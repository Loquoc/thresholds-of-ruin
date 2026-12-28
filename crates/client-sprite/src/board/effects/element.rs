//! Bright cores for disclosed elements. Keep the same silhouette on a moving
//! bolt and a contact flash. A visual alone says nothing about damage.
use crate::canvas::{Canvas, Rect};
use tor_protocol::EffectVisual;

const FLAME: [&[u8; 13]; 13] = [
    b".......s.....",
    b"......sm.....",
    b".....smhs..m.",
    b"...s.smhs....",
    b"..smsmhhms..s",
    b"..smhh*hms.ms",
    b".smhhh**hssms",
    b".smh***hhmhms",
    b"smhh***hhhmms",
    b"smhh*****hmms",
    b".smhh***hhms.",
    b"..smmhhhmms..",
    b"....ssssss...",
];

const FROST: [&[u8; 13]; 13] = [
    b"......m......",
    b"....m.h.m....",
    b".h...h*h...h.",
    b"...m..h..m...",
    b".m.hh.h.hh.m.",
    b"..hhh***hhh..",
    b"mhh*******hhm",
    b"..hhh***hhh..",
    b".m.hh.h.hh.m.",
    b"...m..h..m...",
    b".h...h*h...h.",
    b"....m.h.m....",
    b"......m......",
];

const SPARKS: [&[u8; 13]; 13] = [
    b"........mhhm.",
    b"..h....mh*ms.",
    b"...m..mh*ms..",
    b".....mh*ms..h",
    b"....mh*hms...",
    b".m.mh***hhms.",
    b"..mh*****hms.",
    b".smhh****ms..",
    b"....smh*ms.h.",
    b"....smhms..m.",
    b".h.smhms.....",
    b"..smhms...h..",
    b"..smms.......",
];

/// Paint only the material the player was actually shown. The caller owns the
/// light, footprint and travel. No part of this drawing samples another cell.
pub(super) fn draw(
    c: &mut Canvas,
    center: (i32, i32),
    radius: i32,
    visual: EffectVisual,
    phase: i32,
) -> bool {
    use EffectVisual::*;
    let (rows, palette) = match visual {
        Flame => (&FLAME, [0x99273e, 0xf3502f, 0xffae38, 0xfff6b6]),
        Frost => (&FROST, [0x414991, 0x58aceb, 0x9deeff, 0xf4ffff]),
        Sparks => (&SPARKS, [0x973d39, 0xfb9433, 0xffdb4b, 0xffffdd]),
        Neutral | Vapor | Radiance => return false,
    };
    let side = radius * 2 + 1;
    let edge = |i| (i * side + 6) / 13 - radius;
    let flicker = [0, -1, 0, 1][(phase / 2 % 4) as usize];
    for (j, row) in rows.iter().enumerate() {
        let j = j as i32;
        let top = edge(j);
        let height = edge(j + 1) - top;
        if height == 0 {
            continue;
        }
        // The flame's tips lean over the hot center. Ice and lightning stay
        // angular while a glint travels across the shards and sparks.
        let lean = if visual == Flame && j < 5 {
            flicker * (5 - j) / 4
        } else {
            0
        };
        for (i, &pixel) in row.iter().enumerate() {
            let i = i as i32;
            let level = match pixel {
                b's' => 0,
                b'm' => 1,
                b'h' if (i + j + phase) % 7 != 0 => 2,
                b'h' | b'*' => 3,
                _ => continue,
            };
            let left = edge(i);
            let width = edge(i + 1) - left;
            if width > 0 {
                c.fill(
                    Rect::new(center.0 + left + lean, center.1 + top, width, height),
                    palette[level],
                );
            }
        }
    }
    true
}
