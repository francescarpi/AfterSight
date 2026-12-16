//! Application state and the logic that is independent of drawing.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use eframe::egui;

use crate::diff::Row;
use crate::git::{self, FileEntry, Scope, Snapshot, Stats};
use crate::fonts::Fonts;
use crate::review::Reviews;
use crate::settings::Settings;
use crate::theme;
use crate::ui;
use crate::worker::{DiffKey, Event, LoadedDiff, Worker};

/// How often the working tree is re-read.
pub const REFRESH_EVERY: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Unified,
    Split,
}

impl ViewMode {
    /// Name used in the settings saved between runs.
    fn key(self) -> &'static str {
        match self {
            ViewMode::Unified => "unified",
            ViewMode::Split => "split",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        [ViewMode::Unified, ViewMode::Split].into_iter().find(|m| m.key() == key)
    }
}

/// Key of the diff view mode in eframe's storage.
const VIEW_KEY: &str = "view";
/// Key of the last opened repository root, reopened on start when no path is given.
const LAST_REPO_KEY: &str = "last_repo";

/// Parsed diffs kept in memory; beyond this many the cache is emptied.
const CACHE_LIMIT: usize = 200;
/// How many files before/after the selection are loaded in advance.
const PREFETCH_AROUND: usize = 2;

/// Scroll position of the diff, as reported by the last frame.
#[derive(Default, Clone, Copy)]
pub struct ScrollInfo {
    pub offset: f32,
    pub viewport_h: f32,
    pub content_h: f32,
    /// Horizontal scroll and how far it can go.
    pub offset_x: f32,
    pub max_x: f32,
}

pub struct App {
    pub repo: Option<PathBuf>,
    pub snapshot: Option<Snapshot>,
    pub scope: Scope,
    pub view: ViewMode,
    pub filter: String,
    pub selected: Option<String>,
    /// When the current selection was made (to delay the "loading" message).
    pub selected_at: Instant,
    /// Diff of the selected file, once it has been loaded.
    pub loaded: Option<Arc<LoadedDiff>>,
    pub error: Option<String>,
    pub last_refresh: Instant,
    status_in_flight: bool,
    pub collapsed_dirs: std::collections::HashSet<String>,
    pub reviews: Reviews,

    pub scroll: ScrollInfo,
    /// Scroll to this offset on the next frame.
    pub pending_scroll: Option<f32>,
    /// Horizontal scroll offset to apply on the next frame (`h` / `l`).
    pub pending_hscroll: Option<f32>,
    pub focus_filter: bool,

    worker: Worker,
    cache: HashMap<DiffKey, Arc<LoadedDiff>>,
    /// Scroll offset per diff, restored when coming back to a file.
    scroll_memory: HashMap<DiffKey, f32>,
    pick_on_start: bool,
    pub settings: Settings,
    /// The settings in effect, to notice changes.
    applied: Option<Settings>,
    pub settings_open: bool,
    pub settings_ui: ui::settings::SettingsUi,
    pub fonts: Fonts,
    /// Folder dialog in progress: its answer arrives here (`None` = cancelled).
    folder_pick: Option<mpsc::Receiver<Option<PathBuf>>>,
    egui_ctx: egui::Context,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_path: Option<PathBuf>) -> Self {
        let mut app = App {
            repo: None,
            snapshot: None,
            scope: Scope::All,
            view: cc
                .storage
                .and_then(|s| s.get_string(VIEW_KEY))
                .and_then(|v| ViewMode::from_key(&v))
                .unwrap_or(ViewMode::Unified),
            filter: String::new(),
            selected: None,
            selected_at: Instant::now(),
            loaded: None,
            error: None,
            last_refresh: Instant::now(),
            status_in_flight: false,
            collapsed_dirs: Default::default(),
            reviews: Reviews::default(),
            scroll: ScrollInfo::default(),
            pending_scroll: None,
            pending_hscroll: None,
            focus_filter: false,
            worker: Worker::spawn(cc.egui_ctx.clone()),
            cache: HashMap::new(),
            scroll_memory: HashMap::new(),
            pick_on_start: false,
            settings: Settings::load(cc.storage),
            applied: None,
            settings_open: false,
            settings_ui: Default::default(),
            fonts: Fonts::new(&cc.egui_ctx),
            folder_pick: None,
            egui_ctx: cc.egui_ctx.clone(),
        };
        app.sync_settings(&cc.egui_ctx);
        // No path argument: reopen the last repository if it still exists, else ask.
        let last_repo = cc
            .storage
            .and_then(|s| s.get_string(LAST_REPO_KEY))
            .map(PathBuf::from)
            .filter(|p| p.is_dir());
        match (initial_path, last_repo) {
            (Some(path), _) => app.open(&path),
            (None, Some(last)) => {
                app.open(&last);
                if app.repo.is_none() {
                    // No longer a repository: ask, as on a first run.
                    app.error = None;
                    app.pick_on_start = true;
                }
            }
            (None, None) => app.pick_on_start = true,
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
        self.cache.clear();
        self.scroll_memory.clear();
        self.status_in_flight = false;
        match git::repo_root(path) {
            Ok(root) => {
                self.reviews = Reviews::load(git::git_dir(&root).ok());
                self.repo = Some(root);
                self.error = None;
                self.refresh();
            }
            Err(e) => {
                self.repo = None;
                self.error = Some(format!("{} is not a git repository: {e}", path.display()));
            }
        }
    }

    /// Show the folder dialog without blocking the event loop.
    ///
    /// The blocking `rfd::FileDialog` runs a nested modal loop inside the winit
    /// event handler; quitting while it is open makes winit abort ("tried to handle
    /// event while another event is currently being handled"). The async dialog is
    /// a sheet on macOS: we only wait for its answer on a helper thread.
    pub fn pick_folder(&mut self) {
        if self.folder_pick.is_some() {
            return;
        }
        let dialog = rfd::AsyncFileDialog::new().pick_folder();
        let (tx, rx) = mpsc::channel();
        let ctx = self.egui_ctx.clone();
        std::thread::spawn(move || {
            let path = pollster::block_on(dialog).map(|f| f.path().to_owned());
            let _ = tx.send(path);
            ctx.request_repaint();
        });
        self.folder_pick = Some(rx);
    }

    fn poll_folder_pick(&mut self) {
        let Some(rx) = &self.folder_pick else { return };
        match rx.try_recv() {
            Ok(path) => {
                self.folder_pick = None;
                if let Some(path) = path {
                    self.open(&path);
                }
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => self.folder_pick = None,
        }
    }

    /// Ask the background thread to re-read the repository.
    pub fn refresh(&mut self) {
        let Some(root) = self.repo.clone() else { return };
        self.status_in_flight = true;
        self.worker.request_snapshot(root);
    }

    /// Apply whatever the background threads have finished.
    fn poll_worker(&mut self) {
        while let Some(event) = self.worker.try_recv() {
            match event {
                Event::Snapshot { root, result } => {
                    if self.repo.as_ref() != Some(&root) {
                        continue;
                    }
                    self.status_in_flight = false;
                    self.last_refresh = Instant::now();
                    match result {
                        Ok(snap) => {
                            self.reviews.sync(&snap.files);
                            if self.snapshot.as_ref() != Some(&snap) {
                                self.snapshot = Some(snap);
                            }
                            self.error = None;
                        }
                        Err(e) => self.error = Some(e),
                    }
                    self.ensure_selection();
                    // Re-check the diff on screen too: its content may change
                    // without the line counts changing.
                    self.show_selected();
                }
                Event::Diff { root, key, result } => {
                    if self.repo.as_ref() != Some(&root) {
                        continue;
                    }
                    let current = self.current_key().as_ref() == Some(&key);
                    match result {
                        Ok(loaded) => {
                            if self.cache.len() >= CACHE_LIMIT {
                                self.cache.clear();
                            }
                            self.cache.insert(key, loaded.clone());
                            if current {
                                self.loaded = Some(loaded);
                                self.prefetch_neighbours();
                            }
                        }
                        Err(e) if current => self.error = Some(e),
                        Err(_) => {}
                    }
                }
            }
        }
    }

    // ---------- file list ----------

    /// Files visible in the sidebar (scope + filter), in display order: files still
    /// to review first, then reviewed ones; within each, folders first
    /// (alphabetically), then files at the root.
    pub fn visible_files(&self) -> Vec<&FileEntry> {
        let Some(snap) = &self.snapshot else { return Vec::new() };
        let needle = self.filter.to_lowercase();
        let mut files: Vec<&FileEntry> = snap
            .files
            .iter()
            .filter(|f| f.in_scope(self.scope))
            .filter(|f| needle.is_empty() || f.path.to_lowercase().contains(&needle))
            .collect();
        let key = |f: &FileEntry| (self.reviews.is_reviewed(f), f.dir().is_empty(), f.dir().to_owned(), f.file_name().to_owned());
        files.sort_by_cached_key(|f| key(f));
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

    /// (reviewed, total) among the files of the current scope.
    pub fn review_progress(&self) -> (usize, usize) {
        let Some(snap) = &self.snapshot else { return (0, 0) };
        let files: Vec<&FileEntry> = snap.files.iter().filter(|f| f.in_scope(self.scope)).collect();
        (files.iter().filter(|f| self.reviews.is_reviewed(f)).count(), files.len())
    }

    /// Mark or unmark a file as reviewed. Marking the selected file moves the
    /// selection to the next file still to review.
    pub fn toggle_reviewed(&mut self, path: &str) {
        let Some(file) = self.snapshot.as_ref().and_then(|s| s.files.iter().find(|f| f.path == path)).cloned() else {
            return;
        };
        let reviewed = !self.reviews.is_reviewed(&file);
        let next = if reviewed && self.selected.as_deref() == Some(path) {
            let pending: Vec<String> = self
                .visible_files()
                .into_iter()
                .filter(|f| !self.reviews.is_reviewed(f))
                .map(|f| f.path.clone())
                .collect();
            pending.iter().position(|p| p == path).and_then(|i| {
                pending.get(i + 1).or_else(|| i.checked_sub(1).and_then(|j| pending.get(j))).cloned()
            })
        } else {
            None
        };
        self.reviews.set(&file, reviewed);
        if let Some(next) = next {
            self.select(next);
        }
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
            self.show_selected();
        }
    }

    pub fn set_scope(&mut self, scope: Scope) {
        if self.scope != scope {
            self.scope = scope;
            self.ensure_selection();
            self.show_selected();
        }
    }

    pub fn filter_changed(&mut self) {
        self.ensure_selection();
        self.show_selected();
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

    fn current_key(&self) -> Option<DiffKey> {
        self.selected.as_ref().map(|p| DiffKey { path: p.clone(), scope: self.scope })
    }

    /// Show the selected file's diff: instantly from the cache if we have it, and
    /// ask the background thread to (re)load it either way.
    fn show_selected(&mut self) {
        let key = self.current_key();
        let previous = self.loaded.as_ref().map(|l| l.key.clone());
        if key != previous {
            // Remember where we were in the old file, and go back to where we
            // were in the new one.
            if let Some(prev) = previous {
                self.scroll_memory.insert(prev, self.scroll.offset);
            }
            self.pending_scroll = Some(key.as_ref().and_then(|k| self.scroll_memory.get(k)).copied().unwrap_or(0.0));
            self.selected_at = Instant::now();
            self.loaded = key.as_ref().and_then(|k| self.cache.get(k)).cloned();
        }
        let (Some(root), Some(file)) = (self.repo.clone(), self.selected_file().cloned()) else {
            self.loaded = None;
            return;
        };
        // A diff highlighted with an older theme or code size is loaded again.
        let known = self.loaded.as_ref().filter(|l| l.style == theme::style_gen()).map(|l| l.raw_hash);
        self.worker.request_diff(root, file, self.scope, known, false);
    }

    /// Load the files around the selection in advance so ⌃J/⌃K feels instant.
    fn prefetch_neighbours(&mut self) {
        let Some(root) = self.repo.clone() else { return };
        let visible = self.visible_files();
        let Some(i) = self.selected.as_ref().and_then(|s| visible.iter().position(|f| &f.path == s)) else {
            return;
        };
        let lo = i.saturating_sub(PREFETCH_AROUND);
        let hi = (i + PREFETCH_AROUND).min(visible.len() - 1);
        let wanted: Vec<FileEntry> = (lo..=hi)
            .filter(|&j| j != i)
            .map(|j| visible[j])
            .filter(|f| {
                let key = DiffKey { path: f.path.clone(), scope: self.scope };
                self.cache.get(&key).is_none_or(|l| l.style != theme::style_gen())
            })
            .cloned()
            .collect();
        for file in wanted {
            self.worker.request_diff(root.clone(), file, self.scope, None, true);
        }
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
        let top = self.scroll.offset + crate::theme::row_h() * 1.5;
        self.hunk_rows().iter().filter(|&&r| r as f32 * crate::theme::row_h() <= top).count().max(1)
    }

    pub fn jump_hunk(&mut self, forward: bool) {
        let rows = self.hunk_rows();
        let offset = self.scroll.offset;
        // Leave the gap row above the hunk header visible.
        let target = |r: usize| (r.saturating_sub(1)) as f32 * crate::theme::row_h();
        let next = if forward {
            rows.iter().map(|&r| target(r)).find(|&y| y > offset + 1.0)
        } else {
            rows.iter().rev().map(|&r| target(r)).find(|&y| y < offset - 1.0)
        };
        if let Some(y) = next {
            self.pending_scroll = Some(y);
        }
    }

    // ---------- settings ----------

    /// Apply the settings if they changed (theme, sizes) and keep the fonts installed.
    fn sync_settings(&mut self, ctx: &egui::Context) {
        if self.applied.as_ref() != Some(&self.settings) {
            let previous = self.applied.take();
            theme::set_theme(&self.settings.theme);
            theme::set_sizes(self.settings.ui_size, self.settings.code_size);
            theme::apply(ctx);
            let restyle = previous.is_some_and(|p| p.theme != self.settings.theme || p.code_size != self.settings.code_size);
            if restyle {
                theme::bump_style();
                self.show_selected();
            }
            self.applied = Some(self.settings.clone());
            ctx.request_repaint();
        }
        self.fonts.update(ctx, self.settings.ui_font.as_deref(), self.settings.code_font.as_deref());
    }

    /// Scrolls the diff up or down by a few rows (`dir` is 1 or -1).
    fn scroll_vertically(&mut self, dir: f32) {
        let step = theme::row_h() * 3.0;
        let max = (self.scroll.content_h - self.scroll.viewport_h).max(0.0);
        let from = self.pending_scroll.unwrap_or(self.scroll.offset);
        self.pending_scroll = Some((from + dir * step).clamp(0.0, max));
    }

    /// Scrolls the diff sideways by about ten characters (`dir` is 1 or -1).
    fn scroll_horizontally(&mut self, dir: f32) {
        let step = theme::code_px() * 6.0;
        let from = self.pending_hscroll.unwrap_or(self.scroll.offset_x);
        self.pending_hscroll = Some((from + dir * step).clamp(0.0, self.scroll.max_x));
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
            if i.consume_key(Modifiers::COMMAND, Key::Comma) {
                actions.push("settings");
            }
            if self.settings_open {
                return; // the settings panel takes the keyboard
            }
            if typing {
                if i.consume_key(Modifiers::NONE, Key::Escape) {
                    actions.push("unfocus");
                }
                return;
            }
            if i.consume_key(Modifiers::CTRL, Key::J) {
                actions.push("next-file");
            }
            if i.consume_key(Modifiers::CTRL, Key::K) {
                actions.push("prev-file");
            }
            for (key, action) in [
                (Key::J, "scroll-down"),
                (Key::ArrowDown, "scroll-down"),
                (Key::K, "scroll-up"),
                (Key::ArrowUp, "scroll-up"),
                (Key::N, "next-hunk"),
                (Key::P, "prev-hunk"),
                (Key::L, "scroll-right"),
                (Key::ArrowRight, "scroll-right"),
                (Key::H, "scroll-left"),
                (Key::ArrowLeft, "scroll-left"),
                (Key::V, "toggle-view"),
                (Key::R, "toggle-reviewed"),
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
                "settings" => self.settings_open = !self.settings_open,
                "unfocus" => ctx.memory_mut(|m| m.stop_text_input()),
                "next-file" => self.move_selection(1),
                "prev-file" => self.move_selection(-1),
                "scroll-down" => self.scroll_vertically(1.0),
                "scroll-up" => self.scroll_vertically(-1.0),
                "scroll-right" => self.scroll_horizontally(1.0),
                "scroll-left" => self.scroll_horizontally(-1.0),
                "next-hunk" => self.jump_hunk(true),
                "prev-hunk" => self.jump_hunk(false),
                "toggle-reviewed" => {
                    if let Some(path) = self.selected.clone() {
                        self.toggle_reviewed(&path);
                    }
                }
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
    /// Called by eframe on exit (and every few seconds): settings kept between runs.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(VIEW_KEY, self.view.key().to_owned());
        if let Some(repo) = &self.repo {
            storage.set_string(LAST_REPO_KEY, repo.to_string_lossy().into_owned());
        }
        self.settings.save(storage);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if ui::CUSTOM_TITLEBAR {
            // AppKit resets the buttons on every layout, so this runs every frame.
            frame.set_traffic_lights_position(
                ui.ctx(),
                egui::Rangef::new(0.0, ui::TOP_BAR_H),
                ui::TRAFFIC_LIGHTS_LEFT,
            );
        }
        if self.pick_on_start {
            self.pick_on_start = false;
            self.pick_folder();
        }
        self.poll_folder_pick();
        self.poll_worker();
        if self.repo.is_some() && !self.status_in_flight && self.last_refresh.elapsed() >= REFRESH_EVERY {
            self.refresh();
        }
        // Wake up for auto-refresh and the "updated N s ago" label.
        ui.ctx().request_repaint_after(Duration::from_secs(1));

        self.handle_keys(ui.ctx());
        ui::show(self, ui);
        self.sync_settings(ui.ctx());
    }
}
