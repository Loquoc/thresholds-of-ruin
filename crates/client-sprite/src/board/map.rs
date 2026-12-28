//! The small compass stays centered on the adventurer. The full map fits
//! explored cells to the window, with independent controls for close work.
use super::*;

pub(crate) const STAIR_DOWN: u32 = 0xffab70;

#[derive(Default)]
pub struct MapCamera {
    zoom: i32,
    pan: (i32, i32),
    anchor: Option<Position>,
}

impl MapCamera {
    pub(crate) fn zoom_by(&mut self, step: i32) {
        self.zoom = (self.zoom + step).clamp(0, 4);
    }

    pub(crate) fn pan_by(&mut self, dx: i32, dy: i32) {
        self.pan.0 = (self.pan.0 + dx).clamp(-20000, 20000);
        self.pan.1 = (self.pan.1 + dy).clamp(-20000, 20000);
    }

    pub(crate) fn follow(&mut self, cursor: Position) {
        if self.zoom > 0 || self.pan != (0, 0) || self.anchor.is_some() {
            self.pan = (0, 0);
            self.anchor = Some(cursor);
        }
    }
}

impl Lens {
    // Use the very same inset for hit testing and drawing. Cropped edge
    // cells are not travel affordances or targets for the inspection sheet.
    pub(crate) fn on_map(self, r: Rect, at: Position) -> bool {
        r.inset((self.size / 2 + 5).max(10)).has(self.pixel(at))
    }
}

impl Board {
    pub(crate) fn floor_at(&self, xy: (i32, i32)) -> Option<Position> {
        self.columns.get(&xy).map(|cell| cell.at)
    }

    pub(crate) fn map_target(&self, v: &View, xy: (i32, i32)) -> Option<Position> {
        if self.columns.contains_key(&xy)
            || v.actors
                .iter()
                .any(|a| !a.is_self && (a.position.x, a.position.y) == xy)
        {
            self.at(v, xy)
        } else {
            None
        }
    }

    /// The same walking-height disclosure used to paint the map. An entry
    /// permits inspection only. Travel must still pass the normal tap checks.
    pub(crate) fn stairs(&self) -> impl Iterator<Item = (Position, bool, bool)> + '_ {
        self.columns.values().flat_map(|c| {
            [(true, c.up), (false, c.down)]
                .into_iter()
                .filter_map(move |(up, present)| present.then_some((c.at, up, c.seen)))
        })
    }

    /// One marker per visible pile. Reserve the entire projected square for
    /// actors, even when they are flying over the walking surface.
    pub(crate) fn map_items<'a>(
        &'a self,
        v: &'a View,
    ) -> impl Iterator<Item = &'a model::GroundItem> {
        let mut occupied: BTreeSet<_> = v
            .actors
            .iter()
            .map(|a| (a.position.x, a.position.y))
            .collect();
        occupied.insert((v.feet.x, v.feet.y));
        if let Some(goal) = v.hud.goal_position {
            occupied.insert((goal.x, goal.y));
        }
        v.items.iter().filter(move |item| {
            let at = item.position;
            let xy = (at.x, at.y);
            self.columns.get(&xy).is_some_and(|c| {
                c.at == at && c.seen && !c.trap && !c.up && !c.down && c.door.is_none()
            }) && occupied.insert(xy)
        })
    }

    pub(crate) fn explored(&self, v: &View, c: &mut Canvas, r: Rect, camera: &MapCamera) -> Lens {
        let mut left = v.feet.x;
        let mut right = left;
        let mut top = v.feet.y;
        let mut bottom = top;
        for &(x, y) in self.columns.keys() {
            left = left.min(x);
            right = right.max(x);
            top = top.min(y);
            bottom = bottom.max(y);
        }
        let fit =
            |n: i32, start: i32, end: i32| (n - 24) / (end.saturating_sub(start).saturating_add(1));
        let normal = fit(r.w, left, right)
            .min(fit(r.h, top, bottom))
            .clamp(2, 40);
        let size = normal + (64 - normal) * camera.zoom / 4;
        let focus = camera
            .anchor
            .or_else(|| (camera.zoom > 0).then_some(v.feet));
        let axis = |center: i32, start: i32, end: i32, focus: Option<i32>, pan: i32| {
            let pixel = |n: i32| n.saturating_mul(size).clamp(-10_000_000, 10_000_000);
            let (min, max) = (pixel(start), pixel(end));
            let point = focus.map_or((min + max) / 2, pixel);
            center - (point - pan).clamp(min, max)
        };
        let lens = Lens {
            x: axis(r.center().0, left, right, focus.map(|p| p.x), camera.pan.0),
            y: axis(r.center().1, top, bottom, focus.map(|p| p.y), camera.pan.1),
            size,
        };
        self.draw_map(v, c, r, lens, false)
    }

    pub fn overview(&self, v: &View, c: &mut Canvas, r: Rect, size: i32) -> Lens {
        // Use the frame already painted on the field. A newly explored edge
        // must not change the local compass scale in the middle of a stride.
        let (dx, dy) = self.playback.map_camera(size);
        let lens = Lens {
            x: r.center().0 - v.feet.x * size + dx,
            y: r.center().1 - v.feet.y * size + dy,
            size,
        };
        self.draw_map(v, c, r, lens, true)
    }

    fn draw_map(&self, v: &View, c: &mut Canvas, r: Rect, lens: Lens, follow: bool) -> Lens {
        let size = lens.size;
        c.panel(r, EDGE, INK);
        let light_time = self
            .playback
            .reveal_time(self.lighting_until, self.playback.last_draw());
        for cell in self.columns.values() {
            let (x, y) = lens.pixel(cell.at);
            if !lens.on_map(r, cell.at) {
                continue;
            }
            let color = if cell.trap {
                ROSE
            } else if cell.door.is_some() {
                0xbc8552
            } else if cell.up {
                SEA
            } else if cell.down {
                STAIR_DOWN
            } else if cell.relief.cover() {
                0x654c49
            } else if cell.wall {
                0x34435a
            } else {
                0x8cb5b1
            };
            // Memory includes doors, walls and hazards. None of their old
            // appearances should look like a fresh observation.
            let shade = if follow && cell.shade_until > light_time {
                cell.shade_at(light_time) * 2 / 3
            } else if !cell.seen {
                100
            } else if !cell.lit {
                45
            } else {
                0
            };
            let tile = Rect::new(x - size / 2, y - size / 2, size, size);
            c.fill(tile, mix(color, INK, shade));
            if (cell.up || cell.down) && !cell.trap {
                stair_symbol(c, tile, cell.up, shade);
            }
        }
        for a in &v.actors {
            if !a.is_self {
                let (x, y) = lens.pixel(a.position);
                let (dx, dy) = if follow {
                    self.playback.map_offset(a.id, size)
                } else {
                    (0, 0)
                };
                let (x, y) = (x + dx, y + dy);
                if r.inset((size / 2 + 5).max(10)).has((x, y)) {
                    c.diamond(
                        x,
                        y,
                        (size / 3).max(2),
                        if a.hostile { ROSE } else { 0xb6f18b },
                    )
                }
            }
        }
        let (x, y) = if follow {
            r.center()
        } else {
            lens.pixel(v.feet)
        };
        if follow || lens.on_map(r, v.feet) {
            c.diamond(x, y, (size / 2).max(4) + 1, INK);
            c.diamond(x, y, (size / 2).max(4), GOLD);
            c.diamond(x, y, 2, LIGHT);
        }
        if let Some((at, shade)) = self.goal(v).filter(|(at, _)| lens.on_map(r, *at)) {
            let (x, y) = lens.pixel(at);
            let radius = (size / 6).clamp(2, 8);
            let offset = (size / 2 - radius - 1).max(0);
            goal_star(c, x + offset, y - offset, radius, shade);
        }
        lens
    }
}

fn stair_symbol(c: &mut Canvas, tile: Rect, up: bool, shade: u32) {
    let size = tile.w;
    if size >= 12 {
        let i = if up { Icon::Up } else { Icon::Down };
        c.paint(&icons::icon(i), tile, INK, shade);
    } else if size >= 4 {
        // At overview scales the detailed stairs icon collapses. A dark arrow
        // inside the actual tile remains directional without obscuring neighbors.
        let radius = (size - 2) / 2;
        for row in 0..=radius {
            let dy = if up { row + 1 } else { size - row - 2 };
            c.fill(
                Rect::new(tile.x + size / 2 - row, tile.y + dy, 2 * row + 1, 1),
                INK,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{cell, view};

    #[test]
    fn a_small_map_keeps_both_stair_directions_and_only_the_current_floor() {
        let mut v = view();
        v.actors.clear();
        let mut up = cell(-40, 0);
        up.stairs_up = true;
        let mut elsewhere = cell(-20, 0);
        elsewhere.position.z = 1;
        elsewhere.stairs_down = true;
        let down = cell(40, 0).position;
        v.visible = vec![up.clone(), elsewhere];
        v.memory = vec![serde_json::from_value(serde_json::json!({
            "key":"old","position":down,"stairs_down":true
        }))
        .unwrap()];
        let mut b = Board::default();
        b.update(None, &v, 1);
        assert_eq!(
            b.stairs().collect::<Vec<_>>(),
            vec![(up.position, true, true), (down, false, false)]
        );
        let mut c = Canvas::new(780, 380);
        let r = Rect::new(0, 0, c.w, c.h);
        let lens = b.explored(&v, &mut c, r, &MapCamera::default());
        assert_eq!(lens.size, 9);
        let sample = |p, dy| {
            assert!(lens.on_map(r, p));
            let (x, y) = lens.pixel(p);
            c.pixels[((y + dy) * c.w + x) as usize]
        };
        // The arrowheads point in opposite directions even without colour.
        assert_eq!(sample(up.position, -3), INK);
        assert_eq!(sample(up.position, 3), SEA);
        assert_eq!(sample(down, -3), mix(STAIR_DOWN, INK, 100));
        assert_eq!(sample(down, 3), INK);
        assert!(b.map_target(&v, (-20, 0)).is_none());
    }
}
