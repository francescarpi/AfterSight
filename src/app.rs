//! Application state and the logic that is independent of drawing.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui;

use crate::diff::{self, FileDiff, Row};
use crate::git::{self, FileEntry, Scope, Snapshot, Stats};
use crate::highlight::Highlighter;
use crate::ui;

/// How often the working tree is re-read.
pub const REFRESH_EVERY: Duration = Duration::from_secs(2);
/// Height of one diff row, in points.
pub const ROW_H: f32 = 20.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Unified,
    Split,
}

/// The diff currently on screen.
pub struct LoadedDiff {
    pub path: String,
    pub scope: Scope,
    raw: String,
    pub diff: FileDiff,
    pub language: String,
}

/// Scroll position of the diff, as reported by the last frame.
#[derive(Default, Clone, Copy)]
pub struct ScrollInfo {
    pub offset: f32,
    pub viewport_h: f32,
    pub content_h: f32,
}

pub struct App {
    pub repo: Option<PathBuf>,
    pub snapshot: Option<Snapshot>,
    pub scope: Scope,
    pub view: ViewMode,
    pub filter: String,
    pub selected: Option<String>,
    pub loaded: Option<LoadedDiff>,
    pub error: Option<String>,
    pub last_refresh: Instant,
    pub collapsed_dirs: std::collections::HashSet<String>,

    pub scroll: ScrollInfo,
    /// Scroll to this offset on the next frame.
    pub pending_scroll: Option<f32>,
    pub focus_filter: bool,

    highlighter: Highlighter,
    pick_on_start: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_path: Option<PathBuf>) -> Self {
        crate::theme::apply(&cc.egui_ctx);
        let mut app = App {
            repo: None,
            snapshot: None,
            scope: Scope::All,
            view: ViewMode::Unified,
            filter: String::new(),
            selected: None,
            loaded: None,
            error: None,
            last_refresh: Instant::now(),
            collapsed_dirs: Default::default(),
            scroll: ScrollInfo::default(),
            pending_scroll: None,
            focus_filter: false,
            highlighter: Highlighter::new(),
            pick_on_start: false,
        };
        match initial_path {
            Some(path) => app.open(&path),
            None => app.pick_on_start = true,
        }
        app
    }

    // ---------- repository ----------

    pub fn open(&mut self, path: &Path) {
        self.snapshot = None;
        self.selected = None;
        self.loaded = None;
        self.filter.clear();
        self.collapsed_dirs.clear();
        match git::repo_root(path) {
            Ok(root) => {
                self.repo = Some(root);
                self.error = None;
                self.refresh();
            }
            Err(e) => {
                self.repo = None;
                self.error = Some(format!("{} no es un repositorio git: {e}", path.display()));
            }
        }
    }

    pub fn pick_folder(&mut self) {
        if let Some(path) = rfd::FileDialog::new().pick_folder() {
            self.open(&path);
        }
    }

    pub fn refresh(&mut self) {
        self.last_refresh = Instant::now();
        let Some(root) = self.repo.clone() else { return };
        match git::snapshot(&root) {
            Ok(snap) => {
                if self.snapshot.as_ref() != Some(&snap) {
                    self.snapshot = Some(snap);
                }
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
        self.ensure_selection();
        self.load_diff();
    }

    // ---------- file list ----------

    /// Files visible in the sidebar (scope + filter), in tree order:
    /// folders first (alphabetically), then files at the root.
    pub fn visible_files(&self) -> Vec<&FileEntry> {
        let Some(snap) = &self.snapshot else { return Vec::new() };
        let needle = self.filter.to_lowercase();
        let mut files: Vec<&FileEntry> = snap
            .files
            .iter()
            .filter(|f| f.in_scope(self.scope))
            .filter(|f| needle.is_empty() || f.path.to_lowercase().contains(&needle))
            .collect();
        files.sort_by(|a, b| {
            (a.dir().is_empty(), a.dir(), a.file_name()).cmp(&(b.dir().is_empty(), b.dir(), b.file_name()))
        });
        files
    }

    pub fn scope_count(&self, scope: Scope) -> usize {
        self.snapshot
            .as_ref()
            .map_or(0, |s| s.files.iter().filter(|f| f.in_scope(scope)).count())
    }

    /// Total lines added/removed in the current scope.
    pub fn scope_totals(&self) -> (usize, Stats) {
        let Some(snap) = &self.snapshot else { return (0, Stats::default()) };
        let mut total = Stats::default();
        let mut n = 0;
        for f in snap.files.iter().filter(|f| f.in_scope(self.scope)) {
            n += 1;
            if let Some(s) = f.stats(self.scope) {
                total.added += s.added;
                total.deleted += s.deleted;
            }
        }
        (n, total)
    }

    pub fn selected_file(&self) -> Option<&FileEntry> {
        let sel = self.selected.as_ref()?;
        self.snapshot.as_ref()?.files.iter().find(|f| &f.path == sel && f.in_scope(self.scope))
    }

    /// Keep the selection valid: if the selected file is gone, pick the first visible one.
    fn ensure_selection(&mut self) {
        let visible = self.visible_files();
        let still_there = self.selected.as_ref().is_some_and(|s| visible.iter().any(|f| &f.path == s));
        if !still_there {
            self.selected = visible.first().map(|f| f.path.clone());
        }
    }

    pub fn select(&mut self, path: String) {
        if self.selected.as_ref() != Some(&path) {
            self.selected = Some(path);
            self.load_diff();
        }
    }

    pub fn set_scope(&mut self, scope: Scope) {
        if self.scope != scope {
            self.scope = scope;
            self.ensure_selection();
            self.load_diff();
        }
    }

    pub fn filter_changed(&mut self) {
        self.ensure_selection();
        self.load_diff();
    }

    /// Move the selection by `delta` within the visible files.
    pub fn move_selection(&mut self, delta: isize) {
        let visible = self.visible_files();
        if visible.is_empty() {
            return;
        }
        let current = self
            .selected
            .as_ref()
            .and_then(|s| visible.iter().position(|f| &f.path == s));
        let next = match current {
            Some(i) => (i as isize + delta).clamp(0, visible.len() as isize - 1) as usize,
            None => 0,
        };
        let path = visible[next].path.clone();
        self.select(path);
    }

    // ---------- diff ----------

    /// (Re)load the diff of the selected file. Keeps the parsed diff (and the
    /// scroll position) when nothing changed.
    fn load_diff(&mut self) {
        let (Some(root), Some(file)) = (self.repo.clone(), self.selected_file().cloned()) else {
            self.loaded = None;
            return;
        };
        let raw = match git::file_diff(&root, &file, self.scope) {
            Ok(raw) => raw,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        let same_file = self
            .loaded
            .as_ref()
            .is_some_and(|l| l.path == file.path && l.scope == self.scope);
        if same_file && self.loaded.as_ref().is_some_and(|l| l.raw == raw) {
            return;
        }
        let mut parsed = diff::parse(&raw);
        self.highlighter.highlight(&mut parsed, &file.path);
        if !same_file {
            self.pending_scroll = Some(0.0);
        }
        self.loaded = Some(LoadedDiff {
            path: file.path.clone(),
            scope: self.scope,
            raw,
            diff: parsed,
            language: self.highlighter.language(&file.path),
        });
    }

    /// Row indices where hunks start, in the current view.
    pub fn hunk_rows(&self) -> Vec<usize> {
        let Some(l) = &self.loaded else { return Vec::new() };
        l.diff
            .rows(self.view == ViewMode::Split)
            .iter()
            .enumerate()
            .filter_map(|(i, r)| matches!(r, Row::Hunk(_)).then_some(i))
            .collect()
    }

    /// 1-based index of the hunk at the top of the viewport.
    pub fn current_hunk(&self) -> usize {
        let top = self.scroll.offset + ROW_H * 1.5;
        self.hunk_rows().iter().filter(|&&r| r as f32 * ROW_H <= top).count().max(1)
    }

    pub fn jump_hunk(&mut self, forward: bool) {
        let rows = self.hunk_rows();
        let offset = self.scroll.offset;
        // Leave the gap row above the hunk header visible.
        let target = |r: usize| (r.saturating_sub(1)) as f32 * ROW_H;
        let next = if forward {
            rows.iter().map(|&r| target(r)).find(|&y| y > offset + 1.0)
        } else {
            rows.iter().rev().map(|&r| target(r)).find(|&y| y < offset - 1.0)
        };
        if let Some(y) = next {
            self.pending_scroll = Some(y);
        }
    }

    // ---------- per-frame ----------

    fn handle_keys(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        let typing = ctx.egui_wants_keyboard_input();
        let mut actions = Vec::new();
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::COMMAND, Key::R) {
                actions.push("refresh");
            }
            if i.consume_key(Modifiers::COMMAND, Key::O) {
                actions.push("open");
            }
            if i.consume_key(Modifiers::COMMAND, Key::P) {
                actions.push("filter");
            }
            if typing {
                if i.consume_key(Modifiers::NONE, Key::Escape) {
                    actions.push("unfocus");
                }
                return;
            }
            for (key, action) in [
                (Key::J, "next-file"),
                (Key::ArrowDown, "next-file"),
                (Key::K, "prev-file"),
                (Key::ArrowUp, "prev-file"),
                (Key::N, "next-hunk"),
                (Key::P, "prev-hunk"),
                (Key::V, "toggle-view"),
            ] {
                if i.consume_key(Modifiers::NONE, key) {
                    actions.push(action);
                }
            }
        });
        for action in actions {
            match action {
                "refresh" => self.refresh(),
                "open" => self.pick_folder(),
                "filter" => self.focus_filter = true,
                "unfocus" => ctx.memory_mut(|m| m.stop_text_input()),
                "next-file" => self.move_selection(1),
                "prev-file" => self.move_selection(-1),
                "next-hunk" => self.jump_hunk(true),
                "prev-hunk" => self.jump_hunk(false),
                "toggle-view" => {
                    self.view = match self.view {
                        ViewMode::Unified => ViewMode::Split,
                        ViewMode::Split => ViewMode::Unified,
                    }
                }
                _ => {}
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.pick_on_start {
            self.pick_on_start = false;
            self.pick_folder();
        }
        if self.repo.is_some() && self.last_refresh.elapsed() >= REFRESH_EVERY {
            self.refresh();
        }
        // Wake up for auto-refresh and the "updated N s ago" label.
        ui.ctx().request_repaint_after(Duration::from_secs(1));

        self.handle_keys(ui.ctx());
        ui::show(self, ui);
    }
}
