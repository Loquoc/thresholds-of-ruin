//! A single local text field and an always-available tablet keyboard.
//! Hardware keys can edit the same draft, without changing the input mode.
use super::*;

const FONT: i32 = 24;
const LINE: i32 = 33;

impl Frame {
    pub(super) fn editor(&mut self, g: &Game, c: &mut Canvas) {
        let Some(e) = g.editor.as_ref() else { return };
        c.fill(Rect::new(0, 0, c.w, c.h), INK);
        let (w, h) = ((c.w - 32).min(1000), (c.h - 32).min(704));
        let r = Rect::new((c.w - w) / 2, (c.h - h) / 2, w, h);
        c.panel(r, 0xb39157, 0x101b2b);
        let x = r.x + 24;
        let width = w - 48;
        let top = r.y + 49;
        let (title, scope, save) = match &e.place {
            Some(p) => (
                format!("Rename {}", p.name),
                "Observers can see this name.",
                "Save name",
            ),
            None => (
                "Private note".to_owned(),
                "Only your account can read this note.",
                "Save note",
            ),
        };
        c.tile(&icons::icon(Icon::Journal), Rect::new(x, top - 28, 56, 56));
        c.line(x + 70, top - 14, &title, 30, LIGHT, width - 430);
        c.line(x + 70, top + 17, scope, 18, SEA, width - 430);
        self.button(
            c,
            Rect::new(x + width - 332, top - 29, 144, 58),
            Icon::Close,
            "Cancel",
            Action::Back,
            false,
        );
        let rect = Rect::new(x + width - 176, top - 29, 176, 58);
        if !e.text.trim().is_empty() && g.ready {
            self.button(c, rect, Icon::Save, save, Action::Editing(Edit::Save), true);
        } else {
            c.panel(rect, EDGE, INK);
            c.centered(rect.center().0, top, save, 21, MUTED, rect.w - 28);
        }
        let pitch = (h / 8).clamp(60, 79);
        let keyboard = r.y + h - 18 - pitch * 4;
        self.paper(c, e, Rect::new(x, r.y + 98, width, keyboard - r.y - 123));
        let rows = if e.symbols && e.shift {
            ["1234567890", r"[]{}<>\|^", r"~_+=*.!?,%"]
        } else if e.symbols {
            ["1234567890", r#"!@#$%&*()"#, r#"-+/:;'".,?"#]
        } else {
            ["qwertyuiop", "asdfghjkl", "zxcvbnm,.?"]
        };
        let key_width = width / 10;
        for (i, row) in rows.iter().enumerate() {
            let left = x + (width - key_width * row.len() as i32) / 2;
            for (k, ch) in row.chars().enumerate() {
                let label = if e.shift { ch.to_ascii_uppercase() } else { ch }.to_string();
                let key = Rect::new(
                    left + k as i32 * key_width + 3,
                    keyboard + i as i32 * pitch,
                    key_width - 6,
                    pitch - 7,
                );
                self.plate(
                    c,
                    key,
                    &label,
                    Action::Editing(Edit::Insert(label.clone())),
                    false,
                );
                let (cx, cy) = key.center();
                c.centered(cx, cy, &label, 28, LIGHT, key.w - 10);
            }
        }
        let mut offset = 0;
        for (weight, label, action) in [
            (3, if e.symbols { "ABC" } else { "123" }, Edit::Symbols),
            (3, "Shift", Edit::Shift),
            (2, "Start", Edit::At(0)),
            (2, "Left", Edit::Left),
            (4, "Space", Edit::Insert(" ".into())),
            (2, "Right", Edit::Right),
            (2, "End", Edit::At(e.text.len())),
            (4, "Backspace", Edit::Backspace),
        ] {
            let left = x + width * offset / 22;
            offset += weight;
            let key = Rect::new(
                left + 3,
                keyboard + 3 * pitch,
                x + width * offset / 22 - left - 6,
                pitch - 7,
            );
            let bright = action == Edit::Shift && e.shift;
            self.plate(c, key, label, Action::Editing(action), bright);
            let (cx, cy) = key.center();
            c.centered(
                cx,
                cy,
                label,
                21,
                if bright { GOLD } else { SEA },
                key.w - 14,
            );
        }
    }

    fn paper(&mut self, c: &mut Canvas, e: &Editor, r: Rect) {
        c.panel(r, 0x526c72, 0x090f1d);
        let left = r.x + 17;
        let mut starts = vec![0];
        let mut width = 0;
        for (pos, ch) in e.text.char_indices() {
            let n = c.measure(ch.encode_utf8(&mut [0; 4]), FONT);
            if width + n > r.w - 44 {
                starts.push(pos);
                width = 0;
            }
            width += n;
        }
        let active = starts.partition_point(|&start| start <= e.cursor) - 1;
        let capacity = ((r.h - 16) / LINE).max(1) as usize;
        let first = active
            .saturating_sub(capacity / 2)
            .min(starts.len().saturating_sub(capacity));
        let last = (first + capacity).min(starts.len());
        for i in first..last {
            let y = r.y + 10 + LINE / 2 + (i - first) as i32 * LINE;
            let start = starts[i];
            let end = starts.get(i + 1).copied().unwrap_or(e.text.len());
            let line = &e.text[start..end];
            c.rule(left, y + 16, r.w - 34, 0x1a3040);
            if e.text.is_empty() {
                let prompt = if e.place.is_some() {
                    "New place name"
                } else {
                    "What would you like to remember?"
                };
                c.text(left + 4, y, prompt, FONT, MUTED);
            } else {
                c.text(left, y, line, FONT, LIGHT);
            }
            if active == i {
                let x = left + c.measure(&e.text[start..e.cursor], FONT);
                c.fill(Rect::new(x, y - 13, 2, 27), GOLD);
            }
            // Tapping either half of a glyph chooses the nearest insertion
            // position. Keep offsets out of button labels and the native probe.
            let mut x = left;
            let mut edge = r.x + 4;
            for (offset, ch) in line.char_indices() {
                let n = c.measure(ch.encode_utf8(&mut [0; 4]), FONT);
                let boundary = x + n / 2;
                self.carets.push((
                    Rect::new(edge, y - LINE / 2, boundary - edge, LINE),
                    start + offset,
                ));
                x += n;
                edge = boundary;
            }
            self.carets.push((
                Rect::new(edge, y - LINE / 2, r.x + r.w - 4 - edge, LINE),
                end,
            ));
        }
        if starts.len() > capacity {
            let y = r.y + first as i32 * r.h / starts.len() as i32;
            let height = (capacity as i32 * r.h / starts.len() as i32).max(5);
            c.fill(Rect::new(r.x + r.w - 8, y, 4, height), SEA);
        }
        // A quiet ink meter reflects available space, including multibyte text.
        c.rule(r.x, r.y + r.h + 8, r.w, EDGE);
        let used = r.w * e.text.len() as i32 / e.limit() as i32;
        c.fill(
            Rect::new(r.x, r.y + r.h + 8, used, 3),
            if used == r.w { GOLD } else { SEA },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::view;

    #[test]
    fn the_full_keyboard_fits_compact_wide_and_portrait_layouts() {
        let mut g = Game {
            ready: true,
            touch: true,
            ..Game::default()
        };
        g.receive(Box::new(view()), 0);
        g.open(Page::Journal);
        g.act(Action::WriteNote, 0);
        g.act(Action::Editing(Edit::Insert("héllo".repeat(400))), 0);
        let mut f = Frame::default();
        for (w, h) in [(960, 580), (1500, 760), (960, 1400)] {
            let mut c = Canvas::new(w, h);
            for _ in 0..2 {
                f.draw(&mut g, &mut c, &Picture::title(), 1);
                assert!(f.buttons.iter().any(|b| b.label == "Save note"));
                for b in &f.buttons {
                    let rect = b.rect;
                    assert!(rect.w >= 48 && rect.h >= 48);
                    assert!(
                        rect.x >= 0 && rect.y >= 0 && rect.x + rect.w <= w && rect.y + rect.h <= h
                    );
                    let (x, y) = rect.center();
                    assert_eq!(f.hit(&g, x, y, false), Some(b.action.clone()));
                }
                assert!(f.carets.first().is_some_and(|(_, pos)| *pos > 0));
                assert!(f.carets.iter().all(|(_, pos)| g
                    .editor
                    .as_ref()
                    .unwrap()
                    .text
                    .is_char_boundary(*pos)));
                assert!(f.buttons.iter().all(|b| !b.label.contains("héllo")));
                g.act(Action::Editing(Edit::Symbols), 1);
            }
        }
    }
}
