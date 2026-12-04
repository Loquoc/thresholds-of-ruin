//! Bounded plain-text editing and the visual rows of the ASCII annotation panel.
use std::ops::Range;

pub const EDITOR_COLUMNS: usize = 64;
pub const EDITOR_ROWS: usize = 11;

pub struct NoteEditor {
    text: String,
    caret: usize,
    lines: Vec<Range<usize>>,
    preferred_column: Option<usize>,
    first_row: usize,
}

impl Default for NoteEditor {
    fn default() -> Self {
        Self {
            text: String::new(),
            caret: 0,
            lines: std::iter::once(0..0).collect(),
            preferred_column: None,
            first_row: 0,
        }
    }
}

impl NoteEditor {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn caret(&self) -> (usize, usize) {
        let row = self.lines.partition_point(|line| line.start <= self.caret) - 1;
        let column = self.text[self.lines[row].start..self.caret].chars().count();
        (row, column)
    }

    pub fn first_row(&self) -> usize {
        self.first_row
    }

    pub fn visible_lines(&self) -> impl Iterator<Item = &str> {
        self.lines
            .iter()
            .skip(self.first_row)
            .take(EDITOR_ROWS)
            .map(|range| &self.text[range.clone()])
    }

    pub fn insert(&mut self, input: &str, limit: usize) {
        let mut insert = String::new();
        let remaining = limit.saturating_sub(self.text.len());
        for ch in input.chars().filter(|ch| !ch.is_control() || *ch == '\n') {
            if insert.len() + ch.len_utf8() <= remaining {
                insert.push(ch);
            }
        }
        if !insert.is_empty() {
            self.text.insert_str(self.caret, &insert);
            self.caret += insert.len();
            self.reflow();
        }
    }

    pub fn backspace(&mut self) {
        if let Some((previous, _)) = self.text[..self.caret].char_indices().next_back() {
            self.text.drain(previous..self.caret);
            self.caret = previous;
            self.reflow();
        }
    }

    pub fn move_horizontal(&mut self, right: bool) {
        if right {
            if let Some(ch) = self.text[self.caret..].chars().next() {
                self.caret += ch.len_utf8();
            }
        } else if let Some((previous, _)) = self.text[..self.caret].char_indices().next_back() {
            self.caret = previous;
        }
        self.preferred_column = None;
        self.keep_visible();
    }

    pub fn move_vertical(&mut self, down: bool) {
        let (row, column) = self.caret();
        let Some(target) = (if down {
            (row + 1 < self.lines.len()).then_some(row + 1)
        } else {
            row.checked_sub(1)
        }) else {
            return;
        };
        let desired = *self.preferred_column.get_or_insert(column);
        let line = &self.lines[target];
        let ends_at_wrap = self
            .lines
            .get(target + 1)
            .is_some_and(|next| next.start == line.end);
        let text = &self.text[line.clone()];
        // The insertion point after a soft wrap belongs to the next row. To
        // stay on this row, use the last column before that boundary instead.
        self.caret = line.start
            + text.char_indices().nth(desired).map_or_else(
                || {
                    if ends_at_wrap {
                        text.char_indices().next_back().map_or(0, |(i, _)| i)
                    } else {
                        text.len()
                    }
                },
                |(i, _)| i,
            );
        self.keep_visible();
    }

    fn reflow(&mut self) {
        self.lines.clear();
        let mut start = 0;
        let mut columns = 0;
        for (index, ch) in self.text.char_indices() {
            if ch == '\n' {
                self.lines.push(start..index);
                start = index + 1;
                columns = 0;
            } else {
                if columns == EDITOR_COLUMNS {
                    self.lines.push(start..index);
                    start = index;
                    columns = 0;
                }
                columns += 1;
            }
        }
        self.lines.push(start..self.text.len());
        self.preferred_column = None;
        self.keep_visible();
    }

    fn keep_visible(&mut self) {
        let row = self.caret().0;
        let last_top = self.lines.len().saturating_sub(EDITOR_ROWS);
        self.first_row = self
            .first_row
            .clamp(row.saturating_sub(EDITOR_ROWS - 1), row)
            .min(last_top);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_preserves_utf8_and_applies_byte_limit_at_the_caret() {
        let mut editor = NoteEditor::default();
        editor.insert("A界B", 7);
        editor.move_horizontal(false);
        editor.insert("é\u{7}x", 7);
        assert_eq!(editor.text(), "A界éB");
        editor.backspace();
        editor.backspace();
        assert_eq!(editor.text(), "AB");
        editor.move_horizontal(true);
        editor.backspace();
        assert_eq!(editor.text(), "A");
    }

    #[test]
    fn wrapped_navigation_preserves_column_across_short_and_empty_lines() {
        let mut editor = NoteEditor::default();
        editor.insert(&format!("{}\n short\n\nEND", "d".repeat(70)), 4096);
        assert_eq!(
            editor.visible_lines().map(str::len).collect::<Vec<_>>(),
            [64, 6, 6, 0, 3]
        );
        assert_eq!(editor.caret(), (4, 3));
        editor.move_vertical(false);
        assert_eq!(editor.caret(), (3, 0));
        editor.move_vertical(false);
        assert_eq!(editor.caret(), (2, 3));
        editor.move_vertical(false);
        assert_eq!(editor.caret(), (1, 3));
        editor.move_vertical(false);
        assert_eq!(editor.caret(), (0, 3));
        editor.insert("x", 4096);
        assert_eq!(editor.caret(), (0, 4));
        assert!(editor.text().starts_with("dddx"));
        assert!(editor.text().ends_with("\n short\n\nEND"));
    }

    #[test]
    fn full_hard_line_end_is_distinct_from_the_next_soft_row() {
        let mut editor = NoteEditor::default();
        editor.insert(&format!("{}\n{}Z", "a".repeat(64), "b".repeat(64)), 4096);
        assert_eq!(
            editor.visible_lines().map(str::len).collect::<Vec<_>>(),
            [64, 64, 1]
        );
        for _ in 0..66 {
            editor.move_horizontal(false);
        }
        assert_eq!(editor.caret(), (0, 64));
        editor.move_vertical(true);
        assert_eq!(
            editor.caret(),
            (1, 63),
            "a soft wrap point belongs to the next row"
        );
        editor.move_vertical(false);
        assert_eq!(
            editor.caret(),
            (0, 64),
            "the desired column survives the clamp"
        );
        editor.move_horizontal(true);
        assert_eq!(editor.caret(), (1, 0));
        editor.backspace();
        assert!(!editor.text().contains('\n'));
    }

    #[test]
    fn scrolling_stays_with_the_caret_without_dropping_draft_lines() {
        let mut editor = NoteEditor::default();
        editor.insert(&"line\n".repeat(14), 4096);
        assert_eq!(editor.first_row(), 4);
        assert_eq!(editor.caret(), (14, 0));
        assert_eq!(editor.visible_lines().last(), Some(""));
        for _ in 0..14 {
            editor.move_vertical(false);
        }
        assert_eq!(editor.first_row(), 0);
        assert_eq!(editor.caret(), (0, 0));
        editor.insert("head ", 4096);
        assert_eq!(editor.visible_lines().next(), Some("head line"));
        assert_eq!(editor.text().matches('\n').count(), 14);
    }
}
