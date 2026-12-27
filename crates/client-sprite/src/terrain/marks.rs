//! Decorative details only. No feature here doubles as a pickup, trap or door.
use super::brush::{blend, halo, line, rect, span, stamp, Dice};
use super::stone::Dye;
use super::Site;
use crate::art::Tile;

pub(super) fn draw(tile: &mut Tile, site: Site, d: Dye, mark: &str) {
    let mut rng = Dice(site.seed ^ 0x6cfa_a549);
    let (x, y) = (4 + rng.n(14), if site.wall { 6 } else { 3 + rng.n(16) });
    let dark = blend(d.shade, d.ink, 95);
    let bright = if site.wall {
        blend(d.light, d.rim, 95)
    } else {
        blend(d.mid, d.light, 145)
    };
    let pattern = super::ancestor(tor_protocol::VocabularyAxis::Pattern, mark);
    match pattern {
        "relief.incised" => {
            // Faint corner cuts leave the original paving visible. A complete
            // raised square looks too much like a pressure plate.
            let width = 5 + rng.n(7);
            let low = blend(d.mid, d.shade, 205);
            let high = blend(d.mid, d.light, 70);
            for (px, py, u, v) in [
                (3, 3, 1, 1),
                (28, 3, -1, 1),
                (3, 28, 1, -1),
                (28, 28, -1, -1),
            ] {
                line(tile, px, py, width * u, 0, low);
                line(tile, px, py + 1, width * u, 0, high);
                line(tile, px, py, 0, width * v, low);
                line(tile, px + 1, py, 0, width * v, high);
                tile.put(px + 3 * u, py + 3 * v, low);
                tile.put(px + 3 * u, py + 3 * v + 1, high);
            }
        }
        "relief.panel" | "relief.coffer" | "relief.niche" => {
            let (top, h) = if site.wall { (3, 11) } else { (4, 24) };
            let inset = if pattern == "relief.niche" { 9 } else { 4 };
            let width = 32 - inset * 2;
            rect(tile, inset, top + 1, width, h, bright);
            rect(tile, inset, top, width, h, dark);
            let fill = if pattern == "relief.niche" {
                d.shade
            } else {
                d.mid
            };
            rect(tile, inset + 1, top + 1, width - 2, h - 2, fill);
            if pattern == "relief.niche" {
                stamp(
                    tile,
                    12,
                    top + 2,
                    &[
                        "..1111..", ".122221.", "12100121", "22000022", "21000012", "21000012",
                        "12222221",
                    ],
                    &[d.ink, d.mid, d.light],
                );
            } else {
                span(tile, inset + 3, top + 3, width - 6, d.light);
                span(tile, inset + 3, top + h - 4, width - 6, d.shade);
                for p in [inset + 2, inset + width - 3] {
                    rect(tile, p, top + 3, 1, h - 6, d.shade);
                    tile.put(p, top + 2, bright);
                }
            }
        }
        "relief.star_lozenge" | "relief.spiral" => {
            let star = [
                ".....0.....",
                "....030....",
                "...02320...",
                "..0113110..",
                ".021242120.",
                "03334243330",
                ".021242120.",
                "..0113110..",
                "...02320...",
                "....030....",
                ".....0.....",
            ];
            let spiral = [
                "..0000000..",
                ".033333330.",
                "0300000030.",
                "0303333030.",
                "0303003030.",
                "0303033030.",
                "0303000030.",
                "0303333330.",
                "030000000..",
                ".0333333330",
                "..00000000.",
            ];
            stamp(
                tile,
                10,
                if site.wall { 3 } else { 10 },
                if pattern == "relief.spiral" {
                    &spiral
                } else {
                    &star
                },
                &[dark, d.shade, d.mid, bright, d.accent],
            );
        }
        "relief.rivets" => {
            for (x, y) in [
                (3, 3),
                (26, 3),
                (3, if site.wall { 11 } else { 26 }),
                (26, if site.wall { 11 } else { 26 }),
            ] {
                stamp(
                    tile,
                    x,
                    y,
                    &[".2.", "210", ".0."],
                    &[d.ink, d.accent, d.rim],
                );
            }
        }
        "relief.grate" if !site.wall => {
            // A shallow runnel inset into the paving. The narrow profile
            // and shaded iron leave most of the underlying material visible.
            let iron = blend(d.mid, d.light, 76);
            let recess = blend(d.shade, d.ink, 98);
            span(tile, 7, 11, 18, d.shade);
            rect(tile, 6, 12, 20, 8, recess);
            for x in (7..25).step_by(3) {
                rect(tile, x, 12, 2, 8, d.mid);
                rect(tile, x, 13, 1, 6, iron);
            }
            span(tile, 7, 19, 18, d.shade);
            span(tile, 7, 20, 18, iron);
        }
        "relief.grate" => {
            rect(tile, 5, 6, 22, 21, d.light);
            rect(tile, 6, 6, 20, 20, d.ink);
            for x in (8..25).step_by(3) {
                rect(tile, x, 7, 2, 18, d.shade);
                rect(tile, x, 7, 1, 17, d.light);
            }
            for y in [10, 20] {
                span(tile, 6, y, 20, d.mid);
                span(tile, 6, y + 1, 20, d.shade);
            }
        }
        "relief.beams" => {
            for (px, py, w, h) in [(3, 2, 5, 27), (24, 2, 5, 27), (1, 3, 30, 5)] {
                rect(tile, px, py, w, h, 0x211b28);
                rect(tile, px + 1, py + 1, w - 2, h - 2, 0x694031);
                span(tile, px + 1, py + 1, w - 2, 0xad764a);
                rect(tile, px + 1, py + 1, 1, h - 2, 0x976244);
            }
            for x in [5, 26] {
                tile.put(x, 5, 0xd5b179);
            }
        }
        "relief.roots" => {
            let mut px = 6 + rng.n(18);
            for i in 0..6 {
                let py = i * 5;
                let dx = (rng.n(10) - 5).clamp(-px, 31 - px);
                for (offset, color) in [(2, d.ink), (1, 0x51332c), (0, 0x855236), (-1, 0xb38146)] {
                    line(tile, px + offset, py, dx, 5, color);
                }
                if i % 2 == 1 {
                    let b = if px < 16 { 7 } else { -7 };
                    line(tile, px + 1, py, b, 3, d.ink);
                    line(tile, px, py, b, 3, 0x98653f);
                    line(tile, px + b, py + 3, b / 2, 4, 0x875935);
                    leaves(tile, px + b - 2, py + 1, d);
                }
                px += dx;
            }
        }
        "relief.columns" | "relief.flowstone" | "relief.ribs" => {
            let mut x = 1;
            while x < 29 {
                let w = 3 + rng.n(6);
                let drop = 5 + rng.n(10);
                rect(tile, x, 2, w, drop, d.shade);
                rect(tile, x + 1, 2, w - 2, drop, d.mid);
                rect(tile, x + 1, 3, 1, drop - 1, d.light);
                span(tile, x + 1, 2, w - 2, bright);
                if pattern == "relief.flowstone" {
                    rect(tile, x + 1, drop + 2, 1, rng.n(4) + 1, d.light);
                }
                x += w;
            }
        }
        "relief.ropy" | "cover.sand_drift" => {
            for row in 0..3 {
                let px = x - 2 + row;
                let py = y + row * 3;
                let len = 4 + rng.n(6);
                span(tile, px, py, len, d.shade);
                span(tile, px, py - 1, len, blend(d.mid, d.light, 97));
                line(tile, px + len, py, 5, -3, d.shade);
                line(tile, px + len, py - 1, 5, -3, blend(d.mid, d.light, 97));
            }
        }
        "relief.strata_ledge" | "mark.band" => {
            let n = if pattern == "mark.band" { 1 } else { 3 };
            for row in 0..n {
                let mut y = 3 + rng.n(5) + row * 10;
                let mut x = 0;
                while x < 32 {
                    let width = 3 + rng.n(8);
                    span(tile, x, y + 1, width, d.shade);
                    span(tile, x, y, width, d.light);
                    span(tile, x + 1, y, width / 3, bright);
                    y += rng.n(3) - 1;
                    x += width;
                }
            }
        }
        "mark.stain" | "mark.scorch" | "formation.lava_drip" => {
            let stain = if pattern == "mark.scorch" {
                d.ink
            } else {
                blend(d.shade, 0xa14e30, 124)
            };
            for i in 0..6 {
                rect(tile, x + i, y, 2, 2 + rng.n(8), stain);
            }
            span(tile, x, y, 6, d.shade);
            span(tile, x + 1, y + 1, 2, d.light);
        }
        "mark.wear" => {
            let shade = blend(d.shade, d.mid, 112);
            for _ in 0..5 {
                let px = x + rng.n(9);
                let py = y + rng.n(5);
                span(tile, px, py, 2 + rng.n(3), shade);
                tile.put(px + 1, py + 1, d.mid);
            }
        }
        "mark.tool" => {
            for i in 0..3 {
                let len = 1 + rng.n(4);
                line(tile, x + i * 3, y, -(len / 2), len, d.shade);
                line(tile, x + i * 3 + 1, y, -(len / 2), len, d.light);
            }
        }
        "cover.growth" => {
            for i in 0..3 {
                leaves(tile, x + i * 4 - 2, y + rng.n(6), d);
            }
        }
        "cover.ash" | "cover.frost" | "cover.scatter" => {
            let fleck = if pattern == "cover.frost" {
                0xaad9eb
            } else {
                bright
            };
            for _ in 0..12 {
                let (px, py) = (x + rng.n(11) - 1, y + rng.n(8) - 1);
                tile.put(px, py + 1, d.shade);
                span(tile, px, py, 1 + rng.n(2), fleck);
            }
        }
        "formation.amethyst" | "formation.crystal" | "formation.ice_spire" => {
            let palette = if pattern == "formation.amethyst" {
                [0x302249, 0x61357f, 0x9c61be, 0xd0a7ee, 0xffe6fe]
            } else {
                [0x17334d, 0x2c6181, 0x509bad, 0x8cddda, 0xe2faf9]
            };
            halo(tile, x + 4, y + 5, palette[2]);
            stamp(
                tile,
                x,
                y,
                &[
                    "....3......",
                    "...432.....",
                    "...321...3.",
                    ".3.321..32.",
                    ".23321.431.",
                    "..23212310.",
                    "..13212100.",
                    "..01321023.",
                    ".012321310.",
                    "..0011000..",
                ],
                &palette,
            );
        }
        "formation.icicle"
        | "formation.stalactite"
        | "formation.stalagmite"
        | "formation.spire" => {
            let dir = if matches!(pattern, "formation.icicle" | "formation.stalactite") {
                1
            } else {
                -1
            };
            for (px, h) in [
                (x, 4 + rng.n(3)),
                (x + 4, 7 + rng.n(4)),
                (x + 8, 3 + rng.n(3)),
            ] {
                for i in 0..h {
                    let r = (h - i + 1) / 3;
                    let row = y + if dir > 0 { i } else { 9 - i };
                    span(tile, px - r, row, 2 * r + 1, d.ink);
                    span(tile, px - r, row, 2 * r, d.shade);
                    span(tile, px - r, row, r + 1, d.mid);
                    tile.put(px - r, row, d.light);
                    if i >= h - 2 {
                        tile.put(px - r, row, d.rim);
                    }
                }
            }
        }
        "formation.rubble" => {
            for _ in 0..4 {
                let (px, py) = (x + rng.n(12) - 2, y + rng.n(8));
                stamp(
                    tile,
                    px,
                    py,
                    &[".22..", "21110", ".000."],
                    &[d.ink, d.mid, d.light],
                );
            }
        }
        _ => {}
    }
}

fn leaves(tile: &mut Tile, x: i32, y: i32, d: Dye) {
    stamp(
        tile,
        x,
        y,
        &[
            "...3...", ".321.2.", "..21321", "132123.", ".01210.", ".10.0..",
        ],
        &[d.ink, blend(d.shade, 0x32613e, 120), 0x608043, 0x96ac53],
    );
}

pub(super) fn mushrooms(tile: &mut Tile, site: Site) {
    let x = 3 + (site.seed % 12) as i32;
    let y = if site.wall { 5 } else { 10 };
    let bright = [0xb4f6d9, 0xe1ffe2, 0xc4ffdd, 0x96dcc3][usize::from(site.frame)];
    halo(tile, x + 6, y + 4, 0x43dbb5);
    stamp(
        tile,
        x,
        y,
        &[
            "....3333......",
            "...343233.....",
            "..33333221....",
            "..11222111....",
            "....233.....3.",
            ".....32....343",
            "..33332...2331",
            ".342321....22.",
            "..11232....2..",
            "...2032...12..",
            "...21321112...",
            "..01121110....",
        ],
        &[0x102129, 0x175154, 0x38a293, 0x67e6bc, bright],
    );
}
