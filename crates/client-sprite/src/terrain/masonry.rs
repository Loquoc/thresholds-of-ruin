//! Bevels and shadows communicate the height of a wall. Each free south edge
//! shows a front face, joined walls instead continue the cap into the next tile.
use super::brush::{blend, line, rect, span, stamp, Dice};
use super::marks;
use super::stone::{
    Dye,
    Stone::{self, *},
};
use super::Site;
use crate::art::Tile;

pub(super) fn draw(stone: Stone, site: Site) -> Tile {
    let mut tile = Tile::default();
    let mut d = stone.dye();
    let mut rng = Dice(site.seed);
    if site.wall {
        d.mid = blend(d.mid, d.light, 44);
        let lip = if site.neighbors & 4 == 0 { 17 } else { 32 };
        field(&mut tile, stone, d, lip, &mut rng);
        if lip == 17 {
            facade(&mut tile, stone, d, &mut rng);
        }
        dress(&mut tile, stone, site, d, &mut rng);
        edges(&mut tile, site.neighbors, d);
    } else {
        // Floor relief stays deliberately shallow, leaving contrast for actors,
        // pickups and hazards drawn above it.
        let floor = Dye {
            ink: blend(d.ink, d.shade, 165),
            shade: blend(d.shade, d.mid, 57),
            mid: blend(d.shade, d.mid, 154),
            light: blend(d.mid, d.light, 30),
            rim: blend(d.mid, d.light, 112),
            accent: blend(d.mid, d.accent, 112),
        };
        field(&mut tile, stone, floor, 32, &mut rng);
        dress(&mut tile, stone, site, floor, &mut rng);
        shadows(&mut tile, site.neighbors);
    }
    tile
}

fn field(tile: &mut Tile, stone: Stone, d: Dye, height: i32, rng: &mut Dice) {
    tile.0.fill(d.mid);
    let (row, width) = match stone {
        Planks => (8, 32),
        Sewer => (8, 16),
        Megalith | Iron | Obsidian => (32, 32),
        Ruin | Ashlar | Catacomb | Granite | Roots | Flagstone | Mist | Plaster => (16, 32),
        _ => (0, 0),
    };
    if row > 0 {
        let offset = rng.n(2) * width / 2;
        for r in 0..(height + row - 1) / row {
            let y = r * row;
            let h = (height - y).min(row);
            if h < 2 {
                break;
            }
            let mut x = if row == 32 {
                0
            } else {
                -((offset + r * width / 2) % width)
            };
            while x < 32 {
                block(tile, (x, y, width, h), d, rng);
                x += width;
            }
        }
    } else {
        // Stepped, tapered clusters create planes in the rock without a grid.
        for _ in 0..14 {
            let (mut x, y) = (rng.n(40) - 8, rng.n(height));
            let width = 3 + rng.n(14);
            let h = 2 + rng.n(5);
            let color = if rng.n(2) == 0 { d.shade } else { d.light };
            let fill = blend(d.mid, color, 52 + rng.n(50) as u32);
            for k in 0..h {
                span(tile, x, y + k, width - k, fill);
                x += rng.n(3) - 1;
            }
        }
        if rng.n(3) == 0 {
            crack(tile, rng.n(24) + 4, rng.n(height), d, rng);
        }
    }
    for _ in 0..if stone == Granite { 48 } else { 12 } {
        let (x, y) = (rng.n(32), rng.n(height));
        let ink = if rng.n(2) == 0 { d.light } else { d.shade };
        let old = tile.0[(32 * y + x) as usize];
        span(tile, x, y, 1 + rng.n(3), blend(old, ink, 135));
    }
}

fn block(tile: &mut Tile, (x, y, w, h): (i32, i32, i32, i32), d: Dye, rng: &mut Dice) {
    let mid = blend(
        d.mid,
        if rng.n(2) == 0 { d.light } else { d.shade },
        rng.n(76) as u32,
    );
    let chip = 1 + rng.n(2);
    rect(tile, x, y, w, h, d.ink);
    rect(tile, x + 1, y + 1, w - 1, h - 1, d.shade);
    rect(tile, x + 1, y + 1, w - 2, h - 2, mid);
    span(tile, x + chip, y + 1, w - chip - 2, d.light);
    rect(
        tile,
        x + 1,
        y + chip,
        1,
        h - chip - 2,
        blend(mid, d.light, 135),
    );
    span(
        tile,
        x + 2 + rng.n(w / 2),
        y + 1,
        2 + rng.n(w / 4),
        blend(d.light, d.rim, 90),
    );
    if h >= 10 {
        let hue = blend(d.shade, mid, 178);
        let glint = blend(d.light, mid, 126);
        for i in 0..4 {
            let width = 2 + rng.n(w / 2);
            let inset = 2 + rng.n(w - width - 2);
            let sy = if i % 2 == 0 {
                y + h - 3 - i / 2
            } else {
                y + 2 + i / 2
            };
            span(
                tile,
                x + inset,
                sy,
                width,
                if i % 2 == 0 { hue } else { glint },
            );
        }
        for i in 0..chip + 1 {
            span(tile, x + 1, y + h - 2 - i, chip + 1 - i, d.shade);
            span(tile, x + w - 2 - chip + i, y + i + 1, chip + 1 - i, d.shade);
        }
        if rng.n(2) == 0 {
            let start = x + 3 + rng.n(w - 9);
            span(tile, start, y + 1, 4, d.shade);
            span(tile, start + 1, y + 2, 2, glint);
        }
    }
    if h >= 7 {
        let sx = x + 2 + rng.n(w - 5);
        let sy = y + 3 + rng.n(h - 5);
        span(tile, sx, sy, 3, blend(mid, d.shade, 95));
        span(tile, sx + 1, sy + 1, 2, blend(mid, d.light, 112));
        if rng.n(5) == 0 {
            crack(tile, x + w / 3 + rng.n(w / 3), y + 1, d, rng);
        }
    }
}

fn crack(tile: &mut Tile, mut x: i32, mut y: i32, d: Dye, rng: &mut Dice) {
    let slope = if rng.n(2) == 0 { 1 } else { -1 };
    for _ in 0..4 {
        let dx = slope * (rng.n(5) - 1);
        let dy = 1 + rng.n(3);
        line(tile, x + 1, y, dx, dy, blend(d.mid, d.light, 145));
        line(tile, x, y, dx, dy, blend(d.ink, d.shade, 70));
        x += dx;
        y += dy;
    }
}

fn facade(tile: &mut Tile, stone: Stone, d: Dye, rng: &mut Dice) {
    let front = Dye {
        ink: d.ink,
        shade: blend(d.ink, d.shade, 140),
        mid: d.shade,
        light: d.mid,
        rim: d.light,
        accent: d.accent,
    };
    match stone {
        Flagstone | Mist | Sewer | Roots | Granite | Catacomb | Plaster => {
            let width = if stone == Sewer { 8 } else { 16 };
            for y in [17, 24] {
                let mut x = if y == 17 { 0 } else { -width / 2 };
                while x < 32 {
                    block(tile, (x, y, width, 7), front, rng);
                    x += width;
                }
            }
        }
        Ashlar | Ruin | Megalith | Iron | Obsidian => {
            block(tile, (0, 17, 32, 14), front, rng);
            for x in [2, 28] {
                rect(tile, x, 19, 2, 10, d.mid);
                rect(tile, x, 19, 1, 8, d.light);
            }
        }
        _ => {
            let mut x = -2;
            while x < 32 {
                let width = 5 + rng.n(7);
                let len = 8 + rng.n(7);
                rect(tile, x, 17, width, 15, d.ink);
                rect(tile, x + 1, 18, width - 1, len, d.shade);
                rect(tile, x + 1, 18, width / 2, len - 1, d.mid);
                rect(tile, x + 1, 19, 1, len - 4, d.light);
                span(tile, x + 1, 18, width - 2, d.light);
                if stone != Planks {
                    rect(tile, x + width - 2, 19, 1, rng.n(7) + 1, d.mid);
                    span(tile, x + 2, 25 + rng.n(4), width - 2, d.shade);
                }
                x += width;
            }
        }
    }
    span(tile, 0, 15, 32, d.light);
    span(tile, 0, 16, 32, d.ink);
    span(tile, 0, 17, 32, blend(d.shade, d.mid, 120));
    span(tile, 0, 30, 32, front.shade);
    span(tile, 0, 31, 32, d.ink);
    for _ in 0..4 {
        span(tile, rng.n(30), 15, rng.n(5) + 1, d.rim);
        span(tile, rng.n(30), 15, rng.n(4) + 1, d.mid);
    }
}

pub(super) fn edges(tile: &mut Tile, neighbors: u8, d: Dye) {
    let vertical = neighbors & 5 == 5;
    if vertical {
        // The lit edge stays on the left even when no front face is drawn.
        if neighbors & 8 == 0 {
            rect(tile, 2, 0, 2, 32, d.light);
            rect(tile, 4, 0, 1, 32, d.shade);
        }
        if neighbors & 2 == 0 {
            rect(tile, 27, 0, 1, 32, d.light);
            rect(tile, 28, 0, 3, 32, d.shade);
        }
    }
    if neighbors & 1 == 0 {
        span(tile, 0, 0, 32, d.ink);
        span(tile, 1, 1, 30, d.rim);
        span(tile, 3, 2, 25, d.light);
    }
    if neighbors & 8 == 0 {
        rect(tile, 0, 0, 1, 32, d.ink);
        rect(tile, 1, 1, 1, 30, d.light);
        rect(tile, 1, 1, 1, if vertical { 28 } else { 12 }, d.rim);
    }
    if neighbors & 2 == 0 {
        rect(tile, 31, 0, 1, 32, d.ink);
        rect(tile, 30, 1, 1, 30, d.shade);
    }
}

pub(super) fn shadows(tile: &mut Tile, neighbors: u8) {
    if neighbors == 0 {
        return;
    }
    for (i, col) in tile.0.iter_mut().enumerate() {
        let (x, y) = (i % 32, i / 32);
        let mut shadow = 0;
        if neighbors & 1 != 0 && y < 8 {
            shadow = [164, 139, 115, 82, 56, 37, 25, 12][y];
        }
        if neighbors & 8 != 0 && x < 5 {
            shadow = shadow.max([146, 107, 69, 43, 20][x]);
        }
        if (neighbors & 2 != 0 && x > 29) || (neighbors & 4 != 0 && y > 29) {
            shadow = shadow.max(51);
        }
        if shadow > 0 {
            *col = blend(*col, 0x0d1121, shadow);
        }
    }
}

fn dress(tile: &mut Tile, stone: Stone, site: Site, d: Dye, rng: &mut Dice) {
    let motes = |tile: &mut Tile, rng: &mut Dice, ink| {
        for _ in 0..6 {
            let (x, y) = (rng.n(27) + 2, rng.n(27) + 2);
            tile.put(x, y, ink);
            tile.put(x - 1, y + 1, d.shade);
        }
    };
    match stone {
        Planks => {
            for row in 0..4 {
                for _ in 0..3 {
                    let (x, y) = (rng.n(27), 3 + row * 8 + rng.n(4));
                    span(tile, x, y, 3 + rng.n(9), blend(d.mid, d.shade, 105));
                }
                tile.put(3, row * 8 + 4, d.ink);
                tile.put(28, row * 8 + 4, d.ink);
            }
        }
        Iron => {
            for (x, y) in [
                (2, 2),
                (27, 2),
                (2, if site.wall { 11 } else { 27 }),
                (27, if site.wall { 11 } else { 27 }),
            ] {
                rect(tile, x, y, 3, 3, d.shade);
                tile.put(x + 1, y, d.rim);
                tile.put(x + 1, y + 1, d.light);
            }
            for i in 0..3 {
                let x = rng.n(14) + 4;
                let y = rng.n(12) + 5 + i;
                line(tile, x, y, 5, -2, blend(d.light, d.mid, 145));
            }
        }
        Obsidian | Ice => {
            for _ in 0..2 {
                let (x, y) = (rng.n(32), rng.n(20));
                let dx = if stone == Ice { rng.n(17) - 8 } else { -9 };
                line(tile, x, y, dx, 11, blend(d.light, d.mid, 105));
                line(tile, x - 1, y, dx / 2, 6, d.light);
            }
            if stone == Ice && site.wall {
                rock_lip(tile, d, rng);
            }
            if !site.wall && stone == Ice {
                motes(tile, rng, d.rim);
            }
        }
        Watercourse | Sewer => {
            if stone == Sewer {
                for _ in 0..3 {
                    let (x, y) = (rng.n(28) + 1, rng.n(14) + 4);
                    let color = blend(d.mid, 0x4a733e, 132);
                    rect(tile, x, y, 1, 3 + rng.n(4), color);
                    span(tile, x, y, 2, color);
                }
            } else {
                for _ in 0..7 {
                    let (x, y) = (rng.n(25), 2 + rng.n(27));
                    let w = 3 + rng.n(8);
                    span(tile, x, y, w, d.shade);
                    span(tile, x + 1, y - 1, w / 2, d.light);
                    span(tile, x + i32::from(site.frame), y - 1, 2, d.rim);
                }
            }
        }
        Geode | Sinter => {
            let (x, y) = (rng.n(20) - 2, if site.wall { 2 } else { rng.n(20) });
            if rng.n(if site.wall { 2 } else { 4 }) == 0 {
                stamp(
                    tile,
                    x,
                    y,
                    &[
                        ".........222221....",
                        "......22211001221..",
                        ".....2110333301121.",
                        "...221033101333121.",
                        "..2103310000001321.",
                        ".2133100000033131..",
                        ".2130000033343101..",
                        ".2133003333301122..",
                        "..2133330001122....",
                        "...2110011222......",
                        "....12222..........",
                    ],
                    &[d.shade, d.mid, d.light, d.rim, d.accent],
                );
            } else {
                veins(tile, d, rng);
            }
            if stone == Geode && site.wall && rng.n(3) == 0 {
                stamp(
                    tile,
                    x + 6,
                    y + 1,
                    &[
                        "...4...", "..432..", "..432.3", ".323232", "3223121", "..2121.", "...1...",
                    ],
                    &[d.ink, d.shade, d.light, d.rim, d.accent],
                );
            }
            motes(tile, rng, blend(d.accent, d.mid, 90));
        }
        Roots => vines(tile, site, d, rng),
        Fungal => {
            veins(tile, d, rng);
            if (site.wall && rng.n(3) == 0) || rng.n(7) == 0 {
                marks::mushrooms(tile, site);
            }
            motes(tile, rng, blend(d.light, d.accent, 95));
        }
        Earth | Talus => {
            motes(tile, rng, d.light);
            if stone == Talus || site.seed % 5 == 2 {
                for _ in 0..3 {
                    let (x, y) = (rng.n(24) + 1, rng.n(24) + 2);
                    stamp(
                        tile,
                        x,
                        y,
                        &["..33...", ".3223..", "221113.", ".10000."],
                        &[d.ink, d.shade, d.mid, d.light],
                    );
                }
            }
        }
        Sandstone => {
            let height = if site.wall { 15 } else { 30 };
            for i in 1..=2 {
                let y = rng.n(height / 2) + (i - 1) * height / 2;
                let mut x = 0;
                while x < 32 {
                    let w = 3 + rng.n(8);
                    let sy = y + rng.n(3);
                    span(tile, x, sy + 1, w, d.shade);
                    span(tile, x, sy, w, d.light);
                    x += w;
                }
            }
        }
        Basalt | Limestone | Cavern if site.wall => rock_lip(tile, d, rng),
        Basalt | Cavern | Limestone if rng.n(3) == 1 => veins(tile, d, rng),
        Mine if site.wall => motes(tile, rng, d.accent),
        Flagstone | Ashlar | Catacomb | Granite | Ruin | Megalith | Mist | Plaster => {
            let x = rng.n(21) + 2;
            let y = if site.wall { 5 } else { 3 + rng.n(21) };
            if rng.n(if site.wall { 5 } else { 10 }) == 0 {
                // Small lichen clusters catch light along old joints.
                stamp(
                    tile,
                    x,
                    y,
                    &[
                        ".....3.21.",
                        ".23.3211..",
                        "..123223..",
                        "3201221031",
                        ".012100...",
                    ],
                    &[
                        d.ink,
                        blend(d.shade, 0x4d733f, 120),
                        blend(d.light, 0x74884a, 150),
                        blend(d.rim, 0xa5ae5b, 145),
                    ],
                );
            } else if !site.wall && rng.n(6) == 1 {
                stamp(
                    tile,
                    x,
                    y,
                    &[
                        "..221....",
                        "..110.2..",
                        "...0..0..",
                        "21.....21",
                        "0..122.0.",
                        "...000...",
                    ],
                    &[d.ink, d.light, d.rim],
                );
            }
        }
        _ => {}
    }
}

fn rock_lip(tile: &mut Tile, d: Dye, rng: &mut Dice) {
    // Stagger the edges of the ledge into chunky, split rock facets.
    let mut x = -2;
    while x < 32 {
        let w = 6 + rng.n(9);
        let h = 3 + rng.n(8);
        for i in 0..h {
            let cut = (i - (h - 3)).max(0);
            let y = 14 - h + i;
            span(tile, x + cut, y, w - cut * 2, d.shade);
            span(tile, x + cut + 1, y, w - cut * 2 - 2, d.mid);
            span(tile, x + cut + 1, y, 1 + (h - i) / 3, d.light);
            if i == 0 {
                span(tile, x + 1, y, w - 2, d.light);
                span(tile, x + 2, y, w / 3, d.rim);
            }
        }
        x += w;
    }
}

fn veins(tile: &mut Tile, d: Dye, rng: &mut Dice) {
    let (mut x, mut y) = (rng.n(15) + 7, rng.n(17) + 7);
    let direction = if rng.n(2) == 0 { 1 } else { -1 };
    for _ in 0..5 {
        let dx = direction * (rng.n(5) - 1);
        let dy = 1 + rng.n(4);
        line(tile, x + 1, y, dx, dy, d.shade);
        line(tile, x, y, dx, dy, d.light);
        x += dx;
        y += dy;
        if rng.n(2) == 0 {
            line(tile, x, y, -direction * 3, 2, d.light);
        }
    }
}

fn vines(tile: &mut Tile, site: Site, d: Dye, rng: &mut Dice) {
    let trunk = blend(d.mid, 0x935731, 138);
    let bark = blend(d.rim, 0xb48744, 167);
    let (mut x, mut y) = (16, 0);
    let (end_x, end_y) = match rng.n(4) {
        0 if !site.wall => (0, 16),
        1 if !site.wall => (32, 16),
        _ => (16, 32),
    };
    for i in 1..=6 {
        let shift = if i == 6 { 0 } else { rng.n(5) - 2 };
        let dx = (16 + (end_x - 16) * i / 6 - x) + shift;
        let dy = end_y * i / 6 - y + shift;
        line(tile, x + 1, y, dx, dy, d.ink);
        line(tile, x, y, dx, dy, trunk);
        line(tile, x - 1, y, dx, dy, bark);
        if i % 2 == 0 {
            let b = if rng.n(2) == 0 { 5 } else { -6 };
            line(tile, x + 1, y, b, 4, d.shade);
            line(tile, x, y, b, 4, trunk);
            if rng.n(3) != 0 {
                stamp(
                    tile,
                    x + b - 2,
                    y + 1,
                    &["..2..", "121.2", ".0121", "..00."],
                    &[d.shade, 0x507236, 0x86a449],
                );
            }
        }
        x += dx;
        y += dy;
    }
}
