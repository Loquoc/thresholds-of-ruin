//! Cosmetic variation on the plain tunic and hood. The same fabric follows a
//! figure through every pose. Equipment and declared uniforms keep their dyes.
use super::{Actor, CreatureModel, Tile, EDGE};

// Four shades from shadow to highlight on the source sheets.
const TUNIC: [u32; 4] = [0x163552, 0x12606d, 0x1b9291, 0x53d5b7];
const MANTLE: [u32; 4] = [0x343453, 0x465575, 0x748cb2, 0xa8c8d2];
const CLOTH: [[u32; 4]; 8] = [
    [0x244153, 0x347f84, 0x60bdb1, 0xacedd2],
    [0x4b304a, 0x965375, 0xd58a9a, 0xffd1b5],
    [0x503841, 0x9d663d, 0xd79f55, 0xffdb8a],
    [0x29403e, 0x577a52, 0x92b964, 0xdde69d],
    [0x382f5c, 0x715b99, 0xb595d6, 0xe7c9ee],
    [0x532f3b, 0xac5c46, 0xde8957, 0xffc491],
    [0x2e3b5a, 0x50749f, 0x81b1d5, 0xc7e6e5],
    [0x3b3947, 0x726f74, 0xb5aa98, 0xede2be],
];
const THREAD: [u32; 4] = [0xffdf89, 0xaeefe4, 0xf8c6bb, 0xdbccff];

pub(super) fn paint(tile: &mut Tile, actor: &Actor) {
    if actor.is_self || actor.wearing.guard_livery.is_some() {
        return;
    }
    paint_body(tile, actor.model, actor.appearance_seed);
}

// The same cosmetic hash as the 3D figures. Only the shared appearance
// participates, so changing observers or allegiance never changes a dye.
pub(super) fn design(seed: tor_protocol::AppearanceSeed) -> u64 {
    seed.to_string()
        .bytes()
        .fold(1469598103934665603u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(1099511628211)
        })
}

pub(super) fn paint_body(
    tile: &mut Tile,
    model: CreatureModel,
    seed: Option<tor_protocol::AppearanceSeed>,
) {
    use CreatureModel::{Human, Humanoid, Placeholder};
    let source = match model {
        Human => TUNIC,
        Humanoid | Placeholder => MANTLE,
        _ => return,
    };
    let Some(seed) = seed else { return };
    let design = design(seed);
    let cloth = CLOTH[(design >> 48 & 7) as usize];
    let thread = THREAD[(design >> 32 & 3) as usize];
    // The first gold eye moves with the hood. Anchor the seam to it before
    // mirroring or equipping the figure and only ever stitch on cloth.
    let eye = if model == Placeholder {
        tile.0.iter().position(|&p| p == 0xffed98)
    } else {
        None
    };
    for (i, pixel) in tile.0.iter_mut().enumerate() {
        if let Some(shade) = source.iter().position(|&original| original == *pixel) {
            *pixel = if eye.is_some_and(|at| stitch(at, i, design >> 36 & 3)) {
                thread
            } else {
                cloth[shade]
            };
        }
    }
}

fn stitch(eye: usize, i: usize, motif: u64) -> bool {
    // Twice the distance to the centre between the two eyes.
    let dx = (2 * (i % EDGE)).abs_diff(2 * (eye % EDGE) + 1);
    let dy = (eye / EDGE).saturating_sub(i / EDGE);
    match motif {
        0 => dx == 1 && (3..=6).contains(&dy),
        1 => dx <= 7 && dy == 3,
        2 => matches!((dx, dy), (1, 3) | (3, 4) | (5, 5)),
        _ => dx == 5 && (3..=5).contains(&dy),
    }
}
