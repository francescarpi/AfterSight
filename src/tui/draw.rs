//! Drawing of the terminal version: top bar, file list, diff and status bar, with the colors of
//! the app's theme.

use std::time::Duration;

use eframe::egui::Color32;
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

use super::Tui;
use crate::diff::{self, LineKind, Row};
use crate::git::{FileEntry, Scope};
use crate::theme::{self, pal};

/// The selected diff shows "Loading…" only after this long, to avoid flicker.
const LOADING_AFTER: Duration = Duration::from_millis(150);

/// A theme color for the terminal; translucent ones are blended over the background.
fn c(color: Color32) -> Color {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    if a == 255 {
        return Color::Rgb(r, g, b);
    }
    let [br, bg, bb, _] = pal().bg.to_srgba_unmultiplied();
    let mix = |x: u8, y: u8| ((x as u32 * a as u32 + y as u32 * (255 - a as u32)) / 255) as u8;
    Color::Rgb(mix(r, br), mix(g, bg), mix(b, bb))
}

fn fg(color: Color32) -> Style {
    Style::new().fg(c(color))
}

pub fn frame(tui: &mut Tui, f: &mut Frame) {
    let p = pal();
    let area = f.area();
    f.render_widget(Block::new().style(Style::new().bg(c(p.bg)).fg(c(p.text))), area);
    let [top, body, status] =
        Layout::vertical([Constraint::Length(1), Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    top_bar(tui, f, top);
    let side_w = (body.width / 4).clamp(24, 48).min(body.width / 2);
    let [side, sep, main] =
        Layout::horizontal([Constraint::Length(side_w), Constraint::Length(1), Constraint::Fill(1)]).areas(body);
    let line: Vec<Line> = (0..sep.height).map(|_| Line::styled("│", fg(p.border))).collect();
    f.render_widget(Paragraph::new(line), sep);
    sidebar(tui, f, side);
    diff_pane(tui, f, main);
    status_bar(tui, f, status);
}

fn top_bar(tui: &Tui, f: &mut Frame, area: Rect) {
    let p = pal();
    let app = &tui.app;
    f.render_widget(Block::new().style(Style::new().bg(c(p.panel))), area);
    let mut spans = vec![Span::styled(" ◉ AfterSight ", fg(p.accent).add_modifier(Modifier::BOLD))];
    if let Some(root) = &app.repo {
        let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        spans.push(Span::styled(format!(" {name}"), Style::new().add_modifier(Modifier::BOLD)));
    }
    if let Some(snap) = &app.snapshot {
        spans.push(Span::styled(format!("  ⎇ {}", snap.branch), fg(p.muted)));
    }
    spans.push(Span::raw("   "));
    for (i, (scope, label)) in [(Scope::All, "All"), (Scope::Staged, "Staged"), (Scope::Unstaged, "Unstaged")]
        .into_iter()
        .enumerate()
    {
        let text = format!(" {} {label} {} ", i + 1, app.scope_count(scope));
        let style = if app.scope == scope {
            Style::new().fg(c(p.text)).bg(c(p.seg_on)).add_modifier(Modifier::BOLD)
        } else {
            fg(p.muted)
        };
        spans.push(Span::styled(text, style));
    }
    let (files, totals) = app.scope_totals();
    let right = Line::from(vec![
        Span::styled(format!("{files} files  "), fg(p.muted)),
        Span::styled(format!("+{}", totals.added), fg(p.add)),
        Span::raw(" "),
        Span::styled(format!("−{} ", totals.deleted), fg(p.del)),
    ]);
    left_and_right(f, area, Line::from(spans), right);
}

/// `left` at the start of `area` and `right` at its end, only if there is room for both.
fn left_and_right(f: &mut Frame, area: Rect, left: Line, right: Line) {
    let (lw, rw) = (left.width() as u16, right.width() as u16);
    f.render_widget(Paragraph::new(left), area);
    if lw + 1 + rw <= area.width {
        f.render_widget(Paragraph::new(right).alignment(Alignment::Right), area);
    }
}

/// `path` cut to `width` characters by dropping its start.
fn tail(path: &str, width: usize) -> String {
    let n = path.chars().count();
    if n <= width {
        return path.to_owned();
    }
    if width == 0 {
        return String::new();
    }
    let rest: String = path.chars().skip(n - width + 1).collect();
    format!("…{rest}")
}

fn stats_text(file: &FileEntry, scope: Scope) -> (String, String) {
    match file.stats(scope) {
        Some(s) => (format!("+{}", s.added), format!("−{}", s.deleted)),
        None => (String::new(), "bin".to_owned()),
    }
}

fn file_row(tui: &Tui, file: &FileEntry, width: usize) -> Line<'static> {
    let p = pal();
    let app = &tui.app;
    let (letter_fg, _) = theme::status_colors(file.kind(app.scope));
    let (mark, mark_style) = if app.reviews.is_reviewed(file) {
        ("✓", fg(p.add))
    } else if app.reviews.changed_since_review(file) {
        ("●", fg(p.modified))
    } else {
        (" ", Style::new())
    };
    let (added, deleted) = stats_text(file, app.scope);
    let stats_w = added.chars().count() + deleted.chars().count() + 2;
    let path_w = width.saturating_sub(5 + stats_w);
    let shown = tail(&file.path, path_w);
    let name_len = file.file_name().chars().count().min(shown.chars().count());
    let split = shown.chars().count() - name_len;
    let dir: String = shown.chars().take(split).collect();
    let name: String = shown.chars().skip(split).collect();
    let pad = width.saturating_sub(5 + shown.chars().count() + stats_w);
    let mut line = Line::from(vec![
        Span::raw(" "),
        Span::styled(file.kind(app.scope).letter(), fg(letter_fg).add_modifier(Modifier::BOLD)),
        Span::raw(" "),
        Span::styled(mark, mark_style),
        Span::raw(" "),
        Span::styled(dir, fg(p.muted)),
        Span::styled(name, fg(p.text)),
        Span::raw(" ".repeat(pad + 1)),
        Span::styled(added, fg(p.add)),
        Span::raw(" "),
        Span::styled(deleted, fg(p.del)),
    ]);
    if app.selected.as_deref() == Some(&file.path) {
        line = line.style(Style::new().bg(c(p.selected)));
    }
    line
}

fn sidebar(tui: &mut Tui, f: &mut Frame, area: Rect) {
    let p = pal();
    let width = area.width as usize;
    let [head, list] = Layout::vertical([Constraint::Length(3), Constraint::Fill(1)]).areas(area);

    let (done, total) = tui.app.review_progress();
    let bar_w = width.saturating_sub(2);
    let filled = (bar_w * done).checked_div(total).unwrap_or(0);
    let header = vec![
        Line::from(vec![
            Span::styled(" REVIEW", fg(p.faint).add_modifier(Modifier::BOLD)),
            Span::styled(format!("  {done} of {total} reviewed"), fg(p.muted)),
        ]),
        Line::from(vec![
            Span::raw(" "),
            Span::styled("━".repeat(filled), fg(if done == total && total > 0 { p.add } else { p.accent })),
            Span::styled("━".repeat(bar_w - filled), fg(p.border)),
        ]),
    ];
    f.render_widget(Paragraph::new(header), head);

    let message = |text: &str| Paragraph::new(Line::styled(format!(" {text}"), fg(p.muted)));
    if tui.app.snapshot.is_none() {
        f.render_widget(message("Loading…"), list);
        return;
    }
    let files = tui.app.visible_files();
    if files.is_empty() {
        f.render_widget(message("No changes"), list);
        tui.list_rows.clear();
        tui.list_area = list;
        return;
    }

    // Sections, in the order `n` / `p` follow: still to review, then reviewed.
    let mut rows: Vec<(Line, Option<String>)> = Vec::new();
    let pending = files.iter().filter(|f| !tui.app.reviews.is_reviewed(f)).count();
    for (reviewed, title, count) in [(false, "TO REVIEW", pending), (true, "REVIEWED", files.len() - pending)] {
        if count == 0 {
            continue;
        }
        if !rows.is_empty() {
            rows.push((Line::default(), None));
        }
        rows.push((Line::styled(format!(" {title} · {count}"), fg(p.faint).add_modifier(Modifier::BOLD)), None));
        for file in files.iter().filter(|f| tui.app.reviews.is_reviewed(f) == reviewed) {
            rows.push((file_row(tui, file, width), Some(file.path.clone())));
        }
    }

    // Keep the selected file in sight, with its section title when there is room.
    let height = list.height as usize;
    let selected = rows.iter().position(|(_, path)| path.is_some() && path.as_deref() == tui.app.selected.as_deref());
    if let Some(i) = selected {
        if i < tui.list_offset + 1 {
            tui.list_offset = i.saturating_sub(1);
        } else if i >= tui.list_offset + height {
            tui.list_offset = i + 1 - height;
        }
    }
    tui.list_offset = tui.list_offset.min(rows.len().saturating_sub(height));
    let shown: Vec<(Line, Option<String>)> = rows.into_iter().skip(tui.list_offset).take(height).collect();
    tui.list_rows = shown.iter().map(|(_, path)| path.clone()).collect();
    tui.list_area = list;
    f.render_widget(Paragraph::new(shown.into_iter().map(|(l, _)| l).collect::<Vec<_>>()), list);
}

fn diff_pane(tui: &mut Tui, f: &mut Frame, area: Rect) {
    let p = pal();
    let [head, body] = Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(area);
    tui.diff_area = body;
    let app = &mut tui.app;
    let message = |text: &str| Paragraph::new(Line::styled(text.to_owned(), fg(p.muted))).alignment(Alignment::Center);
    let centered = Rect { y: body.y + body.height / 3, height: 1, ..body };

    let Some(file) = app.selected_file().cloned() else {
        if app.snapshot.as_ref().is_some_and(|s| s.files.is_empty()) {
            f.render_widget(message("Nothing to review: the working tree is clean"), centered);
        }
        return;
    };

    f.render_widget(Block::new().style(Style::new().bg(c(p.panel))), head);
    let (letter_fg, _) = theme::status_colors(file.kind(app.scope));
    let (added, deleted) = stats_text(&file, app.scope);
    let mut title = vec![
        Span::raw(" "),
        Span::styled(file.kind(app.scope).letter(), fg(letter_fg).add_modifier(Modifier::BOLD)),
        Span::raw(" "),
    ];
    if let Some(orig) = &file.orig_path {
        title.push(Span::styled(format!("{orig} → "), fg(p.muted)));
    }
    title.extend([
        Span::styled(file.path.clone(), Style::new().add_modifier(Modifier::BOLD)),
        Span::raw("  "),
        Span::styled(added, fg(p.add)),
        Span::raw(" "),
        Span::styled(deleted, fg(p.del)),
    ]);
    f.render_widget(Paragraph::new(Line::from(title)), head);
    if app.reviews.is_reviewed(&file) {
        let reviewed = Line::styled("✓ Reviewed ", fg(p.add).add_modifier(Modifier::BOLD));
        f.render_widget(Paragraph::new(reviewed).alignment(Alignment::Right), head);
    }

    let Some(loaded) = app.loaded.clone() else {
        if app.selected_at.elapsed() >= LOADING_AFTER {
            f.render_widget(message("Loading…"), centered);
        }
        return;
    };
    let d = &loaded.diff;
    if d.binary {
        f.render_widget(message("Binary file: no diff to show"), centered);
        return;
    }
    if d.hunks.is_empty() {
        f.render_widget(message("No changes to the content"), centered);
        return;
    }

    let layout = app.layout.clone();
    let height = body.height as usize;
    let max = layout.rows.len().saturating_sub(height) as f32;
    let offset = app.pending_scroll.take().unwrap_or(app.scroll.offset).clamp(0.0, max);

    let max_no = d.hunks.iter().flat_map(|h| &h.lines).flat_map(|l| [l.old_no, l.new_no]).flatten().max().unwrap_or(0);
    let digits = (max_no.max(d.source.len() as u32)).to_string().len().max(3);
    let code_w = (body.width as usize).saturating_sub(2 * digits + 4);
    let max_x = (d.max_chars + 1).saturating_sub(code_w) as f32;
    let offset_x = app.pending_hscroll.take().unwrap_or(app.scroll.offset_x).clamp(0.0, max_x);
    app.scroll.offset = offset;
    app.scroll.viewport_h = height as f32;
    app.scroll.content_h = layout.rows.len() as f32;
    app.scroll.offset_x = offset_x;
    app.scroll.max_x = max_x;

    let rows = Rows { diff: d, hidden: &layout.hidden, digits, skip: offset_x as usize };
    let lines: Vec<Line> = layout.rows.iter().skip(offset as usize).take(height).map(|r| rows.line(*r)).collect();
    f.render_widget(Paragraph::new(lines), body);
}

/// Turns diff rows into terminal lines.
struct Rows<'a> {
    diff: &'a diff::FileDiff,
    hidden: &'a [u32],
    /// Width of each line number column.
    digits: usize,
    /// Characters of code scrolled out on the left.
    skip: usize,
}

impl Rows<'_> {
    fn line(&self, row: Row) -> Line<'static> {
        let p = pal();
        let gutter = " ".repeat(2 * self.digits + 4);
        match row {
            Row::Gap => Line::default(),
            Row::Hunk(h) => {
                let hunk = &self.diff.hunks[h];
                let hidden = self.hidden.get(h).copied().unwrap_or(0);
                let fold = if hidden > 0 { format!("  ⋯ {hidden} lines") } else { String::new() };
                Line::from(vec![
                    Span::raw(gutter),
                    Span::raw(format!("@@ -{} +{} @@ {}", hunk.old_start, hunk.new_start, hunk.context)),
                    Span::styled(fold, fg(p.faint)),
                ])
                .style(Style::new().fg(c(p.hunk_text)).bg(c(p.hunk_bg)))
            }
            Row::Fold(g) => {
                let hidden = self.hidden.get(g).copied().unwrap_or(0);
                Line::from(vec![Span::raw(gutter), Span::raw(format!("⋯ {hidden} more lines"))])
                    .style(Style::new().fg(c(p.faint)).bg(c(p.hunk_bg)))
            }
            Row::Line(h, l) => {
                let line = self.diff.line((h, l));
                self.code(line, line.old_no, line.new_no)
            }
            Row::Source { old, new } => match self.diff.source.get(new as usize - 1) {
                Some(line) => self.code(line, Some(old), Some(new)),
                None => Line::default(),
            },
            // The terminal only has the unified view for now.
            Row::Pair(old, new) => match new.or(old) {
                Some(at) => {
                    let line = self.diff.line(at);
                    self.code(line, line.old_no, line.new_no)
                }
                None => Line::default(),
            },
        }
    }

    fn code(&self, line: &diff::Line, old_no: Option<u32>, new_no: Option<u32>) -> Line<'static> {
        let p = pal();
        let (bg, gutter_bg, num, sign, sign_color) = match line.kind {
            LineKind::Context => (p.bg, p.bg, p.faint, ' ', p.faint),
            LineKind::Add => (p.add_bg, p.add_gutter, p.add_num, '+', p.add),
            LineKind::Del => (p.del_bg, p.del_gutter, p.del_num, '-', p.del),
        };
        let no = |n: Option<u32>| n.map(|n| n.to_string()).unwrap_or_default();
        let d = self.digits;
        let mut spans = vec![
            Span::styled(format!("{:>d$} {:>d$} ", no(old_no), no(new_no)), Style::new().fg(c(num)).bg(c(gutter_bg))),
            Span::styled(format!(" {sign} "), Style::new().fg(c(sign_color))),
        ];

        // The highlighted text, or the plain one if it has not been highlighted.
        let job = &line.job;
        let pieces: Vec<(&str, Color32, Color32)> = if job.sections.is_empty() {
            vec![(line.text.as_str(), p.text, Color32::TRANSPARENT)]
        } else {
            job.sections
                .iter()
                .map(|s| (&job.text[s.byte_range.start.0..s.byte_range.end.0], s.format.color, s.format.background))
                .collect()
        };
        let mut skip = self.skip;
        for (text, color, background) in pieces {
            let n = text.chars().count();
            if skip >= n {
                skip -= n;
                continue;
            }
            let shown: String = text.chars().skip(skip).collect();
            skip = 0;
            let mut style = fg(color);
            if background != Color32::TRANSPARENT {
                style = style.bg(c(background));
            }
            spans.push(Span::styled(shown, style));
        }
        Line::from(spans).style(Style::new().bg(c(bg)))
    }
}

fn status_bar(tui: &Tui, f: &mut Frame, area: Rect) {
    let p = pal();
    let app = &tui.app;
    f.render_widget(Block::new().style(Style::new().bg(c(p.panel))), area);
    let left = match &app.error {
        Some(e) => Line::styled(format!(" {e}"), fg(p.del)),
        None => {
            let key = |k: &str, what: &str| {
                [Span::styled(format!(" {k}"), fg(p.text)), Span::styled(format!(" {what} "), fg(p.muted))]
            };
            Line::from(
                [
                    key("n/p", "file"),
                    key("j/k", "scroll"),
                    key("h/l", "sideways"),
                    key("1-3", "scope"),
                    key("r", "reviewed"),
                    key("q", "quit"),
                ]
                .concat(),
            )
        }
    };
    let mut right = Vec::new();
    if let Some(loaded) = &app.loaded {
        right.push(Span::styled(format!("{}  ", loaded.language), fg(p.muted)));
    }
    let secs = app.last_refresh.elapsed().as_secs();
    right.push(Span::styled(format!("updated {secs} s ago "), fg(p.faint)));
    left_and_right(f, area, left, Line::from(right));
}
