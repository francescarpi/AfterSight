//! The terminal version drawn into a buffer in memory, with the real background threads loading
//! a throwaway repository.

use std::sync::Arc;
use std::time::{Duration, Instant};

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use super::Tui;
use crate::app::{App, ViewMode};
use crate::git::Scope;
use crate::testutil::{TempRepo, numbered, numbered_with};

struct Harness {
    tui: Tui,
    term: Terminal<TestBackend>,
    _repo: TempRepo,
}

impl Harness {
    fn open(repo: TempRepo) -> Self {
        let mut app = App::with_waker(Arc::new(|| {}), ViewMode::Unified, true);
        app.open(&repo.root());
        let term = Terminal::new(TestBackend::new(120, 30)).unwrap();
        let mut h = Harness { tui: Tui::new(app), term, _repo: repo };
        h.settle("first diff", |app| app.snapshot.is_some() && app.loaded.is_some());
        h
    }

    fn frame(&mut self) {
        let tui = &mut self.tui;
        self.term.draw(|f| tui.draw(f)).unwrap();
    }

    fn settle(&mut self, what: &str, done: impl Fn(&App) -> bool) {
        let start = Instant::now();
        loop {
            self.frame();
            if done(&self.tui.app) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn press(&mut self, code: KeyCode) {
        self.tui.key(KeyEvent::new(code, KeyModifiers::NONE));
        self.frame();
    }

    /// The screen as text, one line per row.
    fn screen(&self) -> String {
        let buf = self.term.backend().buffer();
        (0..buf.area.height)
            .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn selected(&self) -> String {
        self.tui.app.selected.clone().unwrap_or_default()
    }
}

/// Two committed files, both changed, and one untracked.
fn repo() -> TempRepo {
    let repo = TempRepo::new();
    repo.write("a.txt", &numbered(100));
    repo.write("src/b.rs", "fn main() {}\n");
    repo.commit_all("init");
    repo.write("a.txt", &numbered_with(100, &[(50, "changed fifty")]));
    repo.write("src/b.rs", "fn main() {\n    println!(\"hi\");\n}\n");
    repo.write("new.md", "# New\n");
    repo
}

#[test]
fn shows_the_files_and_the_diff() {
    let mut h = Harness::open(repo());
    let screen = h.screen();
    for text in ["AfterSight", "a.txt", "src/b.rs", "new.md", "TO REVIEW · 3", "0 of 3 reviewed"] {
        assert!(screen.contains(text), "{text:?} missing in:\n{screen}");
    }
    // Folders come first, as in the window.
    assert_eq!(h.selected(), "src/b.rs");
    assert!(screen.contains("println!(\"hi\");"), "{screen}");

    h.tui.app.select("a.txt".into());
    h.settle("a.txt", |app| app.loaded.as_ref().is_some_and(|l| l.key.path == "a.txt"));
    let screen = h.screen();
    assert!(screen.contains("line 50") && screen.contains("changed fifty"), "{screen}");
}

#[test]
fn keys_move_between_files_and_scopes() {
    let mut h = Harness::open(repo());
    let order: Vec<String> = h.tui.app.visible_files().iter().map(|f| f.path.clone()).collect();
    h.press(KeyCode::Char('n'));
    assert_eq!(h.selected(), order[1]);
    h.press(KeyCode::Char('p'));
    h.press(KeyCode::Char('p'));
    assert_eq!(h.selected(), order[0]);

    h.press(KeyCode::Char('3'));
    assert_eq!(h.tui.app.scope, Scope::Unstaged);
    h.press(KeyCode::Tab);
    assert_eq!(h.tui.app.scope, Scope::All);
    h.press(KeyCode::BackTab);
    assert_eq!(h.tui.app.scope, Scope::Unstaged);

    // Nothing staged: the diff pane says so instead of showing a file.
    h.press(KeyCode::Char('2'));
    assert_eq!(h.tui.app.selected, None);
}

#[test]
fn every_file_draws_in_every_scope() {
    let mut h = Harness::open(repo());
    for scope in ['1', '2', '3'] {
        h.press(KeyCode::Char(scope));
        let files: Vec<String> = h.tui.app.visible_files().iter().map(|f| f.path.clone()).collect();
        for path in files {
            h.tui.app.select(path.clone());
            h.settle(&path, |app| app.loaded.as_ref().is_some_and(|l| l.key.path == path));
            // Scrolling past either end, and sideways, must not panic.
            for key in [KeyCode::End, KeyCode::Char('l'), KeyCode::Home, KeyCode::Char('h'), KeyCode::Char('k')] {
                h.press(key);
            }
        }
    }
}

#[test]
fn scrolls_and_stays_within_the_diff() {
    let repo = TempRepo::new();
    repo.write("long.txt", &numbered(10));
    repo.commit_all("init");
    repo.write("long.txt", &numbered(200));
    let mut h = Harness::open(repo);
    h.press(KeyCode::Char('j'));
    assert_eq!(h.tui.app.scroll.offset, 1.0);
    h.press(KeyCode::End);
    let max = h.tui.app.scroll.content_h - h.tui.app.scroll.viewport_h;
    assert_eq!(h.tui.app.scroll.offset, max);
    assert!(h.screen().contains("line 200"), "{}", h.screen());
    h.press(KeyCode::Char('g'));
    assert_eq!(h.tui.app.scroll.offset, 0.0);
}

#[test]
fn marking_reviewed_moves_on_and_regroups() {
    let mut h = Harness::open(repo());
    let first = h.selected();
    h.press(KeyCode::Char('r'));
    assert!(h.tui.app.reviews.is_reviewed(h.tui.app.snapshot.as_ref().unwrap().files.iter().find(|f| f.path == first).unwrap()));
    assert_ne!(h.selected(), first);
    let screen = h.screen();
    assert!(screen.contains("REVIEWED · 1") && screen.contains("1 of 3 reviewed"), "{screen}");
}

#[test]
fn clicking_a_file_selects_it() {
    let mut h = Harness::open(repo());
    let target = h.tui.app.visible_files()[2].path.clone();
    let row = h.tui.list_rows.iter().position(|p| p.as_deref() == Some(target.as_str())).unwrap();
    let area = h.tui.list_area;
    h.tui.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: area.x + 2,
        row: area.y + row as u16,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(h.selected(), target);
}

#[test]
fn quits_on_q_and_ctrl_c() {
    let mut h = Harness::open(repo());
    h.press(KeyCode::Char('q'));
    assert!(h.tui.quit);
    h.tui.quit = false;
    h.tui.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(h.tui.quit);
}
