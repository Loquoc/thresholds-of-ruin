//! The full map has its own scale and position. Selecting a cell only opens
//! the inspector, even when the player's finger lands exactly on a staircase.
use super::*;

const ITEM: u32 = 0x80daff;

/// The square shape distinguishes an item from an actor at a glance.
/// When there is room, show the item's visible appearance.
fn item_badge(c: &mut Canvas, x: i32, y: i32, size: i32, item: Option<&model::GroundItem>) {
    let side = (size - 4).min(38);
    let r = Rect::new(x - side / 2, y - side / 2, side, side);
    c.fill(r, INK);
    c.fill(r.inset(1), ITEM);
    if side >= 9 {
        c.fill(r.inset(2), INK);
    }
    if let Some(i) = item.filter(|_| side >= 20) {
        c.tile(&icons::finished(i.model, i.surface), r.inset(2));
    }
}

impl Frame {
    pub(super) fn map(&mut self, g: &Game, c: &mut Canvas) {
        let Some(v) = &g.view else { return };
        c.pixels.fill(INK);
        let area = Rect::new(24, 86, c.w - 48, c.h - 190);
        let lens = g.board.explored(v, c, area, &g.map_camera);
        self.lens = Some((area, lens));
        let mut items = false;
        if lens.size >= 8 && !v.items.is_empty() {
            for item in g
                .board
                .map_items(v)
                .filter(|i| lens.on_map(area, i.position))
            {
                let (x, y) = lens.pixel(item.position);
                item_badge(c, x, y, lens.size, Some(item));
                items = true;
            }
        }
        if let Some(at) = g.cursor.filter(|&at| lens.on_map(area, at)) {
            let (x, y) = lens.pixel(at);
            let half = (lens.size / 2).max(6);
            for i in [-1, 1] {
                c.fill(Rect::new(x - half, y + i * half - 1, 2 * half + 1, 3), GOLD);
                c.fill(Rect::new(x + i * half - 1, y - half, 3, 2 * half + 1), GOLD);
            }
        }
        c.tile(&icons::icon(Icon::Map), Rect::new(24, 19, 50, 50));
        c.line(86, 44, "Explored territory", 32, LIGHT, c.w - 574);
        let stairs = g.board.stairs().next().is_some();
        if stairs {
            self.button(
                c,
                Rect::new(c.w - 456, 16, 204, 54),
                Icon::Up,
                "Known stairs",
                Action::Open(Page::Stairs),
                true,
            );
        }
        self.button(
            c,
            Rect::new(c.w - 240, 16, 144, 54),
            Icon::Journal,
            "Journal",
            Action::Open(Page::Journal),
            false,
        );
        self.button(
            c,
            Rect::new(c.w - 82, 16, 58, 54),
            Icon::Close,
            "Close",
            Action::Back,
            false,
        );

        let y = c.h - 70;
        c.diamond(38, y, 10, GOLD);
        c.diamond(38, y, 3, LIGHT);
        c.text(58, y, "You", 21, LIGHT);
        if stairs {
            for (x, icon, label, color) in [
                (129, Icon::Up, "Stairs up", SEA),
                (286, Icon::Down, "Stairs down", crate::board::STAIR_DOWN),
            ] {
                c.tile(&icons::icon(icon), Rect::new(x, y - 15, 30, 30));
                c.text(x + 38, y, label, 21, color);
            }
        }
        if v.hud.goal_position.is_some() {
            let x = if stairs { 467 } else { 150 };
            crate::board::goal_star(c, x, y, 11, 0);
            c.text(x + 20, y, "Goal", 21, crate::board::GOAL);
        }
        let guide = if g.touch {
            "Drag to pan   ·   Pinch to zoom   ·   Tap a tile to inspect"
        } else if stairs {
            "Drag to pan   ·   Arrows and Enter inspect   ·   T lists stairs"
        } else {
            "Drag to pan   ·   Arrows and Enter inspect   ·   Home fits the map"
        };
        c.line(28, c.h - 32, guide, 19, MUTED, c.w - 345);
        if items {
            let x = if stairs { 558 } else { 241 };
            item_badge(c, x, y, 21, None);
            c.text(x + 17, y, "Item", 21, ITEM);
        }
        self.button(
            c,
            Rect::new(c.w - 322, y - 10, 150, 60),
            Icon::Compass,
            "Fit map",
            Action::Center,
            false,
        );
        self.button(
            c,
            Rect::new(c.w - 158, y - 10, 60, 60),
            Icon::Minus,
            "Zoom out",
            Action::Zoom(-1),
            false,
        );
        self.button(
            c,
            Rect::new(c.w - 84, y - 10, 60, 60),
            Icon::Plus,
            "Zoom in",
            Action::Zoom(1),
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{cell, view};

    #[test]
    fn map_piles_stay_below_landmarks_and_never_mark_old_or_other_level_items() {
        let mut v = crate::tests::observed_view(crate::tests::skills::aid());
        let at = v.items[0].position;
        v.feet = cell(0, 0).position;
        v.actors.clear();
        v.visible = vec![cell(0, 0), cell(at.x, at.y)];
        let drawn = |v: &model::View| {
            let mut g = Game::default();
            g.receive(Box::new(v.clone()), 0);
            g.open(Page::Map);
            let mut f = Frame::default();
            let mut c = Canvas::new(960, 580);
            f.map(&g, &mut c);
            let (area, lens) = f.lens.unwrap();
            let (x, y) = lens.pixel(at);
            assert!(lens.on_map(area, at));
            let mut pixels = 0;
            for row in y - lens.size / 2..y + lens.size / 2 {
                for col in x - lens.size / 2..x + lens.size / 2 {
                    pixels += usize::from(c.pixels[(row * c.w + col) as usize] == 0x80daff);
                }
            }
            pixels
        };
        let one = drawn(&v);
        assert!(one > 80);
        let mut second = v.items[0].clone();
        second.id = tor_protocol::ItemTarget::from_digest([67; 32]);
        v.items.push(second);
        assert_eq!(drawn(&v), one);
        let mut goal = v.clone();
        goal.hud.goal_position = Some(at);
        assert_eq!(drawn(&goal), 0);
        let mut far = v.clone();
        far.visible.push(cell(90, 0));
        assert!(drawn(&far) > 0);

        for i in 0..5 {
            let mut changed = v.clone();
            match i {
                0 => changed.visible[1].stairs_up = true,
                1 => {
                    changed.visible[1].trap = Some(tor_protocol::TrapView {
                        id: tor_protocol::TrapTarget::from_digest([31; 32]),
                        family: None,
                        reachable: false,
                    })
                }
                2 => {
                    changed.visible.pop();
                    changed.memory.push(
                        serde_json::from_value(serde_json::json!({
                            "position": at, "key": "old"
                        }))
                        .unwrap(),
                    );
                }
                3 => changed
                    .items
                    .iter_mut()
                    .for_each(|item| item.position.z += 1),
                _ => {
                    let mut actor = view().actors.into_iter().find(|a| !a.is_self).unwrap();
                    actor.position = Position { z: 1, ..at };
                    changed.actors.push(actor);
                }
            }
            assert_eq!(drawn(&changed), 0, "case {i}");
        }
    }

    #[test]
    fn tile_cropped_by_the_border_has_no_hit_target_until_panned_into_view() {
        let mut v = view();
        v.actors.clear();
        v.visible = (-8..=8).map(|x| cell(x, 0)).collect();
        let mut g = Game::default();
        g.receive(Box::new(v), 0);
        g.open(Page::Map);
        g.act(Action::Zoom(4), 1);
        let mut c = Canvas::new(960, 580);
        let mut f = Frame::default();
        let art = Picture::title();
        f.draw(&mut g, &mut c, &art, 1);
        let (area, lens) = f.lens.unwrap();
        let edge = cell(7, 0).position;
        let (x, y) = lens.pixel(edge);
        assert!(area.has((x, y)));
        assert!(!lens.on_map(area, edge));
        assert!(f.hit(&g, x, y, false).is_none());
        g.map_camera.pan_by(-128, 0);
        f.draw(&mut g, &mut c, &art, 2);
        let (x, y) = f.lens.unwrap().1.pixel(edge);
        assert_eq!(f.hit(&g, x, y, false), Some(Action::Cell(edge, true)));
        assert_eq!(f.scroll(&g, 1), Some(Action::Zoom(-1)));
        // Arrow-key inspection keeps its selected tile visible at every scale.
        for _ in 0..7 {
            assert!(matches!(
                g.act(Action::Step(Direction::East), 3),
                Effect::None
            ));
        }
        f.draw(&mut g, &mut c, &art, 4);
        let (area, lens) = f.lens.unwrap();
        assert_eq!(g.cursor, Some(edge));
        assert!(lens.on_map(area, edge));
    }
}
