//! Public spell and missile appearances. Geometry is already cropped by the
//! observer. Never draw a trail across two separately disclosed segments.
use crate::{
    board::Lens,
    canvas::{Canvas, Rect, LIGHT},
    icons,
};
use tor_client_3d_model::{self as model, ItemModel};
use tor_protocol::{EffectAppearance, EffectVisual, Position};

mod element;

pub(super) const DURATION: u64 = 360;
/// Time from release to the final disclosed point. Let the impact linger.
pub(super) const FLIGHT: u64 = 265;

pub(super) struct Burst {
    pub form: EffectAppearance,
    pub visual: EffectVisual,
    pub object: Option<ItemModel>,
    pub paths: Vec<Vec<Position>>,
}

/// Use the renderer-independent flight projection for the visible runs.
/// A hidden stretch takes time, but can never own a drawn pixel or a hit.
pub(super) struct Flight {
    legs: Vec<model::playback::Leg<Position>>,
    distance: f64,
}
impl Flight {
    pub fn new(paths: &[Vec<Position>]) -> Self {
        let legs = model::playback::flight_legs(paths, 1.0);
        let distance = legs.last().map_or(0.0, |leg| leg.delay + leg.duration);
        Self { legs, distance }
    }
    fn millis(&self, along: f64) -> u64 {
        if self.distance == 0.0 {
            0
        } else {
            (FLIGHT as f64 * along / self.distance).round() as u64
        }
    }
    pub fn arrival(&self, paths: &[Vec<Position>], p: Position) -> Option<u64> {
        model::playback::arrival(paths, &self.legs, p).map(|at| self.millis(at))
    }
    fn draw(
        &self,
        c: &mut Canvas,
        lens: Lens,
        age: u64,
        visual: EffectVisual,
        object: Option<ItemModel>,
        bolt: bool,
    ) {
        let color = tint(visual);
        let size = lens.size;
        let bounds = Rect::new(0, 0, c.w, c.h).inset(-size);
        for leg in &self.legs {
            let from = self.millis(leg.delay);
            let until = self.millis(leg.delay + leg.duration);
            if age < from || (age > until + if leg.is_point() { 110 } else { 60 } && until < FLIGHT)
            {
                continue;
            }
            let (ax, ay) = lens.pixel(leg.from);
            let (bx, by) = lens.pixel(leg.to);
            let px = |ms: u64| {
                let k = if until == from {
                    1.0
                } else {
                    (ms.saturating_sub(from) as f64 / (until - from) as f64).min(1.0)
                };
                (
                    ax + ((bx - ax) as f64 * k).round() as i32,
                    ay + ((by - ay) as f64 * k).round() as i32,
                )
            };
            let head = age.min(until);
            let (x, y) = px(head);
            if !bounds.has((x, y)) {
                continue;
            }
            for i in (1..=7).rev() {
                let Some(time) = head.checked_sub(i * 7).filter(|t| *t >= from) else {
                    continue;
                };
                let (u, v) = px(time);
                let r = (size * (9 - i as i32) / if bolt { 45 } else { 80 }).max(1);
                c.ellipse(u, v, r + 1, r + 1, color, 110);
                if bolt {
                    c.diamond(u, v, r / 2, LIGHT);
                }
            }
            let glow = size / 4;
            c.ellipse(x, y, glow, glow, color, 70);
            match object {
                Some(ItemModel::Arrow | ItemModel::Dart) if ax != bx || ay != by => {
                    // Rotate the shaft and fletching along the visible leg.
                    let length = f64::from(bx - ax).hypot(f64::from(by - ay));
                    let (dx, dy) = (f64::from(bx - ax) / length, f64::from(by - ay) / length);
                    let w = (size / 3).max(6);
                    for i in -w..=w {
                        let u = x + (dx * f64::from(i)).round() as i32;
                        let v = y + (dy * f64::from(i)).round() as i32;
                        let r = if i > w - 4 || i < 4 - w {
                            (size / 20).max(2)
                        } else {
                            1
                        };
                        c.diamond(
                            u,
                            v,
                            r,
                            if i < 4 - w {
                                0xf06b52
                            } else if i > w - 4 {
                                LIGHT
                            } else {
                                0xdaac69
                            },
                        );
                    }
                }
                Some(item) => {
                    let w = size * 3 / 4;
                    c.tile(&icons::item(item), Rect::new(x - w / 2, y - w / 2, w, w));
                }
                None => {
                    let phase = age as i32 * 12 / DURATION as i32;
                    if !element::draw(c, (x, y), glow, visual, phase) {
                        c.diamond(x, y, glow * 2 / 3, color);
                        c.diamond(x, y, glow / 3, LIGHT);
                    }
                }
            }
        }
    }
}

fn tint(visual: EffectVisual) -> u32 {
    match visual {
        EffectVisual::Neutral => 0x86dabe,
        EffectVisual::Flame => 0xff8841,
        EffectVisual::Frost => 0x83deff,
        EffectVisual::Sparks => 0xf4c862,
        EffectVisual::Vapor => 0xb997dc,
        EffectVisual::Radiance => 0xffec96,
    }
}

pub(super) fn draw(
    c: &mut Canvas,
    lens: Lens,
    paths: &[Vec<Position>],
    form: EffectAppearance,
    visual: EffectVisual,
    object: Option<ItemModel>,
    age: u64,
) {
    if age >= DURATION {
        return;
    }
    let color = tint(visual);
    let size = lens.size;
    let bounds = Rect::new(0, 0, c.w, c.h).inset(-size);
    let phase = age as i32 * 12 / DURATION as i32;
    if matches!(form, EffectAppearance::Missile | EffectAppearance::Bolt) {
        Flight::new(paths).draw(c, lens, age, visual, object, form == EffectAppearance::Bolt);
        return;
    }
    for path in paths {
        for &at in path {
            let (x, y) = lens.pixel(at);
            if !bounds.has((x, y)) {
                continue;
            }
            match form {
                EffectAppearance::Missile | EffectAppearance::Bolt => unreachable!(),
                EffectAppearance::Cloud => {
                    for k in 0..4 {
                        let shift = (phase + k * 3) % 12;
                        let drift = ((k * 7 + at.x.rem_euclid(9)) % 9 - 4) * size / 14;
                        c.ellipse(
                            x + drift,
                            y + size / 5 - shift * size / 27,
                            size / 6,
                            size / 8,
                            color,
                            84,
                        );
                    }
                }
                EffectAppearance::Halo => {
                    let radius = size * (6 + phase) / 40;
                    for &(dx, dy) in &[
                        (0, 10),
                        (7, 7),
                        (10, 0),
                        (7, -7),
                        (0, -10),
                        (-7, -7),
                        (-10, 0),
                        (-7, 7),
                    ] {
                        c.diamond(x + radius * dx / 10, y + radius * dy / 10, 3, color)
                    }
                }
                EffectAppearance::Flash | EffectAppearance::StatusIndicator => {
                    let core = size * (13 - phase) / 40;
                    c.ellipse(x, y, core + 6, core + 6, color, 85);
                    if element::draw(c, (x, y), core + size / 16, visual, phase) {
                        continue;
                    }
                    c.diamond(x, y, core, color);
                    c.diamond(x, y, core / 2, LIGHT);
                    let reach = core + 3;
                    c.fill(Rect::new(x - 1, y - reach, 2, reach * 2), LIGHT);
                    c.fill(Rect::new(x - reach, y - 1, reach * 2, 2), LIGHT);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::cell;
    #[test]
    fn missile_moves_between_adjacent_points_before_impact() {
        let lens = Lens {
            x: 30,
            y: 32,
            size: 48,
        };
        let mut c = Canvas::new(120, 64);
        let paths = vec![vec![cell(0, 0).position, cell(1, 0).position]];
        let empty = c.pixels.clone();
        draw(
            &mut c,
            lens,
            &paths,
            EffectAppearance::Missile,
            EffectVisual::Flame,
            None,
            132,
        );
        let at = 32 * 120 + 54;
        assert_ne!(
            c.pixels[at], empty[at],
            "missile skipped the middle of its flight"
        );
    }
    #[test]
    fn elements_have_different_silhouettes_even_without_color() {
        use EffectVisual::{Flame, Frost, Sparks};
        let paths = vec![vec![cell(0, 0).position, cell(1, 0).position]];
        for size in [32, 48, 64] {
            let lens = Lens { x: 44, y: 42, size };
            for form in [EffectAppearance::Bolt, EffectAppearance::Flash] {
                let render = |visual| {
                    let mut c = Canvas::new(156, 84);
                    draw(&mut c, lens, &paths, form, visual, None, 100);
                    // Ignore hue and the faint glow behind the bright silhouette.
                    c.pixels
                        .into_iter()
                        .map(|p| {
                            let [_, r, g, b] = p.to_be_bytes();
                            r.max(g).max(b) > 150
                        })
                        .collect::<Vec<_>>()
                };
                let [fire, ice, spark] = [Flame, Frost, Sparks].map(render);
                for (a, b) in [(&fire, &ice), (&fire, &spark), (&ice, &spark)] {
                    let changed = a.iter().zip(b).filter(|(a, b)| a != b).count();
                    assert!(
                        changed >= 10,
                        "{form:?} at {size}px differed by only {changed} pixels"
                    );
                }
            }
        }
    }

    #[test]
    fn a_flash_never_connects_disjoint_paths_or_persists_after_its_beat() {
        let lens = Lens {
            x: 36,
            y: 32,
            size: 48,
        };
        let paths = vec![vec![cell(0, 0).position], vec![cell(3, 0).position]];
        for form in [
            EffectAppearance::Missile,
            EffectAppearance::Bolt,
            EffectAppearance::Flash,
            EffectAppearance::Halo,
            EffectAppearance::Cloud,
        ] {
            let mut c = Canvas::new(216, 64);
            let empty = c.pixels.clone();
            draw(
                &mut c,
                lens,
                &paths,
                form,
                EffectVisual::Flame,
                None,
                DURATION,
            );
            assert_eq!(c.pixels, empty);
            draw(&mut c, lens, &paths, form, EffectVisual::Flame, None, 100);
            assert!(c.pixels != empty);
            assert!(c
                .pixels
                .as_chunks::<216>()
                .0
                .iter()
                .zip(empty.as_chunks::<216>().0)
                .all(|(now, prev)| now[60..156] == prev[60..156]));
            let warm = c.pixels.clone();
            c.pixels = empty;
            draw(&mut c, lens, &paths, form, EffectVisual::Frost, None, 100);
            assert!(c.pixels != warm);
        }
    }
}
