//! The whole selection fits a single tablet screen. Each card and its check
//! mark share one keyboard focus stop and one generous touch target.
use super::*;

impl Frame {
    pub(super) fn filters(&mut self, g: &Game, c: &mut Canvas) {
        let (w, h) = ((c.w - 48).min(960), (c.h - 42).min(584));
        let r = Rect::new((c.w - w) / 2, (c.h - h) / 2, w, h);
        let x = r.x + 24;
        let y = r.y;
        c.panel(r, 0xaf8e56, 0x101b2b);
        if g.filters.waiting {
            c.centered(
                r.center().0,
                r.center().1,
                "Changing auto-pickup…",
                28,
                LIGHT,
                w - 50,
            );
            return;
        }
        c.tile(&icons::icon(Icon::Take), Rect::new(x, y + 12, 48, 48));
        let heading = if g.filters.changed() {
            "Auto-pickup · Unsaved changes"
        } else {
            g.filters.label()
        };
        c.line(x + 60, y + 36, heading, 32, LIGHT, w - 300);
        let selected = &g.filters.draft;
        let count = selected.categories.len() + usize::from(selected.recover_own);
        let summary = match count {
            0 => "Nothing selected".into(),
            n => format!("{n} selected"),
        };
        c.centered(r.x + w - 125, y + 36, &summary, 22, GOLD, 200);
        c.line(
            x,
            y + 76,
            "Collect matching items after you move. Each pickup takes time.",
            23,
            LIGHT,
            w - 48,
        );
        c.line(
            x,
            y + 103,
            "Starts off each session. Choose Clear, then Apply to turn it off.",
            20,
            MUTED,
            w - 48,
        );

        let step = (w - 40) / 4;
        let row = (h - 210) / 4;
        let choices = PICKUP_GROUPS
            .into_iter()
            .map(|(kind, art, label)| {
                (
                    Filter::Category(kind),
                    art,
                    label,
                    selected.categories.contains(&kind),
                )
            })
            .chain([(
                Filter::OwnShots,
                model::ItemModel::Arrow,
                "Recover my shots",
                selected.recover_own,
            )]);
        for (i, (choice, art, label, checked)) in choices.enumerate() {
            let i = i as i32;
            let shots = choice == Filter::OwnShots;
            let width = if shots { step * 2 } else { step };
            let b = Rect::new(x + i % 4 * step, y + 130 + i / 4 * row, width - 8, row - 8);
            let hot = self.plate(c, b, label, Action::Filter(choice), checked);
            let cy = b.center().1;
            c.tile(&icons::item(art), Rect::new(b.x + 10, cy - 19, 38, 38));
            let color = if hot || checked { GOLD } else { LIGHT };
            let size = if c.measure(label, 22) > b.w - 90 {
                19
            } else {
                22
            };
            c.line(
                b.x + 52,
                cy - if shots { 11 } else { 0 },
                label,
                size,
                color,
                b.w - 89,
            );
            if shots {
                c.line(
                    b.x + 52,
                    cy + 13,
                    "Items you fired or threw",
                    19,
                    MUTED,
                    b.w - 89,
                );
            }
            let right = b.x + b.w - 22;
            c.panel(
                Rect::new(right - 10, cy - 10, 21, 21),
                if checked { GOLD } else { EDGE },
                INK,
            );
            if checked {
                for j in -5i32..=5 {
                    c.fill(Rect::new(right + j - 1, cy + 3 - (j + 2).abs(), 3, 3), SEA);
                }
            }
        }
        let button = |i| Rect::new(x + i * step, y + h - 74, step - 8, 54);
        self.button(c, button(0), Icon::Back, "Cancel", Action::Back, false);
        self.button(
            c,
            button(1),
            Icon::Pack,
            "All types",
            Action::Filter(Filter::All),
            false,
        );
        self.button(
            c,
            button(2),
            Icon::Minus,
            "Clear",
            Action::Filter(Filter::Clear),
            false,
        );
        if g.filters.changed() {
            self.button(
                c,
                button(3),
                Icon::Play,
                "Apply",
                Action::Filter(Filter::Apply),
                true,
            );
        } else {
            let b = button(3);
            c.panel(b, EDGE, INK);
            c.centered(b.center().0, b.center().1, "Apply", 21, MUTED, b.w - 24);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_filter_and_the_footer_share_mouse_keyboard_and_tablet_targets() {
        let mut g = Game {
            ready: true,
            ..Game::default()
        };
        g.receive(Box::new(crate::tests::view()), 0);
        g.open(Page::Pause);
        g.act(Action::Open(Page::AutoPickup), 1);
        for (w, h, touch) in [(960, 580, true), (1366, 768, false)] {
            g.touch = touch;
            let mut c = Canvas::new(w, h);
            let mut f = Frame::default();
            f.filters(&g, &mut c);
            assert_eq!(
                f.buttons
                    .iter()
                    .filter(|b| matches!(b.action, Action::Filter(Filter::Category(_))))
                    .count(),
                PICKUP_GROUPS.len()
            );
            assert!(f.buttons.iter().any(|b| b.label == "Recover my shots"));
            assert!(!f.buttons.iter().any(|b| b.label == "Apply"));
            assert!(f.key(&mut g, KeyCode::Tab).is_none());
            let first = f.key(&mut g, KeyCode::Space).unwrap();
            assert_eq!(
                first,
                Action::Filter(Filter::Category(tor_protocol::ItemClass::Coin))
            );
            // The heading distinguishes an unconfirmed edit from the
            // settings on the previous screen. Count the heading only.
            let heading = |c: &Canvas| {
                let x = (w - (w - 48).min(960)) / 2 + 84;
                let y = (h - (h - 42).min(584)) / 2 + 16;
                (y..y + 40)
                    .flat_map(|i| {
                        let start = (i * w + x) as usize;
                        c.pixels[start..start + 465].iter().copied()
                    })
                    .collect::<Vec<_>>()
            };
            let confirmed = heading(&c);
            g.act(first, 2);
            let mut changed = Frame::default();
            changed.filters(&g, &mut c);
            assert!(heading(&c) != confirmed, "Label unapplied changes");
            assert!(changed.buttons.iter().any(|b| b.label == "Apply"));
            for b in &changed.buttons {
                let r = b.rect;
                assert!(r.w >= 48 && r.h >= 48);
                assert!(r.x >= 0 && r.x + r.w <= w && r.y >= 0 && r.y + r.h <= h);
                let (x, y) = r.center();
                assert_eq!(changed.hit(&g, x, y, false), Some(b.action.clone()));
            }
            g.act(Action::Filter(Filter::Clear), 3);
        }
    }
}
