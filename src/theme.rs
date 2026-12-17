//! Colors (one palette per theme), font sizes and egui style.
//!
//! The current palette and sizes are process-wide (atomics), so drawing code and the
//! highlighting thread read them with `pal()`, `ui_font()`, `mono()` and `code()`.
//! Changing them is done from the settings (`App::apply_settings`).

use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};

use eframe::egui::{self, Color32, CornerRadius, Stroke, FontId};

pub const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied_const(r, g, b, a)
}

const fn hex(c: u32) -> Color32 {
    rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

const fn hexa(c: u32, a: u8) -> Color32 {
    rgba((c >> 16) as u8, (c >> 8) as u8, c as u8, a)
}

/// Colors for syntax highlighting.
#[derive(Clone, Copy)]
pub struct Syntax {
    pub comment: Color32,
    pub string: Color32,
    pub number: Color32,
    pub keyword: Color32,
    pub operator: Color32,
    pub type_: Color32,
    pub function: Color32,
    pub macro_: Color32,
    pub attribute: Color32,
    pub tag: Color32,
}

pub struct Palette {
    pub id: &'static str,
    pub name: &'static str,
    pub dark: bool,

    pub bg: Color32,
    pub panel: Color32,
    pub panel_2: Color32,
    pub selected: Color32,
    pub seg_on: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub on_accent: Color32,

    pub add: Color32,
    pub del: Color32,
    pub modified: Color32,
    pub untracked: Color32,

    pub add_bg: Color32,
    pub add_gutter: Color32,
    pub add_emph: Color32,
    pub add_num: Color32,
    pub del_bg: Color32,
    pub del_gutter: Color32,
    pub del_emph: Color32,
    pub del_num: Color32,
    pub hunk_bg: Color32,
    pub hunk_line: Color32,
    pub hunk_text: Color32,
    /// Empty cells of the +/− bars and the progress track.
    pub stat_empty: Color32,

    pub syntax: Syntax,
}

impl Palette {
    /// A faint overlay: white on dark themes, black on light ones.
    pub fn tint(&self, alpha: u8) -> Color32 {
        if self.dark { Color32::from_white_alpha(alpha) } else { Color32::from_black_alpha(alpha.saturating_mul(2)) }
    }
}

/// The colors a theme is written with; the tinted variants are derived from them.
struct Base {
    id: &'static str,
    name: &'static str,
    dark: bool,
    bg: u32,
    panel: u32,
    panel_2: u32,
    selected: u32,
    seg_on: u32,
    border: u32,
    text: u32,
    muted: u32,
    faint: u32,
    accent: u32,
    on_accent: u32,
    add: u32,
    del: u32,
    modified: u32,
    untracked: u32,
    hunk_text: u32,
    stat_empty: u32,
    /// comment, string, number, keyword, operator, type, function, macro, attribute, tag
    syntax: [u32; 10],
}

const fn palette(b: Base) -> Palette {
    // Light backgrounds need stronger tints to show the same contrast.
    let (bg, gutter, emph, num, hunk_bg, hunk_line) = if b.dark { (26, 16, 74, 140, 18, 30) } else { (36, 26, 84, 210, 22, 48) };
    let s = b.syntax;
    Palette {
        id: b.id,
        name: b.name,
        dark: b.dark,
        bg: hex(b.bg),
        panel: hex(b.panel),
        panel_2: hex(b.panel_2),
        selected: hex(b.selected),
        seg_on: hex(b.seg_on),
        border: hex(b.border),
        text: hex(b.text),
        muted: hex(b.muted),
        faint: hex(b.faint),
        accent: hex(b.accent),
        on_accent: hex(b.on_accent),
        add: hex(b.add),
        del: hex(b.del),
        modified: hex(b.modified),
        untracked: hex(b.untracked),
        add_bg: hexa(b.add, bg),
        add_gutter: hexa(b.add, gutter),
        add_emph: hexa(b.add, emph),
        add_num: hexa(b.add, num),
        del_bg: hexa(b.del, bg),
        del_gutter: hexa(b.del, gutter),
        del_emph: hexa(b.del, emph),
        del_num: hexa(b.del, num),
        hunk_bg: hexa(b.accent, hunk_bg),
        hunk_line: hexa(b.accent, hunk_line),
        hunk_text: hex(b.hunk_text),
        stat_empty: hex(b.stat_empty),
        syntax: Syntax {
            comment: hex(s[0]),
            string: hex(s[1]),
            number: hex(s[2]),
            keyword: hex(s[3]),
            operator: hex(s[4]),
            type_: hex(s[5]),
            function: hex(s[6]),
            macro_: hex(s[7]),
            attribute: hex(s[8]),
            tag: hex(s[9]),
        },
    }
}

const SOLARIZED_SYNTAX: [u32; 10] =
    [0x586e75, 0x2aa198, 0xd33682, 0x859900, 0x6c71c4, 0xb58900, 0x268bd2, 0xcb4b16, 0x6c71c4, 0x268bd2];

/// Every theme, in the order the settings show them. The first one is the default.
pub static PALETTES: [Palette; 16] = [
    palette(Base {
        id: "aftersight-dark",
        name: "AfterSight Dark",
        dark: true,
        bg: 0x0d0f14,
        panel: 0x12151c,
        panel_2: 0x171b24,
        selected: 0x1e2330,
        seg_on: 0x262c3b,
        border: 0x222837,
        text: 0xd6dae3,
        muted: 0x7b8396,
        faint: 0x4b5263,
        accent: 0xa78bfa,
        on_accent: 0x14101f,
        add: 0x4ade80,
        del: 0xf87171,
        modified: 0xfbbf24,
        untracked: 0x60a5fa,
        hunk_text: 0x9d93c9,
        stat_empty: 0x2a3040,
        syntax: [0x636b80, 0xc3e88d, 0xf78c6c, 0xc792ea, 0x89ddff, 0x82aaff, 0xffcb6b, 0x89ddff, 0x8a93a8, 0xf07178],
    }),
    palette(Base {
        id: "aftersight-light",
        name: "AfterSight Light",
        dark: false,
        bg: 0xffffff,
        panel: 0xf6f7f9,
        panel_2: 0xeef0f4,
        selected: 0xe9e5fb,
        seg_on: 0xffffff,
        border: 0xdde1e8,
        text: 0x1f2430,
        muted: 0x667085,
        faint: 0x9aa1b0,
        accent: 0x7c3aed,
        on_accent: 0xffffff,
        add: 0x16a34a,
        del: 0xdc2626,
        modified: 0xd97706,
        untracked: 0x2563eb,
        hunk_text: 0x6d5bd0,
        stat_empty: 0xdde1e8,
        syntax: [0x6e7781, 0x0a3069, 0x0550ae, 0xcf222e, 0x0550ae, 0x953800, 0x8250df, 0x0550ae, 0x6e7781, 0x116329],
    }),
    palette(Base {
        id: "dracula",
        name: "Dracula",
        dark: true,
        bg: 0x282a36,
        panel: 0x21222c,
        panel_2: 0x2e303e,
        selected: 0x44475a,
        seg_on: 0x44475a,
        border: 0x383a4a,
        text: 0xf8f8f2,
        muted: 0x9aa0c0,
        faint: 0x6272a4,
        accent: 0xbd93f9,
        on_accent: 0x282a36,
        add: 0x50fa7b,
        del: 0xff5555,
        modified: 0xf1fa8c,
        untracked: 0x8be9fd,
        hunk_text: 0xa991e6,
        stat_empty: 0x44475a,
        syntax: [0x6272a4, 0xf1fa8c, 0xbd93f9, 0xff79c6, 0xff79c6, 0x8be9fd, 0x50fa7b, 0x8be9fd, 0xffb86c, 0xff79c6],
    }),
    palette(Base {
        id: "nord",
        name: "Nord",
        dark: true,
        bg: 0x2e3440,
        panel: 0x292e39,
        panel_2: 0x343b48,
        selected: 0x434c5e,
        seg_on: 0x434c5e,
        border: 0x3b4252,
        text: 0xeceff4,
        muted: 0x9aa5b9,
        faint: 0x616e88,
        accent: 0x88c0d0,
        on_accent: 0x2e3440,
        add: 0xa3be8c,
        del: 0xbf616a,
        modified: 0xebcb8b,
        untracked: 0x81a1c1,
        hunk_text: 0x8fbcbb,
        stat_empty: 0x434c5e,
        syntax: [0x616e88, 0xa3be8c, 0xb48ead, 0x81a1c1, 0x81a1c1, 0x8fbcbb, 0x88c0d0, 0x5e81ac, 0xd08770, 0x81a1c1],
    }),
    // Catppuccin colors: https://github.com/catppuccin/palette (MIT).
    palette(Base {
        id: "catppuccin-latte",
        name: "Catppuccin Latte",
        dark: false,
        bg: 0xeff1f5,
        panel: 0xe6e9ef,
        panel_2: 0xdce0e8,
        selected: 0xccd0da,
        seg_on: 0xeff1f5,
        border: 0xccd0da,
        text: 0x4c4f69,
        muted: 0x6c6f85,
        faint: 0x9ca0b0,
        accent: 0x8839ef,
        on_accent: 0xeff1f5,
        add: 0x40a02b,
        del: 0xd20f39,
        modified: 0xdf8e1d,
        untracked: 0x1e66f5,
        hunk_text: 0x7287fd,
        stat_empty: 0xccd0da,
        syntax: [0x7c7f93, 0x40a02b, 0xfe640b, 0x8839ef, 0x04a5e5, 0xdf8e1d, 0x1e66f5, 0x179299, 0xdd7878, 0xe64553],
    }),
    palette(Base {
        id: "catppuccin-frappe",
        name: "Catppuccin Frappé",
        dark: true,
        bg: 0x303446,
        panel: 0x292c3c,
        panel_2: 0x383c4f,
        selected: 0x414559,
        seg_on: 0x51576d,
        border: 0x414559,
        text: 0xc6d0f5,
        muted: 0x838ba7,
        faint: 0x737994,
        accent: 0xca9ee6,
        on_accent: 0x232634,
        add: 0xa6d189,
        del: 0xe78284,
        modified: 0xe5c890,
        untracked: 0x8caaee,
        hunk_text: 0xbabbf1,
        stat_empty: 0x51576d,
        syntax: [0x949cbb, 0xa6d189, 0xef9f76, 0xca9ee6, 0x99d1db, 0xe5c890, 0x8caaee, 0x81c8be, 0xeebebe, 0xea999c],
    }),
    palette(Base {
        id: "catppuccin-macchiato",
        name: "Catppuccin Macchiato",
        dark: true,
        bg: 0x24273a,
        panel: 0x1e2030,
        panel_2: 0x2d3044,
        selected: 0x363a4f,
        seg_on: 0x494d64,
        border: 0x363a4f,
        text: 0xcad3f5,
        muted: 0x8087a2,
        faint: 0x6e738d,
        accent: 0xc6a0f6,
        on_accent: 0x181926,
        add: 0xa6da95,
        del: 0xed8796,
        modified: 0xeed49f,
        untracked: 0x8aadf4,
        hunk_text: 0xb7bdf8,
        stat_empty: 0x494d64,
        syntax: [0x939ab7, 0xa6da95, 0xf5a97f, 0xc6a0f6, 0x91d7e3, 0xeed49f, 0x8aadf4, 0x8bd5ca, 0xf0c6c6, 0xee99a0],
    }),
    palette(Base {
        id: "catppuccin-mocha",
        name: "Catppuccin Mocha",
        dark: true,
        bg: 0x1e1e2e,
        panel: 0x181825,
        panel_2: 0x282839,
        selected: 0x313244,
        seg_on: 0x45475a,
        border: 0x313244,
        text: 0xcdd6f4,
        muted: 0x7f849c,
        faint: 0x6c7086,
        accent: 0xcba6f7,
        on_accent: 0x11111b,
        add: 0xa6e3a1,
        del: 0xf38ba8,
        modified: 0xf9e2af,
        untracked: 0x89b4fa,
        hunk_text: 0xb4befe,
        stat_empty: 0x45475a,
        syntax: [0x9399b2, 0xa6e3a1, 0xfab387, 0xcba6f7, 0x89dceb, 0xf9e2af, 0x89b4fa, 0x94e2d5, 0xf2cdcd, 0xeba0ac],
    }),
    palette(Base {
        id: "solarized-dark",
        name: "Solarized Dark",
        dark: true,
        bg: 0x002b36,
        panel: 0x01313d,
        panel_2: 0x073642,
        selected: 0x0b4150,
        seg_on: 0x0e4a5a,
        border: 0x0e3f4b,
        text: 0x93a1a1,
        muted: 0x6f8489,
        faint: 0x4f656c,
        accent: 0x6c71c4,
        on_accent: 0xfdf6e3,
        add: 0x859900,
        del: 0xdc322f,
        modified: 0xb58900,
        untracked: 0x268bd2,
        hunk_text: 0x8a8fd6,
        stat_empty: 0x0e4a5a,
        syntax: SOLARIZED_SYNTAX,
    }),
    palette(Base {
        id: "solarized-light",
        name: "Solarized Light",
        dark: false,
        bg: 0xfdf6e3,
        panel: 0xeee8d5,
        panel_2: 0xe8e1cc,
        selected: 0xe2dbc4,
        seg_on: 0xfdf6e3,
        border: 0xddd6c1,
        text: 0x3b4f56,
        muted: 0x657b83,
        faint: 0x93a1a1,
        accent: 0x6c71c4,
        on_accent: 0xfdf6e3,
        add: 0x859900,
        del: 0xdc322f,
        modified: 0xb58900,
        untracked: 0x268bd2,
        hunk_text: 0x6c71c4,
        stat_empty: 0xddd6c1,
        syntax: SOLARIZED_SYNTAX,
    }),
    // Gruvbox colors: https://github.com/morhetz/gruvbox (MIT).
    palette(Base {
        id: "gruvbox-dark",
        name: "Gruvbox Dark",
        dark: true,
        bg: 0x282828,
        panel: 0x1d2021,
        panel_2: 0x32302f,
        selected: 0x504945,
        seg_on: 0x504945,
        border: 0x3c3836,
        text: 0xebdbb2,
        muted: 0xa89984,
        faint: 0x7c6f64,
        accent: 0xfe8019,
        on_accent: 0x1d2021,
        add: 0xb8bb26,
        del: 0xfb4934,
        modified: 0xfabd2f,
        untracked: 0x83a598,
        hunk_text: 0xd79921,
        stat_empty: 0x504945,
        syntax: [0x928374, 0xb8bb26, 0xd3869b, 0xfb4934, 0xfe8019, 0xfabd2f, 0x8ec07c, 0x8ec07c, 0x83a598, 0x83a598],
    }),
    palette(Base {
        id: "gruvbox-light",
        name: "Gruvbox Light",
        dark: false,
        bg: 0xfbf1c7,
        panel: 0xf2e5bc,
        panel_2: 0xebdbb2,
        selected: 0xe0cfa5,
        seg_on: 0xfbf1c7,
        border: 0xd5c4a1,
        text: 0x3c3836,
        muted: 0x6b5f56,
        faint: 0xa89984,
        accent: 0xaf3a03,
        on_accent: 0xfbf1c7,
        add: 0x79740e,
        del: 0x9d0006,
        modified: 0xb57614,
        untracked: 0x076678,
        hunk_text: 0xaf3a03,
        stat_empty: 0xd5c4a1,
        syntax: [0x7c6f64, 0x79740e, 0x8f3f71, 0x9d0006, 0xaf3a03, 0xb57614, 0x427b58, 0x427b58, 0x076678, 0x076678],
    }),
    // Tokyo Night colors: https://github.com/folke/tokyonight.nvim (Apache-2.0).
    palette(Base {
        id: "tokyo-night",
        name: "Tokyo Night",
        dark: true,
        bg: 0x1a1b26,
        panel: 0x16161e,
        panel_2: 0x1f2130,
        selected: 0x292e42,
        seg_on: 0x2f354d,
        border: 0x292e42,
        text: 0xc0caf5,
        muted: 0x848cb5,
        faint: 0x565f89,
        accent: 0x7aa2f7,
        on_accent: 0x16161e,
        add: 0x9ece6a,
        del: 0xf7768e,
        modified: 0xe0af68,
        untracked: 0x7dcfff,
        hunk_text: 0xbb9af7,
        stat_empty: 0x414868,
        syntax: [0x6b74a3, 0x9ece6a, 0xff9e64, 0xbb9af7, 0x89ddff, 0x2ac3de, 0x7aa2f7, 0x7dcfff, 0xe0af68, 0xf7768e],
    }),
    // One Dark colors: https://github.com/atom/one-dark-syntax (MIT).
    palette(Base {
        id: "one-dark",
        name: "One Dark",
        dark: true,
        bg: 0x282c34,
        panel: 0x21252b,
        panel_2: 0x2f343e,
        selected: 0x3a3f4b,
        seg_on: 0x3e4451,
        border: 0x383d48,
        text: 0xabb2bf,
        muted: 0x8b93a2,
        faint: 0x5c6370,
        accent: 0x61afef,
        on_accent: 0x21252b,
        add: 0x98c379,
        del: 0xe06c75,
        modified: 0xe5c07b,
        untracked: 0x56b6c2,
        hunk_text: 0xc678dd,
        stat_empty: 0x3e4451,
        syntax: [0x7f848e, 0x98c379, 0xd19a66, 0xc678dd, 0x56b6c2, 0xe5c07b, 0x61afef, 0x56b6c2, 0xd19a66, 0xe06c75],
    }),
    palette(Base {
        id: "high-contrast",
        name: "High Contrast",
        dark: true,
        bg: 0x000000,
        panel: 0x000000,
        panel_2: 0x141414,
        selected: 0x2e2e2e,
        seg_on: 0x3a3a3a,
        border: 0x8c8c8c,
        text: 0xffffff,
        muted: 0xdcdcdc,
        faint: 0xa8a8a8,
        accent: 0xffd60a,
        on_accent: 0x000000,
        add: 0x3dff6e,
        del: 0xff6b6b,
        modified: 0xffb000,
        untracked: 0x5cc8ff,
        hunk_text: 0xffe666,
        stat_empty: 0x4d4d4d,
        syntax: [0xb8b8b8, 0x9dff8a, 0xffb86b, 0xff9cf5, 0xffffff, 0x7fdcff, 0xffe45c, 0x7fffe9, 0xd0d0d0, 0xff9c9c],
    }),
    // Like an old monitor: shades of amber, but the diff keeps its green and red.
    palette(Base {
        id: "amber-phosphor",
        name: "Amber Phosphor",
        dark: true,
        bg: 0x120b02,
        panel: 0x0d0801,
        panel_2: 0x1c1204,
        selected: 0x3a2506,
        seg_on: 0x46300a,
        border: 0x3a2709,
        text: 0xffb733,
        muted: 0xc78a2b,
        faint: 0x7d5a20,
        accent: 0xffcc4d,
        on_accent: 0x120b02,
        add: 0x8fe04a,
        del: 0xff6a4d,
        modified: 0xffe08a,
        untracked: 0xe8a860,
        hunk_text: 0xd99a2e,
        stat_empty: 0x46300a,
        syntax: [0x9a6f28, 0xffd98a, 0xff9a3c, 0xffcf5c, 0xd99a2e, 0xffe7b0, 0xfff0c2, 0xffa94d, 0xc78a2b, 0xffcf5c],
    }),
];

static THEME: AtomicUsize = AtomicUsize::new(0);
/// Bumped when anything baked into highlighted diffs changes (colors, code size).
static STYLE_GEN: AtomicU64 = AtomicU64::new(0);

pub fn style_gen() -> u64 {
    STYLE_GEN.load(Relaxed)
}

/// Mark every highlighted diff as stale (they are highlighted again when shown).
pub fn bump_style() {
    STYLE_GEN.fetch_add(1, Relaxed);
}

/// The current palette.
pub fn pal() -> &'static Palette {
    &PALETTES[THEME.load(Relaxed)]
}

/// Switch theme by id; unknown ids are ignored. Returns true if it changed.
pub fn set_theme(id: &str) -> bool {
    let Some(i) = PALETTES.iter().position(|p| p.id == id) else { return false };
    THEME.swap(i, Relaxed) != i
}

// ---------- sizes ----------

pub const DEFAULT_UI_PX: f32 = 14.0;
pub const DEFAULT_CODE_PX: f32 = 13.5;
pub const SIZE_RANGE: std::ops::RangeInclusive<f32> = 10.0..=22.0;

static UI_PX: AtomicU32 = AtomicU32::new(DEFAULT_UI_PX.to_bits());
static CODE_PX: AtomicU32 = AtomicU32::new(DEFAULT_CODE_PX.to_bits());

pub fn ui_px() -> f32 {
    f32::from_bits(UI_PX.load(Relaxed))
}

pub fn code_px() -> f32 {
    f32::from_bits(CODE_PX.load(Relaxed))
}

pub fn set_sizes(ui: f32, code: f32) {
    UI_PX.store(ui.clamp(*SIZE_RANGE.start(), *SIZE_RANGE.end()).to_bits(), Relaxed);
    CODE_PX.store(code.clamp(*SIZE_RANGE.start(), *SIZE_RANGE.end()).to_bits(), Relaxed);
}

/// Font sizes in the code are written for a 13 px interface: this scales them to the
/// chosen interface size.
pub fn ui_font(size: f32) -> FontId {
    FontId::proportional(size * ui_px() / 13.0)
}

/// Monospaced text in the interface (paths, counts, shortcuts): follows the interface size.
pub fn mono(size: f32) -> FontId {
    FontId::monospace(size * ui_px() / 13.0)
}

/// Diff content: sizes are written for 12.5 px and follow the code size.
pub fn code(size: f32) -> FontId {
    FontId::monospace(size * code_px() / 12.5)
}

/// Height of one diff row, in points; grows with the code size.
pub fn row_h() -> f32 {
    (22.0 * code_px() / DEFAULT_CODE_PX).round().max(16.0)
}

pub const RADIUS: u8 = 7;

/// Color and tinted background for a status badge.
pub fn status_colors(kind: crate::git::Kind) -> (Color32, Color32) {
    use crate::git::Kind;
    let p = pal();
    let c = match kind {
        Kind::Modified | Kind::Renamed => p.modified,
        Kind::Added => p.add,
        Kind::Deleted => p.del,
        Kind::Untracked => p.untracked,
    };
    (c, c.gamma_multiply(if p.dark { 0.14 } else { 0.16 }))
}

/// Apply the current palette and sizes to egui's style.
pub fn apply(ctx: &egui::Context) {
    let p = pal();
    let (theme, mut v) = if p.dark {
        (egui::Theme::Dark, egui::Visuals::dark())
    } else {
        (egui::Theme::Light, egui::Visuals::light())
    };
    v.panel_fill = p.panel;
    v.window_fill = p.panel_2;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.extreme_bg_color = p.bg;
    v.faint_bg_color = p.panel_2;
    v.override_text_color = Some(p.text);
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.error_fg_color = p.del;
    v.warn_fg_color = p.modified;
    v.text_cursor.stroke = Stroke::new(2.0, p.accent);

    let r = CornerRadius::same(RADIUS);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.panel;
    w.noninteractive.weak_bg_fill = p.panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    for (wv, fill) in [
        (&mut w.inactive, p.panel_2),
        (&mut w.hovered, p.seg_on),
        (&mut w.active, p.seg_on),
        (&mut w.open, p.seg_on),
    ] {
        wv.bg_fill = fill;
        wv.weak_bg_fill = fill;
        wv.bg_stroke = Stroke::new(1.0, p.border);
        wv.corner_radius = r;
        wv.expansion = 0.0;
    }
    w.inactive.fg_stroke = Stroke::new(1.0, p.text);
    w.hovered.fg_stroke = Stroke::new(1.0, p.text);
    w.active.fg_stroke = Stroke::new(1.0, p.text);
    w.hovered.bg_stroke = Stroke::new(1.0, p.faint);
    ctx.set_visuals_of(theme, v);
    ctx.set_theme(theme);

    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 0.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.floating = true;
        style.text_styles.insert(egui::TextStyle::Body, ui_font(13.0));
        style.text_styles.insert(egui::TextStyle::Button, ui_font(12.5));
        style.text_styles.insert(egui::TextStyle::Monospace, mono(12.5));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG contrast between two opaque colors: 1 (the same) to 21 (black on white).
    fn contrast(a: Color32, b: Color32) -> f32 {
        let luminance = |c: Color32| {
            let [r, g, b, _] = egui::Rgba::from(c).to_array();
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let (a, b) = (luminance(a), luminance(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn themes_are_readable() {
        for (i, p) in PALETTES.iter().enumerate() {
            assert!(PALETTES[..i].iter().all(|q| q.id != p.id && q.name != p.name), "{} is twice", p.id);
            let checks = [("text", p.text, p.bg, 4.5), ("selected text", p.text, p.selected, 4.0), ("muted", p.muted, p.panel, 3.0), ("button", p.on_accent, p.accent, 3.0)];
            for (what, color, on, least) in checks {
                let c = contrast(color, on);
                assert!(c >= least, "{}: {what} has a contrast of {c:.1}", p.id);
            }
            assert_eq!(p.dark, contrast(p.bg, Color32::WHITE) > contrast(p.bg, Color32::BLACK), "{}", p.id);
        }
        let high = PALETTES.iter().find(|p| p.id == "high-contrast").unwrap();
        let s = &high.syntax;
        for c in [high.text, high.muted, high.add, high.del, s.comment, s.string, s.number, s.keyword, s.type_, s.function] {
            assert!(contrast(c, high.bg) >= 7.0, "{c:?}");
        }
    }
}
