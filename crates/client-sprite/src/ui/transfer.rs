//! Amount entry and persistent controls for a multi-page pickup.
use super::*;

impl Frame {
    pub(super) fn gather_footer(&mut self, g: &Game, c: &mut Canvas, r: Rect) {
        let count = g.pickup.rows.len();
        let left = Rect::new(r.x, r.y, 220, r.h);
        let right = Rect::new(r.x + 234, r.y, r.w - 234, r.h);
        if count == 0 {
            let limit = tor_protocol::MAX_TRANSFER_ITEMS;
            let too_many = g
                .view
                .as_ref()
                .is_some_and(|v| v.items.iter().filter(|i| i.reachable).nth(limit).is_some());
            if too_many {
                c.centered(
                    left.center().0,
                    left.center().1,
                    &format!("Up to {limit} stacks"),
                    20,
                    GOLD,
                    left.w,
                );
            } else {
                self.button(
                    c,
                    left,
                    Icon::Plus,
                    "Select all",
                    Action::Transfer(AmountEdit::All),
                    false,
                );
            }
            c.centered(
                right.center().0,
                right.center().1,
                "Choose one or more items",
                21,
                MUTED,
                right.w,
            );
        } else {
            self.button(
                c,
                left,
                Icon::Minus,
                "Clear",
                Action::Transfer(AmountEdit::Clear),
                false,
            );
            let suffix = if count == 1 { "stack" } else { "stacks" };
            self.button(
                c,
                right,
                Icon::Take,
                &format!("Pick up {count} {suffix}"),
                Action::Transfer(AmountEdit::Apply),
                true,
            );
        }
    }

    pub(super) fn amount(&mut self, g: &Game, c: &mut Canvas) {
        let Some(a) = &g.pickup.amount else { return };
        let Some(v) = g.view.as_deref() else { return };
        let item = if matches!(a.from, Page::Item(_)) {
            v.inventory
                .iter()
                .find(|i| i.id == a.item)
                .map(|i| (&i.name, i.model, i.surface))
        } else {
            v.items
                .iter()
                .find(|i| i.id == a.item && i.reachable)
                .map(|i| (&i.name, i.model, i.surface))
        };
        let Some((name, model, surface)) = item else {
            return;
        };
        let w = 544;
        let h = (c.h - 32).min(612);
        let r = Rect::new((c.w - w) / 2, (c.h - h) / 2, w, h);
        let x = r.center().0;
        c.panel(r, 0xbb9259, 0x111e2e);
        c.tile(
            &icons::finished(model, surface),
            Rect::new(r.x + 22, r.y + 15, 66, 66),
        );
        c.line(r.x + 103, r.y + 35, &capital(name), 28, LIGHT, w - 200);
        c.line(
            r.x + 103,
            r.y + 67,
            &format!("{} available", a.max),
            20,
            MUTED,
            w - 200,
        );
        self.button(
            c,
            Rect::new(r.x + w - 76, r.y + 19, 54, 54),
            Icon::Close,
            "Cancel",
            Action::Back,
            false,
        );
        c.rule(r.x + 24, r.y + 96, w - 48, EDGE);
        let y = r.y + 110;
        self.button(
            c,
            Rect::new(r.x + 23, y, 65, 58),
            Icon::Minus,
            "Less",
            Action::Transfer(AmountEdit::Less),
            false,
        );
        self.button(
            c,
            Rect::new(r.x + w - 88, y, 65, 58),
            Icon::Plus,
            "More",
            Action::Transfer(AmountEdit::More),
            false,
        );
        let valid = a.value().is_some();
        let color = if valid { GOLD } else { ROSE };
        c.panel(Rect::new(r.x + 98, y, w - 196, 58), color, INK);
        let digits = if a.text.is_empty() { "—" } else { &a.text };
        c.centered(
            x,
            y + 29,
            digits,
            if digits.len() > 15 { 22 } else { 30 },
            color,
            w - 212,
        );
        let stride = (w - 40) / 3;
        let step = (h - 260) / 4;
        for key in 0..12 {
            let rect = Rect::new(
                r.x + 23 + key % 3 * stride,
                r.y + 181 + key / 3 * step,
                stride - 6,
                step - 6,
            );
            match key {
                9 => self.button(
                    c,
                    rect,
                    Icon::Back,
                    "Erase",
                    Action::Transfer(AmountEdit::Erase),
                    false,
                ),
                11 => self.button(
                    c,
                    rect,
                    Icon::Plus,
                    "All",
                    Action::Transfer(AmountEdit::All),
                    false,
                ),
                _ => {
                    let n = ((key + 1) % 11) as u8;
                    let label = n.to_string();
                    self.plate(
                        c,
                        rect,
                        &label,
                        Action::Transfer(AmountEdit::Digit(n)),
                        false,
                    );
                    c.centered(
                        rect.center().0,
                        rect.center().1,
                        &label,
                        26,
                        LIGHT,
                        rect.w - 10,
                    );
                }
            }
        }
        let left = Rect::new(r.x + 23, r.y + h - 70, 170, 55);
        if a.from == Page::Gather && g.pickup.selected(a.item).is_some() {
            self.button(
                c,
                left,
                Icon::Minus,
                "Remove",
                Action::Transfer(AmountEdit::Clear),
                false,
            )
        } else {
            self.button(c, left, Icon::Back, "Back", Action::Back, false)
        }
        let right = Rect::new(r.x + 205, left.y, w - 228, 55);
        if valid {
            let (ic, verb) = match a.from {
                Page::Gather => (Icon::Plus, "Select"),
                Page::Item(_) => (Icon::Drop, "Drop"),
                _ => (Icon::Take, "Pick up"),
            };
            let label = format!("{verb} {}", a.text);
            let label = if c.measure(&label, 21) <= right.w - 62 {
                &label
            } else {
                verb
            };
            self.button(
                c,
                right,
                ic,
                label,
                Action::Transfer(AmountEdit::Apply),
                true,
            );
        } else {
            c.centered(
                right.center().0,
                right.center().1,
                &format!("Enter 1 to {}", a.max),
                18,
                ROSE,
                right.w,
            );
        }
    }
}
