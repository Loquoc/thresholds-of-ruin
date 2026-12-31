//! Software drawing primitives shared by the window, mobile surface and test frames.
use crate::art::Tile;
use fontdue::{Font, FontSettings, Metrics};
use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;

pub const GOLD: u32 = 0xf1c879;
pub const LIGHT: u32 = 0xffefcd;
pub const MUTED: u32 = 0xa3b9c1;
pub const INK: u32 = 0x080d1a;
pub const SEA: u32 = 0x69e0cf;
pub const ROSE: u32 = 0xff8871;
pub const EDGE: u32 = 0x526378;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn inset(self, n: i32) -> Self {
        Self::new(self.x + n, self.y + n, self.w - 2 * n, self.h - 2 * n)
    }
    pub fn center(self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
    pub fn has(self, (x, y): (i32, i32)) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

// Blend with a fixed 8-bit weight (256 is the foreground).
#[inline]
pub fn mix(a: u32, b: u32, t: u32) -> u32 {
    let n = 256 - t;
    ((((a & 0xff00ff) * n + (b & 0xff00ff) * t) >> 8) & 0xff00ff)
        | ((((a & 0x00ff00) * n + (b & 0x00ff00) * t) >> 8) & 0x00ff00)
}
pub struct Picture {
    pub w: usize,
    pub h: usize,
    pub pixels: Vec<u32>,
}
impl Picture {
    pub fn title() -> Self {
        let mut decoder = png::Decoder::new(Cursor::new(include_bytes!("../assets/threshold.png")));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().expect("title illustration");
        let mut data = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut data).unwrap();
        let pixels = data[..info.buffer_size()]
            .chunks_exact(info.color_type.samples())
            .map(|p| u32::from_be_bytes([0, p[0], p[1], p[2]]))
            .collect();
        Self {
            w: info.width as usize,
            h: info.height as usize,
            pixels,
        }
    }
}

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub pixels: Vec<u32>,
    font: Font,
    cache: HashMap<(char, i32), (Metrics, Vec<u8>)>,
}
impl Canvas {
    pub fn new(w: i32, h: i32) -> Self {
        let font = Font::from_bytes(
            include_bytes!("../../client-3d/assets/ui/CrimsonPro.ttf") as &[u8],
            FontSettings::default(),
        )
        .expect("bundled Crimson Pro font");
        Self {
            w,
            h,
            pixels: vec![INK; (w * h) as usize],
            font,
            cache: HashMap::new(),
        }
    }
    pub fn size(&mut self, w: i32, h: i32) {
        self.w = w;
        self.h = h;
        self.pixels.resize((w * h) as usize, INK);
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        Self::save_pixels(path, (self.w, self.h), &self.pixels, false)
    }
    pub(crate) fn save_pixels(
        path: &Path,
        (w, h): (i32, i32),
        pixels: &[u32],
        trace: bool,
    ) -> std::io::Result<()> {
        let file = std::io::BufWriter::new(std::fs::File::create(path)?);
        let mut encoder = png::Encoder::new(file, w as u32, h as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_compression(png::Compression::Fast);
        if trace {
            encoder.set_filter(png::Filter::NoFilter);
        }
        let mut writer = encoder.write_header()?;
        let bytes: Vec<u8> = pixels
            .iter()
            .flat_map(|v| [(v >> 16) as u8, (v >> 8) as u8, *v as u8])
            .collect();
        writer.write_image_data(&bytes)?;
        writer.finish()?;
        Ok(())
    }
    pub fn backdrop(&mut self, picture: &Picture) {
        // Keep the full width and both the menu and lantern in frame.
        let (w, h) = (self.w as usize, self.h as usize);
        let scale = (picture.w as f32 / w as f32).min(picture.h as f32 / h as f32);
        let offset = (picture.w as f32 - w as f32 * scale) * 0.58;
        let top = (picture.h as f32 - h as f32 * scale) * 0.45;
        let xs: Vec<_> = (0..w)
            .map(|x| ((offset + x as f32 * scale) as usize).min(picture.w - 1))
            .collect();
        for (y, row) in self.pixels.chunks_exact_mut(w).enumerate() {
            let at = ((top + y as f32 * scale) as usize).min(picture.h - 1) * picture.w;
            for (x, p) in row.iter_mut().enumerate() {
                let shade = (156 - (x * 300 / w) as i32).max(0);
                *p = mix(picture.pixels[at + xs[x]], 0x030817, shade as u32);
            }
        }
    }
    pub fn fill(&mut self, r: Rect, color: u32) {
        let x = r.x.max(0);
        let end = (r.x + r.w).min(self.w);
        if x >= end {
            return;
        }
        for y in r.y.max(0)..(r.y + r.h).min(self.h) {
            let row = y * self.w;
            self.pixels[(row + x) as usize..(row + end) as usize].fill(color);
        }
    }
    pub fn tint(&mut self, r: Rect, color: u32, t: u32) {
        let x = r.x.max(0);
        let end = (r.x + r.w).min(self.w);
        if x >= end {
            return;
        }
        for y in r.y.max(0)..(r.y + r.h).min(self.h) {
            let row = y * self.w;
            for p in &mut self.pixels[(row + x) as usize..(row + end) as usize] {
                *p = mix(*p, color, t)
            }
        }
    }
    pub fn diamond(&mut self, x: i32, y: i32, r: i32, color: u32) {
        for i in -r..=r {
            let b = r - i.abs();
            self.fill(Rect::new(x - b, y + i, 2 * b + 1, 1), color)
        }
    }
    pub fn ellipse(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32, opacity: u32) {
        for i in -h..=h {
            let dx = (w as f32 * (1. - (i as f32 / h.max(1) as f32).powi(2)).sqrt()) as i32;
            self.tint(Rect::new(x - dx, y + i, dx * 2 + 1, 1), color, opacity)
        }
    }
    pub fn tile(&mut self, tile: &Tile, r: Rect) {
        self.paint(tile, r, 0, 0)
    }
    /// Nearest-neighbor scaling into exactly the physical rectangle used by hit testing.
    pub fn blit(&self, buffer: &mut [u32], stride: usize, view: Rect) {
        let (x, y, w, h) = (
            view.x as usize,
            view.y as usize,
            view.w as usize,
            view.h as usize,
        );
        let (width, height) = (self.w as usize, self.h as usize);
        if stride == w && buffer.len() == w * h && (w, h) == (width, height) {
            buffer.copy_from_slice(&self.pixels);
            return;
        }
        if stride != w || buffer.len() != w * h {
            buffer.fill(INK)
        }
        let indices: Vec<_> = (0..w).map(|i| i * width / w).collect();
        for (row, dest) in buffer.chunks_exact_mut(stride).skip(y).take(h).enumerate() {
            let offset = (row * height / h) * width;
            for (dst, &src) in dest[x..x + w].iter_mut().zip(&indices) {
                *dst = self.pixels[offset + src];
            }
        }
    }
    /// A subtle focal light on already illuminated scenery. Distance is
    /// measured from the character in tiles, independent of camera and zoom.
    pub(crate) fn light(&mut self, r: Rect, (cx, cy): (i32, i32)) {
        let radius = r.w.clamp(0, 112) * 6;
        let x0 = r.x.max(0);
        let x1 = (r.x + r.w).min(self.w);
        if radius <= 0 || x1 <= x0 {
            return;
        }
        let limit = radius * radius;
        let step = (1 << 24) / limit;
        for y in r.y.max(0)..(r.y + r.h).min(self.h) {
            let row = y * self.w;
            let dy = cy.abs_diff(y).min(radius as u32) as i32;
            let yy = dy * dy;
            for (x, pixel) in
                (x0..x1).zip(&mut self.pixels[(row + x0) as usize..(row + x1) as usize])
            {
                let dx = cx.abs_diff(x).min(radius as u32) as i32;
                let weight = (((dx * dx + yy).min(limit) * step) >> 16).min(256);
                if weight < 64 {
                    let warm = ((64 - weight) * (64 - weight) / 168) as u32;
                    *pixel = mix(*pixel, 0xffc27a, warm);
                } else {
                    *pixel = mix(*pixel, 0x070d21, ((weight - 64) / 4) as u32);
                }
            }
        }
    }
    pub fn paint(&mut self, tile: &Tile, r: Rect, color: u32, t: u32) {
        let x0 = r.x.max(0);
        let x1 = (r.x + r.w).min(self.w);
        if x0 >= x1 || r.h < 1 {
            return;
        }
        let step = (32 << 16) / r.w;
        for y in r.y.max(0)..(r.y + r.h).min(self.h) {
            let row = y * self.w;
            let src = (((y - r.y) * 32 + 16) / r.h * 32) as usize;
            let mut index = (x0 - r.x) * step + step / 2;
            for pixel in &mut self.pixels[(row + x0) as usize..(row + x1) as usize] {
                let sample = tile.0[src + (index >> 16) as usize];
                if sample != 0 {
                    *pixel = if t == 0 {
                        sample
                    } else {
                        mix(sample, color, t)
                    }
                }
                index += step;
            }
        }
    }
    fn slab(&mut self, r: Rect, color: u32) {
        self.fill(Rect::new(r.x + 4, r.y, r.w - 8, r.h), color);
        self.fill(Rect::new(r.x + 2, r.y + 2, r.w - 4, r.h - 4), color);
        self.fill(Rect::new(r.x, r.y + 4, r.w, r.h - 8), color);
    }
    pub fn panel(&mut self, r: Rect, edge: u32, bg: u32) {
        self.slab(Rect::new(r.x - 1, r.y, r.w + 2, r.h + 3), 0x040812);
        self.slab(r, edge);
        self.slab(r.inset(1), INK);
        self.slab(r.inset(3), bg);
        self.fill(Rect::new(r.x + 5, r.y + 3, r.w - 10, 1), mix(bg, edge, 92));
    }
    pub fn rule(&mut self, x: i32, y: i32, w: i32, color: u32) {
        self.fill(Rect::new(x + 3, y, w - 6, 1), color);
        for p in [x + 3, x + w / 2, x + w - 3] {
            self.diamond(p, y, 3, color)
        }
    }
    fn advance(&self, c: char, size: i32) -> i32 {
        self.font.metrics(c, size as f32).advance_width.round() as i32
    }
    pub fn measure(&self, text: &str, size: i32) -> i32 {
        text.chars().map(|c| self.advance(c, size)).sum()
    }
    pub fn wrap(&self, text: &str, size: i32, max: i32) -> Vec<String> {
        let mut lines = vec![];
        for paragraph in text.lines() {
            let mut line = String::new();
            let mut width = 0;
            for word in paragraph.split_whitespace() {
                if width > 0 {
                    if width + self.advance(' ', size) + self.measure(word, size) > max {
                        lines.push(std::mem::take(&mut line));
                        width = 0;
                    } else {
                        line.push(' ');
                        width += self.advance(' ', size);
                    }
                }
                for c in word.chars() {
                    let next = self.advance(c, size);
                    if width + next > max && width > 0 {
                        lines.push(std::mem::take(&mut line));
                        width = 0;
                    }
                    line.push(c);
                    width += next;
                }
            }
            lines.push(line);
        }
        lines
    }
    pub fn fit(&self, text: &str, size: i32, max: i32) -> String {
        if self.measure(text, size) <= max {
            return text.into();
        }
        let mut w = self.advance('…', size);
        let mut shortened = String::new();
        for c in text.chars() {
            w += self.advance(c, size);
            if w > max {
                break;
            }
            shortened.push(c)
        }
        shortened.push('…');
        shortened
    }
    /// y is the optical centre of a single line.
    pub fn text(&mut self, x: i32, y: i32, text: &str, size: i32, color: u32) {
        let mut x = x;
        let y = y + size * 3 / 10;
        for c in text.chars() {
            if x >= self.w {
                break;
            }
            if self.cache.len() > 4096 {
                self.cache.clear()
            }
            let (m, bitmap) = self
                .cache
                .entry((c, size))
                .or_insert_with(|| self.font.rasterize(c, size as f32));
            let (left, top) = (x + m.xmin, y - m.ymin - m.height as i32);
            for j in 0..m.height {
                let b = top + j as i32;
                if !(0..self.h).contains(&b) {
                    continue;
                }
                for i in 0..m.width {
                    let a = left + i as i32;
                    if !(0..self.w).contains(&a) {
                        continue;
                    }
                    let opacity = bitmap[j * m.width + i] as u32;
                    if opacity == 0 {
                        continue;
                    }
                    let p = &mut self.pixels[(b * self.w + a) as usize];
                    *p = mix(*p, color, opacity);
                }
            }
            x += m.advance_width.round() as i32;
        }
    }
    pub fn line(&mut self, x: i32, y: i32, text: &str, size: i32, color: u32, max: i32) {
        self.text(x, y, &self.fit(text, size, max), size, color);
    }
    pub fn centered(&mut self, x: i32, y: i32, text: &str, size: i32, color: u32, max: i32) {
        let label = self.fit(text, size, max);
        self.text(x - self.measure(&label, size) / 2, y, &label, size, color)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn warm_center_moves_with_the_board_and_only_tints_the_requested_tile() {
        let mut c = Canvas::new(120, 120);
        c.pixels.fill(0x606060);
        c.light(Rect::new(10, 14, 32, 32), (26, 30));
        assert_ne!(c.pixels[26 + 30 * 120], 0x606060);
        assert_eq!(c.pixels[9 + 30 * 120], 0x606060);
        c.light(Rect::new(56, 14, 32, 32), (72, 30));
        assert_eq!(c.pixels[26 + 30 * 120], c.pixels[72 + 30 * 120]);
        c.light(Rect::new(-22, -14, 32, 32), (3, 4));
        assert_eq!(c.pixels[119], 0x606060);
    }
    #[test]
    fn scaled_surface_and_finger_use_the_same_pixels_even_with_system_bars() {
        let mut c = Canvas::new(7, 5);
        for (i, p) in c.pixels.iter_mut().enumerate() {
            *p = i as u32
        }
        let mut dest = vec![0; 20 * 15];
        let r = Rect::new(2, 2, 15, 10);
        c.blit(&mut dest, 20, r);
        for y in 0..15 {
            for x in 0..20 {
                let pos = crate::touch::logical(r, (7, 5), (x as f64, y as f64));
                let expected = if r.has((x, y)) {
                    (pos.0 + 7 * pos.1) as u32
                } else {
                    INK
                };
                assert_eq!(dest[(x + y * 20) as usize], expected);
            }
        }
    }
    #[test]
    fn clips_at_each_edge_without_wrapping_onto_adjacent_rows() {
        let mut c = Canvas::new(10, 10);
        let t = Tile([GOLD; 1024]);
        for r in [Rect::new(-17, -17, 20, 20), Rect::new(7, 7, 22, 22)] {
            c.tile(&t, r)
        }
        assert_eq!(c.pixels.iter().filter(|&&p| p == GOLD).count(), 18);
        c.tile(&Tile::default(), Rect::new(0, 0, 10, 10));
        assert_eq!(c.pixels[0], GOLD);
        assert_eq!(mix(GOLD, INK, 256), INK);
    }
    #[test]
    fn compact_text_wraps_long_words_and_remains_unicode_safe() {
        let c = Canvas::new(80, 100);
        let text = "Lost Éclair · lanternlight";
        let lines = c.wrap(text, 22, 58);
        assert!(lines.iter().all(|s| c.measure(s, 22) <= 58));
        assert_eq!(lines.join("").replace(' ', ""), text.replace(' ', ""));
        assert!(c.fit(text, 22, 58).ends_with('…'));
    }
}
