//! Row navigation shared by the inventory and ordinary item pickers.
use crate::Key;
use std::ops::Range;

pub(crate) const INVENTORY_ROWS: usize = 25;
pub(crate) const PICKER_ROWS: usize = 11;
pub(crate) const DETAIL_ROWS: usize = 25;
pub(crate) const DETAIL_WIDTH: usize = 64;

#[derive(Clone, Copy)]
pub(crate) struct Page {
    count: usize,
    size: usize,
    pub cursor: usize,
}

impl Page {
    pub fn new(count: usize, cursor: usize, size: usize) -> Self {
        Self {
            count,
            size,
            cursor: cursor.min(count.saturating_sub(1)),
        }
    }

    pub fn rows(self) -> Range<usize> {
        let start = self.cursor / self.size * self.size;
        start..(start + self.size).min(self.count)
    }

    pub fn label(self) -> String {
        format!(
            "Page {}/{}",
            self.cursor / self.size + 1,
            self.count.div_ceil(self.size).max(1)
        )
    }

    /// Preserve the highlighted row within the next page where possible.
    /// Never jump to the last row again when already on the last page.
    pub fn navigate(self, key: Key) -> Option<usize> {
        let start = self.rows().start;
        let cursor = match key {
            Key::Up => self.cursor.saturating_sub(1),
            Key::Down => self.cursor + 1,
            Key::Ascend if start == 0 => self.cursor,
            Key::Ascend => self.cursor - self.size,
            Key::Descend if self.rows().end == self.count => self.cursor,
            Key::Descend => self.cursor + self.size,
            _ => return None,
        };
        Some(cursor.min(self.count.saturating_sub(1)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_can_be_reached_and_short_pages_clamp_without_wrapping() {
        let first = Page::new(29, 9, 11);
        assert_eq!(first.rows(), 0..11);
        assert_eq!(first.navigate(Key::Descend), Some(20));
        let middle = Page::new(29, 20, 11);
        assert_eq!(middle.rows(), 11..22);
        assert_eq!(middle.navigate(Key::Descend), Some(28));
        let last = Page::new(29, 28, 11);
        assert_eq!(last.rows(), 22..29);
        assert_eq!(last.navigate(Key::Descend), Some(28));
        assert_eq!(last.navigate(Key::Ascend), Some(17));
        assert_eq!(Page::new(29, 10, 11).navigate(Key::Down), Some(11));
        assert_eq!(Page::new(0, 99, 11).rows(), 0..0);
        assert_eq!(Page::new(0, 99, 11).navigate(Key::Down), Some(0));
        assert_eq!(Page::new(0, 99, 11).label(), "Page 1/1");
    }
}
