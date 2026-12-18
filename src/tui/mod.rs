//! The terminal version (`aftersight tui`): the same `App` as a window (repository, background
//! threads, selection, diff cache, review marks), drawn with ratatui instead of egui.
//!
//! In here the scroll offsets of `App` (`scroll`, `pending_scroll`, `pending_hscroll`) count
//! rows and characters, not points.

mod draw;

use std::io;
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton,
    MouseEvent, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::layout::{Position, Rect};

use crate::app::{App, ViewMode};
use crate::git::Scope;
use crate::theme;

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
    quit: bool,
}

impl Tui {
    pub fn new(app: App) -> Self {
        Tui { app, list_area: Rect::default(), diff_area: Rect::default(), list_offset: 0, list_rows: Vec::new(), quit: false }
    }

    /// One key press.
    pub fn key(&mut self, key: KeyEvent) {
        if key.kind == KeyEventKind::Release {
            return;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let page = (self.app.scroll.viewport_h - 2.0).max(1.0);
        match key.code {
            KeyCode::Char('c') if ctrl => self.quit = true,
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Char('r') if ctrl => self.app.refresh(),
            KeyCode::Char('n') => self.app.move_selection(1),
            KeyCode::Char('p') => self.app.move_selection(-1),
            KeyCode::Char('d') if ctrl => self.scroll_by(page / 2.0),
            KeyCode::Char('u') if ctrl => self.scroll_by(-page / 2.0),
            KeyCode::Char('f') if ctrl => self.scroll_by(page),
            KeyCode::Char('b') if ctrl => self.scroll_by(-page),
            KeyCode::Char('j') | KeyCode::Down => self.scroll_by(1.0),
            KeyCode::Char('k') | KeyCode::Up => self.scroll_by(-1.0),
            KeyCode::Char(' ') | KeyCode::PageDown => self.scroll_by(page),
            KeyCode::PageUp => self.scroll_by(-page),
            KeyCode::Char('g') | KeyCode::Home => self.app.pending_scroll = Some(0.0),
            KeyCode::Char('G') | KeyCode::End => self.scroll_by(f32::MAX / 2.0),
            KeyCode::Char('l') | KeyCode::Right => self.hscroll_by(HSCROLL_CHARS),
            KeyCode::Char('h') | KeyCode::Left => self.hscroll_by(-HSCROLL_CHARS),
            KeyCode::Char('r') => {
                if let Some(path) = self.app.selected.clone() {
                    self.app.toggle_reviewed(&path);
                }
            }
            KeyCode::Char('1') => self.app.set_scope(Scope::All),
            KeyCode::Char('2') => self.app.set_scope(Scope::Staged),
            KeyCode::Char('3') => self.app.set_scope(Scope::Unstaged),
            KeyCode::Tab => self.app.set_scope(next_scope(self.app.scope, 1)),
            KeyCode::BackTab => self.app.set_scope(next_scope(self.app.scope, -1)),
            _ => {}
        }
    }

    pub fn mouse(&mut self, m: MouseEvent) {
        let at = Position::new(m.column, m.row);
        let over_diff = self.diff_area.contains(at);
        match m.kind {
            MouseEventKind::ScrollDown if over_diff => self.scroll_by(WHEEL_ROWS),
            MouseEventKind::ScrollUp if over_diff => self.scroll_by(-WHEEL_ROWS),
            MouseEventKind::ScrollRight if over_diff => self.hscroll_by(WHEEL_ROWS),
            MouseEventKind::ScrollLeft if over_diff => self.hscroll_by(-WHEEL_ROWS),
            MouseEventKind::ScrollDown if self.list_area.contains(at) => self.app.move_selection(1),
            MouseEventKind::ScrollUp if self.list_area.contains(at) => self.app.move_selection(-1),
            MouseEventKind::Down(MouseButton::Left) if self.list_area.contains(at) => {
                let row = (m.row - self.list_area.y) as usize;
                if let Some(Some(path)) = self.list_rows.get(row) {
                    self.app.select(path.clone());
                }
            }
            _ => {}
        }
    }

    fn scroll_by(&mut self, rows: f32) {
        let from = self.app.pending_scroll.unwrap_or(self.app.scroll.offset);
        self.app.pending_scroll = Some((from + rows).max(0.0));
    }

    fn hscroll_by(&mut self, chars: f32) {
        let from = self.app.pending_hscroll.unwrap_or(self.app.scroll.offset_x);
        self.app.pending_hscroll = Some((from + chars).max(0.0));
    }

    /// Apply the background threads' news and draw.
    pub fn draw(&mut self, frame: &mut ratatui::Frame) {
        self.app.poll();
        self.app.update_layout();
        draw::frame(self, frame);
    }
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
    let _ = execute!(io::stdout(), EnableMouseCapture);
    std::thread::spawn(move || {
        while let Ok(e) = event::read() {
            if tx.send(Msg::Input(e)).is_err() {
                return;
            }
        }
    });

    let result = (|| -> io::Result<()> {
        while !tui.quit {
            terminal.draw(|f| tui.draw(f))?;
            let first = match rx.recv_timeout(IDLE_REDRAW) {
                Ok(msg) => msg,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            };
            for msg in std::iter::once(first).chain(rx.try_iter()) {
                match msg {
                    Msg::Input(Event::Key(k)) => tui.key(k),
                    Msg::Input(Event::Mouse(m)) => tui.mouse(m),
                    Msg::Input(_) | Msg::Wake => {}
                }
            }
        }
        Ok(())
    })();

    let _ = execute!(io::stdout(), DisableMouseCapture);
    ratatui::restore();
    result.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
