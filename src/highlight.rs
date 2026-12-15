//! Syntax highlighting of diff lines with syntect.

use std::ops::Range;

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Color32, FontId};
use syntect::easy::HighlightLines;
use std::str::FromStr;

use syntect::highlighting::{Color, ScopeSelectors, Style, StyleModifier, Theme, ThemeItem, ThemeSettings};
use syntect::parsing::{SyntaxReference, SyntaxSet};

use crate::diff::{FileDiff, LineKind};
use crate::theme;

/// Above this many lines we skip syntax highlighting to stay responsive.
const MAX_HIGHLIGHT_LINES: usize = 5_000;

pub struct Highlighter {
    syntaxes: SyntaxSet,
    theme: Theme,
}

impl Highlighter {
    pub fn new() -> Self {
        Self { syntaxes: SyntaxSet::load_defaults_newlines(), theme: code_theme() }
    }

    fn syntax_for(&self, path: &str) -> &SyntaxReference {
        let name = path.rsplit('/').next().unwrap_or(path);
        let ext = name.rsplit_once('.').map_or(name, |(_, e)| e);
        self.syntaxes
            .find_syntax_by_extension(ext)
            .or_else(|| self.syntaxes.find_syntax_by_extension(name))
            .unwrap_or_else(|| self.syntaxes.find_syntax_plain_text())
    }

    /// Human-readable language name for the status bar.
    pub fn language(&self, path: &str) -> String {
        self.syntax_for(path).name.clone()
    }

    /// Fill `line.job` for every line in the diff.
    pub fn highlight(&self, diff: &mut FileDiff, path: &str) {
        let font = theme::mono(12.5);
        let plain = diff.line_count() > MAX_HIGHLIGHT_LINES;
        let syntax = self.syntax_for(path);

        for hunk in &mut diff.hunks {
            // Highlight the old and new sides separately so multi-line constructs
            // (strings, comments) keep their state on each side.
            let mut old_side = HighlightLines::new(syntax, &self.theme);
            let mut new_side = HighlightLines::new(syntax, &self.theme);
            for line in &mut hunk.lines {
                let text = format!("{}\n", line.text);
                let ranges = if plain {
                    Vec::new()
                } else {
                    let old = matches!(line.kind, LineKind::Context | LineKind::Del)
                        .then(|| old_side.highlight_line(&text, &self.syntaxes).ok())
                        .flatten();
                    let new = matches!(line.kind, LineKind::Context | LineKind::Add)
                        .then(|| new_side.highlight_line(&text, &self.syntaxes).ok())
                        .flatten();
                    new.or(old).unwrap_or_default()
                };
                let emph_bg = match line.kind {
                    LineKind::Add => theme::ADD_EMPH,
                    LineKind::Del => theme::DEL_EMPH,
                    LineKind::Context => Color32::TRANSPARENT,
                };
                line.job = build_job(&line.text, &ranges, line.emph.clone(), emph_bg, &font);
            }
        }
    }
}

fn to_color32(style: &Style) -> Color32 {
    let c = style.foreground;
    Color32::from_rgb(c.r, c.g, c.b)
}

/// Turn syntect spans into a LayoutJob, adding a background over the `emph` byte range.
fn build_job(
    text: &str,
    spans: &[(Style, &str)],
    emph: Option<Range<usize>>,
    emph_bg: Color32,
    font: &FontId,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let emph = emph.unwrap_or(0..0);
    let format = |color: Color32, emphasized: bool| TextFormat {
        font_id: font.clone(),
        color,
        background: if emphasized { emph_bg } else { Color32::TRANSPARENT },
        ..Default::default()
    };

    // Without highlighting, treat the whole line as one span.
    let spans: Vec<(Color32, &str)> = if spans.is_empty() {
        vec![(theme::TEXT, text)]
    } else {
        spans.iter().map(|(s, t)| (to_color32(s), *t)).collect()
    };

    let mut pos = 0;
    for (color, piece) in spans {
        let piece = piece.strip_suffix('\n').unwrap_or(piece);
        let start = pos;
        let end = (pos + piece.len()).min(text.len());
        // Split the span at the emphasis boundaries.
        let mut cuts = vec![start, end];
        for b in [emph.start, emph.end] {
            if b > start && b < end {
                cuts.push(b);
            }
        }
        cuts.sort_unstable();
        for w in cuts.windows(2) {
            if w[0] < w[1] {
                let inside = w[0] >= emph.start && w[1] <= emph.end && emph.start < emph.end;
                job.append(&text[w[0]..w[1]], 0.0, format(color, inside));
            }
        }
        pos = end;
    }
    job
}

/// Our own palette (the one in design/ui-proposal-v1.png) as a syntect theme.
fn code_theme() -> Theme {
    const RULES: &[(&str, u32)] = &[
        ("comment, punctuation.definition.comment", 0x636b80),
        ("string, punctuation.definition.string", 0xc3e88d),
        ("constant.numeric, constant.character", 0xf78c6c),
        ("constant.language, variable.language", 0xc792ea),
        ("keyword, storage, keyword.operator.word", 0xc792ea),
        ("keyword.operator, punctuation.accessor", 0x89ddff),
        ("entity.name.type, entity.name.struct, entity.name.enum, entity.name.class, entity.name.trait, support.type, support.class, entity.other.inherited-class", 0x82aaff),
        ("entity.name.function, support.function, variable.function, meta.function-call.identifier", 0xffcb6b),
        ("entity.name.macro, support.macro, meta.macro", 0x89ddff),
        ("meta.annotation, meta.attribute, punctuation.definition.annotation", 0x8a93a8),
        ("entity.name.tag", 0xf07178),
        ("entity.other.attribute-name, support.type.property-name", 0xffcb6b),
        ("markup.heading, entity.name.section", 0x82aaff),
        ("markup.inserted", 0x4ade80),
        ("markup.deleted", 0xf87171),
    ];
    let color = |hex: u32| Color { r: (hex >> 16) as u8, g: (hex >> 8) as u8, b: hex as u8, a: 0xff };
    Theme {
        name: Some("what-ia-did".into()),
        author: None,
        settings: ThemeSettings { foreground: Some(color(0xd6dae3)), ..Default::default() },
        scopes: RULES
            .iter()
            .map(|(scope, hex)| ThemeItem {
                scope: ScopeSelectors::from_str(scope).expect("valid scope selector"),
                style: StyleModifier { foreground: Some(color(*hex)), background: None, font_style: None },
            })
            .collect(),
    }
}

#[cfg(test)]
mod bench {
    #[test]
    #[ignore]
    fn time_load() {
        use std::time::Instant;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let t = Instant::now();
        let h = super::Highlighter::new();
        eprintln!("highlighter init: {:?}", t.elapsed());
        let t = Instant::now();
        let snap = crate::git::snapshot(root).unwrap();
        eprintln!("snapshot: {:?}", t.elapsed());
        for path in ["src/ui/diff_view.rs", "src/app.rs", "src/git.rs"] {
            let raw = std::process::Command::new("git").args(["-C", root.to_str().unwrap(), "diff", "085876b", "--", path]).output().unwrap();
            let raw = String::from_utf8_lossy(&raw.stdout);
            let t = Instant::now();
            let mut d = crate::diff::parse(&raw);
            let tp = t.elapsed();
            let t = Instant::now();
            h.highlight(&mut d, path);
            eprintln!("{path}: {} lines, parse {:?}, highlight {:?}", d.line_count(), tp, t.elapsed());
        }
        let _ = snap;
    }
}
