//! The terminal version (`aftersight tui`): the same `App` as a window (repository, background
//! threads, selection, diff cache, review marks, comments for the agent), drawn with ratatui
//! instead of egui.
//!
//! In here the scroll offsets of `App` (`scroll`, `pending_scroll`, `pending_hscroll`) count
//! rows and characters, not points.

mod draw;
mod editor;

use std::io;
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, Event, KeyCode,
    KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::layout::{Position, Rect};

use crate::app::{App, ViewMode};
use crate::diff::{LineKind, Row};
use crate::git::Scope;
use crate::handoff::Comment;
use crate::theme;
use crate::worker::DiffKey;
use editor::TextBox;

/// How often the screen is drawn again with nothing happening (the "updated N s ago" label,
/// the "Loading…" message).
const IDLE_REDRAW: Duration = Duration::from_millis(500);
/// Rows scrolled by the mouse wheel.
const WHEEL_ROWS: f32 = 3.0;
/// Characters scrolled sideways by `h` / `l`.
const HSCROLL_CHARS: f32 = 8.0;

enum Msg {
    Input(Event),
    /// A background thread has something.
    Wake,
}

/// The terminal frontend's own state, around the shared `App`.
pub struct Tui {
    pub app: App,
    /// Where the last frame drew the file list and the diff (for the mouse).
    list_area: Rect,
    diff_area: Rect,
    /// First row of the file list on screen, and the file of each row drawn (for clicks).
    list_offset: usize,
    list_rows: Vec<Option<String>>,
    /// The diff row the line cursor is on, and the diff it is in.
    cursor: usize,
    cursor_for: Option<DiffKey>,
    /// The cursor moved by the keyboard: the view follows it on the next frame.
    cursor_moved: bool,
    /// The other end of the lines picked for a comment (`V`, or a drag), if any.
    anchor: Option<usize>,
    /// Where a mouse drag over the diff started.
    drag_from: Option<usize>,
    /// The text of the comment being written (`app.comment`), and the width it wraps at.
    text: Option<TextBox>,
    text_width: usize,
    /// The list of comments (`L`) is open, with this one selected.
    list: Option<usize>,
    quit: bool,
}

impl Tui {
    pub fn new(app: App) -> Self {
        Tui {
            app,
            list_area: Rect::default(),
            diff_area: Rect::default(),
            list_offset: 0,
            list_rows: Vec::new(),
            cursor: 0,
            cursor_for: None,
            cursor_moved: false,
            anchor: None,
            drag_from: None,
            text: None,
            text_width: 60,
            list: None,
            quit: false,
        }
    }

    /// One key press.
    pub fn key(&mut self, key: KeyEvent) {
        if key.kind == KeyEventKind::Release {
            return;
        }
        if self.app.comment.is_some() {
            return self.editor_key(key);
        }
        if self.list.is_some() {
            return self.list_key(key);
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let page = (self.app.scroll.viewport_h - 2.0).max(1.0);
        match key.code {
            KeyCode::Char('c') if ctrl => self.quit = true,
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('r') if ctrl => self.app.refresh(),
            KeyCode::Char('n') => self.app.move_selection(1),
            KeyCode::Char('p') => self.app.move_selection(-1),
            KeyCode::Char('d') if ctrl => self.page(page / 2.0),
            KeyCode::Char('u') if ctrl => self.page(-page / 2.0),
            KeyCode::Char('f') if ctrl => self.page(page),
            KeyCode::Char('b') if ctrl => self.page(-page),
            KeyCode::Char('j') | KeyCode::Down => self.move_cursor(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_cursor(-1),
            KeyCode::Char(' ') | KeyCode::PageDown => self.page(page),
            KeyCode::PageUp => self.page(-page),
            KeyCode::Char('g') | KeyCode::Home => self.move_cursor(isize::MIN / 2),
            KeyCode::Char('G') | KeyCode::End => self.move_cursor(isize::MAX / 2),
            KeyCode::Char('l') | KeyCode::Right => self.hscroll_by(HSCROLL_CHARS),
            KeyCode::Char('h') | KeyCode::Left => self.hscroll_by(-HSCROLL_CHARS),
            KeyCode::Char('r') => {
                if let Some(path) = self.app.selected.clone() {
                    self.app.toggle_reviewed(&path);
                }
            }
            KeyCode::Char('V') => self.anchor = if self.anchor.is_some() { None } else { Some(self.cursor) },
            KeyCode::Esc => self.anchor = None,
            KeyCode::Char('c') => match self.picked_lines() {
                Some((old, start, end)) => {
                    self.app.comment_lines(old, start, end);
                    self.anchor = None;
                }
                None => self.app.comment_file(),
            },
            KeyCode::Char('C') => self.app.edit_comment(Comment::default()),
            KeyCode::Char('L') if !self.app.handoff.drafts.is_empty() => self.list = Some(0),
            KeyCode::Char('1') => self.app.set_scope(Scope::All),
            KeyCode::Char('2') => self.app.set_scope(Scope::Staged),
            KeyCode::Char('3') => self.app.set_scope(Scope::Unstaged),
            KeyCode::Tab => self.app.set_scope(next_scope(self.app.scope, 1)),
            KeyCode::BackTab => self.app.set_scope(next_scope(self.app.scope, -1)),
            _ => {}
        }
    }

    /// Keys while a comment is being written: they are text, except the ones that close it,
    /// which keep it as a draft (an empty one is removed).
    fn editor_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Esc => self.close_editor(),
            KeyCode::Char('s' | 'c') if ctrl => self.close_editor(),
            _ => {
                let width = self.text_width;
                self.text.get_or_insert_with(|| TextBox::new(&self.app.comment.as_ref().unwrap().comment.text)).key(key, width);
            }
        }
    }

    fn close_editor(&mut self) {
        let Some(mut editor) = self.app.comment.take() else { return };
        if let Some(text) = self.text.take() {
            editor.comment.text = text.text();
        }
        self.app.save_comment(editor.comment);
    }

    fn list_key(&mut self, key: KeyEvent) {
        let n = self.app.handoff.drafts.len();
        let Some(i) = self.list.filter(|&i| i < n) else {
            self.list = None;
            return;
        };
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => self.list = Some((i + 1).min(n - 1)),
            KeyCode::Char('k') | KeyCode::Up => self.list = Some(i.saturating_sub(1)),
            KeyCode::Enter => {
                self.list = None;
                let draft = self.app.handoff.drafts[i].clone();
                self.app.open_draft(draft);
            }
            KeyCode::Esc | KeyCode::Char('q' | 'L') => self.list = None,
            _ => {}
        }
    }

    /// Pasted text (only a comment being written takes it).
    pub fn paste(&mut self, text: &str) {
        if let (Some(_), Some(t)) = (&self.app.comment, &mut self.text) {
            t.paste(text);
        }
    }

    pub fn mouse(&mut self, m: MouseEvent) {
        if self.app.comment.is_some() || self.list.is_some() {
            return;
        }
        let at = Position::new(m.column, m.row);
        let over_diff = self.diff_area.contains(at);
        let diff_row = || self.app.scroll.offset as usize + (m.row - self.diff_area.y) as usize;
        match m.kind {
            MouseEventKind::ScrollDown if over_diff => self.scroll_by(WHEEL_ROWS),
            MouseEventKind::ScrollUp if over_diff => self.scroll_by(-WHEEL_ROWS),
            MouseEventKind::ScrollRight if over_diff => self.hscroll_by(WHEEL_ROWS),
            MouseEventKind::ScrollLeft if over_diff => self.hscroll_by(-WHEEL_ROWS),
            MouseEventKind::ScrollDown if self.list_area.contains(at) => self.app.move_selection(1),
            MouseEventKind::ScrollUp if self.list_area.contains(at) => self.app.move_selection(-1),
            MouseEventKind::Down(MouseButton::Left) if over_diff => {
                self.cursor = diff_row();
                self.anchor = None;
                self.drag_from = Some(self.cursor);
            }
            MouseEventKind::Drag(MouseButton::Left) if over_diff && self.drag_from.is_some() => {
                self.cursor = diff_row();
                self.anchor = self.drag_from;
            }
            MouseEventKind::Up(_) => self.drag_from = None,
            MouseEventKind::Down(MouseButton::Left) if self.list_area.contains(at) => {
                let row = (m.row - self.list_area.y) as usize;
                if let Some(Some(path)) = self.list_rows.get(row) {
                    self.app.select(path.clone());
                }
            }
            _ => {}
        }
    }

    fn move_cursor(&mut self, rows: isize) {
        let (first, last) = cursor_range(&self.app.layout.rows);
        self.cursor = (self.cursor as isize).saturating_add(rows).clamp(first as isize, last as isize) as usize;
        self.cursor_moved = true;
    }

    /// Scroll by a page (or part of one), with the cursor.
    fn page(&mut self, rows: f32) {
        self.scroll_by(rows);
        self.move_cursor(rows as isize);
    }

    fn scroll_by(&mut self, rows: f32) {
        let from = self.app.pending_scroll.unwrap_or(self.app.scroll.offset);
        self.app.pending_scroll = Some((from + rows).max(0.0));
    }

    fn hscroll_by(&mut self, chars: f32) {
        let from = self.app.pending_hscroll.unwrap_or(self.app.scroll.offset_x);
        self.app.pending_hscroll = Some((from + chars).max(0.0));
    }

    /// The side and line of a diff row, for comments: deleted lines are on the old side, the
    /// rest on the new one (the numbers the agent sees).
    fn line_of(&self, row: usize) -> Option<(bool, u32)> {
        let loaded = self.app.loaded.as_ref()?;
        match *self.app.layout.rows.get(row)? {
            Row::Line(h, l) => {
                let line = loaded.diff.line((h, l));
                let old = line.kind == LineKind::Del;
                Some((old, if old { line.old_no } else { line.new_no }?))
            }
            Row::Source { new, .. } => Some((false, new)),
            _ => None,
        }
    }

    /// The lines picked for a comment: on the side of the first line, from the anchor to the
    /// cursor.
    fn picked_lines(&self) -> Option<(bool, u32, u32)> {
        let anchor = self.anchor?;
        let (a, b) = (anchor.min(self.cursor), anchor.max(self.cursor));
        let (old, _) = (a..=b).find_map(|r| self.line_of(r))?;
        let numbers: Vec<u32> = (a..=b).filter_map(|r| self.line_of(r)).filter(|l| l.0 == old).map(|l| l.1).collect();
        Some((old, *numbers.iter().min()?, *numbers.iter().max()?))
    }

    /// Apply the background threads' news and draw.
    pub fn draw(&mut self, frame: &mut ratatui::Frame) {
        self.app.poll();
        self.app.update_layout();
        match &self.app.comment {
            Some(editor) if self.text.is_none() => self.text = Some(TextBox::new(&editor.comment.text)),
            None => self.text = None,
            _ => {}
        }
        draw::frame(self, frame);
        // The agent knows how the review ended: like the window, the terminal closes.
        if self.app.finished {
            self.quit = true;
        }
    }
}

/// The rows the line cursor can be on: not the blank ones around the diff.
fn cursor_range(rows: &[Row]) -> (usize, usize) {
    let first = rows.iter().position(|r| *r != Row::Gap).unwrap_or(0);
    let last = rows.iter().rposition(|r| *r != Row::Gap).unwrap_or(0).max(first);
    (first, last)
}

fn next_scope(scope: Scope, dir: isize) -> Scope {
    const ALL: [Scope; 3] = [Scope::All, Scope::Staged, Scope::Unstaged];
    let i = ALL.iter().position(|&s| s == scope).unwrap_or(0) as isize;
    ALL[(i + dir).rem_euclid(ALL.len() as isize) as usize]
}

/// The theme chosen in the app's settings, read from eframe's storage (a JSON map of strings).
fn load_theme() {
    let saved = eframe::storage_dir("aftersight")
        .and_then(|dir| std::fs::read_to_string(dir.join("app.ron")).ok())
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|v| v.get("theme")?.as_str().map(str::to_owned));
    if let Some(id) = saved {
        theme::set_theme(&id);
    }
}

/// Run the terminal version on the repository at `path` until the user quits.
pub fn run(path: &Path) -> Result<(), String> {
    load_theme();
    let (tx, rx) = mpsc::channel();
    let wake = tx.clone();
    let mut app = App::with_waker(Arc::new(move || drop(wake.send(Msg::Wake))), ViewMode::Unified, true);
    app.open(path);
    if app.repo.is_none() {
        return Err(app.error.unwrap_or_else(|| format!("cannot open {}", path.display())));
    }
    let mut tui = Tui::new(app);

    let mut terminal = ratatui::init();
    let _ = execute!(io::stdout(), EnableMouseCapture, EnableBracketedPaste);
    std::thread::spawn(move || {
        while let Ok(e) = event::read() {
            if tx.send(Msg::Input(e)).is_err() {
                return;
            }
        }
    });

    let result = (|| -> io::Result<()> {
        loop {
            terminal.draw(|f| tui.draw(f))?;
            if tui.quit {
                return Ok(());
            }
            let first = match rx.recv_timeout(IDLE_REDRAW) {
                Ok(msg) => msg,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            };
            for msg in std::iter::once(first).chain(rx.try_iter()) {
                match msg {
                    Msg::Input(Event::Key(k)) => tui.key(k),
                    Msg::Input(Event::Mouse(m)) => tui.mouse(m),
                    Msg::Input(Event::Paste(text)) => tui.paste(&text),
                    Msg::Input(_) | Msg::Wake => {}
                }
            }
        }
    })();

    // Never lose a comment being written.
    tui.close_editor();
    let _ = execute!(io::stdout(), DisableMouseCapture, DisableBracketedPaste);
    ratatui::restore();
    if tui.app.finished {
        println!("The agent knows how the review ended.");
    }
    result.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
