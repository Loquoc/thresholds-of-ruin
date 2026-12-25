//! Rock painted once per face instead of once per pixel per frame.
//!
//! The surface recipes in `cave.wesl` read many layers of noise, and one
//! shader holds all of them. A small GPU pays for that in every rock pixel of
//! every frame. Here each face of live terrain owns a square of a shared
//! texture. Its recipe runs there once, at the true world position, so roots,
//! crystals and waterlines still meet the pattern they were built for. The
//! scene then reads the finished color and only adds light.
//!
//! A face keeps its square while its shape stays the same, so walking repaints
//! only what a step reveals.
use super::CaveParams;
use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    mesh::VertexAttributeValues,
    platform::collections::HashMap,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages},
};
use std::hash::{BuildHasher, Hasher};

pub(crate) mod paint;

/// Texels along each edge of the shared texture.
pub(crate) const EDGE: u32 = 4096;
/// Texels along each edge of one face's square.
pub(crate) const SLOT: u32 = 64;
/// Kept clear around each face, so filtering never reads its neighbor.
const MARGIN: f32 = 2.0;
/// How far, in texels, paint runs past a triangle's edges.
const BLEED: f32 = 1.5;
/// Finished color, and the bumped normal with its glow.
pub(crate) const FORMATS: [TextureFormat; 2] =
    [TextureFormat::Rgba8UnormSrgb, TextureFormat::Rgba8Unorm];
/// Never painted. Faces that find no room share it and draw plain rock.
const PLAIN: u16 = 0;
const SLOTS: u32 = (EDGE / SLOT) * (EDGE / SLOT);

/// One vertex of a face as the painter draws it, flat on the texture.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Dab {
    /// Clip coordinates on the shared texture.
    pub at: [f32; 2],
    pub world: [f32; 3],
    pub normal: [f32; 3],
    pub owner: [f32; 2],
    pub mix: [f32; 2],
}

/// Faces of one material waiting for paint.
pub(crate) struct Job {
    pub params: CaveParams,
    pub dabs: Vec<Dab>,
}

/// One rock mesh of a chunk, with the recipe that colors it.
pub(crate) struct Piece<'a> {
    /// Tells the meshes of a chunk apart between rebuilds.
    pub surface: u64,
    pub params: &'a CaveParams,
    pub mesh: &'a mut Mesh,
}

/// Triangles that can lie side by side: one cell, one facing, one recipe.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Face {
    surface: u64,
    cell: IVec3,
    facing: u8,
    /// Cutaway caps, timber and crystal are colored apart from the rock.
    tag: [u8; 2],
}

struct Placed {
    slot: u16,
    shape: u64,
}

pub(crate) struct RockAtlas {
    /// One texture per entry of [`FORMATS`].
    pub images: [Handle<Image>; 2],
    /// The baked noise the recipes read, once it exists.
    pub noise: Option<[Handle<Image>; 3]>,
    free: Vec<u16>,
    chunks: HashMap<IVec3, HashMap<Face, Placed>>,
    /// Taken by the renderer each frame.
    pub(crate) jobs: Vec<Job>,
    hasher: bevy::platform::hash::FixedHasher,
}

impl RockAtlas {
    pub(crate) fn new(images: &mut Assets<Image>) -> Self {
        Self::with_images(FORMATS.map(|format| images.add(blank(format))))
    }

    fn with_images(images: [Handle<Image>; 2]) -> Self {
        Self {
            images,
            noise: None,
            free: (PLAIN + 1..SLOTS as u16).rev().collect(),
            chunks: HashMap::default(),
            jobs: Vec::new(),
            hasher: default(),
        }
    }

    /// Forget every chunk, as when the whole scene is replaced.
    pub(crate) fn clear(&mut self) {
        for (_, faces) in self.chunks.drain() {
            self.free.extend(
                faces
                    .into_values()
                    .map(|placed| placed.slot)
                    .filter(|&slot| slot != PLAIN),
            );
        }
        self.jobs.clear();
    }

    /// Point a rebuilt chunk's meshes at their squares and queue paint for
    /// faces that are new or changed shape. The meshes' second coordinates
    /// carried the blend between two rocks; the painter keeps those, and the
    /// mesh carries its place on the texture instead. `floor` is the height of
    /// the surface the character stands on. Walls between the camera and the
    /// character open above `cut`; triangles there have two added to their
    /// first coordinate, so the shader can drop them whole.
    pub(crate) fn place(
        &mut self,
        chunk: IVec3,
        floor: f32,
        cut: Option<f32>,
        pieces: &mut [Piece],
    ) {
        let mut before = self.chunks.remove(&chunk).unwrap_or_default();
        let mut after = HashMap::default();
        let mut waiting = Vec::new();
        for piece in pieces.iter_mut() {
            if let Some(cut) = cut {
                split_at(piece.mesh, cut);
            }
            self.place_mesh(piece, floor, &mut before, &mut after, &mut waiting);
            if let Some(cut) = cut {
                mark_above(piece.mesh, cut);
            }
        }
        // Unused squares go back only now, so a face that merely moved within
        // the chunk's list still finds its own.
        self.free.extend(
            before
                .into_values()
                .map(|placed| placed.slot)
                .filter(|&slot| slot != PLAIN),
        );
        if !after.is_empty() {
            self.chunks.insert(chunk, after);
        }
        self.jobs.append(&mut waiting);
    }

    fn place_mesh(
        &mut self,
        piece: &mut Piece,
        floor: f32,
        before: &mut HashMap<Face, Placed>,
        after: &mut HashMap<Face, Placed>,
        waiting: &mut Vec<Job>,
    ) {
        let Some(rock) = Rock::read(piece.mesh) else {
            return;
        };
        let mut faces: HashMap<Face, Vec<usize>> = HashMap::default();
        for first in (0..rock.positions.len()).step_by(3) {
            faces
                .entry(rock.face(piece.surface, first))
                .or_default()
                .push(first);
        }
        let mut places = vec![[0.0_f32; 2]; rock.positions.len()];
        let mut dabs = Vec::new();
        for (face, triangles) in faces {
            let chart = Chart::around(&rock, face.facing, &triangles);
            let shape = rock.shape(&self.hasher, &triangles);
            let kept = before.remove(&face).filter(|old| old.slot != PLAIN);
            // A reshaped face repaints the square it already has.
            let current = kept.as_ref().is_some_and(|old| old.shape == shape);
            let slot = kept
                .map(|old| old.slot)
                .or_else(|| self.free.pop())
                .unwrap_or(PLAIN);
            for &first in &triangles {
                for (i, place) in places.iter_mut().enumerate().skip(first).take(3) {
                    *place = if slot == PLAIN {
                        [0.5 * SLOT as f32 / EDGE as f32; 2]
                    } else {
                        (chart.texel(slot, rock.positions[i]) / EDGE as f32).to_array()
                    };
                }
            }
            if !current && slot != PLAIN {
                rock.dab(&chart, slot, triangles, &mut dabs);
            }
            after.insert(face, Placed { slot, shape });
        }
        piece.mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, places);
        if !dabs.is_empty() {
            let mut params = piece.params.clone();
            // Damp and plinths rise from the floor in use when a face is
            // painted, even before the camera has reported it.
            params.player.w = floor;
            waiting.push(Job { params, dabs });
        }
    }
}

fn blank(format: TextureFormat) -> Image {
    let size = Extent3d {
        width: EDGE,
        height: EDGE,
        depth_or_array_layers: 1,
    };
    let usage = RenderAssetUsages::RENDER_WORLD;
    let mut image = Image::new_uninit(size, TextureDimension::D2, format, usage);
    image.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT;
    image.sampler = ImageSampler::linear();
    image
}

/// Divide each triangle that crosses `height`, so that a cutaway there takes
/// or leaves whole triangles. Neighbors that share an edge gain the same point.
fn split_at(mesh: &mut Mesh, height: f32) {
    let Some(rock) = Rock::read(mesh) else {
        return;
    };
    let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
    else {
        return;
    };
    let crosses = |first: usize| {
        let y = rock.corners(first).map(|p| p.y);
        y.iter().any(|&y| y < height) && y.iter().any(|&y| y > height)
    };
    let corners = rock.positions.len();
    if !(0..corners).step_by(3).any(crosses) {
        return;
    }
    let corner = |i: usize| Corner {
        position: rock.positions[i],
        normal: rock.normals[i],
        owner: rock.owners[i].into(),
        mix: rock.mixes[i].into(),
        color: colors[i].into(),
    };
    let mut out = Vec::with_capacity(corners * 5 / 4);
    for first in (0..corners).step_by(3) {
        let tri = [0, 1, 2].map(|k| corner(first + k));
        if !crosses(first) {
            out.extend(tri);
            continue;
        }
        for upper in [false, true] {
            // Walk the outline, keeping one side of the plane.
            let mut side = Vec::with_capacity(4);
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                let [from, to] = [a, b].map(|c| c.position.y - height);
                if from == 0.0 || (from > 0.0) == upper {
                    side.push(a);
                }
                if from * to < 0.0 {
                    // The same arithmetic whichever way a neighbor walks.
                    side.push(if from < 0.0 {
                        a.toward(&b, height)
                    } else {
                        b.toward(&a, height)
                    });
                }
            }
            for k in 1..side.len().saturating_sub(1) {
                out.extend([side[0], side[k], side[k + 1]]);
            }
        }
    }
    let each = |f: fn(&Corner) -> [f32; 3]| out.iter().map(f).collect::<Vec<_>>();
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, each(|c| c.position.to_array()));
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, each(|c| c.normal.to_array()));
    let pair = |f: fn(&Corner) -> [f32; 2]| out.iter().map(f).collect::<Vec<_>>();
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, pair(|c| c.owner.to_array()));
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, pair(|c| c.mix.to_array()));
    let colors: Vec<_> = out.iter().map(|c| c.color.to_array()).collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.compress_normals().expect("rock normals are float3");
}

/// Add two to the first texture coordinate of every triangle above `height`.
fn mark_above(mesh: &mut Mesh, height: f32) {
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    let above: Vec<bool> = positions
        .as_chunks::<3>()
        .0
        .iter()
        .map(|tri| tri.iter().any(|p| p[1] > height))
        .collect();
    let Some(VertexAttributeValues::Float32x2(places)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_1)
    else {
        return;
    };
    for (corners, _) in places
        .as_chunks_mut::<3>()
        .0
        .iter_mut()
        .zip(above)
        .filter(|(_, above)| *above)
    {
        for place in corners {
            place[0] += 2.0;
        }
    }
}

#[derive(Clone, Copy)]
struct Corner {
    position: Vec3,
    normal: Vec3,
    owner: Vec2,
    mix: Vec2,
    color: Vec4,
}

impl Corner {
    /// The point at `height` on the way from this lower corner to `other`.
    fn toward(&self, other: &Self, height: f32) -> Self {
        let t = (height - self.position.y) / (other.position.y - self.position.y);
        Self {
            position: self.position.lerp(other.position, t).with_y(height),
            normal: self.normal.lerp(other.normal, t).normalize_or(self.normal),
            // Owners and their tags hold for a whole triangle.
            owner: self.owner,
            mix: self.mix.lerp(other.mix, t),
            color: self.color.lerp(other.color, t),
        }
    }
}

/// The parts of a rock mesh that decide its color.
struct Rock {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    owners: Vec<[f32; 2]>,
    mixes: Vec<[f32; 2]>,
}

impl Rock {
    /// Cave meshes list three corners per triangle without an index.
    fn read(mesh: &Mesh) -> Option<Self> {
        if mesh.indices().is_some() {
            return None;
        }
        let VertexAttributeValues::Float32x3(positions) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)?
        else {
            return None;
        };
        let normals = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL)? {
            VertexAttributeValues::Snorm16x2(packed) => {
                packed.iter().map(|&n| unpack_normal(n)).collect()
            }
            VertexAttributeValues::Float32x3(plain) => {
                plain.iter().map(|&n| Vec3::from_array(n)).collect()
            }
            _ => return None,
        };
        let VertexAttributeValues::Float32x2(owners) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)? else {
            return None;
        };
        let VertexAttributeValues::Float32x2(mixes) = mesh.attribute(Mesh::ATTRIBUTE_UV_1)? else {
            return None;
        };
        Some(Self {
            positions: positions.iter().map(|&p| Vec3::from_array(p)).collect(),
            normals,
            owners: owners.clone(),
            mixes: mixes.clone(),
        })
    }

    fn corners(&self, first: usize) -> [Vec3; 3] {
        [0, 1, 2].map(|k| self.positions[first + k])
    }

    fn face(&self, surface: u64, first: usize) -> Face {
        let [a, b, c] = self.corners(first);
        let normal = (b - a).cross(c - a);
        let size = normal.abs();
        // Floors lie on the boundary between two cells and walls span one.
        let middle = (a.y + b.y + c.y) / 3.0;
        let axis = if size.y >= size.x && size.y >= size.z {
            1
        } else if size.x >= size.z {
            0
        } else {
            2
        };
        // The shader reads the owner's column and its tags the same way.
        let owner = Vec2::from_array(self.owners[first]);
        let column = (owner + 0.015625).floor();
        let tag = (owner - column) * 64.0;
        Face {
            surface,
            cell: IVec3::new(
                column.x as i32,
                if axis == 1 { middle } else { middle + 0.5 }.floor() as i32,
                column.y as i32,
            ),
            facing: axis * 2 + u8::from(normal[axis as usize] < 0.0),
            tag: [tag.x.round() as u8, tag.y.round() as u8],
        }
    }

    fn shape(&self, hasher: &impl BuildHasher, triangles: &[usize]) -> u64 {
        let mut state = hasher.build_hasher();
        for &first in triangles {
            for i in first..first + 3 {
                state.write(bytemuck::bytes_of(&self.positions[i].to_array()));
                state.write(bytemuck::bytes_of(&self.normals[i].to_array()));
                state.write(bytemuck::bytes_of(&self.owners[i]));
                state.write(bytemuck::bytes_of(&self.mixes[i]));
            }
        }
        state.finish()
    }

    /// Lay a face's triangles on its square, the outermost last. A slightly
    /// oversized copy of each goes down first, so filtering at an edge finds
    /// more of the same rock instead of an unpainted texel. Only the exact ones
    /// may cover a neighbor: a grown pebble has points like a star.
    fn dab(&self, chart: &Chart, slot: u16, mut triangles: Vec<usize>, out: &mut Vec<Dab>) {
        let height = |first: &usize| {
            self.corners(*first)
                .iter()
                .map(|p| chart.outward(*p))
                .sum::<f32>()
        };
        triangles.sort_by(|a, b| height(a).total_cmp(&height(b)));
        for (grown, &first) in [true, false]
            .into_iter()
            .flat_map(|grown| triangles.iter().map(move |first| (grown, first)))
        {
            let flat = [0, 1, 2].map(|k| chart.texel(slot, self.positions[first + k]));
            let low = Vec2::new(
                f32::from(slot % (EDGE / SLOT) as u16),
                f32::from(slot / (EDGE / SLOT) as u16),
            ) * SLOT as f32;
            let factor = match growth(flat) {
                _ if !grown => 1.0,
                Some(factor) => factor,
                None => {
                    self.surround(first, flat, low, out);
                    continue;
                }
            };
            let grow3 = |v: [Vec3; 3]| {
                let middle = (v[0] + v[1] + v[2]) / 3.0;
                v.map(|p| middle + (p - middle) * factor)
            };
            let grow2 = |v: [Vec2; 3]| {
                let middle = (v[0] + v[1] + v[2]) / 3.0;
                v.map(|p| middle + (p - middle) * factor)
            };
            let at = grow2(flat).map(|p| p.clamp(low, low + SLOT as f32));
            let world = grow3(self.corners(first));
            let normal = grow3([0, 1, 2].map(|k| self.normals[first + k]));
            let mix = grow2([0, 1, 2].map(|k| Vec2::from_array(self.mixes[first + k])));
            for k in 0..3 {
                let clip = at[k] / EDGE as f32 * 2.0 - 1.0;
                out.push(Dab {
                    at: [clip.x, -clip.y],
                    world: world[k].to_array(),
                    normal: normal[k].normalize_or(Vec3::Y).to_array(),
                    owner: self.owners[first + k],
                    mix: mix[k].to_array(),
                });
            }
        }
    }

    /// Lay a box that reaches [`BLEED`] past a sliver on every side. The rock
    /// varies along its longest edge only; across, it is a few texels wide.
    fn surround(&self, first: usize, flat: [Vec2; 3], low: Vec2, out: &mut Vec<Dab>) {
        let length = |k: usize| flat[k].distance(flat[(k + 1) % 3]);
        let from = (0..3)
            .max_by(|&a, &b| length(a).total_cmp(&length(b)))
            .expect("three edges");
        let to = (from + 1) % 3;
        let along = (flat[to] - flat[from]).normalize_or(Vec2::X);
        let across = along.perp();
        let depth = (flat[(from + 2) % 3] - flat[from]).dot(across);
        let sides = [depth.min(0.0) - BLEED, depth.max(0.0) + BLEED];
        let corner = |end: usize, side: f32| {
            let outward = if end == from { -BLEED } else { BLEED };
            let at = flat[end] + along * outward + across * side;
            let clip = at.clamp(low, low + SLOT as f32) / EDGE as f32 * 2.0 - 1.0;
            Dab {
                at: [clip.x, -clip.y],
                world: self.positions[first + end].to_array(),
                normal: self.normals[first + end].to_array(),
                owner: self.owners[first + end],
                mix: self.mixes[first + end],
            }
        };
        let [a, b, c, d] = [
            corner(from, sides[0]),
            corner(to, sides[0]),
            corner(to, sides[1]),
            corner(from, sides[1]),
        ];
        out.extend([a, b, c, a, c, d]);
    }
}

/// How much to scale a triangle about its middle so that every edge moves out
/// by [`BLEED`], or nothing for a sliver, whose points would shoot far away.
fn growth(p: [Vec2; 3]) -> Option<f32> {
    let double_area = (p[1] - p[0]).perp_dot(p[2] - p[0]).abs();
    let longest = (p[1] - p[0])
        .length()
        .max((p[2] - p[1]).length())
        .max((p[0] - p[2]).length());
    // A third of the smallest height reaches from the middle to that edge.
    let reach = double_area / longest.max(1e-6) / 3.0;
    let factor = 1.0 + BLEED / reach.max(1e-6);
    (factor <= 3.0).then_some(factor)
}

/// Where a face lies on its square: its two in-plane axes, scaled to fit.
struct Chart {
    across: usize,
    up: usize,
    out: usize,
    sign: f32,
    low: Vec2,
    scale: f32,
}

impl Chart {
    fn around(rock: &Rock, facing: u8, triangles: &[usize]) -> Self {
        let out = usize::from(facing / 2);
        let (across, up) = [(2, 1), (0, 2), (0, 1)][out];
        let mut low = Vec2::INFINITY;
        let mut high = Vec2::NEG_INFINITY;
        for &first in triangles {
            for p in rock.corners(first) {
                let p = Vec2::new(p[across], p[up]);
                low = low.min(p);
                high = high.max(p);
            }
        }
        // One cell fills the square. A smaller scrap is no sharper for it.
        let size = (high - low).max_element().max(1.0);
        Self {
            across,
            up,
            out,
            sign: if facing.is_multiple_of(2) { 1.0 } else { -1.0 },
            low,
            scale: (SLOT as f32 - 2.0 * MARGIN) / size,
        }
    }

    fn texel(&self, slot: u16, p: Vec3) -> Vec2 {
        let row = (EDGE / SLOT) as u16;
        let corner = Vec2::new(f32::from(slot % row), f32::from(slot / row)) * SLOT as f32;
        corner + MARGIN + (Vec2::new(p[self.across], p[self.up]) - self.low) * self.scale
    }

    fn outward(&self, p: Vec3) -> f32 {
        p[self.out] * self.sign
    }
}

/// Bevy packs normals onto an octahedron, two signed shorts each.
fn unpack_normal(packed: [i16; 2]) -> Vec3 {
    let f = Vec2::new(f32::from(packed[0]), f32::from(packed[1])) / 32767.0;
    let mut n = Vec3::new(f.x, f.y, 1.0 - f.x.abs() - f.y.abs());
    let t = (-n.z).clamp(0.0, 1.0);
    n.x += if n.x >= 0.0 { -t } else { t };
    n.y += if n.y >= 0.0 { -t } else { t };
    n.normalize_or(Vec3::Y)
}

#[cfg(test)]
mod tests;
