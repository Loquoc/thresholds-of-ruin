//! One original 32-pixel sprite. Zero is transparent, other pixels are RGB.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile(pub [u32; 1024]);
impl Default for Tile {
    fn default() -> Self {
        Self([0; 1024])
    }
}
impl Tile {
    pub fn put(&mut self, x: i32, y: i32, color: u32) {
        if (0..32).contains(&x) && (0..32).contains(&y) {
            self.0[(y * 32 + x) as usize] = color;
        }
    }
}
