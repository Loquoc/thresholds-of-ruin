//! Let the last hit land on the board. The summary moves beside the final
//! scene on a laptop and below it on a tablet held upright.
use super::*;
mod emblem;
#[cfg(test)]
mod tests;

const DURATION: u64 = 1040;

fn ease(now: u64, start: u64, span: u64) -> i32 {
    let k = (now.saturating_sub(start).min(span) * 256 / span) as i32;
    k * k * (768 - 2 * k) / 65536
}

fn layout(c: &Canvas) -> (Rect, (i32, i32)) {
    let h = (c.h - 40).min(546);
    if c.h > c.w {
        let w = (c.w - 56).min(546);
        let r = Rect::new((c.w - w) / 2, c.h - h - 32, w, h);
        (r, (0, (r.y - c.h) / 2))
    } else {
        let w = (c.w * 44 / 100).clamp(434, 510);
        let r = Rect::new(c.w - w - 26, (c.h - h) / 2, w, h);
        (r, ((r.x - c.w) / 2, 0))
    }
}

// Gold rises in a fan, then falls. The cooler sparks float out of sight.
fn sparks(c: &mut Canvas, center: (i32, i32), size: i32, now: u64, won: bool) {
    let (x, y) = center;
    let unit = (size / 23).clamp(2, 4);
    let spread = size.clamp(48, 92);
    let (bright, warm) = if won {
        (0xffefae, 0xf7aa42)
    } else {
        (0xdbf7ff, 0x7fb9e5)
    };
    for (i, path) in [-4, 5, -9, 11, 7, -12, -2, 3, -7, 9, -5, 13]
        .into_iter()
        .enumerate()
    {
        let t = now.saturating_sub(42 + i as u64 * 20);
        if !(1..645).contains(&t) {
            continue;
        }
        let k = t as i32 * 256 / 645;
        let arch = k * (256 - k) / 64;
        let rise = spread * (8 + (i as i32 * 7) % 6);
        let (dx, dy) = if won {
            (
                path * spread * (45 + k) / 1840,
                spread / 6 - rise * arch / 1700,
            )
        } else {
            (
                path * spread / 20 + (i as i32 % 3 - 1) * arch * spread / 1024,
                spread / 5 - rise * k / 1270,
            )
        };
        let r = Rect::new(x + dx, y + dy, unit, unit);
        let light = if i.is_multiple_of(4) {
            if won {
                SEA
            } else {
                ROSE
            }
        } else {
            warm
        };
        if i.is_multiple_of(3) && arch > 140 {
            c.tint(
                Rect::new(r.x - unit, r.y, unit * 3, unit),
                light,
                arch as u32,
            );
            c.tint(
                Rect::new(r.x, r.y - unit * 2, unit, unit * 5),
                light,
                arch as u32,
            );
        } else {
            c.tint(r.inset(-1), light, arch as u32 / 2);
        }
        c.tint(r, bright, arch as u32);
    }
}

fn note(g: &Game, v: &model::View) -> Option<String> {
    if v.hud.victorious || (v.hud.terminal && !v.hud.dead) {
        return v
            .hp
            .map(|(hp, max)| format!("You finished with {hp} of {max} health."));
    }
    if v.hud.dead {
        return g.last_exchange.clone();
    }
    let recent = g.recent.iter().rev().map(String::as_str);
    let history = v.history.iter().rev().map(|s| field::history_text(s));
    recent
        .chain(history)
        .find(|s| !s.trim().is_empty())
        .map(|s| hints::for_player(s, g.touch).into_owned())
}

impl Frame {
    pub(super) fn ending(&mut self, g: &mut Game, c: &mut Canvas, now: u64) {
        let elapsed = match g.page {
            Page::Finale(_) if g.board.presenting(now) => {
                g.page = Page::Finale(None);
                0
            }
            Page::Finale(since) => {
                let since = since.unwrap_or(now);
                let age = now.saturating_sub(since).min(DURATION);
                if age == DURATION {
                    g.open(Page::End);
                    self.focus = None;
                    self.pressed = None;
                } else {
                    g.page = Page::Finale(Some(since));
                }
                age
            }
            _ => DURATION,
        };
        let Some(v) = g.view.as_deref() else { return };
        let won = v.hud.victorious;
        let (mut card, (dx, dy)) = layout(c);
        let drift = ease(elapsed, 400, 540);
        let pan = (dx * drift / 256, dy * drift / 256);
        let lens = g.board.lens(v, c, pan, tile_size(g, c), now);
        g.board.draw(v, c, lens, now, None, false);
        if elapsed == 0 {
            return;
        }
        if won || v.hud.dead {
            sparks(c, lens.pixel(v.feet), lens.size, elapsed, won);
        }
        let entering = 256 - ease(elapsed, 660, DURATION - 660);
        if entering < 256 {
            card.x -= dx * 2 * entering / 256;
            card.y -= dy * 2 * entering / 256;
            self.summary(g, v, c, card);
            if entering > 0 {
                // The panel is still moving. Leaving the adventure needs a
                // deliberate press on a stationary target.
                self.buttons.clear();
            }
        } else if elapsed > 140 {
            self.button(
                c,
                Rect::new(22, c.h - 76, 166, 54),
                Icon::Play,
                "Continue",
                Action::Open(Page::End),
                false,
            );
        }
    }

    fn summary(&mut self, g: &Game, v: &model::View, c: &mut Canvas, r: Rect) {
        use emblem::Design::{Crown, Dawn, Memorial};

        // An arena can end while the player is alive, without a personal victory.
        let (design, heading, edge, accent, guidance) = if v.hud.victorious {
            (Crown, "Victory", 0xc48645, 0xffdc83, "victory")
        } else if v.hud.dead {
            let last = if g.last_exchange.is_some() {
                "encounter"
            } else {
                "defeat"
            };
            (Memorial, "Fallen", 0x728cae, 0xc7e7f5, last)
        } else {
            (Dawn, "Journey’s end", 0x468f89, 0x99ead4, "complete")
        };
        self.guidance = Some(guidance);
        let scale = if r.h >= 510 { 4 } else { 3 };
        let mid = r.center().0;
        c.tint(r.inset(-5), INK, 96);
        c.panel(r, edge, 0x101b2b);
        for x in [r.x + 13, r.x + r.w - 13] {
            for y in [r.y + 13, r.y + r.h - 13] {
                c.diamond(x, y, 5, edge);
                c.diamond(x, y, 2, accent);
            }
        }
        emblem::draw(c, mid, r.y + 16, scale, design);
        let top = r.y + 25 * scale;
        let place = v.hud.place_name.as_deref().or(v.hud.level_name.as_deref());
        c.centered(
            mid,
            top + if place.is_some() { 43 } else { 56 },
            heading,
            48,
            accent,
            r.w - 48,
        );
        if let Some(name) = place {
            c.centered(mid, top + 80, name, 23, LIGHT, r.w - 50);
        }
        let left = r.x + 24;
        let width = r.w - 48;
        let stats = top + 101;
        for y in [stats, stats + 60] {
            c.rule(left, y, width, edge);
        }
        c.fill(Rect::new(mid, stats + 12, 1, 36), EDGE);
        let moment = match v.shown.cursor.tick {
            1 => "1 moment".into(),
            n => format!("{n} moments"),
        };
        for (i, (icon, label, number)) in [
            (Icon::Coin, "Known gold", v.hud.gold.to_string()),
            (Icon::Wait, "World time", moment),
        ]
        .into_iter()
        .enumerate()
        {
            let x = left + width / 2 * i as i32 + 11;
            c.tile(&icons::icon(icon), Rect::new(x, stats + 12, 36, 36));
            c.line(x + 47, stats + 18, label, 18, MUTED, width / 2 - 63);
            let max = width / 2 - 63;
            let size = (16..=24)
                .rev()
                .find(|&size| c.measure(&number, size) <= max)
                .unwrap_or(16);
            c.line(x + 47, stats + 41, &number, size, LIGHT, max);
        }

        let actions = r.y + r.h - 146;
        if let Some(text) = note(g, v) {
            let caption = match design {
                Memorial => "Last encounter",
                Crown | Dawn => "At the finish",
            };
            c.centered(mid, stats + 83, caption, 18, accent, width);
            let lines = c.wrap(&text, 21, width - 14);
            let count = ((actions - stats - 99) / 24).clamp(1, 3) as usize;
            for (i, line) in lines.iter().take(count).enumerate() {
                let suffix = if i + 1 == count && lines.len() > count {
                    "…"
                } else {
                    ""
                };
                c.centered(
                    mid,
                    stats + 109 + 24 * i as i32,
                    &format!("{line}{suffix}"),
                    21,
                    LIGHT,
                    width - 4,
                );
            }
        } else {
            c.centered(
                mid,
                (stats + 60 + actions) / 2,
                "Revisit the field for a last look.",
                21,
                MUTED,
                width,
            );
        }

        let half = (width - 10) / 2;
        self.button(
            c,
            Rect::new(left, actions, half, 54),
            Icon::Journal,
            "Read journal",
            Action::Open(Page::Journal),
            true,
        );
        self.button(
            c,
            Rect::new(left + half + 10, actions, half, 54),
            Icon::Look,
            "Look around",
            Action::Open(Page::Field),
            false,
        );
        let (icon, label) = if g.external {
            (Icon::Close, "Leave game")
        } else {
            (Icon::Back, "Return to title")
        };
        self.button(
            c,
            Rect::new(left, actions + 64, width, 58),
            icon,
            label,
            Action::Leave(g.external),
            false,
        );
    }

    pub(super) fn review_controls(&mut self, g: &Game, c: &mut Canvas) {
        self.button(
            c,
            Rect::new(16, 16, 168, 56),
            Icon::Back,
            "Summary",
            Action::Open(Page::End),
            true,
        );
        self.button(
            c,
            Rect::new(c.w - 305, 16, 112, 56),
            Icon::Map,
            "Map",
            Action::Open(Page::Map),
            false,
        );
        self.button(
            c,
            Rect::new(c.w - 181, 16, 165, 56),
            Icon::Journal,
            "Journal",
            Action::Open(Page::Journal),
            false,
        );
        for (i, (icon, label, action)) in [
            (Icon::Plus, "Zoom in", Action::Zoom(1)),
            (Icon::Minus, "Zoom out", Action::Zoom(-1)),
            (Icon::Compass, "Recenter", Action::Center),
        ]
        .into_iter()
        .enumerate()
        {
            if i != 2 || g.field_pan() != (0, 0) {
                self.button(
                    c,
                    Rect::new(c.w - 72, 88 + i as i32 * 62, 56, 54),
                    icon,
                    label,
                    action,
                    false,
                );
            }
        }
        let hint = if g.touch {
            "Tap a tile to inspect it."
        } else {
            "Click a tile or use arrows and Enter to inspect it."
        };
        let width = c.measure(hint, 21) + 40;
        let r = Rect::new((c.w - width) / 2, c.h - 70, width, 46);
        c.panel(r, EDGE, 0x101b2b);
        c.centered(r.center().0, r.center().1, hint, 21, LIGHT, width - 12);
        self.blocked.push(r);
    }
}
