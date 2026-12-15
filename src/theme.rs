//! Colors, fonts and egui style.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke};

pub const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const(r, g, b, a)
}

pub const BG: Color32 = rgb(0x0d, 0x0f, 0x14);
pub const PANEL: Color32 = rgb(0x12, 0x15, 0x1c);
pub const PANEL_2: Color32 = rgb(0x17, 0x1b, 0x24);
pub const SELECTED: Color32 = rgb(0x1e, 0x23, 0x30);
pub const SEG_ON: Color32 = rgb(0x26, 0x2c, 0x3b);
pub const BORDER: Color32 = rgb(0x22, 0x28, 0x37);
pub const TEXT: Color32 = rgb(0xd6, 0xda, 0xe3);
pub const MUTED: Color32 = rgb(0x7b, 0x83, 0x96);
pub const FAINT: Color32 = rgb(0x4b, 0x52, 0x63);
pub const ACCENT: Color32 = rgb(0xa7, 0x8b, 0xfa);
pub const ACCENT_2: Color32 = rgb(0x60, 0xa5, 0xfa);
pub const ON_ACCENT: Color32 = rgb(0x14, 0x10, 0x1f);

pub const ADD: Color32 = rgb(0x4a, 0xde, 0x80);
pub const DEL: Color32 = rgb(0xf8, 0x71, 0x71);
pub const MODIFIED: Color32 = rgb(0xfb, 0xbf, 0x24);
pub const UNTRACKED: Color32 = rgb(0x60, 0xa5, 0xfa);

pub const ADD_BG: Color32 = rgba(0x4a, 0xde, 0x80, 26);
pub const ADD_GUTTER: Color32 = rgba(0x4a, 0xde, 0x80, 16);
pub const ADD_EMPH: Color32 = rgba(0x4a, 0xde, 0x80, 72);
pub const ADD_NUM: Color32 = rgba(0x4a, 0xde, 0x80, 140);
pub const DEL_BG: Color32 = rgba(0xf8, 0x71, 0x71, 26);
pub const DEL_GUTTER: Color32 = rgba(0xf8, 0x71, 0x71, 16);
pub const DEL_EMPH: Color32 = rgba(0xf8, 0x71, 0x71, 76);
pub const DEL_NUM: Color32 = rgba(0xf8, 0x71, 0x71, 140);
pub const HUNK_BG: Color32 = rgba(0xa7, 0x8b, 0xfa, 18);
pub const HUNK_LINE: Color32 = rgba(0xa7, 0x8b, 0xfa, 30);
pub const HUNK_TEXT: Color32 = rgb(0x9d, 0x93, 0xc9);

pub const RADIUS: u8 = 7;

pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

pub fn ui_font(size: f32) -> FontId {
    FontId::proportional(size)
}

/// Color and tinted background for a status badge.
pub fn status_colors(kind: crate::git::Kind) -> (Color32, Color32) {
    use crate::git::Kind;
    let c = match kind {
        Kind::Modified | Kind::Renamed => MODIFIED,
        Kind::Added => ADD,
        Kind::Deleted => DEL,
        Kind::Untracked => UNTRACKED,
    };
    (c, c.gamma_multiply(0.14))
}

pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_theme(egui::Theme::Dark);

    let mut v = egui::Visuals::dark();
    v.panel_fill = PANEL;
    v.window_fill = PANEL_2;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.extreme_bg_color = BG;
    v.faint_bg_color = PANEL_2;
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = ACCENT;
    v.selection.bg_fill = ACCENT.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.error_fg_color = DEL;
    v.warn_fg_color = MODIFIED;

    let r = CornerRadius::same(RADIUS);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = PANEL;
    w.noninteractive.weak_bg_fill = PANEL;
    w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    for (wv, fill) in [
        (&mut w.inactive, PANEL_2),
        (&mut w.hovered, SEG_ON),
        (&mut w.active, SEG_ON),
        (&mut w.open, SEG_ON),
    ] {
        wv.bg_fill = fill;
        wv.weak_bg_fill = fill;
        wv.bg_stroke = Stroke::new(1.0, BORDER);
        wv.corner_radius = r;
        wv.expansion = 0.0;
    }
    w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    w.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    w.active.fg_stroke = Stroke::new(1.0, TEXT);
    w.hovered.bg_stroke = Stroke::new(1.0, FAINT);
    ctx.set_visuals_of(egui::Theme::Dark, v);

    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 0.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.floating = true;
        style
            .text_styles
            .insert(egui::TextStyle::Body, ui_font(13.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, ui_font(12.5));
        style
            .text_styles
            .insert(egui::TextStyle::Monospace, mono(12.5));
    });
}

/// Use the platform's UI and code fonts when they can be found; keep egui's
/// bundled fonts as fallback (they also provide the glyphs those may lack).
fn install_fonts(ctx: &egui::Context) {
    #[cfg(target_os = "macos")]
    const UI: &[&str] = &["/System/Library/Fonts/SFNS.ttf"];
    #[cfg(target_os = "macos")]
    const MONO: &[&str] = &["/System/Library/Fonts/SFNSMono.ttf", "/System/Library/Fonts/Menlo.ttc"];

    #[cfg(target_os = "windows")]
    const UI: &[&str] = &["C:\\Windows\\Fonts\\segoeui.ttf"];
    #[cfg(target_os = "windows")]
    const MONO: &[&str] = &["C:\\Windows\\Fonts\\CascadiaMono.ttf", "C:\\Windows\\Fonts\\consola.ttf"];

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    const UI: &[&str] = &[
        "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
        "/usr/share/fonts/opentype/inter/Inter-Regular.otf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    ];
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    const MONO: &[&str] = &[
        "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    ];

    let mut fonts = FontDefinitions::default();
    for (family, candidates, name) in [
        (FontFamily::Proportional, UI, "system-ui"),
        (FontFamily::Monospace, MONO, "system-mono"),
    ] {
        if let Some(bytes) = candidates.iter().find_map(|p| std::fs::read(p).ok()) {
            fonts
                .font_data
                .insert(name.to_owned(), FontData::from_owned(bytes).into());
            fonts.families.entry(family).or_default().insert(0, name.to_owned());
        }
    }
    ctx.set_fonts(fonts);
}
