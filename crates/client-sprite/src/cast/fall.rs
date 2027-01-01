//! A fall reuses the rendered pixel silhouette, including any visible gear.
//! All profiles share the same floor anchor and inverse nearest-neighbor
//! sampling. They differ only in the authored resting angle and projection.
use super::{Tile, EDGE};

#[derive(Clone, Copy)]
pub(super) enum Layout {
    Upright,
    Broad,
    Trailing,
}

impl Layout {
    fn rest(self) -> (f32, f32) {
        match self {
            Self::Upright => (90.0, 0.72),
            Self::Broad => (35.0, 0.72),
            Self::Trailing => (53.0, 0.63),
        }
    }
}

pub(super) const LAST: u8 = 6;
pub(super) const FLOOR: i32 = 28;

pub(super) fn pose(tile: &Tile, layout: Layout, phase: u8, left: bool) -> Tile {
    if phase == 0 {
        return tile.clone();
    }
    let progress = f32::from(phase.min(LAST)) / f32::from(LAST);
    let t = progress * progress * (3.0 - 2.0 * progress);
    let (angle, depth) = layout.rest();
    let sign = if left { -1.0 } else { 1.0 };
    let (sin, cos) = (sign * angle.to_radians() * t).sin_cos();
    let squash = 1.0 + (depth - 1.0) * t;

    // Project actual opaque pixel centers, not the empty corners of the
    // source bounding rectangle. A long or irregular body otherwise loses
    // much of its recognizable silhouette to unnecessary downscaling.
    let mut min_x = EDGE as f32;
    let mut max_x = -1.0_f32;
    let mut max_y = -1.0_f32;
    let mut lo = [f32::INFINITY; 2];
    let mut hi = [f32::NEG_INFINITY; 2];
    for (i, &pixel) in tile.0.iter().enumerate() {
        if pixel == 0 {
            continue;
        }
        let x = (i % EDGE) as f32;
        let y = (i / EDGE) as f32;
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
        let rotated = [cos * x - sin * y, sin * x + cos * y];
        for (axis, value) in rotated.into_iter().enumerate() {
            lo[axis] = lo[axis].min(value);
            hi[axis] = hi[axis].max(value);
        }
    }
    if max_x < min_x {
        return Tile::default();
    }
    let cx = (min_x + max_x) * 0.5;
    let rx = (lo[0] + hi[0]) * 0.5;
    let ry = (lo[1] + hi[1]) * 0.5;
    // Nearest-neighbor samples the whole unit square surrounding each
    // center, so include that square's projected extent in the fit.
    let pixel_extent = sin.abs() + cos.abs();
    let w = hi[0] - lo[0] + pixel_extent;
    let h = (hi[1] - lo[1] + pixel_extent) * squash;
    let fit = 1.0_f32
        .min((EDGE as f32 - 2.0) / w)
        .min((FLOOR as f32 + 1.0) / h);
    let bottom = max_y + (FLOOR as f32 - max_y) * t;
    let tx = cx + ((EDGE as f32 - 1.0) * 0.5 - cx) * t;
    let ty = bottom - (h * fit - 1.0) * 0.5;

    // Unchanged integer source pixels are sampled into the destination;
    // no interpolation colors or alpha holes are introduced.
    let mut out = Tile::default();
    for (i, pixel) in out.0.iter_mut().enumerate() {
        let x = (i % EDGE) as f32;
        let y = (i / EDGE) as f32;
        let dx = (x - tx) / fit + rx;
        let dy = (y - ty) / (fit * squash) + ry;
        let sx = (cos * dx + sin * dy).round() as i32;
        let sy = (-sin * dx + cos * dy).round() as i32;
        if (0..EDGE as i32).contains(&sx) && (0..EDGE as i32).contains(&sy) {
            *pixel = tile.0[sy as usize * EDGE + sx as usize];
        }
    }
    // A slanted sprite rarely occupies the corners of its bounding box.
    // Anchor the actual sampled silhouette, not those empty corners.
    if let (Some(first), Some(last)) = (
        out.0.iter().position(|&pixel| pixel != 0),
        out.0.iter().rposition(|&pixel| pixel != 0),
    ) {
        let top = first / EDGE;
        let foot = last / EDGE;
        let row = (bottom.round() as usize).max(foot - top).min(EDGE - 1);
        if row > foot {
            let shift = (row - foot) * EDGE;
            out.0.copy_within(..EDGE * EDGE - shift, shift);
            out.0[..shift].fill(0);
        } else if row < foot {
            let shift = (foot - row) * EDGE;
            out.0.copy_within(shift.., 0);
            out.0[EDGE * EDGE - shift..].fill(0);
        }
    }
    out
}
