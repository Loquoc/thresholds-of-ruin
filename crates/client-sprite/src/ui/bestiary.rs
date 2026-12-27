//! The Bestiary uses the same eight-column order as the local cast.
use super::*;
use crate::cast::{Cycle, PORTRAITS};

mod scene;

struct Chapter {
    title: &'static str,
    landscape: &'static str,
    light: u32,
}

const CHAPTERS: [Chapter; Preview::PAGES] = [
    Chapter {
        title: "Wayfarers",
        landscape: "Ancient",
        light: 0x76d6dd,
    },
    Chapter {
        title: "Enchantment",
        landscape: "Crystal pocket",
        light: 0xda99ff,
    },
    Chapter {
        title: "Brawn and stone",
        landscape: "Frosted basalt",
        light: 0x84bfff,
    },
    Chapter {
        title: "Restless spirits",
        landscape: "Catacomb",
        light: 0x75e4ba,
    },
    Chapter {
        title: "Wing and hoof",
        landscape: "Crumbling court",
        light: 0xffca7f,
    },
    Chapter {
        title: "Fang and flame",
        landscape: "Volcanic dikes",
        light: 0xff9874,
    },
    Chapter {
        title: "Silk and scales",
        landscape: "Flooded sewer",
        light: 0xc5e88e,
    },
    Chapter {
        title: "Oddities",
        landscape: "Buried pillars",
        light: 0xff9dbb,
    },
];

impl Frame {
    pub(super) fn bestiary_key(&mut self, p: Preview, key: KeyCode) -> Option<Action> {
        use KeyCode::*;
        let step = match key {
            ArrowLeft => -1,
            ArrowRight => 1,
            ArrowUp => -2,
            ArrowDown => 2,
            Space | Enter | NumpadEnter if self.focus.is_none() => {
                let cycle = match p.cycle {
                    Cycle::Idle => Cycle::Walk,
                    Cycle::Walk => Cycle::Attack,
                    Cycle::Attack => Cycle::Idle,
                };
                return Some(Preview::show(p.index, cycle));
            }
            _ => return None,
        };
        self.focus = None;
        self.mouse = None;
        let index = (p.index as i32 + step).rem_euclid(PORTRAITS.len() as i32);
        Some(Preview::show(index as usize, p.cycle))
    }

    pub(super) fn bestiary(&mut self, g: &mut Game, c: &mut Canvas, p: Preview, now: u64) {
        let chapter = &CHAPTERS[p.index / Preview::PER_PAGE];
        let w = (c.w - 40).min(1300);
        let h = (c.h - 36).min(750);
        let r = Rect::new((c.w - w) / 2, (c.h - h) / 2, w, h);
        c.fill(Rect::new(0, 0, c.w, c.h), INK);
        c.panel(r, 0xaf8e56, 0x101b2b);
        c.tile(
            &icons::icon(Icon::Journal),
            Rect::new(r.x + 22, r.y + 18, 44, 44),
        );
        c.text(r.x + 78, r.y + 40, "Bestiary", 36, LIGHT);
        let hint = if g.touch {
            "Tap a portrait  ·  Swipe to turn the page"
        } else {
            "Arrows browse  ·  Space changes pose  ·  PgUp / PgDn turn pages"
        };
        c.centered(r.center().0 + 28, r.y + 40, hint, 19, MUTED, w - 396);
        c.rule(r.x + 22, r.y + 78, w - 44, 0x705d48);

        let body = Rect::new(r.x + 22, r.y + 92, w - 44, h - 112);
        let left = body.w * 45 / 100;
        let artwork = Rect::new(body.x, body.y, left, body.h - 68);
        let cards = Rect::new(body.x + left + 20, body.y, body.w - left - 20, body.h - 68);
        scene::draw(c, artwork, p, chapter, now);
        self.portraits(c, cards, p, chapter);

        let y = body.y + body.h - 54;
        let stride = (left + 8) / 3;
        for (i, (pose, icon)) in [
            (Cycle::Idle, Icon::Eye),
            (Cycle::Walk, Icon::Travel),
            (Cycle::Attack, Icon::Sword),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = Rect::new(body.x + i as i32 * stride, y, stride - 8, 54);
            self.button(
                c,
                rect,
                icon,
                pose.label(),
                Preview::show(p.index, pose),
                p.cycle == pose,
            );
            if p.cycle == pose {
                c.fill(
                    Rect::new(rect.x + 14, y + 48, rect.w - 28, 2),
                    chapter.light,
                );
            }
        }
        self.paging(
            g,
            c,
            Rect::new(cards.center().0 - 144, y + 2, 288, 50),
            Preview::PAGES,
        );
        self.button(
            c,
            Rect::new(r.x + w - 152, r.y + 14, 130, 52),
            Icon::Back,
            "Back",
            Action::Back,
            false,
        );
    }

    fn portraits(&mut self, c: &mut Canvas, r: Rect, p: Preview, chapter: &Chapter) {
        let mid = r.center().0;
        c.centered(mid, r.y + 18, chapter.title, 27, chapter.light, r.w - 80);
        let trim = ((r.w - c.measure(chapter.title, 27)) / 2 - 22).max(0);
        c.rule(r.x, r.y + 18, trim, EDGE);
        c.rule(r.x + r.w - trim, r.y + 18, trim, EDGE);
        let col = (r.w + 10) / 2;
        let row = (r.h - 46 + 8) / 4;
        let start = p.index / Preview::PER_PAGE * Preview::PER_PAGE;
        for (i, portrait) in PORTRAITS
            .iter()
            .skip(start)
            .take(Preview::PER_PAGE)
            .enumerate()
        {
            let index = start + i;
            let selected = p.index == index;
            let card = Rect::new(
                r.x + i as i32 % 2 * col,
                r.y + 46 + i as i32 / 2 * row,
                col - 10,
                row - 8,
            );
            let hot = self.plate(
                c,
                card,
                portrait.name,
                Preview::show(index, p.cycle),
                selected,
            );
            let y = card.center().1;
            c.tile(
                &portrait.frame(Cycle::Idle, 0),
                Rect::new(card.x + 6, y - 32, 64, 64),
            );
            let size = if c.measure(portrait.name, 22) <= card.w - 80 {
                22
            } else {
                18
            };
            c.line(
                card.x + 72,
                y,
                portrait.name,
                size,
                if hot || selected { LIGHT } else { 0xd0dfdf },
                card.w - 80,
            );
            if selected {
                c.diamond(card.x + card.w - 13, card.y + 12, 5, GOLD);
            }
        }
    }
}
