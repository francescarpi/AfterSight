//! Parse unified diffs and lay them out as rows for the unified and split views.

use std::ops::Range;

use eframe::egui::text::LayoutJob;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Context,
    Add,
    Del,
}

#[derive(Debug, Clone)]
pub struct Line {
    pub kind: LineKind,
    pub old_no: Option<u32>,
    pub new_no: Option<u32>,
    pub text: String,
    /// Byte range of the part that changed relative to its paired line.
    pub emph: Option<Range<usize>>,
    /// Syntax-highlighted text, filled by the highlighter.
    pub job: LayoutJob,
}

#[derive(Debug, Clone)]
pub struct Hunk {
    pub old_start: u32,
    pub new_start: u32,
    /// Text after the second `@@` (usually the enclosing function).
    pub context: String,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Gap,
    Hunk(usize),
    /// Unified view: (hunk, line).
    Line(usize, usize),
    /// Split view: old side and new side, each (hunk, line).
    Pair(Option<(usize, usize)>, Option<(usize, usize)>),
}

#[derive(Debug, Clone, Default)]
pub struct FileDiff {
    pub hunks: Vec<Hunk>,
    pub binary: bool,
    /// Longest line, in chars (for horizontal scrolling).
    pub max_chars: usize,
    pub unified: Vec<Row>,
    pub split: Vec<Row>,
}

impl FileDiff {
    pub fn rows(&self, split: bool) -> &[Row] {
        if split { &self.split } else { &self.unified }
    }

    pub fn line(&self, (h, l): (usize, usize)) -> &Line {
        &self.hunks[h].lines[l]
    }

    pub fn line_count(&self) -> usize {
        self.hunks.iter().map(|h| h.lines.len()).sum()
    }
}

pub fn parse(text: &str) -> FileDiff {
    let mut diff = FileDiff::default();
    let mut old_no = 0;
    let mut new_no = 0;

    for raw in text.lines() {
        if let Some(rest) = raw.strip_prefix("@@") {
            let (old_start, new_start, context) = parse_hunk_header(rest);
            old_no = old_start;
            new_no = new_start;
            diff.hunks.push(Hunk { old_start, new_start, context, lines: Vec::new() });
            continue;
        }
        let Some(hunk) = diff.hunks.last_mut() else {
            if raw.starts_with("Binary files") || raw.starts_with("GIT binary patch") {
                diff.binary = true;
            }
            continue;
        };
        let (kind, body) = match raw.as_bytes().first() {
            Some(b'+') => (LineKind::Add, &raw[1..]),
            Some(b'-') => (LineKind::Del, &raw[1..]),
            Some(b' ') => (LineKind::Context, &raw[1..]),
            None => (LineKind::Context, ""),
            // "\ No newline at end of file" and anything else.
            _ => continue,
        };
        let (o, n) = match kind {
            LineKind::Context => (Some(old_no), Some(new_no)),
            LineKind::Add => (None, Some(new_no)),
            LineKind::Del => (Some(old_no), None),
        };
        if o.is_some() {
            old_no += 1;
        }
        if n.is_some() {
            new_no += 1;
        }
        let text = body.replace('\t', "    ");
        diff.max_chars = diff.max_chars.max(text.chars().count());
        hunk.lines.push(Line { kind, old_no: o, new_no: n, text, emph: None, job: LayoutJob::default() });
    }

    for hunk in &mut diff.hunks {
        mark_changed_words(&mut hunk.lines);
    }
    build_rows(&mut diff);
    diff
}

/// `rest` is what follows the leading "@@": " -a,b +c,d @@ context".
fn parse_hunk_header(rest: &str) -> (u32, u32, String) {
    let (ranges, context) = rest.split_once("@@").unwrap_or((rest, ""));
    let mut old_start = 0;
    let mut new_start = 0;
    for part in ranges.split_whitespace() {
        let num = |s: &str| s.split(',').next().and_then(|n| n.parse().ok()).unwrap_or(0);
        if let Some(r) = part.strip_prefix('-') {
            old_start = num(r);
        } else if let Some(r) = part.strip_prefix('+') {
            new_start = num(r);
        }
    }
    (old_start, new_start, context.trim().to_string())
}

/// Runs of consecutive deletions followed by additions, as index ranges.
fn change_blocks(lines: &[Line]) -> Vec<(Range<usize>, Range<usize>)> {
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].kind != LineKind::Del {
            i += 1;
            continue;
        }
        let del_start = i;
        while i < lines.len() && lines[i].kind == LineKind::Del {
            i += 1;
        }
        let add_start = i;
        while i < lines.len() && lines[i].kind == LineKind::Add {
            i += 1;
        }
        blocks.push((del_start..add_start, add_start..i));
    }
    blocks
}

/// For each deleted line paired with an added one, highlight the part in the middle
/// that differs (after stripping the common prefix and suffix).
fn mark_changed_words(lines: &mut [Line]) {
    for (dels, adds) in change_blocks(lines) {
        for (d, a) in dels.zip(adds) {
            if let Some((rd, ra)) = changed_ranges(&lines[d].text, &lines[a].text) {
                lines[d].emph = Some(rd);
                lines[a].emph = Some(ra);
            }
        }
    }
}

fn changed_ranges(old: &str, new: &str) -> Option<(Range<usize>, Range<usize>)> {
    let o: Vec<(usize, char)> = old.char_indices().collect();
    let n: Vec<(usize, char)> = new.char_indices().collect();
    let prefix = o.iter().zip(&n).take_while(|(a, b)| a.1 == b.1).count();
    let max_suffix = o.len().min(n.len()) - prefix;
    let suffix = o
        .iter()
        .rev()
        .zip(n.iter().rev())
        .take(max_suffix)
        .take_while(|(a, b)| a.1 == b.1)
        .count();

    // Only worth it if the lines share real content, not just indentation.
    let indent = o.iter().take_while(|(_, c)| c.is_whitespace()).count().min(prefix);
    if prefix + suffix - indent < 3 {
        return None;
    }
    let byte = |v: &[(usize, char)], s: &str, i: usize| v.get(i).map_or(s.len(), |(b, _)| *b);
    let ro = byte(&o, old, prefix)..byte(&o, old, o.len() - suffix);
    let rn = byte(&n, new, prefix)..byte(&n, new, n.len() - suffix);
    Some((ro, rn))
}

fn build_rows(diff: &mut FileDiff) {
    let mut unified = vec![Row::Gap];
    let mut split = vec![Row::Gap];
    for (h, hunk) in diff.hunks.iter().enumerate() {
        if h > 0 {
            unified.push(Row::Gap);
            split.push(Row::Gap);
        }
        unified.push(Row::Hunk(h));
        split.push(Row::Hunk(h));
        unified.extend((0..hunk.lines.len()).map(|l| Row::Line(h, l)));

        let mut i = 0;
        let lines = &hunk.lines;
        while i < lines.len() {
            if lines[i].kind == LineKind::Context {
                split.push(Row::Pair(Some((h, i)), Some((h, i))));
                i += 1;
                continue;
            }
            let del_start = i;
            while i < lines.len() && lines[i].kind == LineKind::Del {
                i += 1;
            }
            let add_start = i;
            while i < lines.len() && lines[i].kind == LineKind::Add {
                i += 1;
            }
            let (dels, adds) = (add_start - del_start, i - add_start);
            for k in 0..dels.max(adds) {
                split.push(Row::Pair(
                    (k < dels).then_some((h, del_start + k)),
                    (k < adds).then_some((h, add_start + k)),
                ));
            }
        }
    }
    unified.push(Row::Gap);
    split.push(Row::Gap);
    diff.unified = unified;
    diff.split = split;
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "diff --git a/f.rs b/f.rs
--- a/f.rs
+++ b/f.rs
@@ -10,4 +10,5 @@ struct App {
     repo: Option<PathBuf>,
-    diff: String,
+    diff: Vec<DiffLine>,
+    filter: String,
     error: Option<String>,
\\ No newline at end of file
";

    #[test]
    fn parses_hunks_and_numbers() {
        let d = parse(SAMPLE);
        assert_eq!(d.hunks.len(), 1);
        let h = &d.hunks[0];
        assert_eq!((h.old_start, h.new_start), (10, 10));
        assert_eq!(h.context, "struct App {");
        assert_eq!(h.lines.len(), 5);
        assert_eq!((h.lines[1].old_no, h.lines[1].new_no), (Some(11), None));
        assert_eq!((h.lines[2].old_no, h.lines[2].new_no), (None, Some(11)));
        assert_eq!((h.lines[4].old_no, h.lines[4].new_no), (Some(12), Some(13)));
    }

    #[test]
    fn marks_changed_words() {
        let d = parse(SAMPLE);
        let l = &d.hunks[0].lines;
        assert_eq!(&l[1].text[l[1].emph.clone().unwrap()], "String");
        assert_eq!(&l[2].text[l[2].emph.clone().unwrap()], "Vec<DiffLine>");
        assert!(l[3].emph.is_none());
    }

    #[test]
    fn split_rows_pair_changes() {
        let d = parse(SAMPLE);
        // Gap, Hunk, ctx, (del|add), (-|add), ctx, Gap
        assert_eq!(d.split.len(), 7);
        assert_eq!(d.split[3], Row::Pair(Some((0, 1)), Some((0, 2))));
        assert_eq!(d.split[4], Row::Pair(None, Some((0, 3))));
    }

    #[test]
    fn binary() {
        let d = parse("diff --git a/x b/x\nBinary files a/x and b/x differ\n");
        assert!(d.binary);
        assert!(d.hunks.is_empty());
    }
}
