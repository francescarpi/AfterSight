//! The diff pane: file header, unified/split rows and the minimap.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Painter, Rect, RichText, Sense, Stroke, Ui,
    pos2, vec2,
};

use crate::app::{App, ROW_H, ScrollInfo, ViewMode};
use crate::diff::{FileDiff, Line, LineKind, Row};
use crate::icons::{self, Icon};
use crate::theme::{self, *};
use crate::widgets;

const NUM_W: f32 = 52.0;
const SIGN_W: f32 = 18.0;

pub fn show(app: &mut App, ui: &mut Ui) {
    if app.repo.is_none() {
        return welcome(app, ui);
    }
    let Some(snapshot) = &app.snapshot else {
        return loading(app, ui);
    };
    if snapshot.files.is_empty() {
        return empty_state(ui, Icon::Check, "No changes", "The working tree is clean.");
    }
    if app.selected_file().is_none() {
        return empty_state(ui, Icon::Search, "Select a file", "Pick a file from the list to see its diff.");
    }

    file_header(app, ui);

    let Some(loaded) = app.loaded.as_ref() else {
        return loading(app, ui);
    };
    if loaded.diff.binary {
        return empty_state(ui, Icon::Copy, "Binary file", "Its contents cannot be shown.");
    }
    if loaded.diff.hunks.is_empty() {
        return empty_state(ui, Icon::Check, "No content changes", "Only the mode or the name changed.");
    }

    let split = app.view == ViewMode::Split;
    let scroll = app.scroll;
    let mut jump = None;
    egui::Panel::right("minimap")
        .exact_size(14.0)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::new().fill(PANEL))
        .show(ui, |ui| {
            jump = minimap(ui, &loaded.diff, split, scroll);
        });
    if jump.is_some() {
        app.pending_scroll = jump;
    }

    let loaded = app.loaded.as_ref().expect("checked above");
    let rows = loaded.diff.rows(split);
    let char_w = ui.painter().layout_no_wrap("0".into(), theme::mono(12.5), TEXT).size().x;

    let mut area = if split {
        egui::ScrollArea::vertical()
    } else {
        egui::ScrollArea::both()
    }
    .id_salt(("diff", split))
    .auto_shrink(false);
    if let Some(y) = app.pending_scroll.take() {
        area = area.vertical_scroll_offset(y.max(0.0));
    }

    let out = area.show_rows(ui, ROW_H, rows.len(), |ui, range| {
        let width = if split {
            ui.available_width()
        } else {
            let text_w = NUM_W * 2.0 + SIGN_W + loaded.diff.max_chars as f32 * char_w + 40.0;
            ui.available_width().max(text_w)
        };
        for row in &rows[range] {
            let (rect, _) = ui.allocate_exact_size(vec2(width, ROW_H), Sense::hover());
            let painter = ui.painter();
            match *row {
                Row::Gap => {}
                Row::Hunk(h) => hunk_header(painter, rect, &loaded.diff, h),
                Row::Line(h, l) => unified_line(painter, rect, &loaded.diff.hunks[h].lines[l]),
                Row::Pair(old, new) => {
                    let mid = rect.center().x;
                    let left = Rect::from_min_max(rect.min, pos2(mid, rect.max.y));
                    let right = Rect::from_min_max(pos2(mid, rect.min.y), rect.max);
                    split_side(painter, left, old.map(|i| loaded.diff.line(i)), true);
                    split_side(painter, right, new.map(|i| loaded.diff.line(i)), false);
                    painter.vline(mid, rect.y_range(), Stroke::new(1.0, BORDER));
                }
            }
        }
    });
    app.scroll = ScrollInfo {
        offset: out.state.clamped_offset().y,
        viewport_h: out.inner_rect.height(),
        content_h: out.content_size.y,
    };
}

fn file_header(app: &mut App, ui: &mut Ui) {
    let Some(file) = app.selected_file().cloned() else { return };
    let hunks = app.hunk_rows().len();
    let current = app.current_hunk();
    let reviewed = app.reviews.is_reviewed(&file);
    let changed = app.reviews.changed_since_review(&file);
    egui::Panel::top("file-header")
        .exact_size(50.0)
        .frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(20, 0)))
        .show(ui, |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                widgets::badge(ui, file.kind(app.scope));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let dir = file.dir().trim_end_matches('/');
                    if !dir.is_empty() {
                        let crumbs = dir.replace('/', " / ");
                        ui.label(RichText::new(format!("{crumbs} / ")).font(theme::mono(13.0)).color(MUTED));
                    }
                    ui.label(RichText::new(file.file_name()).font(theme::mono(13.0)).color(TEXT).strong());
                });
                if let Some(orig) = &file.orig_path {
                    ui.label(RichText::new(format!("← {orig}")).font(theme::mono(12.0)).color(MUTED));
                }
                ui.label(widgets::stats_job(file.stats(app.scope), 12.0));
                if changed {
                    changed_pill(ui);
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if widgets::review_toggle(ui, reviewed).clicked() {
                        app.toggle_reviewed(&file.path);
                    }
                    ui.add_space(6.0);
                    if widgets::icon_button(ui, Icon::Copy, "Copy path", true).clicked() {
                        ui.ctx().copy_text(file.path.clone());
                    }
                    if widgets::icon_button(ui, Icon::ChevronDown, "Next hunk (n)", hunks > 1).clicked() {
                        app.jump_hunk(true);
                    }
                    if widgets::icon_button(ui, Icon::ChevronUp, "Previous hunk (p)", hunks > 1).clicked() {
                        app.jump_hunk(false);
                    }
                    if hunks > 0 {
                        let word = if hunks == 1 { "hunk" } else { "hunks" };
                        ui.add_space(4.0);
                        ui.label(RichText::new(format!("{} of {hunks} {word}", current.min(hunks))).font(theme::ui_font(12.0)).color(MUTED));
                    }
                });
            });
        });
}

/// Amber "changed since review" tag.
fn changed_pill(ui: &mut Ui) {
    Frame::new()
        .fill(MODIFIED.gamma_multiply(0.12))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new("Changed since review").font(theme::ui_font(11.5)).color(MODIFIED));
        })
        .response
        .on_hover_text("You marked this file as reviewed, but it has changed since.");
}

fn hunk_header(painter: &Painter, rect: Rect, diff: &FileDiff, h: usize) {
    let hunk = &diff.hunks[h];
    painter.rect_filled(rect, CornerRadius::ZERO, HUNK_BG);
    painter.hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, HUNK_LINE));
    painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, HUNK_LINE));
    painter.text(pos2(rect.left() + NUM_W, rect.center().y), Align2::CENTER_CENTER, "⋯", theme::mono(12.0), FAINT);
    let font = theme::mono(12.0);
    let header = format!("@@ −{} +{} @@", hunk.old_start, hunk.new_start);
    let r = painter.text(
        pos2(rect.left() + NUM_W * 2.0 + SIGN_W, rect.center().y),
        Align2::LEFT_CENTER,
        header,
        font.clone(),
        HUNK_TEXT,
    );
    if !hunk.context.is_empty() {
        painter.text(pos2(r.right() + 12.0, rect.center().y), Align2::LEFT_CENTER, &hunk.context, font, MUTED);
    }
}

struct LineStyle {
    bg: Color32,
    gutter: Color32,
    number: Color32,
    sign: &'static str,
    sign_color: Color32,
}

fn line_style(kind: LineKind) -> LineStyle {
    match kind {
        LineKind::Add => LineStyle { bg: ADD_BG, gutter: ADD_GUTTER, number: ADD_NUM, sign: "+", sign_color: ADD },
        LineKind::Del => LineStyle { bg: DEL_BG, gutter: DEL_GUTTER, number: DEL_NUM, sign: "−", sign_color: DEL },
        LineKind::Context => LineStyle {
            bg: Color32::TRANSPARENT,
            gutter: Color32::TRANSPARENT,
            number: FAINT,
            sign: "",
            sign_color: FAINT,
        },
    }
}

fn number(painter: &Painter, right_x: f32, cy: f32, n: Option<u32>, color: Color32) {
    if let Some(n) = n {
        painter.text(pos2(right_x - 12.0, cy), Align2::RIGHT_CENTER, n.to_string(), theme::mono(12.0), color);
    }
}

fn code(painter: &Painter, x: f32, cy: f32, line: &Line) {
    let galley = painter.layout_job(line.job.clone());
    let y = cy - galley.size().y / 2.0;
    painter.galley(pos2(x, y), galley, TEXT);
}

fn unified_line(painter: &Painter, rect: Rect, line: &Line) {
    let s = line_style(line.kind);
    let cy = rect.center().y;
    painter.rect_filled(rect, CornerRadius::ZERO, s.bg);
    let gutter = Rect::from_min_size(rect.min, vec2(NUM_W * 2.0, rect.height()));
    painter.rect_filled(gutter, CornerRadius::ZERO, s.gutter);
    number(painter, rect.left() + NUM_W, cy, line.old_no, s.number);
    number(painter, rect.left() + NUM_W * 2.0, cy, line.new_no, s.number);
    painter.text(pos2(rect.left() + NUM_W * 2.0 + 2.0, cy), Align2::LEFT_CENTER, s.sign, theme::mono(12.5), s.sign_color);
    code(painter, rect.left() + NUM_W * 2.0 + SIGN_W, cy, line);
}

fn split_side(painter: &Painter, rect: Rect, line: Option<&Line>, old_side: bool) {
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let Some(line) = line else {
        painter.rect_filled(rect, CornerRadius::ZERO, Color32::from_white_alpha(4));
        return;
    };
    let s = line_style(line.kind);
    let cy = rect.center().y;
    painter.rect_filled(rect, CornerRadius::ZERO, s.bg);
    painter.rect_filled(Rect::from_min_size(rect.min, vec2(NUM_W, rect.height())), CornerRadius::ZERO, s.gutter);
    let n = if old_side { line.old_no } else { line.new_no };
    number(&painter, rect.left() + NUM_W, cy, n, s.number);
    painter.text(pos2(rect.left() + NUM_W + 2.0, cy), Align2::LEFT_CENTER, s.sign, theme::mono(12.5), s.sign_color);
    code(&painter, rect.left() + NUM_W + SIGN_W, cy, line);
}

/// Overview of all changes; click or drag to scroll. Returns a new scroll offset.
fn minimap(ui: &mut Ui, diff: &FileDiff, split: bool, scroll: ScrollInfo) -> Option<f32> {
    let rect = ui.max_rect();
    let painter = ui.painter();
    painter.vline(rect.left(), rect.y_range(), Stroke::new(1.0, BORDER));
    let rows = diff.rows(split);
    if rows.is_empty() {
        return None;
    }
    let n = rows.len() as f32;
    let row_h = rect.height() / n;
    let y_of = |i: usize| rect.top() + i as f32 * row_h;

    let marker = |r: &Row| -> (bool, bool) {
        let is = |i: Option<(usize, usize)>, k: LineKind| i.is_some_and(|i| diff.line(i).kind == k);
        match *r {
            Row::Line(h, l) => {
                let k = diff.hunks[h].lines[l].kind;
                (k == LineKind::Del, k == LineKind::Add)
            }
            Row::Pair(a, b) => (is(a, LineKind::Del), is(b, LineKind::Add)),
            _ => (false, false),
        }
    };

    // Merge consecutive rows with the same marker into one rectangle.
    let mut i = 0;
    while i < rows.len() {
        let m = marker(&rows[i]);
        let start = i;
        while i < rows.len() && marker(&rows[i]) == m {
            i += 1;
        }
        let (del, add) = m;
        if !del && !add {
            continue;
        }
        let y0 = y_of(start);
        let y1 = y_of(i).max(y0 + 2.0);
        let x = rect.x_range();
        let full = Rect::from_x_y_ranges(x.min + 3.0..=x.max - 3.0, y0..=y1);
        let radius = CornerRadius::same(1);
        match (del, add) {
            (true, true) => {
                let (l, r) = full.split_left_right_at_fraction(0.5);
                painter.rect_filled(l, radius, DEL.gamma_multiply(0.8));
                painter.rect_filled(r, radius, ADD.gamma_multiply(0.8));
            }
            (true, false) => {
                painter.rect_filled(full, radius, DEL.gamma_multiply(0.8));
            }
            _ => {
                painter.rect_filled(full, radius, ADD.gamma_multiply(0.8));
            }
        }
    }

    // Visible part of the document.
    if scroll.content_h > scroll.viewport_h && scroll.content_h > 0.0 {
        let top = rect.top() + scroll.offset / scroll.content_h * rect.height();
        let h = scroll.viewport_h / scroll.content_h * rect.height();
        let view = Rect::from_x_y_ranges(rect.x_range(), top..=top + h);
        painter.rect_filled(view, CornerRadius::ZERO, Color32::from_white_alpha(10));
        painter.hline(view.x_range(), view.top(), Stroke::new(1.0, Color32::from_white_alpha(22)));
        painter.hline(view.x_range(), view.bottom(), Stroke::new(1.0, Color32::from_white_alpha(22)));
    }

    let resp = ui.interact(rect, ui.scope_id().with("minimap"), Sense::click_and_drag());
    if (resp.clicked() || resp.dragged()) && scroll.content_h > 0.0 {
        let pos = resp.interact_pointer_pos()?;
        let frac = ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
        return Some(frac * scroll.content_h - scroll.viewport_h / 2.0);
    }
    None
}

/// Shown while the background thread works; only after a short delay so that
/// fast loads don't flash.
fn loading(app: &App, ui: &mut Ui) {
    const DELAY: std::time::Duration = std::time::Duration::from_millis(150);
    if app.selected_at.elapsed() < DELAY {
        ui.ctx().request_repaint_after(DELAY);
        return;
    }
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.45).max(20.0));
        ui.label(RichText::new("Loading…").color(MUTED));
    });
}

fn empty_state(ui: &mut Ui, icon: Icon, title: &str, subtitle: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.38).max(20.0));
        let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
        ui.painter().rect(r, CornerRadius::same(12), PANEL, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
        icons::paint(ui.painter(), Rect::from_center_size(r.center(), vec2(20.0, 20.0)), icon, MUTED);
        ui.add_space(14.0);
        ui.label(RichText::new(title).font(theme::ui_font(15.0)).color(TEXT));
        ui.add_space(6.0);
        ui.label(RichText::new(subtitle).color(MUTED));
    });
}

fn welcome(app: &mut App, ui: &mut Ui) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.32).max(20.0));
        super::logo(ui, 56.0);
        ui.add_space(18.0);
        ui.label(RichText::new("Open a git repository").font(theme::ui_font(20.0)).color(TEXT));
        ui.add_space(8.0);
        ui.label(RichText::new("or pass its path on start:  what-ia-did <path>").font(theme::mono(12.0)).color(MUTED));
        ui.add_space(20.0);
        let shortcut = format!("{}O", widgets::SHORTCUT_MOD);
        if widgets::button(ui, Some(Icon::Folder), "Open repo", Some(&shortcut), true).clicked() {
            app.pick_folder();
        }
    });
}
