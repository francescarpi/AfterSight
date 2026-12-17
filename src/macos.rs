//! macOS only: the native menu bar and the traffic lights of every window.

use std::ffi::CStr;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};

use eframe::egui::{self, Rangef};
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{AboutMetadata, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSView, NSWindow, NSWindowButton, NSWindowStyleMask};

/// What the user picked in the menu bar.
pub enum MenuAction {
    Open,
    OpenRecent(PathBuf),
    ClearRecent,
    Settings,
    CheckUpdates,
}

/// The menu bar: AfterSight, File (Open, Open Recent, Close Window) and Window.
pub struct AppMenu {
    // Kept alive: dropping the menu removes it from the menu bar.
    _menu: Menu,
    recent: Submenu,
    clear_recent: MenuItem,
    /// Menu id of each "Open Recent" entry.
    recent_ids: Vec<(MenuId, PathBuf)>,
    open: MenuId,
    settings: MenuId,
    check_updates: MenuId,
    events: mpsc::Receiver<MenuEvent>,
}

impl AppMenu {
    /// Installs the menu bar. Menu clicks wake the app up through `ctx`.
    pub fn install(ctx: &egui::Context) -> Self {
        let (tx, events) = mpsc::channel();
        let ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event| {
            let _ = tx.send(event);
            ctx.request_repaint();
        })));

        let cmd = |code| Some(Accelerator::new(Modifiers::META, code));
        let open = MenuItem::new("Open…", true, cmd(Code::KeyO));
        let settings = MenuItem::new("Settings…", true, cmd(Code::Comma));
        let check_updates = MenuItem::new("Check for Updates…", true, None);
        let clear_recent = MenuItem::new("Clear Menu", true, None);
        let recent = Submenu::new("Open Recent", true);

        let about = AboutMetadata {
            name: Some("AfterSight".into()),
            version: Some(env!("CARGO_PKG_VERSION").into()),
            ..Default::default()
        };
        let app_menu = Submenu::with_items(
            "AfterSight",
            true,
            &[
                &PredefinedMenuItem::about(Some("About AfterSight"), Some(about)),
                &check_updates,
                &PredefinedMenuItem::separator(),
                &settings,
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::services(None),
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::hide(None),
                &PredefinedMenuItem::hide_others(None),
                &PredefinedMenuItem::show_all(None),
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::quit(None),
            ],
        )
        .expect("app menu");
        let file_menu = Submenu::with_items(
            "File",
            true,
            &[&open, &recent, &PredefinedMenuItem::separator(), &PredefinedMenuItem::close_window(None)],
        )
        .expect("file menu");
        let window_menu = Submenu::with_items(
            "Window",
            true,
            &[
                &PredefinedMenuItem::minimize(None),
                &PredefinedMenuItem::maximize(None),
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::fullscreen(None),
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::bring_all_to_front(None),
            ],
        )
        .expect("window menu");

        let menu = Menu::with_items(&[&app_menu, &file_menu, &window_menu]).expect("menu bar");
        menu.init_for_nsapp();
        // macOS lists the open windows at the end of this menu.
        window_menu.set_as_windows_menu_for_nsapp();

        AppMenu {
            _menu: menu,
            recent,
            clear_recent,
            recent_ids: Vec::new(),
            open: open.id().clone(),
            settings: settings.id().clone(),
            check_updates: check_updates.id().clone(),
            events,
        }
    }

    /// Rebuilds "Open Recent" from `repos` (most recent first).
    pub fn set_recent(&mut self, repos: &[PathBuf]) {
        while self.recent.remove_at(0).is_some() {}
        self.recent_ids.clear();
        for repo in repos {
            let item = MenuItem::new(crate::ui::tilde(repo), true, None);
            let _ = self.recent.append(&item);
            self.recent_ids.push((item.id().clone(), repo.clone()));
        }
        if !repos.is_empty() {
            let _ = self.recent.append(&PredefinedMenuItem::separator());
        }
        let _ = self.recent.append(&self.clear_recent);
        self.clear_recent.set_enabled(!repos.is_empty());
    }

    /// Menu picks since the last call.
    pub fn actions(&self) -> Vec<MenuAction> {
        let mut actions = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            let id = event.id();
            if id == &self.open {
                actions.push(MenuAction::Open);
            } else if id == &self.settings {
                actions.push(MenuAction::Settings);
            } else if id == &self.check_updates {
                actions.push(MenuAction::CheckUpdates);
            } else if id == self.clear_recent.id() {
                actions.push(MenuAction::ClearRecent);
            } else if let Some((_, repo)) = self.recent_ids.iter().find(|(i, _)| i == id) {
                actions.push(MenuAction::OpenRecent(repo.clone()));
            }
        }
        actions
    }
}

/// Centers the traffic lights of every app window in `title_bar_y` (egui points from the
/// top of the window), with the close button `left_margin` from the left edge.
///
/// eframe does this only for the main window (`Frame::set_traffic_lights_position`); this
/// is the same logic applied to every window winit created. AppKit resets the buttons on
/// each layout, so it has to run every frame.
pub fn position_traffic_lights(zoom: f32, title_bar_y: Rangef, left_margin: f32) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    for window in NSApplication::sharedApplication(mtm).windows().iter() {
        // Only our own windows: not the open panel, the About box or the menus.
        if !is_ours(window.class().name()) {
            continue;
        }
        position_in(&window, zoom * title_bar_y, zoom * left_margin);
    }
}

/// Whether a window of this class was created by winit. While somebody observes one of its
/// properties (winit does), macOS gives the window a subclass: "NSKVONotifying_WinitWindow".
fn is_ours(class: &CStr) -> bool {
    class.to_bytes().ends_with(b"WinitWindow")
}

/// Whether macOS itself drags the focused window from `y` (native points from its top). It
/// does in the native title bar, which is invisible but still there, and shorter than ours.
pub fn drags_from(y: f32) -> bool {
    let Some(mtm) = MainThreadMarker::new() else { return false };
    let Some(window) = NSApplication::sharedApplication(mtm).keyWindow() else { return false };
    let content = window.contentLayoutRect();
    (y as f64) < window.frame().size.height - (content.origin.y + content.size.height)
}

fn position_in(ns_window: &NSWindow, title_bar_y: Rangef, left_margin: f32) -> Option<()> {
    let style = ns_window.styleMask();
    if style.contains(NSWindowStyleMask::FullScreen) || !style.contains(NSWindowStyleMask::FullSizeContentView) {
        return Some(());
    }
    let close_button = ns_window.standardWindowButton(NSWindowButton::CloseButton)?;
    let close_button_frame = close_button.frame();

    // The buttons live in an `NSTitlebarView`, inside an `NSTitlebarContainerView`,
    // inside the window's theme frame.
    // SAFETY: we are on the main thread, and every view stays retained while we access its superview.
    let (title_bar_view, title_bar_container, theme_frame): (objc2::rc::Retained<NSView>, _, _) = unsafe {
        let title_bar_view = close_button.superview()?;
        let title_bar_container = title_bar_view.superview()?;
        let theme_frame = title_bar_container.superview()?;
        (title_bar_view, title_bar_container, theme_frame)
    };

    let half_button_height = close_button_frame.size.height / 2.0;
    let center_y = (title_bar_y.center() as f64).max(half_button_height);
    let title_bar_height = (title_bar_y.max as f64).max(center_y + half_button_height);

    // Make the native title bar tall enough to hold the buttons, or they stop getting clicks.
    let theme_bounds = theme_frame.bounds();
    let mut container_frame = title_bar_container.frame();
    container_frame.size.height = title_bar_height;
    container_frame.origin.y = if theme_frame.isFlipped() {
        theme_bounds.origin.y
    } else {
        theme_bounds.origin.y + theme_bounds.size.height - title_bar_height
    };
    if title_bar_container.frame() != container_frame {
        title_bar_container.setFrame(container_frame);
    }
    if title_bar_view.frame() != title_bar_container.bounds() {
        title_bar_view.setFrame(title_bar_container.bounds());
    }

    let x_offset = left_margin as f64 - close_button_frame.origin.x;
    let bounds = title_bar_view.bounds();
    let flipped = title_bar_view.isFlipped();
    for kind in [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton] {
        let button = ns_window.standardWindowButton(kind)?;
        let frame = button.frame();
        let top_margin = center_y - frame.size.height / 2.0;
        let mut origin = frame.origin;
        origin.x += x_offset;
        origin.y = if flipped {
            bounds.origin.y + top_margin
        } else {
            bounds.origin.y + bounds.size.height - top_margin - frame.size.height
        };
        if origin != frame.origin {
            button.setFrameOrigin(origin);
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_our_windows() {
        assert!(is_ours(c"WinitWindow"));
        assert!(is_ours(c"NSKVONotifying_WinitWindow"));
        assert!(!is_ours(c"NSOpenPanel"));
        assert!(!is_ours(c"NSKVONotifying_TUINSWindow"));
    }
}
