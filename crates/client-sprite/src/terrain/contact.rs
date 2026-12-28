//! Material contacts are cuts between two independently drawn sprites. A
//! ranked shape lets the exposed area follow every percentage from 1 to 99,
//! including a thin rind, without changing the underlying stone as it grows.
use super::brush::{blend, hash};
use super::masonry;
use super::stone::Stone::{self, *};
use super::Site;
use crate::art::Tile;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Contact {
    Ruined,
    Encrusted,
    Veined,
    Layered,
}

impl Contact {
    fn resolve(a: Stone, b: Stone, hint: Option<&str>) -> Self {
        match hint {
            Some("ruined") => Self::Ruined,
            Some("encrusted") => Self::Encrusted,
            Some("veined") => Self::Veined,
            Some("layered") => Self::Layered,
            _ => match (a, b) {
                (Megalith, Earth) | (_, Watercourse | Sewer) => Self::Layered,
                (_, Roots | Talus) => Self::Ruined,
                (_, Ice | Sinter | Fungal) => Self::Encrusted,
                (_, Geode) | (Limestone, Basalt) => Self::Veined,
                (_, Earth | Sandstone) if a.structured() || a == Sewer => Self::Ruined,
                (_, Earth) => Self::Encrusted,
                _ if a.structured() && b.structured() => Self::Layered,
                _ if a.structured() || b.structured() => Self::Ruined,
                _ => Self::Veined,
            },
        }
    }
}

impl Stone {
    fn structured(self) -> bool {
        matches!(
            self,
            Flagstone
                | Mist
                | Ashlar
                | Ruin
                | Megalith
                | Catacomb
                | Granite
                | Iron
                | Planks
                | Plaster
                | Obsidian
                | Sewer
        )
    }
}

pub(super) fn combine(site: Site, a: Stone, b: Stone, percent_b: u8, hint: Option<&str>) -> Tile {
    if a == b {
        return masonry::draw(a, site);
    }
    // The material enum orders foundations before deposits. Inverting the
    // description and complementing its weight must leave the result unchanged.
    let (base, deposit, percent) = if a < b {
        (a, b, percent_b)
    } else {
        (b, a, 100_u8.saturating_sub(percent_b))
    };
    let mut tile = masonry::draw(base, site);
    let top = masonry::draw(deposit, site);
    let style = Contact::resolve(base, deposit, hint);
    let map = ranks(style, site.seed as usize % VARIANTS, site.wall);
    let exposure = (usize::from(percent) * 1024 + 50) / 100;
    let d = deposit.dye();
    for (i, col) in tile.0.iter_mut().enumerate() {
        if usize::from(map[i]) < exposure {
            let upper = i >= 32 && usize::from(map[i - 32]) >= exposure;
            let left = i % 32 != 0 && usize::from(map[i - 1]) >= exposure;
            *col = if upper || left {
                let (hue, power) = match deposit {
                    Watercourse => (d.accent, 72),
                    Geode | Sinter => (d.rim, 105),
                    Ice => (d.rim, 92),
                    _ => (d.rim, if site.wall { 60 } else { 38 }),
                };
                blend(top.0[i], hue, power)
            } else if matches!(deposit, Geode | Sinter)
                && exposure.saturating_sub(usize::from(map[i])) < 75
            {
                blend(top.0[i], d.light, 90)
            } else {
                top.0[i]
            };
        }
    }
    tile
}

const VARIANTS: usize = 24;

fn ranks(style: Contact, variant: usize, wall: bool) -> &'static [u16; 1024] {
    // Bounded, lazily computed, independent of the number of rooms or styles
    // visited. Only walls need a separate vertical stratification pattern.
    static MAPS: [OnceLock<Box<[u16; 1024]>>; 5 * VARIANTS] =
        [const { OnceLock::new() }; 5 * VARIANTS];
    let wall_band = wall && style == Contact::Layered;
    let group = if wall_band { 4 } else { style as usize };
    MAPS[group * VARIANTS + variant].get_or_init(|| {
        let seed = hash(variant as u32);
        let mut order: [(i32, usize); 1024] = std::array::from_fn(|i| {
            let (x, y) = ((i % 32) as i32, (i / 32) as i32);
            let n = noise(x, y, 8, seed);
            let fine = noise(x, y, 4, seed);
            let mass = noise(x, y, 16, seed);
            let point = hash(seed ^ i as u32);
            let rough = (point % 7) as i32 - 3;
            let value = match style {
                Contact::Ruined => {
                    let row = (y + rough / 3 + n / 8).div_euclid(8);
                    let col = (x + rough / 3 + 5 * row + fine / 9).div_euclid(10);
                    let block = hash(seed ^ (row * 10 + col) as u32);
                    (block % 38) as i32 + mass + n / 2 + rough
                }
                Contact::Encrusted => mass + n + fine / 2 + rough,
                Contact::Veined => {
                    let v = if variant & 1 == 0 { y } else { -y };
                    let ridge = (x - v + n / 3 + fine / 9).rem_euclid(32);
                    let seam = (x + v + mass / 3).rem_euclid(32);
                    (ridge - 16).abs().min((seam - 16).abs() + 5) * 4 + rough + mass / 3
                }
                Contact::Layered if wall_band => -2 * y + n / 2 + fine / 4 + rough / 2,
                Contact::Layered => mass + noise(x / 2, y, 8, seed) + n / 2 + fine / 6 + rough / 2,
            };
            (value * 256 + (point % 256) as i32, i)
        });
        order.sort_unstable();
        let mut rank = [0; 1024];
        for (level, (_, i)) in order.into_iter().enumerate() {
            rank[i] = level as u16;
        }
        Box::new(rank)
    })
}

/// Integer value noise. Keep the broader banks soft at the edges and vary
/// their grain by cell, independent of the observer's current position.
fn noise(x: i32, y: i32, size: i32, seed: u32) -> i32 {
    let sample = |u: i32, v: i32| {
        let (u, v) = (u % (32 / size), v % (32 / size));
        let key = (u + v * 16 + size) as u32;
        let n = (hash(seed ^ key) % 64) as i32 - 32;
        if u == 0 || v == 0 {
            n / 3 + (hash(key) % 16) as i32 - 8
        } else {
            n
        }
    };
    let (u, v) = (x / size, y / size);
    let (dx, dy) = (x % size, y % size);
    let row = |r| sample(u, r) * (size - dx) + sample(u + 1, r) * dx;
    (row(v) * (size - dy) + row(v + 1) * dy) / (size * size)
}
