//! Transparent travel sprites. Leave an open gateway clear in the middle.
use super::brush::{blend, rect, span, stamp};
use crate::art::Tile;

const INK: u32 = 0x111221;
const STONE: u32 = 0x51566c;
const SHADE: u32 = 0x292a42;
const LIGHT: u32 = 0x8e98a0;
const GLINT: u32 = 0xe5d5ae;
const GOLD: u32 = 0xe5a34b;

pub fn door(open: bool) -> Tile {
    let mut tile = Tile::default();
    let t = &mut tile;
    for side in [2, 25] {
        rect(t, side, 8, 5, 22, INK);
        for y in [9, 16, 23] {
            rect(t, side + 1, y, 3, 6, STONE);
            span(t, side + 1, y, 3, LIGHT);
            rect(t, side + 1, y + 1, 1, 4, LIGHT);
        }
        rect(t, side - 1, 26, 7, 4, INK);
        rect(t, side, 27, 5, 2, STONE);
        span(t, side, 27, 5, LIGHT);
    }
    if open {
        span(t, 7, 29, 18, INK);
        span(t, 7, 28, 18, STONE);
        span(t, 8, 28, 7, LIGHT);
        rect(t, 6, 9, 5, 21, INK);
        rect(t, 7, 10, 5, 18, INK);
        rect(t, 7, 10, 3, 19, 0x80432b);
        rect(t, 7, 10, 1, 18, 0xc27940);
        rect(t, 10, 11, 1, 16, 0xc27940);
        for y in [13, 24] {
            span(t, 7, y, 4, STONE);
            span(t, 7, y + 1, 4, SHADE);
            t.put(8, y, GOLD);
        }
        t.put(11, 19, GOLD);
        t.put(11, 18, GLINT);
    } else {
        rect(t, 6, 6, 20, 24, INK);
        for x in [7, 11, 15, 19, 23] {
            let h = if x == 7 || x == 23 { 21 } else { 23 };
            rect(t, x, 29 - h, 3.min(25 - x), h, 0x99472c);
            rect(t, x, 29 - h, 1, h - 2, 0xd87e3d);
            rect(t, x + 1, 16 + (x % 3), 1, 4, 0x6a2e29);
            t.put(x, 30 - h, 0xffbb63);
        }
        for y in [12, 23] {
            rect(t, 6, y, 20, 3, INK);
            span(t, 7, y, 18, LIGHT);
            span(t, 7, y + 1, 18, STONE);
            for x in [8, 14, 22] {
                t.put(x, y + 1, GLINT);
            }
        }
        stamp(
            t,
            16,
            16,
            &[".0000.", "023320", "012210", "020020", "012210", ".0110."],
            &[INK, 0x8d512f, GOLD, 0xffedac],
        );
    }
    let arch = [
        "...........00000",
        "........00043332",
        "......0044332232",
        ".....04332210221",
        "....043201220000",
        "...043221000....",
        "..0432200.......",
        "..032210........",
        ".0433330........",
        ".0322210........",
        ".0000000........",
    ];
    for (row, line) in arch.into_iter().enumerate() {
        for (x, ink) in line.bytes().enumerate() {
            if ink.is_ascii_digit() {
                let shade = (ink - b'0') as usize;
                t.put(
                    x as i32,
                    row as i32,
                    [INK, SHADE, STONE, LIGHT, GLINT][shade],
                );
                t.put(
                    31 - x as i32,
                    row as i32,
                    [INK, SHADE, STONE, 0x69758b, LIGHT][shade],
                );
            }
        }
    }
    stamp(
        t,
        12,
        0,
        &[
            "00000000", "04433310", ".432321.", ".323221.", "..2311..", "..1111..", "...00...",
        ],
        &[INK, 0x824328, GOLD, 0xffde8a, 0xfff8da],
    );
    tile
}

pub fn stairs(up: bool) -> Tile {
    let mut tile = Tile::default();
    let t = &mut tile;
    for i in 0..5 {
        let y = if up { 8 } else { 4 } + 4 * i;
        let x = if up { 9 - i } else { 5 + i };
        let w = 32 - 2 * x;
        let amount = if up { 22 + 23 * i } else { 30 + 49 * i } as u32;
        let tread = blend(if up { GLINT } else { 0xb8d6dc }, INK, amount);
        let riser = blend(0x8991a0, INK, amount);
        rect(t, x - 3, y - 1, w + 6, 6, INK);
        rect(t, x, y, w, 3, riser);
        span(t, x, y, w, tread);
        span(t, x + w / 2, y + 2, w / 2, blend(riser, INK, 86));
        t.put(x + 3 + (i * 7) % 9, y, riser);
        for end in [x - 2, x + w] {
            rect(t, end, y, 2, 4, SHADE);
            rect(t, end, y, 1, 3, STONE);
            span(t, end, y, 2, LIGHT);
            t.put(end, y, GLINT);
        }
    }
    let chevron = [
        ".....0.....",
        "....020....",
        "...02220...",
        "..0221220..",
        ".022101220.",
        "02210.01220",
        "0110...0110",
        ".00.....00.",
    ];
    let arrow = if up { 0xffce6b } else { 0x88f1f6 };
    for x in [3, 25] {
        stamp(
            t,
            x,
            if up { 24 } else { 2 },
            &[".00.", "0320", "0210", ".00."],
            &[INK, STONE, LIGHT, GLINT],
        );
    }
    for (row, line) in chevron.into_iter().enumerate() {
        let y = if up { 1 + row } else { 30 - row };
        stamp(
            t,
            10,
            y as i32,
            &[line],
            &[INK, blend(INK, arrow, 96), arrow],
        );
    }
    tile
}
