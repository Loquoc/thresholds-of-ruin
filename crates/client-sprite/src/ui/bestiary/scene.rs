//! A small stage for the local sprite. The scenery sets a mood for each
//! chapter and never claims a creature lives in a particular adventure.
use super::*;
use std::sync::OnceLock;

fn sky(c: &mut Canvas, r: Rect, light: u32, now: u64) {
    // Banded dusk, a crescent and distant ruins.
    for band in 0..24 {
        let y = r.y + band * r.h / 24;
        let bottom = r.y + (band + 1) * r.h / 24;
        c.fill(
            Rect::new(r.x, y, r.w, bottom - y),
            mix(0x0c1529, light, 14 + band as u32 * 5),
        );
    }
    // Place stars in small, jittered patches. Using the panel dimensions
    // as moduli can turn the entire sky into a diagonal on a small screen.
    for n in 0..40i32 {
        let noise = (n as u32 + 1)
            .wrapping_mul(0x9e3779b9)
            .rotate_left(9)
            .wrapping_mul(0x85ebca6b);
        let col = n % 8 * 100 + 10 + (noise % 80) as i32;
        let row = n / 8 * 100 + 10 + ((noise >> 16) % 80) as i32;
        let x = r.x + 4 + col * (r.w - 8) / 800;
        let y = r.y + 4 + row * (r.h * 2 / 3) / 500;
        let beat = ((now / 160 + n as u64 * 7) % 12).abs_diff(6) as u32;
        c.diamond(
            x,
            y,
            if n % 9 == 0 { 2 } else { 1 },
            mix(0x28425c, LIGHT, 55 + beat * 27),
        );
    }
    let moon = (r.w / 18).min(r.h / 11);
    let (mx, my) = (r.x + r.w / 7, r.y + r.h / 5);
    c.ellipse(mx, my, moon * 2, moon * 2, light, 23);
    c.ellipse(mx, my, moon, moon, LIGHT, 210);
    c.ellipse(
        mx + moon / 3,
        my - moon / 4,
        moon,
        moon,
        mix(0x0c1529, light, 33),
        243,
    );
    let base = r.y + r.h;
    for (layer, shade) in [(0, 63), (1, 28)] {
        let color = mix(INK, light, shade);
        for i in 0..60 {
            let x = r.x + r.w * i / 60;
            let width = r.x + r.w * (i + 1) / 60 - x;
            let ridge = ((i + layer * 9) % 23 - 11i32).abs();
            let h = r.h * (9 + ridge + (i * 13) % 5 - layer * 5) / 60;
            c.fill(Rect::new(x, base - h, width, h), color);
        }
    }
    for (part, height) in [(2, 4), (3, 3), (15, 3), (16, 5), (17, 4)] {
        let x = r.x + r.w * part / 20;
        let w = r.w / 22;
        let h = r.h * height / 10;
        let color = mix(INK, light, 16);
        c.fill(Rect::new(x, base - h, w, h), color);
        for j in [0, 2, 4] {
            c.fill(Rect::new(x + j * w / 5, base - h - 5, w / 5, 6), color);
        }
        c.fill(
            Rect::new(x + w / 2 - 1, base - h + 10, 3, 8),
            mix(color, light, 190),
        );
    }
}

#[test]
fn a_small_dusk_sky_has_stars_across_the_scene() {
    // Check twinkling pixels, independent of the moon, ruins or palette.
    for (width, height) in [(380, 200), (405, 252), (510, 300)] {
        let rect = Rect::new(0, 0, width, height);
        let mut c = Canvas::new(width, height);
        sky(&mut c, rect, GOLD, 0);
        let still = c.pixels.clone();
        sky(&mut c, rect, GOLD, 160);
        let mut quarters = [0; 4];
        for (i, (a, b)) in c.pixels.iter().zip(&still).enumerate() {
            if a != b {
                quarters[(i % width as usize) * 4 / width as usize] += 1;
            }
        }
        assert!(
            quarters.into_iter().all(|n| n >= 4),
            "sky {width} x {height}: {quarters:?}"
        );
    }
}

fn ground(c: &mut Canvas, r: Rect, chapter: &Chapter) -> i32 {
    // Each terrain sample is a wall and its matching floor. Decode once
    // on first entry, then reuse the same pixels at every animation beat.
    static SETS: OnceLock<Vec<(&str, Tile)>> = OnceLock::new();
    let tiles = SETS.get_or_init(crate::terrain::gallery);
    let (pairs, _) = tiles.as_chunks::<2>();
    let pair = pairs
        .iter()
        .find(|pair| pair[0].0 == chapter.landscape)
        .unwrap_or(&pairs[0]);
    let level = r.h * 7 / 10;
    for i in 0..4 {
        let x = r.x + r.w * i / 4;
        let w = r.x + r.w * (i + 1) / 4 - x;
        c.paint(&pair[1].1, Rect::new(x, r.y, w, level), INK, 52);
        c.paint(
            &pair[0].1,
            Rect::new(x, r.y + level, w, r.h - level),
            INK,
            96,
        );
    }
    c.fill(Rect::new(r.x, r.y, r.w, 2), mix(INK, chapter.light, 126));
    c.tint(Rect::new(r.x, r.y + level, r.w, 3), INK, 144);
    r.y + level * 2 / 3
}

pub(super) fn draw(c: &mut Canvas, bounds: Rect, p: Preview, chapter: &Chapter, now: u64) {
    let mid = bounds.center().0;
    c.panel(bounds, 0x7c6548, 0x111f31);
    c.centered(mid, bounds.y + 29, p.name(), 32, LIGHT, bounds.w - 66);
    for x in [bounds.x + 22, bounds.x + bounds.w - 22] {
        c.diamond(x, bounds.y + 29, 5, GOLD);
        c.diamond(x, bounds.y + 29, 2, INK);
    }
    let r = Rect::new(bounds.x + 7, bounds.y + 58, bounds.w - 14, bounds.h - 65);
    let floor = (r.h / 3).min(138);
    sky(c, Rect::new(r.x, r.y, r.w, r.h - floor), chapter.light, now);
    let feet = ground(c, Rect::new(r.x, r.y + r.h - floor, r.w, floor), chapter);
    let s = ((feet - r.y - 6) / 30).min((r.w - 30) / 42).min(12);
    let phase = p.phase(now);
    let mut x = mid;
    c.ellipse(mid, feet, 13 * s, 3 * s, chapter.light, 34);
    c.ellipse(mid, feet, 10 * s, 2 * s, INK, 156);
    match p.cycle {
        Cycle::Idle => {}
        Cycle::Walk => {
            for i in 0..3 {
                let age = (i32::from(phase) + i * 2) % 8;
                c.diamond(
                    x - (5 + age) * s,
                    feet - age * 2 - i * 3,
                    5 - age / 2,
                    mix(INK, chapter.light, 180 - age as u32 * 17),
                );
            }
        }
        Cycle::Attack => {
            x += s * [-1, -2, -2, 2, 3, 2, 1, 0][phase as usize];
            if matches!(phase, 3 | 4) {
                let hit = mid + 17 * s;
                let y = feet - 14 * s;
                c.ellipse(hit, y, s * 3, s * 3, GOLD, 35);
                c.diamond(hit, y, s, GOLD);
                c.fill(Rect::new(hit - 1, y - 2 * s, 3, 4 * s), LIGHT);
                c.fill(Rect::new(hit - 2 * s, y - 1, 4 * s, 3), LIGHT);
            }
        }
    }
    c.tile(
        &PORTRAITS[p.index].frame(p.cycle, phase),
        Rect::new(x - 16 * s, feet - 30 * s, 32 * s, 32 * s),
    );
}
