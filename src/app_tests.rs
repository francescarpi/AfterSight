//! Tests of a whole window without a screen: egui draws frames in memory, so these run the
//! real app (background threads, git, the views) against throwaway repositories.

use std::time::{Duration, Instant};

use eframe::egui::{self, Pos2, RawInput, Rect, vec2};

use crate::app::{App, Shared, ViewMode};
use crate::diff::{Expand, Row};
use crate::fonts::Fonts;
use crate::git::Scope;
use crate::settings::Settings;
use crate::testutil::{TempRepo, numbered, numbered_with};
use crate::theme;

struct Harness {
    ctx: egui::Context,
    app: App,
    shared: Shared,
    _repo: TempRepo,
}

impl Harness {
    /// A window showing `repo`, once its file list and the first diff have loaded.
    fn open(repo: TempRepo) -> Self {
        let ctx = egui::Context::default();
        let settings = Settings::default();
        theme::set_theme(&settings.theme);
        theme::set_sizes(settings.ui_size, settings.code_size);
        theme::apply(&ctx);
        let mut fonts = Fonts::new(&ctx);
        fonts.update(&ctx, None, None);
        let mut app = App::new(&ctx, ViewMode::Unified);
        app.open(&repo.root());
        let mut h = Harness { ctx, app, shared: Shared { settings, fonts }, _repo: repo };
        h.settle("first diff", |app| app.snapshot.is_some() && app.loaded.is_some());
        h
    }

    fn input() -> RawInput {
        RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1300.0, 800.0))), ..Default::default() }
    }

    /// One normal frame.
    fn frame(&mut self) {
        let (app, shared) = (&mut self.app, &mut self.shared);
        self.ctx.run_ui(Self::input(), |ui| app.frame(ui, shared)).drop_without_applying_deltas();
    }

    /// One frame in which `key` is pressed (no modifiers).
    fn press(&mut self, key: egui::Key) {
        let mut input = Self::input();
        input.events.push(egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        let (app, shared) = (&mut self.app, &mut self.shared);
        self.ctx.run_ui(input, |ui| app.frame(ui, shared)).drop_without_applying_deltas();
    }

    /// Draw frames until `done` holds (the background threads need a moment).
    fn settle(&mut self, what: &str, done: impl Fn(&App) -> bool) {
        let start = Instant::now();
        loop {
            self.frame();
            if done(&self.app) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Select `path` and wait until its diff (with the whole file, if it has one) is shown.
    fn show(&mut self, path: &str) {
        self.app.select(path.to_owned());
        self.settle(path, |app| {
            app.loaded.as_ref().is_some_and(|l| {
                l.key.path == path && (!crate::diff::has_both_sides(&l.diff) || !l.diff.source.is_empty())
            })
        });
        self.frame();
    }

    fn paths(&self) -> Vec<String> {
        self.app.visible_files().iter().map(|f| f.path.clone()).collect()
    }
}

/// `two.txt`: 120 lines, two hunks far apart. `one.txt`: 3 lines, one hunk. Plus an
/// untracked file and a deleted one.
fn sample_repo() -> TempRepo {
    let repo = TempRepo::new();
    repo.write("two.txt", &numbered(120));
    repo.write("one.txt", &numbered(3));
    repo.write("gone.txt", &numbered(4));
    repo.commit_all("init");
    repo.write("two.txt", &numbered_with(120, &[(40, "forty"), (90, "ninety")]));
    repo.write("one.txt", &numbered_with(3, &[(3, "three")]));
    repo.remove("gone.txt");
    repo.write("src/new.rs", "fn main() {}\n");
    repo
}

#[test]
fn every_file_in_every_view_and_scope() {
    let mut h = Harness::open(sample_repo());
    for scope in [Scope::All, Scope::Unstaged, Scope::Staged] {
        h.app.set_scope(scope);
        for view in [ViewMode::Unified, ViewMode::Split] {
            h.app.view = view;
            for path in h.paths() {
                h.show(&path);
                let loaded = h.app.loaded.as_ref().unwrap();
                assert!(!loaded.diff.hunks.is_empty(), "{path} has no hunks");
                assert_eq!(h.app.layout.hidden.len(), loaded.diff.hunks.len() + 1);
            }
        }
    }
}

/// Regression: the selection changing during a frame (a sidebar click, the Reviewed
/// button) used to draw the new diff with the old diff's rows, and panic.
#[test]
fn selection_changes_in_the_middle_of_a_frame() {
    let mut h = Harness::open(sample_repo());
    h.show("one.txt");
    h.show("two.txt");
    for view in [ViewMode::Unified, ViewMode::Split] {
        h.app.view = view;
        for target in ["one.txt", "two.txt", "one.txt"] {
            h.frame();
            let (app, shared) = (&mut h.app, &mut h.shared);
            h.ctx
                .run_ui(Harness::input(), |ui| {
                    // What a click in the sidebar does, after the rows were built.
                    app.select(target.to_owned());
                    crate::ui::show(app, shared, ui);
                })
                .drop_without_applying_deltas();
        }
    }
}

#[test]
fn expanding_folds() {
    let mut h = Harness::open(sample_repo());
    h.show("two.txt");
    let count = |h: &Harness| h.app.layout.rows.iter().filter(|r| matches!(r, Row::Source { .. })).count();
    let hidden = |h: &Harness| h.app.layout.hidden.clone();

    // Default context is 3 lines: hidden 1..=36, 44..=86, 94..=120.
    assert_eq!(hidden(&h), vec![36, 43, 27]);
    assert_eq!(count(&h), 0);

    h.app.expand_fold(1, Expand::Down);
    h.app.expand_fold(1, Expand::Up);
    assert_eq!(hidden(&h), vec![36, 3, 27]);
    assert_eq!(count(&h), 40);

    // The last few lines open in one go and the two hunks join.
    h.app.expand_fold(1, Expand::All);
    assert_eq!(hidden(&h)[1], 0);
    assert!(!h.app.layout.rows.contains(&Row::Hunk(1)));

    // Kept per file and per view.
    h.show("one.txt");
    h.show("two.txt");
    assert_eq!(hidden(&h), vec![36, 0, 27]);
    h.app.view = ViewMode::Split;
    h.frame();
    assert_eq!(hidden(&h), vec![36, 0, 27]);

    // Line numbers of revealed lines match the file.
    h.app.expand_fold(0, Expand::Up);
    let loaded = h.app.loaded.clone().unwrap();
    for row in &h.app.layout.rows {
        if let Row::Source { old, new } = *row {
            assert_eq!(old, new, "no lines added or removed before line 90");
            assert_eq!(loaded.diff.source[new as usize - 1].text, format!("line {new}"));
        }
    }
}

#[test]
fn moving_between_files_and_reviewing() {
    let mut h = Harness::open(sample_repo());
    let paths = h.paths();
    assert_eq!(paths.len(), 4);
    h.show(&paths[0]);

    h.app.move_selection(1);
    assert_eq!(h.app.selected.as_deref(), Some(paths[1].as_str()));
    h.app.move_selection(-1);
    h.app.move_selection(-1);
    assert_eq!(h.app.selected.as_deref(), Some(paths[0].as_str()), "stays on the first file");

    // Marking the selected file as reviewed moves to the next one still to review.
    h.app.toggle_reviewed(&paths[0]);
    assert!(h.app.reviews.is_reviewed(h.app.snapshot.as_ref().unwrap().files.iter().find(|f| f.path == paths[0]).unwrap()));
    assert_ne!(h.app.selected.as_deref(), Some(paths[0].as_str()));
    h.frame();
}

#[test]
fn n_and_p_move_between_files() {
    let mut h = Harness::open(sample_repo());
    let paths = h.paths();
    h.show(&paths[0]);
    h.press(egui::Key::N);
    assert_eq!(h.app.selected.as_deref(), Some(paths[1].as_str()));
    h.press(egui::Key::N);
    assert_eq!(h.app.selected.as_deref(), Some(paths[2].as_str()));
    h.press(egui::Key::P);
    assert_eq!(h.app.selected.as_deref(), Some(paths[1].as_str()));
}
