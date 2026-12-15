//! File list: filter, scope tabs, tree and last commit.

use eframe::egui::{
    self, Align, Align2, CornerRadius, Frame, Layout, Margin, Rect, RichText, Sense, Stroke, TextWrapMode, Ui, pos2,
    text::{LayoutJob, TextFormat, TextWrapping},
    vec2,
};

use crate::app::App;
use crate::git::{Kind, Scope, Stats};
use crate::icons::{self, Icon};
use crate::theme::{self, *};
use crate::widgets::{self, SHORTCUT_MOD};

enum TreeRow {
    Folder { dir: String, collapsed: bool },
    File { path: String, name: String, kind: Kind, stats: Option<Stats>, indent: bool },
}

pub fn show(app: &mut App, ui: &mut Ui) {
    egui::Panel::left("sidebar")
        .resizable(true)
        .default_size(320.0)
        .size_range(240.0..=600.0)
        .frame(Frame::new().fill(PANEL))
        .show(ui, |ui| {
            header(app, ui);
            footer(app, ui);
            tree(app, ui);
        });
}

fn header(app: &mut App, ui: &mut Ui) {
    egui::Panel::top("sidebar-header")
        .frame(Frame::new().inner_margin(Margin { left: 14, right: 14, top: 14, bottom: 10 }))
        .show(ui, |ui| {
            Frame::new()
                .fill(BG)
                .stroke(Stroke::new(1.0, BORDER))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(14.0, 18.0), Sense::hover());
                        icons::paint(ui.painter(), Rect::from_center_size(r.center(), vec2(14.0, 14.0)), Icon::Search, FAINT);
                        let edit = egui::TextEdit::singleline(&mut app.filter)
                            .frame(Frame::NONE)
                            .hint_text(RichText::new("Filtrar ficheros…").color(FAINT))
                            .font(theme::ui_font(13.0))
                            .desired_width(ui.available_width() - 40.0);
                        let resp = ui.add(edit);
                        if app.focus_filter {
                            app.focus_filter = false;
                            resp.request_focus();
                        }
                        if resp.changed() {
                            app.filter_changed();
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            widgets::kbd(ui, &format!("{SHORTCUT_MOD}P"));
                        });
                    });
                });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (scope, label) in [(Scope::All, "Todos"), (Scope::Staged, "Staged"), (Scope::Unstaged, "Sin stage")] {
                    if tab(ui, label, app.scope_count(scope), app.scope == scope).clicked() {
                        app.set_scope(scope);
                    }
                }
            });
        });
}

fn tab(ui: &mut Ui, label: &str, count: usize, on: bool) -> egui::Response {
    let mut job = LayoutJob::default();
    job.append(
        label,
        0.0,
        TextFormat { font_id: theme::ui_font(12.5), color: if on { TEXT } else { MUTED }, ..Default::default() },
    );
    job.append(
        &count.to_string(),
        5.0,
        TextFormat { font_id: theme::mono(11.0), color: FAINT, ..Default::default() },
    );
    let galley = ui.painter().layout_job(job);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + vec2(18.0, 10.0), Sense::click());
    if on {
        ui.painter().rect_filled(rect, CornerRadius::same(6), PANEL_2);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(6), PANEL_2.gamma_multiply(0.6));
    }
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, TEXT);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn footer(app: &App, ui: &mut Ui) {
    let Some(head) = app.snapshot.as_ref().and_then(|s| s.head.clone()) else { return };
    egui::Panel::bottom("sidebar-footer")
        .frame(Frame::new().inner_margin(Margin::symmetric(14, 12)))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(RichText::new("ÚLTIMO COMMIT").font(theme::ui_font(10.5)).color(FAINT));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.label(RichText::new(&head.hash).font(theme::mono(11.0)).color(ACCENT));
                ui.add(egui::Label::new(RichText::new(&head.subject).color(TEXT)).wrap_mode(TextWrapMode::Truncate))
                    .on_hover_text(&head.subject);
            });
        });
}

fn build_rows(app: &App) -> Vec<TreeRow> {
    let mut rows = Vec::new();
    let mut current_dir: Option<&str> = None;
    for f in app.visible_files() {
        let dir = f.dir();
        if !dir.is_empty() && current_dir != Some(dir) {
            rows.push(TreeRow::Folder { dir: dir.to_string(), collapsed: app.collapsed_dirs.contains(dir) });
        }
        current_dir = Some(dir);
        if !dir.is_empty() && app.collapsed_dirs.contains(dir) {
            continue;
        }
        rows.push(TreeRow::File {
            path: f.path.clone(),
            name: f.file_name().to_string(),
            kind: f.kind(app.scope),
            stats: f.stats(app.scope),
            indent: !dir.is_empty(),
        });
    }
    rows
}

fn tree(app: &mut App, ui: &mut Ui) {
    // Separator under the tabs.
    let top = ui.max_rect().top();
    ui.painter()
        .hline(ui.max_rect().x_range(), top, Stroke::new(1.0, BORDER));

    let rows = build_rows(app);
    let mut clicked_file = None;
    let mut toggled_dir = None;

    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.add_space(8.0);
        if rows.is_empty() {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                let msg = if app.filter.is_empty() { "Sin cambios aquí" } else { "Nada coincide con el filtro" };
                ui.label(RichText::new(msg).color(MUTED));
            });
        }
        for row in &rows {
            match row {
                TreeRow::Folder { dir, collapsed } => {
                    if folder_row(ui, dir, *collapsed).clicked() {
                        toggled_dir = Some(dir.clone());
                    }
                }
                TreeRow::File { path, name, kind, stats, indent } => {
                    let selected = app.selected.as_ref() == Some(path);
                    if file_row(ui, name, *kind, *stats, *indent, selected).on_hover_text(path).clicked() {
                        clicked_file = Some(path.clone());
                    }
                }
            }
        }
        ui.add_space(8.0);
    });

    if let Some(dir) = toggled_dir {
        if !app.collapsed_dirs.remove(&dir) {
            app.collapsed_dirs.insert(dir);
        }
    }
    if let Some(path) = clicked_file {
        app.select(path);
    }
}

fn folder_row(ui: &mut Ui, dir: &str, collapsed: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    let inner = rect.shrink2(vec2(16.0, 0.0));
    let color = if resp.hovered() { TEXT } else { MUTED };
    let icon = if collapsed { Icon::ChevronRight } else { Icon::ChevronDown };
    icons::paint(ui.painter(), Rect::from_center_size(pos2(inner.left() + 6.0, inner.center().y), vec2(12.0, 12.0)), icon, color);
    ui.painter().text(
        pos2(inner.left() + 18.0, inner.center().y),
        Align2::LEFT_CENTER,
        dir,
        theme::ui_font(12.0),
        color,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn file_row(ui: &mut Ui, name: &str, kind: Kind, stats: Option<Stats>, indent: bool, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let painter = ui.painter();
    let inner = rect.shrink2(vec2(8.0, 1.0));
    if selected {
        painter.rect_filled(inner, CornerRadius::same(7), SELECTED);
        let bar = Rect::from_min_size(pos2(inner.left(), inner.top() + 7.0), vec2(3.0, inner.height() - 14.0));
        painter.rect_filled(bar, CornerRadius::same(2), ACCENT);
    } else if resp.hovered() {
        painter.rect_filled(inner, CornerRadius::same(7), PANEL_2);
    }

    let x0 = inner.left() + if indent { 26.0 } else { 8.0 };
    let cy = inner.center().y;
    widgets::paint_badge(painter, Rect::from_center_size(pos2(x0 + 9.0, cy), vec2(18.0, 18.0)), kind);

    // Right side: "+a −d" and the bar.
    let stats_galley = painter.layout_job(widgets::stats_job(stats, 11.0));
    let bar_w = 5.0 * 6.5 - 1.5;
    let bar_x = inner.right() - 8.0 - bar_w;
    widgets::paint_stat_bar(painter, pos2(bar_x, cy), stats);
    let stats_x = bar_x - 8.0 - stats_galley.size().x;
    let stats_size = stats_galley.size();
    painter.galley(pos2(stats_x, cy - stats_size.y / 2.0), stats_galley, TEXT);

    // File name, truncated with an ellipsis.
    let name_x = x0 + 28.0;
    let deleted = kind == Kind::Deleted;
    let mut job = LayoutJob::single_section(
        name.to_string(),
        TextFormat {
            font_id: theme::ui_font(13.0),
            color: if deleted { MUTED } else { TEXT },
            strikethrough: if deleted { Stroke::new(1.0, FAINT) } else { Stroke::NONE },
            ..Default::default()
        },
    );
    job.wrap = TextWrapping {
        max_width: (stats_x - 10.0 - name_x).max(20.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = painter.layout_job(job);
    let h = galley.size().y;
    painter.galley(pos2(name_x, cy - h / 2.0), galley, TEXT);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
