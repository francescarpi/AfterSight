//! A small multi-line text box for comments: the text, a cursor and word wrapping.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Debug, Default)]
pub struct TextBox {
    chars: Vec<char>,
    /// Position of the cursor, in characters.
    cursor: usize,
    /// Column to go back to when moving up and down through shorter rows.
    goal: Option<usize>,
}

/// One row on screen: characters `start..end`; `last` if its line ends there (no wrap).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Row {
    start: usize,
    end: usize,
    last: bool,
}

impl TextBox {
    pub fn new(text: &str) -> Self {
        let chars: Vec<char> = text.chars().collect();
        TextBox { cursor: chars.len(), chars, goal: None }
    }

    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    pub fn paste(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        for c in text.chars() {
            self.insert(c);
        }
    }

    fn insert(&mut self, c: char) {
        self.chars.insert(self.cursor, c);
        self.cursor += 1;
        self.goal = None;
    }

    /// An editing key; `width` is the width the text is wrapped at (for up and down).
    pub fn key(&mut self, key: KeyEvent, width: usize) {
        let ctrl = key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        let rows = self.rows(width);
        let (row, col) = self.cursor_at(&rows);
        let vertical = matches!(key.code, KeyCode::Up | KeyCode::Down);
        match key.code {
            KeyCode::Char(c) if !ctrl => self.insert(c),
            KeyCode::Enter => self.insert('\n'),
            KeyCode::Tab => self.insert('\t'),
            KeyCode::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                self.chars.remove(self.cursor);
            }
            KeyCode::Delete if self.cursor < self.chars.len() => drop(self.chars.remove(self.cursor)),
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(self.chars.len()),
            KeyCode::Home => self.cursor = rows[row].start,
            KeyCode::End => self.cursor = Self::row_end(rows[row]),
            KeyCode::Up | KeyCode::Down => {
                let goal = *self.goal.get_or_insert(col);
                let target = if key.code == KeyCode::Up { row.checked_sub(1) } else { Some(row + 1) };
                match target.and_then(|r| rows.get(r)) {
                    Some(&r) => self.cursor = (r.start + goal).min(Self::row_end(r)),
                    None if key.code == KeyCode::Up => self.cursor = 0,
                    None => self.cursor = self.chars.len(),
                }
            }
            _ => {}
        }
        if !vertical {
            self.goal = None;
        }
    }

    /// The last place the cursor can be in a row: a wrapped row's end is the next row's start.
    fn row_end(r: Row) -> usize {
        if r.last || r.end == r.start { r.end } else { r.end - 1 }
    }

    /// The rows of the text wrapped at `width`: at the last space that fits, or anywhere in a
    /// word longer than a row.
    fn rows(&self, width: usize) -> Vec<Row> {
        let width = width.max(2);
        let mut rows = Vec::new();
        let mut start = 0;
        for line in self.chars.split(|&c| c == '\n') {
            let end = start + line.len();
            let mut at = start;
            while end - at > width {
                let fits = &self.chars[at..at + width];
                let cut = fits.iter().rposition(|&c| c == ' ').filter(|&i| i > 0).map_or(width, |i| i + 1);
                rows.push(Row { start: at, end: at + cut, last: false });
                at += cut;
            }
            rows.push(Row { start: at, end, last: true });
            start = end + 1;
        }
        rows
    }

    fn cursor_at(&self, rows: &[Row]) -> (usize, usize) {
        let row = rows
            .iter()
            .position(|r| self.cursor >= r.start && (self.cursor < r.end || (self.cursor == r.end && r.last)))
            .unwrap_or(rows.len() - 1);
        (row, self.cursor - rows[row].start)
    }

    /// The text as rows of `width` characters at most, and the cursor's (row, column).
    pub fn layout(&self, width: usize) -> (Vec<String>, (usize, usize)) {
        let rows = self.rows(width);
        let cursor = self.cursor_at(&rows);
        let text = rows.iter().map(|r| self.chars[r.start..r.end].iter().collect::<String>().replace('\t', " ")).collect();
        (text, cursor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(t: &mut TextBox, code: KeyCode) {
        t.key(KeyEvent::new(code, KeyModifiers::NONE), 10);
    }

    #[test]
    fn types_and_deletes() {
        let mut t = TextBox::new("ab");
        press(&mut t, KeyCode::Left);
        press(&mut t, KeyCode::Char('x'));
        press(&mut t, KeyCode::Enter);
        assert_eq!(t.text(), "ax\nb");
        press(&mut t, KeyCode::Backspace);
        press(&mut t, KeyCode::Delete);
        assert_eq!(t.text(), "ax");
        t.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL), 10);
        assert_eq!(t.text(), "ax", "control keys type nothing");
        t.paste("1\r\n2");
        assert_eq!(t.text(), "ax1\n2");
    }

    #[test]
    fn wraps_at_spaces_and_inside_long_words() {
        let t = TextBox::new("hello there world\n\nabcdefghijklmn");
        let (rows, cursor) = t.layout(10);
        assert_eq!(rows, ["hello ", "there ", "world", "", "abcdefghij", "klmn"]);
        assert_eq!(cursor, (5, 4));
    }

    #[test]
    fn moves_up_and_down_keeping_the_column() {
        let mut t = TextBox::new("abcdef\nx\nabcdef");
        press(&mut t, KeyCode::Left);
        press(&mut t, KeyCode::Up);
        assert_eq!(t.layout(10).1, (1, 1), "the short line stops the cursor at its end");
        press(&mut t, KeyCode::Up);
        assert_eq!(t.layout(10).1, (0, 5), "and the column comes back");
        press(&mut t, KeyCode::Up);
        assert_eq!(t.layout(10).1, (0, 0));
        press(&mut t, KeyCode::End);
        assert_eq!(t.layout(10).1, (0, 6));

        // Through a wrapped line: the end of a wrapped row belongs to the next one.
        let mut t = TextBox::new("aaaa bbbb cccc");
        press(&mut t, KeyCode::Up);
        assert_eq!(t.layout(10).1, (0, 4));
        press(&mut t, KeyCode::End);
        assert_eq!(t.layout(10).1, (0, 9), "before the space the row wraps at");
    }
}
