//! The rock's surface noise, baked into repeating textures so the
//! shader reads it instead of hashing it for every pixel.
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

/// Lattice cells along each edge of the lattice texture, one texel each.
pub(super) const LATTICE: usize = 32;
/// Texels along each edge of the sums texture, covering 16 units of noise.
pub(super) const SUMS: usize = 128;
/// The baked slope is divided by this to fit a texel.
pub(super) const SLOPE_RANGE: f32 = 3.0;

/// The rock shader's lattice hash, with the shader's own constants.
#[allow(clippy::approx_constant)]
pub(super) fn hash(p: Vec3) -> f32 {
    let q = (p * 0.318_309_9 + Vec3::new(0.71, 0.113, 0.419)).fract() * 17.0;
    (q.x * q.y * q.z * (q.x + q.y + q.z)).fract()
}

fn byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The hash at each lattice point of the cube.
pub(super) fn lattice() -> Vec<u8> {
    let mut data = Vec::with_capacity(LATTICE * LATTICE * LATTICE);
    for z in 0..LATTICE {
        for y in 0..LATTICE {
            for x in 0..LATTICE {
                data.push(byte(hash(Vec3::new(x as f32, y as f32, z as f32))));
            }
        }
    }
    data
}

/// Every voxel between two lattice planes uses the same two bilinear
/// samples. Expand each plane once, preserving the original x, y, z order
/// of operations so lighting and the quantized slope channels stay identical.
fn add_octave(field: &mut [f32], octave: usize, amplitude: f32) {
    let cells = 16 << octave;
    let offset = Vec3::new(37.0, 11.0, 5.0) * octave as f32;
    let corner =
        |x: usize, y: usize, z: usize| hash(Vec3::new(x as f32, y as f32, z as f32) + offset);
    const PLANE: usize = SUMS * SUMS;
    if cells == SUMS {
        // Every final-octave texel lands exactly on a lattice point.
        for (z, plane) in field.as_chunks_mut::<PLANE>().0.iter_mut().enumerate() {
            for (y, row) in plane.as_chunks_mut::<SUMS>().0.iter_mut().enumerate() {
                for (x, value) in row.iter_mut().enumerate() {
                    *value += amplitude * corner(x, y, z);
                }
            }
        }
        return;
    }

    let spacing = SUMS / cells;
    let axis: [_; SUMS] = std::array::from_fn(|i| {
        let lo = i / spacing;
        let t = (i % spacing) as f32 / spacing as f32;
        (lo, (lo + 1) % cells, t * t * (3.0 - 2.0 * t))
    });
    let mut lattice = vec![0.0; cells * cells];
    let mut expand = |z: usize, plane: &mut [f32]| {
        for (y, row) in lattice.chunks_exact_mut(cells).enumerate() {
            for (x, value) in row.iter_mut().enumerate() {
                *value = corner(x, y, z);
            }
        }
        for (row, &(y0, y1, ty)) in plane.as_chunks_mut::<SUMS>().0.iter_mut().zip(&axis) {
            for (value, &(x0, x1, tx)) in row.iter_mut().zip(&axis) {
                let across =
                    |y: usize| lattice[y * cells + x0] * (1.0 - tx) + lattice[y * cells + x1] * tx;
                *value = across(y0) * (1.0 - ty) + across(y1) * ty;
            }
        }
    };

    let mut near = vec![0.0; PLANE];
    let mut far = vec![0.0; PLANE];
    expand(0, &mut near);
    let first = near.clone();
    for (z, slab) in field.chunks_exact_mut(spacing * PLANE).enumerate() {
        if z + 1 == cells {
            far.copy_from_slice(&first);
        } else {
            expand(z + 1, &mut far);
        }
        // Each slab starts at a knot, so the first spacing weights repeat.
        for (plane, &(_, _, tz)) in slab.as_chunks_mut::<PLANE>().0.iter_mut().zip(&axis) {
            for ((value, &a), &b) in plane.iter_mut().zip(&near).zip(&far) {
                *value += amplitude * (a * (1.0 - tz) + b * tz);
            }
        }
        std::mem::swap(&mut near, &mut far);
    }
}

/// Four octaves of value noise that repeat across the cube, each texel
/// holding the sum and then its slope per unit along x, y and z, divided by
/// [`SLOPE_RANGE`] and centred on a half.
pub(super) fn sums() -> Vec<u8> {
    let mut field = vec![0.0_f32; SUMS * SUMS * SUMS];
    let at = |x: usize, y: usize, z: usize| (z * SUMS + y) * SUMS + x;
    let mut amplitude = 0.5;
    for octave in 0..4_usize {
        add_octave(&mut field, octave, amplitude);
        amplitude *= 0.5;
    }
    let mut data = Vec::with_capacity(field.len() * 4);
    let wrap = |v: usize, d: isize| (v as isize + d).rem_euclid(SUMS as isize) as usize;
    // One texel is an eighth of a unit, so a two-texel difference spans a quarter.
    let slope = |ahead: f32, behind: f32| {
        byte(((ahead - behind) * 4.0 / SLOPE_RANGE).clamp(-1.0, 1.0) * 0.5 + 0.5)
    };
    for z in 0..SUMS {
        for y in 0..SUMS {
            for x in 0..SUMS {
                data.push(byte(field[at(x, y, z)]));
                data.push(slope(
                    field[at(wrap(x, 1), y, z)],
                    field[at(wrap(x, -1), y, z)],
                ));
                data.push(slope(
                    field[at(x, wrap(y, 1), z)],
                    field[at(x, wrap(y, -1), z)],
                ));
                data.push(slope(
                    field[at(x, y, wrap(z, 1))],
                    field[at(x, y, wrap(z, -1))],
                ));
            }
        }
    }
    data
}

fn repeating(edge: usize, data: Vec<u8>, format: TextureFormat) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: edge as u32,
            height: edge as u32,
            depth_or_array_layers: edge as u32,
        },
        TextureDimension::D3,
        data,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        address_mode_w: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    image
}

// The red channel records the distance gap between the
// closest two sites. Retain the world-space weather and warp in the shader.
// Eight cells at 64 samples per cell resolve the narrow quartz highlights.
const CELLS: usize = 8;
const SAMPLES: usize = 64;
const EDGE: usize = CELLS * SAMPLES;

/// Sample the same jitter as nearest_stone in cave.wesl. Wrap the hash
/// coordinates, but keep the actual neighbor on its side of the boundary.
fn sites(x: usize, y: usize) -> [Vec2; 9] {
    std::array::from_fn(|i| {
        let cell = Vec2::new((x + i % 3) as f32, (y + i / 3) as f32) - Vec2::ONE;
        let key = cell.rem_euclid(Vec2::splat(CELLS as f32));
        let jitter = Vec2::new(hash(key.extend(2.0)), hash(key.extend(5.0)));
        cell + Vec2::splat(0.14) + jitter * 0.72
    })
}

// The other three channels share a footprint on upward-facing bedrock.
// Over eight metres these give the original 16, 10.5 and 7.5 cells per metre.
fn floor_channel(pixels: &mut [[u8; 4]], channel: usize, cells: usize) {
    let knots: Vec<_> = (0..cells * cells)
        .map(|i| {
            hash(Vec3::new(
                (i % cells) as f32,
                (i / cells) as f32,
                cells as f32,
            ))
        })
        .collect();
    let axis: [_; EDGE] = std::array::from_fn(|i| {
        let p = (i as f32 + 0.5) * cells as f32 / EDGE as f32;
        let t = p.fract();
        (p as usize, (p as usize + 1) % cells, t * t * (3. - 2. * t))
    });
    for (row, &(y0, y1, v)) in pixels.as_chunks_mut::<EDGE>().0.iter_mut().zip(&axis) {
        for (pixel, &(x0, x1, u)) in row.iter_mut().zip(&axis) {
            let line = |y: usize| knots[y * cells + x0] * (1. - u) + knots[y * cells + x1] * u;
            pixel[channel] = byte(line(y0) * (1. - v) + line(y1) * v);
        }
    }
}

pub(super) fn stone_gaps() -> Image {
    let mut pixels = vec![[0; 4]; EDGE * EDGE];
    for (channel, cells) in [(1, 128), (2, 84), (3, 60)] {
        floor_channel(&mut pixels, channel, cells);
    }
    for y in 0..CELLS {
        for x in 0..CELLS {
            let neighbors = sites(x, y);
            for row in y * SAMPLES..(y + 1) * SAMPLES {
                for col in x * SAMPLES..(x + 1) * SAMPLES {
                    let p = (Vec2::new(col as f32, row as f32) + Vec2::splat(0.5)) / SAMPLES as f32;
                    let mut nearest = f32::INFINITY;
                    let mut second = f32::INFINITY;
                    for site in &neighbors {
                        let d = p.distance_squared(*site);
                        second = second.min(nearest.max(d));
                        nearest = nearest.min(d);
                    }
                    // Both seams fade out before 1/8 of a cell.
                    pixels[row * EDGE + col][0] = byte((second.sqrt() - nearest.sqrt()) * 8.0);
                }
            }
        }
    }
    // The shader shares the lattice's linear, repeating sampler.
    Image::new(
        Extent3d {
            width: EDGE as u32,
            height: EDGE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels.into_flattened(),
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    )
}

pub(super) fn lattice_image() -> Image {
    repeating(LATTICE, lattice(), TextureFormat::R8Unorm)
}

pub(super) fn sums_image() -> Image {
    repeating(SUMS, sums(), TextureFormat::Rgba8Unorm)
}
