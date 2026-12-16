//! The diff pane: file header, unified/split rows and the minimap.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Painter, Rect, RichText, Sense, Stroke, Ui,
    pos2, vec2,
};

use crate::app::{App, ScrollInfo, ViewMode};
use crate::diff::{FileDiff, Line, LineKind, Row};
use crate::icons::{self, Icon};
use crate::theme::{self, *};
use crate::widgets;
use std::sync::Arc;

/// Width of a line-number column and of the +/− column; they grow with the code size.
fn num_w() -> f32 {
    (52.0 * theme::code_px() / theme::DEFAULT_CODE_PX).round()
}

fn sign_w() -> f32 {
    (18.0 * theme::code_px() / theme::DEFAULT_CODE_PX).round()
}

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
        .frame(Frame::new().fill(pal().panel))
        .show(ui, |ui| {
            jump = minimap(ui, &loaded.diff, split, scroll);
        });
    if jump.is_some() {
        app.pending_scroll = jump;
    }

    let loaded = app.loaded.as_ref().expect("checked above");
    let rows = loaded.diff.rows(split);
    let char_w = ui.painter().layout_no_wrap("0".into(), theme::code(12.5), pal().text).size().x;

    let mut area = egui::ScrollArea::both().id_salt(("diff", split)).auto_shrink(false);
    if let Some(y) = app.pending_scroll.take() {
        area = area.vertical_scroll_offset(y.max(0.0));
    }
    if let Some(x) = app.pending_hscroll.take() {
        area = area.horizontal_scroll_offset(x.max(0.0));
    }

    let out = area.show_rows(ui, theme::row_h(), rows.len(), |ui, range| {
        let view_w = ui.available_width();
        let code_w = loaded.diff.max_chars as f32 * char_w + 40.0;
        let width = if split {
            // Both halves share one horizontal offset: the content is as wide as the
            // view plus whatever the longest line overflows one half's code column.
            let code_view_w = view_w / 2.0 - num_w() - sign_w();
            view_w + (code_w - code_view_w).max(0.0)
        } else {
            view_w.max(num_w() * 2.0 + sign_w() + code_w)
        };
        for row in &rows[range] {
            let (rect, _) = ui.allocate_exact_size(vec2(width, theme::row_h()), Sense::hover());
            let painter = ui.painter();
            // In split view the row is painted over the visible part only (gutters stay
            // put) and just the code is shifted by the horizontal scroll.
            let scroll_x = (painter.clip_rect().left() - rect.left()).max(0.0);
            let visible = Rect::from_min_size(pos2(rect.left() + scroll_x, rect.top()), vec2(view_w, rect.height()));
            match *row {
                Row::Gap => {}
                Row::Hunk(h) => hunk_header(painter, if split { visible } else { rect }, &loaded.diff, h),
                Row::Line(h, l) => unified_line(painter, rect, &loaded.diff.hunks[h].lines[l]),
                Row::Pair(old, new) => {
                    let mid = visible.center().x;
                    let left = Rect::from_min_max(visible.min, pos2(mid, visible.max.y));
                    let right = Rect::from_min_max(pos2(mid, visible.min.y), visible.max);
                    split_side(painter, left, old.map(|i| loaded.diff.line(i)), true, scroll_x);
                    split_side(painter, right, new.map(|i| loaded.diff.line(i)), false, scroll_x);
                    painter.vline(mid, visible.y_range(), Stroke::new(1.0, pal().border));
                }
            }
        }
    });
    app.scroll = ScrollInfo {
        offset: out.state.clamped_offset().y,
        viewport_h: out.inner_rect.height(),
        content_h: out.content_size.y,
        offset_x: out.state.clamped_offset().x,
        max_x: (out.content_size.x - out.inner_rect.width()).max(0.0),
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
        .frame(Frame::new().fill(pal().bg).inner_margin(Margin::symmetric(20, 0)))
        .show(ui, |ui| {
            // The controls on the right are laid out first, so a long path can never push
            // them out of the window: the path gets whatever width is left.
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
                    ui.label(RichText::new(format!("{} of {hunks} {word}", current.min(hunks))).font(theme::ui_font(12.0)).color(pal().muted));
                }
                ui.add_space(16.0);

                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    widgets::badge(ui, file.kind(app.scope));

                    let stats = ui.painter().layout_job(widgets::stats_job(file.stats(app.scope), 12.0));
                    // The "changed since review" chip shrinks to a dot when it would cut the
                    // file name.
                    let name_w = ui.painter().layout_no_wrap(format!("… / {}", file.file_name()), theme::mono(13.0), pal().text).size().x;
                    let room = ui.available_width() - stats.size().x - 12.0;
                    let compact_pill = changed && name_w + changed_pill_width(ui) + 12.0 > room;
                    let pill_w = match (changed, compact_pill) {
                        (false, _) => 0.0,
                        (true, true) => PILL_DOT + 12.0,
                        (true, false) => changed_pill_width(ui) + 12.0,
                    };
                    let orig = file.orig_path.as_ref().map(|o| {
                        ui.painter().layout_no_wrap(format!("← {o}"), theme::mono(12.0), pal().muted)
                    });
                    let mut path_w = ui.available_width() - stats.size().x - 12.0 - pill_w;

                    // The old name of a renamed file only shows when everything fits.
                    let orig = orig.filter(|o| {
                        let fits = full_path_width(ui, &file.path) + o.size().x + 12.0 <= path_w;
                        if fits {
                            path_w -= o.size().x + 12.0;
                        }
                        fits
                    });

                    let dir = file.dir().trim_end_matches('/');
                    let dirs: Vec<&str> = if dir.is_empty() { Vec::new() } else { dir.split('/').collect() };
                    let fmt = |color| egui::TextFormat { font_id: theme::mono(13.0), color, ..Default::default() };
                    let name_fmt = fmt(pal().text);
                    let (galley, elided) =
                        widgets::path_galley(ui, &dirs, file.file_name(), " / ", &fmt(pal().muted), &name_fmt, path_w);
                    let (rect, resp) = ui.allocate_exact_size(galley.size(), Sense::hover());
                    ui.painter().galley(rect.min, galley, pal().text);
                    if elided || file.orig_path.is_some() && orig.is_none() {
                        let mut tip = file.path.clone();
                        if let Some(o) = &file.orig_path {
                            tip.push_str(&format!("\nRenamed from {o}"));
                        }
                        resp.on_hover_text(tip);
                    }

                    if let Some(orig) = orig {
                        let (rect, _) = ui.allocate_exact_size(orig.size(), Sense::hover());
                        ui.painter().galley(rect.min, orig, pal().muted);
                    }
                    let (rect, _) = ui.allocate_exact_size(stats.size(), Sense::hover());
                    ui.painter().galley(rect.min, stats, pal().text);
                    if changed {
                        changed_pill(ui, compact_pill);
                    }
                });
            });
        });
}

/// Width of `path` in the header font, with " / " between folders.
fn full_path_width(ui: &Ui, path: &str) -> f32 {
    let text = path.replace('/', " / ");
    ui.painter().layout_no_wrap(text, theme::mono(13.0), pal().text).size().x
}

const PILL_TEXT: &str = "changed since review";
const PILL_PAD: f32 = 6.0;
/// Diameter of the compact "changed since review" dot.
const PILL_DOT: f32 = 8.0;

fn changed_pill_galley(ui: &Ui) -> Arc<egui::Galley> {
    ui.painter().layout_no_wrap(PILL_TEXT.to_owned(), theme::ui_font(10.5), pal().modified)
}

fn changed_pill_width(ui: &Ui) -> f32 {
    changed_pill_galley(ui).size().x + 2.0 * PILL_PAD
}

/// Small amber "changed since review" chip, or just an amber dot when `compact`.
fn changed_pill(ui: &mut Ui, compact: bool) {
    let resp = if compact {
        let (rect, resp) = ui.allocate_exact_size(vec2(PILL_DOT, PILL_DOT), Sense::hover());
        ui.painter().circle_filled(rect.center(), PILL_DOT / 2.0, pal().modified);
        resp
    } else {
        let galley = changed_pill_galley(ui);
        let size = vec2(galley.size().x + 2.0 * PILL_PAD, galley.size().y + 2.0);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter().rect_filled(rect, CornerRadius::same((size.y / 2.0) as u8), pal().modified.gamma_multiply(0.14));
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, pal().modified);
        resp
    };
    let tip = if compact { "Changed since review: you marked this file as reviewed, but it has changed since." } else { "You marked this file as reviewed, but it has changed since." };
    resp.on_hover_text(tip);
}

fn hunk_header(painter: &Painter, rect: Rect, diff: &FileDiff, h: usize) {
    let hunk = &diff.hunks[h];
    painter.rect_filled(rect, CornerRadius::ZERO, pal().hunk_bg);
    painter.hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, pal().hunk_line));
    painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, pal().hunk_line));
    painter.text(pos2(rect.left() + num_w(), rect.center().y), Align2::CENTER_CENTER, "⋯", theme::code(12.0), pal().faint);
    let font = theme::code(12.0);
    let header = format!("@@ −{} +{} @@", hunk.old_start, hunk.new_start);
    let r = painter.text(
        pos2(rect.left() + num_w() * 2.0 + sign_w(), rect.center().y),
        Align2::LEFT_CENTER,
        header,
        font.clone(),
        pal().hunk_text,
    );
    if !hunk.context.is_empty() {
        painter.text(pos2(r.right() + 12.0, rect.center().y), Align2::LEFT_CENTER, &hunk.context, font, pal().muted);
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
        LineKind::Add => LineStyle { bg: pal().add_bg, gutter: pal().add_gutter, number: pal().add_num, sign: "+", sign_color: pal().add },
        LineKind::Del => LineStyle { bg: pal().del_bg, gutter: pal().del_gutter, number: pal().del_num, sign: "−", sign_color: pal().del },
        LineKind::Context => LineStyle {
            bg: Color32::TRANSPARENT,
            gutter: Color32::TRANSPARENT,
            number: pal().faint,
            sign: "",
            sign_color: pal().faint,
        },
    }
}

fn number(painter: &Painter, right_x: f32, cy: f32, n: Option<u32>, color: Color32) {
    if let Some(n) = n {
        painter.text(pos2(right_x - 12.0, cy), Align2::RIGHT_CENTER, n.to_string(), theme::code(12.0), color);
    }
}

fn code(painter: &Painter, x: f32, cy: f32, line: &Line) {
    let galley = painter.layout_job(line.job.clone());
    let y = cy - galley.size().y / 2.0;
    painter.galley(pos2(x, y), galley, pal().text);
}

fn unified_line(painter: &Painter, rect: Rect, line: &Line) {
    let s = line_style(line.kind);
    let cy = rect.center().y;
    painter.rect_filled(rect, CornerRadius::ZERO, s.bg);
    let gutter = Rect::from_min_size(rect.min, vec2(num_w() * 2.0, rect.height()));
    painter.rect_filled(gutter, CornerRadius::ZERO, s.gutter);
    number(painter, rect.left() + num_w(), cy, line.old_no, s.number);
    number(painter, rect.left() + num_w() * 2.0, cy, line.new_no, s.number);
    painter.text(pos2(rect.left() + num_w() * 2.0 + 2.0, cy), Align2::LEFT_CENTER, s.sign, theme::code(12.5), s.sign_color);
    code(painter, rect.left() + num_w() * 2.0 + sign_w(), cy, line);
}

/// One half of a split row. `scroll_x` shifts the code left; the gutter does not move.
fn split_side(painter: &Painter, rect: Rect, line: Option<&Line>, old_side: bool, scroll_x: f32) {
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let Some(line) = line else {
        painter.rect_filled(rect, CornerRadius::ZERO, pal().tint(4));
        return;
    };
    let s = line_style(line.kind);
    let cy = rect.center().y;
    painter.rect_filled(rect, CornerRadius::ZERO, s.bg);
    painter.rect_filled(Rect::from_min_size(rect.min, vec2(num_w(), rect.height())), CornerRadius::ZERO, s.gutter);
    let n = if old_side { line.old_no } else { line.new_no };
    number(&painter, rect.left() + num_w(), cy, n, s.number);
    painter.text(pos2(rect.left() + num_w() + 2.0, cy), Align2::LEFT_CENTER, s.sign, theme::code(12.5), s.sign_color);
    let code_x = rect.left() + num_w() + sign_w();
    let code_clip = Rect::from_min_max(pos2(code_x, rect.top()), rect.max);
    let code_painter = painter.with_clip_rect(code_clip.intersect(painter.clip_rect()));
    code(&code_painter, code_x - scroll_x, cy, line);
}

/// Overview of all changes; click or drag to scroll. Returns a new scroll offset.
fn minimap(ui: &mut Ui, diff: &FileDiff, split: bool, scroll: ScrollInfo) -> Option<f32> {
    let rect = ui.max_rect();
    let painter = ui.painter();
    painter.vline(rect.left(), rect.y_range(), Stroke::new(1.0, pal().border));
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
                painter.rect_filled(l, radius, pal().del.gamma_multiply(0.8));
                painter.rect_filled(r, radius, pal().add.gamma_multiply(0.8));
            }
            (true, false) => {
                painter.rect_filled(full, radius, pal().del.gamma_multiply(0.8));
            }
            _ => {
                painter.rect_filled(full, radius, pal().add.gamma_multiply(0.8));
            }
        }
    }

    // Visible part of the document.
    if scroll.content_h > scroll.viewport_h && scroll.content_h > 0.0 {
        let top = rect.top() + scroll.offset / scroll.content_h * rect.height();
        let h = scroll.viewport_h / scroll.content_h * rect.height();
        let view = Rect::from_x_y_ranges(rect.x_range(), top..=top + h);
        painter.rect_filled(view, CornerRadius::ZERO, pal().tint(10));
        painter.hline(view.x_range(), view.top(), Stroke::new(1.0, pal().tint(22)));
        painter.hline(view.x_range(), view.bottom(), Stroke::new(1.0, pal().tint(22)));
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
        ui.label(RichText::new("Loading…").color(pal().muted));
    });
}

fn empty_state(ui: &mut Ui, icon: Icon, title: &str, subtitle: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.38).max(20.0));
        let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
        ui.painter().rect(r, CornerRadius::same(12), pal().panel, Stroke::new(1.0, pal().border), egui::StrokeKind::Inside);
        icons::paint(ui.painter(), Rect::from_center_size(r.center(), vec2(20.0, 20.0)), icon, pal().muted);
        ui.add_space(14.0);
        ui.label(RichText::new(title).font(theme::ui_font(15.0)).color(pal().text));
        ui.add_space(6.0);
        ui.label(RichText::new(subtitle).color(pal().muted));
    });
}

fn welcome(app: &mut App, ui: &mut Ui) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.32).max(20.0));
        super::logo(ui, 56.0);
        ui.add_space(18.0);
        ui.label(RichText::new("Open a git repository").font(theme::ui_font(20.0)).color(pal().text));
        ui.add_space(8.0);
        ui.label(RichText::new("or pass its path on start:  aftersight <path>").font(theme::mono(12.0)).color(pal().muted));
        ui.add_space(20.0);
        let shortcut = format!("{}O", widgets::SHORTCUT_MOD);
        if widgets::button(ui, Some(Icon::Folder), "Open repo", Some(&shortcut), true).clicked() {
            app.pick_folder();
        }
    });
}
