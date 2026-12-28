use crate::art::Tile;

pub(super) fn hash(mut v: u32) -> u32 {
    v ^= v >> 16;
    v = v.wrapping_mul(0x7feb352d);
    v ^= v >> 15;
    v = v.wrapping_mul(0x846ca68b);
    v ^ (v >> 16)
}

pub(super) struct Dice(pub u32);

impl Dice {
    pub fn n(&mut self, scale: i32) -> i32 {
        self.0 = self.0.wrapping_add(0x9e3779b9);
        (hash(self.0) % scale as u32) as i32
    }
}

/// 0 keeps the first color, 256 selects the second.
pub(super) fn blend(a: u32, b: u32, t: u32) -> u32 {
    let s = 256 - t;
    let rb = ((a & 0xff00ff) * s + (b & 0xff00ff) * t) >> 8;
    let g = ((a & 0xff00) * s + (b & 0xff00) * t) >> 8;
    (rb & 0xff00ff) | (g & 0xff00)
}

pub(super) fn tint(tile: &mut Tile, color: u32, amount: u32) {
    for pixel in &mut tile.0 {
        *pixel = blend(*pixel, color, amount);
    }
}

/// A few stepped rings of reflected color preserve the pixel-art palette.
pub(super) fn halo(tile: &mut Tile, x: i32, y: i32, color: u32) {
    for row in (y - 8).max(0)..=(y + 8).min(31) {
        for col in (x - 8).max(0)..=(x + 8).min(31) {
            let distance = (row - y).pow(2) + (col - x).pow(2);
            let amount = match distance {
                0..=9 => 60,
                10..=25 => 38,
                26..=49 => 23,
                50..=64 => 12,
                _ => continue,
            };
            let pixel = &mut tile.0[(row * 32 + col) as usize];
            *pixel = blend(*pixel, color, amount);
        }
    }
}

pub(super) fn span(tile: &mut Tile, x: i32, y: i32, len: i32, color: u32) {
    if (0..32).contains(&y) {
        let i = (32 * y + x.clamp(0, 32)) as usize;
        let end = (32 * y + (x + len).clamp(0, 32)) as usize;
        if i < end {
            tile.0[i..end].fill(color);
        }
    }
}

pub(super) fn rect(tile: &mut Tile, x: i32, y: i32, w: i32, h: i32, color: u32) {
    for row in y..y + h {
        span(tile, x, row, w, color);
    }
}

pub(super) fn line(tile: &mut Tile, x: i32, y: i32, dx: i32, dy: i32, color: u32) {
    let steps = dx.abs().max(dy.abs()).max(1);
    for i in 0..=steps {
        tile.put(x + dx * i / steps, y + dy * i / steps, color);
    }
}

/// Digits index into a small palette, periods leave the underlying tile intact.
pub(super) fn stamp(tile: &mut Tile, x: i32, y: i32, pixels: &[&str], inks: &[u32]) {
    for (row, text) in pixels.iter().enumerate() {
        for (column, index) in text.bytes().enumerate() {
            if index.is_ascii_digit() {
                tile.put(
                    x + column as i32,
                    y + row as i32,
                    inks[(index - b'0') as usize],
                );
            }
        }
    }
}
