//! Settings panel (⌘,): theme, fonts and sizes. Changes apply instantly.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Painter, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, pos2, text::LayoutJob, text::TextFormat, vec2,
};

use crate::app::{App, Shared};
use crate::fonts::{self, Fonts};
use crate::icons::{self, Icon};
use crate::review_in::ReviewIn;
use crate::settings::Settings;
use crate::theme::{self, PALETTES, Palette, pal};
use crate::widgets;

const WIDTH: f32 = 780.0;
const PAD: f32 = 22.0;
const GAP: f32 = 12.0;
const LIST_ROW_H: f32 = 30.0;
const SIZE_STEP: f32 = 0.5;
/// Theme cards per row, and rows on view (the rest scrolls).
const COLUMNS: usize = 4;
const THEME_ROWS: usize = 2;
const CARD_H: f32 = 118.0;
const CARD_GAP: f32 = 8.0;

/// Which font the inline font list is choosing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Interface,
    Code,
}

/// State of the panel that is not a setting.
#[derive(Default)]
pub struct SettingsUi {
    pub picker: Option<Slot>,
    pub search: String,
    /// Put the cursor in the search box on the next frame.
    focus_search: bool,
    /// The theme list has been scrolled to the current theme.
    theme_shown: bool,
    /// Where agents' review requests go, read from its file when the panel opens.
    review_in: Option<ReviewIn>,
}

pub fn show(app: &mut App, shared: &mut Shared, ctx: &egui::Context) {
    let p = pal();
    let mut close = false;
    let response = egui::Modal::new(egui::Id::unique("settings"))
        .backdrop_color(Color32::from_black_alpha(if p.dark { 150 } else { 90 }))
        .frame(
            Frame::new()
                .fill(p.panel)
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::ZERO),
        )
        .show(ctx, |ui| {
            ui.set_width(WIDTH);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            close |= header(ui);
            separator(ui);
            // Header and footer stay put; the body scrolls if the window is short.
            let max_h = (ctx.content_rect().height() - 240.0).max(200.0);
            egui::ScrollArea::vertical().max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
                Frame::new().inner_margin(Margin { left: PAD as i8, right: PAD as i8, top: 18, bottom: 18 }).show(ui, |ui| {
                    theme_section(ui, &mut shared.settings, &mut app.settings_ui);
                    ui.add_space(22.0);
                    font_section(ui, &mut shared.settings, &mut shared.fonts, &mut app.settings_ui);
                    ui.add_space(14.0);
                    preview(ui);
                });
            });
            separator(ui);
            super::update::settings_row(ui, &mut shared.settings, &mut shared.updates, PAD);
            separator(ui);
            agents_row(ui, &mut app.settings_ui);
            separator(ui);
            close |= footer(ui, &mut shared.settings);
        });
    // Esc first closes an open font list, then the panel.
    if response.should_close() && app.settings_ui.picker.take().is_none() {
        close = true;
    }
    if close {
        app.settings_open = false;
        app.settings_ui = SettingsUi::default();
    }
}

fn separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::ZERO, pal().border);
}

fn header(ui: &mut Ui) -> bool {
    let mut close = false;
    Frame::new().inner_margin(Margin::symmetric(PAD as i8, 14)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.label(RichText::new("Settings").font(theme::ui_font(15.5)).color(pal().text).strong());
            widgets::kbd(ui, &format!("{}{}", widgets::SHORTCUT_MOD, ","));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = widgets::icon_button(ui, Icon::Close, "Close (Esc)", true).clicked();
            });
        });
    });
    close
}

fn section_title(ui: &mut Ui, title: &str, hint: &str) {
    let p = pal();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
    let font = theme::ui_font(10.5);
    ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, title, font.clone(), p.muted);
    ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, hint, theme::ui_font(11.5), p.faint);
    ui.add_space(10.0);
}

// ---------- theme ----------

/// The theme cards, in a box of their own that scrolls.
fn theme_section(ui: &mut Ui, settings: &mut Settings, state: &mut SettingsUi) {
    let p = pal();
    section_title(ui, "THEME", &format!("{} themes · applies instantly", PALETTES.len()));
    let mut area = egui::ScrollArea::vertical()
        .id_salt("themes")
        .max_height(CARD_GAP + THEME_ROWS as f32 * (CARD_H + CARD_GAP))
        .auto_shrink(false)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible);
    if !std::mem::replace(&mut state.theme_shown, true) {
        // Open it where the current theme is.
        let row = PALETTES.iter().position(|t| t.id == settings.theme).unwrap_or(0) / COLUMNS;
        let last = PALETTES.len().div_ceil(COLUMNS).saturating_sub(THEME_ROWS);
        area = area.vertical_scroll_offset(row.min(last) as f32 * (CARD_H + CARD_GAP));
    }
    Frame::new().fill(p.bg).stroke(Stroke::new(1.0, p.border)).corner_radius(CornerRadius::same(10)).show(ui, |ui| {
        // Always in view, not only under the mouse: it tells that there are more themes.
        let bar = &mut ui.spacing_mut().scroll;
        bar.dormant_handle_opacity = bar.active_handle_opacity;
        area.show(ui, |ui| {
            // Room on the right for the scroll bar.
            Frame::new().inner_margin(Margin { left: CARD_GAP as i8, right: CARD_GAP as i8 + 6, top: CARD_GAP as i8, bottom: 0 }).show(ui, |ui| {
                let card_w = (ui.available_width() - CARD_GAP * (COLUMNS - 1) as f32) / COLUMNS as f32;
                for row in PALETTES.chunks(COLUMNS) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = CARD_GAP;
                        for palette in row {
                            if theme_card(ui, palette, card_w, settings.theme == palette.id).clicked() {
                                settings.theme = palette.id.to_owned();
                            }
                        }
                    });
                    ui.add_space(CARD_GAP);
                }
            });
        });
    });
}

fn theme_card(ui: &mut Ui, palette: &Palette, width: f32, on: bool) -> egui::Response {
    let p = pal();
    let (rect, response) = ui.allocate_exact_size(vec2(width, CARD_H), Sense::click());
    let painter = ui.painter();
    let hovered = response.hovered();
    let stroke = if on {
        Stroke::new(2.0, p.accent)
    } else {
        Stroke::new(1.0, if hovered { p.faint } else { p.border })
    };
    painter.rect(rect, CornerRadius::same(10), p.panel_2, stroke, StrokeKind::Inside);

    let mini = Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2(width - 16.0, 78.0));
    paint_mini(painter, mini, palette);

    let cy = mini.bottom() + 16.0;
    let radio = pos2(rect.left() + 15.0, cy);
    if on {
        painter.circle_filled(radio, 7.0, p.accent);
        painter.circle_filled(radio, 3.0, p.panel_2);
    } else {
        painter.circle_stroke(radio, 6.5, Stroke::new(1.5, p.faint));
    }
    let name = painter.with_clip_rect(rect.shrink(4.0));
    name.text(radio + vec2(12.0, 0.0), Align2::LEFT_CENTER, palette.name, theme::ui_font(12.0), p.text);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A tiny drawing of the app in another palette: top bar, sidebar and a few diff lines.
fn paint_mini(painter: &Painter, rect: Rect, t: &Palette) {
    let r = CornerRadius::same(6);
    painter.rect(rect, r, t.bg, Stroke::new(1.0, t.border), StrokeKind::Inside);
    let painter = painter.with_clip_rect(rect.shrink(1.0));
    let top = Rect::from_min_size(rect.min, vec2(rect.width(), 14.0));
    painter.rect_filled(top, CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, t.panel);
    painter.hline(top.x_range(), top.bottom(), Stroke::new(1.0, t.border));
    painter.rect_filled(Rect::from_min_size(top.min + vec2(6.0, 3.5), vec2(7.0, 7.0)), CornerRadius::same(2), t.accent);
    painter.rect_filled(Rect::from_min_size(top.min + vec2(17.0, 5.5), vec2(26.0, 3.0)), CornerRadius::same(1), t.muted);

    let side = Rect::from_min_max(pos2(rect.left(), top.bottom()), pos2(rect.left() + rect.width() * 0.34, rect.bottom()));
    painter.rect_filled(side, CornerRadius { nw: 0, ne: 0, sw: 6, se: 0 }, t.panel);
    painter.vline(side.right(), side.y_range(), Stroke::new(1.0, t.border));
    for (i, (w, color)) in [(0.7, t.muted), (0.8, t.accent), (0.6, t.muted), (0.75, t.muted), (0.5, t.muted)].into_iter().enumerate() {
        let y = side.top() + 7.0 + i as f32 * 8.5;
        let bar = Rect::from_min_size(pos2(side.left() + 6.0, y), vec2((side.width() - 12.0) * w, 3.5));
        painter.rect_filled(bar, CornerRadius::same(2), color.gamma_multiply(if color == t.accent { 1.0 } else { 0.6 }));
    }

    let s = &t.syntax;
    let lines: [(Option<Color32>, &[(Color32, f32)]); 6] = [
        (None, &[(s.keyword, 14.0), (t.text, 30.0)]),
        (Some(t.del_bg), &[(s.keyword, 12.0), (t.del, 22.0), (t.text, 16.0)]),
        (Some(t.add_bg), &[(s.keyword, 12.0), (t.add, 26.0), (t.text, 12.0)]),
        (Some(t.add_bg), &[(s.type_, 18.0), (s.string, 20.0)]),
        (None, &[(s.comment, 36.0)]),
        (None, &[(s.keyword, 10.0), (s.function, 24.0)]),
    ];
    let code_left = side.right() + 6.0;
    for (i, (bg, spans)) in lines.iter().enumerate() {
        let y = top.bottom() + 5.0 + i as f32 * 9.5;
        if let Some(bg) = bg {
            painter.rect_filled(Rect::from_min_max(pos2(side.right() + 1.0, y - 2.0), pos2(rect.right() - 6.0, y + 6.0)), CornerRadius::same(1), *bg);
        }
        let mut x = code_left + 3.0;
        for (color, w) in spans.iter() {
            painter.rect_filled(Rect::from_min_size(pos2(x, y + 0.5), vec2(*w, 3.0)), CornerRadius::same(1), *color);
            x += w + 3.0;
        }
    }
}

// ---------- fonts ----------

fn font_section(ui: &mut Ui, settings: &mut Settings, fonts: &mut Fonts, state: &mut SettingsUi) {
    let hint = if fonts.ready() { "any font installed on this computer" } else { "reading installed fonts…" };
    section_title(ui, "FONTS", hint);
    let field_w = (ui.available_width() - GAP) / 2.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for slot in [Slot::Interface, Slot::Code] {
            font_field(ui, field_w, slot, settings, fonts, state);
        }
    });
    if let Some(slot) = state.picker {
        ui.add_space(8.0);
        font_list(ui, slot, settings, fonts, state);
    }
}

fn font_field(ui: &mut Ui, width: f32, slot: Slot, settings: &mut Settings, fonts: &mut Fonts, state: &mut SettingsUi) {
    let p = pal();
    let (label, chosen, builtin) = match slot {
        Slot::Interface => ("Interface", settings.ui_font.clone(), fonts::BUILTIN_UI),
        Slot::Code => ("Code", settings.code_font.clone(), fonts::BUILTIN_CODE),
    };
    Frame::new()
        .fill(p.panel_2)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(width - 24.0);
            ui.vertical(|ui| {
            ui.label(RichText::new(label).font(theme::ui_font(12.0)).color(p.muted));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let stepper_w = 120.0;
                let name = chosen.as_deref().unwrap_or(builtin);
                let open = state.picker == Some(slot);
                if picker_button(ui, ui.available_width() - stepper_w - 8.0, name, chosen.is_none(), open, fonts).clicked() {
                    state.picker = if open { None } else { Some(slot) };
                    state.search.clear();
                    state.focus_search = !open;
                }
                let size = match slot {
                    Slot::Interface => &mut settings.ui_size,
                    Slot::Code => &mut settings.code_size,
                };
                stepper(ui, stepper_w, size);
            });
            });
        });
}

/// The closed "select": current font name, drawn in its own face.
fn picker_button(ui: &mut Ui, width: f32, name: &str, builtin: bool, open: bool, fonts: &mut Fonts) -> egui::Response {
    let p = pal();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let stroke = if open || response.hovered() { p.accent } else { p.border };
    let painter = ui.painter();
    painter.rect(rect, CornerRadius::same(7), p.bg, Stroke::new(1.0, stroke), StrokeKind::Inside);
    let family = fonts.preview(name).unwrap_or(egui::FontFamily::Proportional);
    let font = egui::FontId::new(theme::ui_font(13.0).size, family);
    let painter = painter.with_clip_rect(rect.shrink(1.0));
    let r = painter.text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, name, font, p.text);
    if builtin {
        tag(&painter, pos2(r.right() + 8.0, rect.center().y), "built-in");
    }
    let chevron = Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), vec2(12.0, 12.0));
    icons::paint(&painter, chevron, if open { Icon::ChevronUp } else { Icon::ChevronDown }, p.muted);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn tag(painter: &Painter, left_center: egui::Pos2, text: &str) {
    let p = pal();
    let galley = painter.layout_no_wrap(text.to_owned(), theme::ui_font(10.5), p.accent);
    let rect = Rect::from_min_size(pos2(left_center.x, left_center.y - 9.0), vec2(galley.size().x + 10.0, 18.0));
    painter.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, p.accent.gamma_multiply(0.45)), StrokeKind::Inside);
    painter.galley(rect.center() - galley.size() / 2.0, galley, p.accent);
}

/// "− 14 px +"
fn stepper(ui: &mut Ui, width: f32, value: &mut f32) {
    let p = pal();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 32.0), Sense::hover());
    ui.painter().rect(rect, CornerRadius::same(7), p.bg, Stroke::new(1.0, p.border), StrokeKind::Inside);
    let side = 30.0;
    let minus = Rect::from_min_size(rect.min, vec2(side, rect.height()));
    let plus = Rect::from_min_size(pos2(rect.right() - side, rect.top()), vec2(side, rect.height()));
    for (r, sign, delta) in [(minus, "−", -SIZE_STEP), (plus, "+", SIZE_STEP)] {
        let resp = ui.interact(r, ui.scope_id().with(("step", sign, rect.min.x as i32)), Sense::click());
        let limit = if delta < 0.0 { *theme::SIZE_RANGE.start() } else { *theme::SIZE_RANGE.end() };
        let enabled = (*value - limit).abs() > f32::EPSILON;
        let color = if !enabled { p.faint } else if resp.hovered() { p.text } else { p.muted };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, sign, theme::ui_font(15.0), color);
        if enabled && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *value = (*value + delta).clamp(*theme::SIZE_RANGE.start(), *theme::SIZE_RANGE.end());
        }
    }
    ui.painter().vline(minus.right(), rect.y_range().shrink(1.0), Stroke::new(1.0, p.border));
    ui.painter().vline(plus.left(), rect.y_range().shrink(1.0), Stroke::new(1.0, p.border));
    let text = format!("{} px", trim(*value));
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, theme::mono(12.0), p.text);
}

fn trim(v: f32) -> String {
    if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.1}") }
}

/// The open font list: search box, the built-in font, then installed ones.
fn font_list(ui: &mut Ui, slot: Slot, settings: &mut Settings, fonts: &mut Fonts, state: &mut SettingsUi) {
    let p = pal();
    let (builtin, chosen) = match slot {
        Slot::Interface => (fonts::BUILTIN_UI, &mut settings.ui_font),
        Slot::Code => (fonts::BUILTIN_CODE, &mut settings.code_font),
    };
    let needle = state.search.to_lowercase();
    let mut entries: Vec<(String, bool)> = Vec::new(); // (name, is built-in)
    if needle.is_empty() || builtin.to_lowercase().contains(&needle) {
        entries.push((builtin.to_owned(), true));
    }
    entries.extend(
        fonts
            .families
            .iter()
            .filter(|f| slot == Slot::Interface || f.monospaced)
            .filter(|f| needle.is_empty() || f.name.to_lowercase().contains(&needle))
            .map(|f| (f.name.clone(), false)),
    );

    Frame::new()
        .fill(p.panel_2)
        .stroke(Stroke::new(1.0, p.accent.gamma_multiply(0.6)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let search = egui::TextEdit::singleline(&mut state.search)
                .hint_text(match slot {
                    Slot::Interface => "Search fonts…",
                    Slot::Code => "Search monospaced fonts…",
                })
                .font(theme::ui_font(12.5))
                .margin(Margin::symmetric(8, 6))
                .desired_width(f32::INFINITY);
            let search = ui.add(search);
            if std::mem::take(&mut state.focus_search) {
                search.request_focus();
            }
            ui.add_space(6.0);
            let count = if fonts.ready() { entries.len() } else { entries.len() + 1 };
            egui::ScrollArea::vertical().max_height(LIST_ROW_H * 7.0).auto_shrink([false, true]).show_rows(
                ui,
                LIST_ROW_H,
                count,
                |ui, range| {
                    for i in range {
                        let Some((name, is_builtin)) = entries.get(i) else {
                            list_note(ui, "Reading installed fonts…");
                            continue;
                        };
                        let selected = if *is_builtin { chosen.is_none() } else { chosen.as_deref() == Some(name) };
                        if font_row(ui, name, *is_builtin, selected, fonts).clicked() {
                            *chosen = if *is_builtin { None } else { Some(name.clone()) };
                            state.picker = None;
                        }
                    }
                },
            );
            if fonts.ready() && entries.is_empty() {
                list_note(ui, "No fonts match.");
            }
        });
}

fn list_note(ui: &mut Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), LIST_ROW_H), Sense::hover());
    ui.painter().text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, text, theme::ui_font(12.0), pal().faint);
}

fn font_row(ui: &mut Ui, name: &str, builtin: bool, selected: bool, fonts: &mut Fonts) -> egui::Response {
    let p = pal();
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), LIST_ROW_H), Sense::click());
    let painter = ui.painter();
    if selected || response.hovered() {
        painter.rect_filled(rect.shrink2(vec2(0.0, 1.0)), CornerRadius::same(6), if selected { p.selected } else { p.seg_on });
    }
    // Drawn in its own face once loaded (the first frame uses the interface font).
    let family = fonts.preview(name).unwrap_or(egui::FontFamily::Proportional);
    let font = egui::FontId::new(theme::ui_font(13.5).size, family);
    let r = painter.text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, name, font, p.text);
    if builtin {
        tag(painter, pos2(r.right() + 8.0, rect.center().y), "built-in");
    }
    if selected {
        let check = Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), vec2(13.0, 13.0));
        icons::paint(painter, check, Icon::Check, p.accent);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

// ---------- preview ----------

/// A few diff lines drawn with the current theme, code font and size.
fn preview(ui: &mut Ui) {
    let p = pal();
    let s = &p.syntax;
    let row_h = theme::row_h();
    type Spans = &'static [(u8, &'static str)];
    // Span colors: 0 text, 1 keyword, 2 type, 3 string, 4 function, 5 comment, 6 emphasized string.
    let lines: [(Option<bool>, u32, Spans); 4] = [
        (None, 41, &[(5, "/// Key of the diff view mode in eframe's storage.")]),
        (Some(false), 42, &[(1, "const "), (0, "VIEW_KEY: &"), (2, "str"), (0, " = "), (3, "\""), (6, "mode"), (3, "\""), (0, ";")]),
        (Some(true), 42, &[(1, "const "), (0, "VIEW_KEY: &"), (2, "str"), (0, " = "), (3, "\""), (6, "view"), (3, "\""), (0, ";")]),
        (Some(true), 43, &[(1, "fn "), (4, "from_key"), (0, "(key: &"), (2, "str"), (0, ") -> "), (2, "Option"), (0, "<"), (2, "Self"), (0, "> { … }")]),
    ];

    Frame::new()
        .fill(p.bg)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
            ui.painter().rect_filled(head, CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 }, p.panel_2);
            ui.painter().hline(head.x_range(), head.bottom(), Stroke::new(1.0, p.border));
            let r = ui.painter().text(head.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, "Preview", theme::ui_font(12.5), p.text);
            ui.painter().text(pos2(r.right() + 8.0, head.center().y), Align2::LEFT_CENTER, "src/app.rs", theme::mono(11.5), p.muted);

            for (kind, number, spans) in lines {
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::hover());
                let (bg, emph, sign, sign_color, num_color) = match kind {
                    Some(true) => (p.add_bg, p.add_emph, "+", p.add, p.add_num),
                    Some(false) => (p.del_bg, p.del_emph, "−", p.del, p.del_num),
                    None => (Color32::TRANSPARENT, Color32::TRANSPARENT, "", p.faint, p.faint),
                };
                let painter = ui.painter();
                painter.rect_filled(rect, CornerRadius::ZERO, bg);
                let cy = rect.center().y;
                painter.text(pos2(rect.left() + 44.0, cy), Align2::RIGHT_CENTER, number.to_string(), theme::code(12.0), num_color);
                painter.text(pos2(rect.left() + 54.0, cy), Align2::LEFT_CENTER, sign, theme::code(12.5), sign_color);
                let mut job = LayoutJob::default();
                for (kind, text) in spans {
                    let (color, background) = match kind {
                        1 => (s.keyword, Color32::TRANSPARENT),
                        2 => (s.type_, Color32::TRANSPARENT),
                        3 => (s.string, Color32::TRANSPARENT),
                        4 => (s.function, Color32::TRANSPARENT),
                        5 => (s.comment, Color32::TRANSPARENT),
                        6 => (s.string, emph),
                        _ => (p.text, Color32::TRANSPARENT),
                    };
                    job.append(text, 0.0, TextFormat { font_id: theme::code(12.5), color, background, ..Default::default() });
                }
                let galley = painter.layout_job(job);
                painter.galley(pos2(rect.left() + 72.0, cy - galley.size().y / 2.0), galley, p.text);
            }
            ui.add_space(6.0);
        });
}

// ---------- agents ----------

/// Where coding agents' review requests go. Its own file (`review_in.rs`), not `Settings`: the
/// agent's side reads it without the app.
fn agents_row(ui: &mut Ui, state: &mut SettingsUi) {
    let current = *state.review_in.get_or_insert_with(ReviewIn::load);
    Frame::new().inner_margin(Margin::symmetric(PAD as i8, 10)).show(ui, |ui| {
        // As tall as the control, so the text is centered with it.
        ui.spacing_mut().interact_size.y = 30.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            let text = |t: &str, c| RichText::new(t).font(theme::ui_font(12.5)).color(c);
            ui.label(text("Agents' reviews open in", pal().text));
            let mut chosen = current;
            if widgets::segmented(ui, &mut chosen, &[(ReviewIn::Window, "This window"), (ReviewIn::Terminal, "The terminal")])
                && chosen.save().is_ok()
            {
                state.review_in = Some(chosen);
            }
            if chosen == ReviewIn::Terminal {
                ui.label(text("you run aftersight tui", pal().muted));
            }
        });
    });
}

// ---------- footer ----------

fn footer(ui: &mut Ui, settings: &mut Settings) -> bool {
    let mut done = false;
    Frame::new().inner_margin(Margin::symmetric(PAD as i8, 14)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Saved automatically · kept between runs").font(theme::ui_font(12.0)).color(pal().faint));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                done = widgets::button(ui, None, "Done", None, true).clicked();
                let is_default = *settings == Settings::default();
                if widgets::button(ui, None, "Reset to defaults", None, false).clicked() && !is_default {
                    *settings = Settings::default();
                }
            });
        });
    });
    done
}
