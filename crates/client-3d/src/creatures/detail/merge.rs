//! Fewer triangles where a surface is plain. The grids in the parent module
//! space vertices evenly, so a flat back gets as many as a hand. This pass then
//! folds a vertex into a neighbor wherever the surface, its pigment and its
//! joints hardly change, and leaves outlines and painted features alone.
use bevy::{
    asset::RenderAssetUsages,
    math::{DMat3, DVec3},
    mesh::{Indices, Mesh, PrimitiveTopology, VertexAttributeValues},
    platform::collections::HashMap,
    prelude::*,
};

const PASSES: usize = 40;
/// How far a triangle may turn when one of its corners moves.
const LEAST_TURN: f32 = 0.5;
/// Two vertices at one point with a lower cosine than this face apart.
const BACK_TO_BACK: f32 = -0.9;
/// Repeated points this close in facing and pigment can share a vertex.
const SAME_FACING: f32 = 0.9;
const SAME_TONE: f32 = 0.05;

/// Squared distance to a set of weighted planes.
#[derive(Clone, Copy)]
struct Planes {
    a: DMat3,
    b: DVec3,
    c: f64,
    weight: f64,
}

impl Planes {
    const NONE: Self = Self {
        a: DMat3::ZERO,
        b: DVec3::ZERO,
        c: 0.0,
        weight: 0.0,
    };

    fn triangle(p: [Vec3; 3]) -> Self {
        let [p0, p1, p2] = p.map(Vec3::as_dvec3);
        let cross = (p1 - p0).cross(p2 - p0);
        let area = cross.length();
        if area <= 1e-14 {
            return Self::NONE;
        }
        let n = cross / area;
        let d = -n.dot(p0);
        Self {
            a: DMat3::from_cols(n * n.x, n * n.y, n * n.z) * area,
            b: n * (d * area),
            c: d * d * area,
            weight: area,
        }
    }

    fn add(&mut self, other: &Self) {
        self.a += other.a;
        self.b += other.b;
        self.c += other.c;
        self.weight += other.weight;
    }

    /// Mean squared distance of these planes from `p`.
    fn error(&self, p: Vec3) -> f32 {
        let p = p.as_dvec3();
        let sum = p.dot(self.a * p) + 2.0 * self.b.dot(p) + self.c;
        (sum.max(0.0) / self.weight.max(1e-14)) as f32
    }
}

struct Surface {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    colors: Vec<Vec4>,
    weights: Option<Vec<Vec4>>,
}

impl Surface {
    /// Changes other than shape, as a distance: pigment and joints matter in
    /// proportion to the length over which they are given up.
    fn difference(&self, from: usize, to: usize) -> f32 {
        // Closer to how the eye weighs dark paint than linear light is.
        let tone = |i: usize| self.colors[i].max(Vec4::ZERO).map(f32::sqrt);
        let mut change = tone(from).distance(tone(to));
        change += 0.25 * (1.0 - self.normals[from].dot(self.normals[to]));
        if let Some(weights) = &self.weights {
            change += 0.5 * weights[from].distance(weights[to]);
        }
        change * self.positions[from].distance(self.positions[to])
    }

    /// Triangles that share one vertex wherever two are alike.
    fn welded(&self, indices: &[u32]) -> Vec<[u32; 3]> {
        let twins = twins(self);
        let triangles = indices.as_chunks::<3>().0.iter();
        triangles.map(|t| t.map(|v| twins[v as usize])).collect()
    }

    /// A mesh of the vertices these triangles still use.
    fn mesh(&self, triangles: &[[u32; 3]]) -> Mesh {
        let mut slots = vec![u32::MAX; self.positions.len()];
        let mut kept = Vec::new();
        let indices: Vec<u32> = triangles
            .iter()
            .flatten()
            .map(|&v| {
                let slot = &mut slots[v as usize];
                if *slot == u32::MAX {
                    *slot = kept.len() as u32;
                    kept.push(v as usize);
                }
                *slot
            })
            .collect();
        let indices = crate::props::compact_indices(indices, kept.len());
        let pick3 = |all: &[Vec3]| kept.iter().map(|&i| all[i].to_array()).collect::<Vec<_>>();
        let pick4 = |all: &[Vec4]| kept.iter().map(|&i| all[i].to_array()).collect::<Vec<_>>();
        let mut out = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pick3(&self.positions))
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, pick3(&self.normals))
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, pick4(&self.colors))
        .with_inserted_indices(indices);
        if let Some(weights) = &self.weights {
            out.insert_attribute(
                Mesh::ATTRIBUTE_JOINT_INDEX,
                VertexAttributeValues::Uint16x4(vec![[0, 1, 2, 3]; kept.len()]),
            );
            out.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, pick4(weights));
        }
        out
    }
}

/// The triangles around each vertex.
struct Rings {
    starts: Vec<u32>,
    triangles: Vec<u32>,
}

impl Rings {
    fn new(vertices: usize, triangles: &[[u32; 3]]) -> Self {
        let mut starts = vec![0_u32; vertices + 1];
        for &v in triangles.iter().flatten() {
            starts[v as usize + 1] += 1;
        }
        for i in 1..starts.len() {
            starts[i] += starts[i - 1];
        }
        let mut next = starts.clone();
        let mut around = vec![0; triangles.len() * 3];
        for (t, tri) in triangles.iter().enumerate() {
            for &v in tri {
                around[next[v as usize] as usize] = t as u32;
                next[v as usize] += 1;
            }
        }
        Self {
            starts,
            triangles: around,
        }
    }

    fn of(&self, vertex: u32) -> &[u32] {
        let v = vertex as usize;
        &self.triangles[self.starts[v] as usize..self.starts[v + 1] as usize]
    }
}

/// Vertex numbers ordered by place, so that those at one point are together.
fn by_place(surface: &Surface) -> (Vec<u32>, impl Fn(u32) -> [u32; 3] + '_) {
    let place = |v: u32| surface.positions[v as usize].to_array().map(f32::to_bits);
    let mut order: Vec<_> = (0..surface.positions.len() as u32).collect();
    order.sort_unstable_by_key(|&v| (place(v), v));
    (order, place)
}

/// For each vertex, the first one at its point that looks the same. Cloth
/// sewn from patches repeats the points along every patch.
fn twins(surface: &Surface) -> Vec<u32> {
    let (order, place) = by_place(surface);
    let mut twins: Vec<_> = (0..order.len() as u32).collect();
    let tone = |v: u32| surface.colors[v as usize].max(Vec4::ZERO).map(f32::sqrt);
    for same in order.chunk_by(|&a, &b| place(a) == place(b)) {
        for (k, &v) in same.iter().enumerate() {
            let alike = same[..k].iter().find(|&&o| {
                twins[o as usize] == o
                    && surface.normals[v as usize].dot(surface.normals[o as usize]) > SAME_FACING
                    && tone(v).distance(tone(o)) < SAME_TONE
            });
            if let Some(&o) = alike {
                twins[v as usize] = o;
            }
        }
    }
    twins
}

/// Vertices that must stay: open rims, and seams where one point has several.
/// The two faces of a cloth lie back to back without a seam between them.
fn fixed(surface: &Surface, triangles: &[[u32; 3]]) -> Vec<bool> {
    let mut fixed = vec![false; surface.positions.len()];
    let mut used = fixed.clone();
    for &v in triangles.iter().flatten() {
        used[v as usize] = true;
    }
    let (order, place) = by_place(surface);
    for same in order.chunk_by(|&a, &b| place(a) == place(b)) {
        for &v in same {
            let normal = surface.normals[v as usize];
            fixed[v as usize] = same.iter().any(|&o| {
                o != v && used[o as usize] && normal.dot(surface.normals[o as usize]) > BACK_TO_BACK
            });
        }
    }
    let mut edges = HashMap::<(u32, u32), u32>::with_capacity(triangles.len() * 3 / 2);
    for &[a, b, c] in triangles {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            *edges.entry((u.min(v), u.max(v))).or_default() += 1;
        }
    }
    for ((a, b), count) in edges {
        if count != 2 {
            fixed[a as usize] = true;
            fixed[b as usize] = true;
        }
    }
    fixed
}

/// Merge vertices of an indexed, unpacked mesh while no point strays more than
/// about each tolerance from it, smallest first. `None` if the mesh has other
/// data. A level is `None` if it would save less than a fifth.
pub(super) fn levels<const N: usize>(
    mesh: &Mesh,
    tolerances: [f32; N],
) -> Option<[Option<Mesh>; N]> {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return None;
    }
    let source: Vec<u32> = mesh.indices()?.iter().map(|i| i as u32).collect();
    let VertexAttributeValues::Float32x3(positions) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)?
    else {
        return None;
    };
    let VertexAttributeValues::Float32x3(normals) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)? else {
        return None;
    };
    let VertexAttributeValues::Float32x4(colors) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)? else {
        return None;
    };
    let weights = match mesh.attributes().count() {
        3 => None,
        5 => Some(super::soft_weights(mesh, positions.len())?),
        _ => return None,
    };
    let surface = Surface {
        positions: positions.iter().map(|&p| p.into()).collect(),
        normals: normals.iter().map(|&n| n.into()).collect(),
        colors: colors.iter().map(|&c| c.into()).collect(),
        weights: weights.map(|w| w.iter().map(|&w| w.into()).collect()),
    };
    let full = source.len() / 3;
    let mut folding = Folding::new(&surface, surface.welded(&source));
    // Each level carries on from the one before.
    Some(tolerances.map(|tolerance| {
        folding.fold(tolerance, f32::INFINITY);
        let left = folding.triangles.len();
        (left > 0 && left * 5 <= full * 4).then(|| surface.mesh(&folding.triangles))
    }))
}

/// A shorter triangle list over the same vertices, for cloth that code moves
/// point by point. No vertex moves further than `reach`, so folds still bend.
pub(super) fn thinned(mesh: &Mesh, tolerance: f32, reach: f32) -> Option<Indices> {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return None;
    }
    let source: Vec<u32> = mesh.indices()?.iter().map(|i| i as u32).collect();
    let float3 = |attribute| Some(mesh.attribute(attribute)?.as_float3()?.to_vec());
    let vectors = |v: Vec<[f32; 3]>| v.into_iter().map(Vec3::from_array).collect::<Vec<_>>();
    let positions = vectors(float3(Mesh::ATTRIBUTE_POSITION)?);
    let normals = vectors(float3(Mesh::ATTRIBUTE_NORMAL)?);
    let VertexAttributeValues::Float32x4(colors) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)? else {
        return None;
    };
    let colors = colors.iter().map(|&c| c.into()).collect();
    let vertices = positions.len();
    let surface = Surface {
        positions,
        normals,
        colors,
        weights: None,
    };
    let mut folding = Folding::new(&surface, surface.welded(&source));
    folding.fold(tolerance, reach);
    let triangles = folding.triangles;
    (!triangles.is_empty() && triangles.len() * 3 < source.len())
        .then(|| crate::props::compact_indices(triangles.into_flattened(), vertices))
}

/// A surface part way through merging.
struct Folding<'a> {
    surface: &'a Surface,
    triangles: Vec<[u32; 3]>,
    planes: Vec<Planes>,
    fixed: Vec<bool>,
}

impl<'a> Folding<'a> {
    fn new(surface: &'a Surface, triangles: Vec<[u32; 3]>) -> Self {
        let mut planes = vec![Planes::NONE; surface.positions.len()];
        for tri in &triangles {
            let own = Planes::triangle(tri.map(|v| surface.positions[v as usize]));
            for &v in tri {
                planes[v as usize].add(&own);
            }
        }
        Self {
            fixed: fixed(surface, &triangles),
            surface,
            triangles,
            planes,
        }
    }

    fn fold(&mut self, tolerance: f32, reach: f32) {
        let Self {
            surface,
            triangles,
            planes,
            fixed,
        } = self;
        let count = surface.positions.len();
        let at = |v: u32| surface.positions[v as usize];
        let limit = tolerance * tolerance;
        let mut moves = Vec::new();
        let mut goes = (0..count as u32).collect::<Vec<_>>();
        for _ in 0..PASSES {
            let rings = Rings::new(count, triangles);
            moves.clear();
            // A vertex that may move has a triangle on each side of every
            // edge, so this sees both directions.
            for tri in triangles.iter() {
                for (from, to) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                    if fixed[from as usize] || at(from).distance_squared(at(to)) > reach * reach {
                        continue;
                    }
                    let shape = planes[from as usize].error(at(to));
                    if shape >= limit {
                        continue;
                    }
                    let other = surface.difference(from as usize, to as usize);
                    let cost = shape + other * other;
                    if cost < limit {
                        moves.push((cost, from, to));
                    }
                }
            }
            // Ties break by index, so every run makes the same mesh.
            moves.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
            let mut busy = vec![false; count];
            let mut merged = 0;
            for &(_, from, to) in &moves {
                if busy[from as usize]
                    || busy[to as usize]
                    || !allowed(&rings, triangles, from, to, at)
                {
                    continue;
                }
                goes[from as usize] = to;
                let own = planes[from as usize];
                planes[to as usize].add(&own);
                merged += 1;
                // The checks above read this neighborhood as it was.
                for &t in rings.of(from).iter().chain(rings.of(to)) {
                    for v in triangles[t as usize] {
                        busy[v as usize] = true;
                    }
                }
            }
            if merged == 0 {
                break;
            }
            triangles.retain_mut(|tri| {
                *tri = tri.map(|v| goes[v as usize]);
                tri[0] != tri[1] && tri[1] != tri[2] && tri[2] != tri[0]
            });
            if merged * 50 < triangles.len() {
                break;
            }
        }
    }
}

/// Moving `from` onto `to` folds nothing over and joins nothing new.
fn allowed(
    rings: &Rings,
    triangles: &[[u32; 3]],
    from: u32,
    to: u32,
    at: impl Fn(u32) -> Vec3,
) -> bool {
    let mut shared = 0;
    let mut near = Vec::with_capacity(12);
    for &t in rings.of(from) {
        let tri = triangles[t as usize];
        near.extend(tri.into_iter().filter(|&v| v != from && v != to));
        if tri.contains(&to) {
            shared += 1;
            continue;
        }
        let normal = |tri: [u32; 3]| {
            let [a, b, c] = tri.map(&at);
            (b - a).cross(c - a)
        };
        let (old, new) = (
            normal(tri),
            normal(tri.map(|v| if v == from { to } else { v })),
        );
        let (old_size, new_size) = (old.length(), new.length());
        // Slivers that were already degenerate have no direction to keep.
        if old_size > 1e-12 && (new_size < 1e-10 || old.dot(new) < LEAST_TURN * old_size * new_size)
        {
            return false;
        }
    }
    near.sort_unstable();
    near.dedup();
    let mut both: Vec<_> = rings
        .of(to)
        .iter()
        .flat_map(|&t| triangles[t as usize])
        .filter(|v| near.binary_search(v).is_ok())
        .collect();
    both.sort_unstable();
    both.dedup();
    both.len() == shared
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::MeshVertexAttribute;

    fn merged(mesh: &Mesh, tolerance: f32) -> Option<Mesh> {
        let [level] = levels(mesh, [tolerance])?;
        level
    }

    /// A sphere, closed and without seams.
    fn ball(rings: u32, sectors: u32, color: impl Fn(Vec3) -> Vec4) -> Mesh {
        let mut points = vec![Vec3::Y];
        for r in 1..rings {
            let polar = std::f32::consts::PI * r as f32 / rings as f32;
            for s in 0..sectors {
                let turn = std::f32::consts::TAU * s as f32 / sectors as f32;
                points.push(Vec3::new(
                    polar.sin() * turn.cos(),
                    polar.cos(),
                    polar.sin() * turn.sin(),
                ));
            }
        }
        points.push(Vec3::NEG_Y);
        let last = points.len() as u32 - 1;
        let at = |r: u32, s: u32| match r {
            0 => 0,
            r if r == rings => last,
            r => 1 + (r - 1) * sectors + s % sectors,
        };
        let mut indices = Vec::new();
        for r in 0..rings {
            for s in 0..sectors {
                let [a, b, c, d] = [at(r, s), at(r, s + 1), at(r + 1, s), at(r + 1, s + 1)];
                if r > 0 {
                    indices.extend([a, b, c]);
                }
                if r + 1 < rings {
                    indices.extend([b, d, c]);
                }
            }
        }
        let colors: Vec<_> = points.iter().map(|&p| color(p).to_array()).collect();
        let points: Vec<_> = points.iter().map(|p| p.to_array()).collect();
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, points.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(bevy::mesh::Indices::U32(indices))
    }

    fn points(mesh: &Mesh) -> Vec<Vec3> {
        let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions");
        };
        p.iter().map(|&p| p.into()).collect()
    }

    fn triangles(mesh: &Mesh) -> Vec<[Vec3; 3]> {
        let points = points(mesh);
        let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
        let tris = indices.as_chunks::<3>().0;
        tris.iter().map(|t| t.map(|i| points[i])).collect()
    }

    #[test]
    fn a_plain_ball_keeps_its_shape_with_far_fewer_triangles() {
        let full = ball(48, 96, |_| Vec4::ONE);
        let small = merged(&full, 0.01).expect("a plain ball merges");
        let (before, after) = (triangles(&full).len(), triangles(&small).len());
        assert!(after * 4 < before, "{after} of {before}");
        let mut volume = 0.0;
        for [a, b, c] in triangles(&small) {
            let middle = (a + b + c) / 3.0;
            assert!(middle.length() > 0.95, "sank to {}", middle.length());
            assert!((b - a).cross(c - a).dot(middle) > 0.0, "turned over");
            volume += a.dot(b.cross(c)) / 6.0;
        }
        // Closed still: an open or folded shell would lose volume.
        assert!((volume - 4.19).abs() < 0.15, "{volume}");
        // A stricter limit keeps more.
        let strict = merged(&full, 0.002).expect("some of it merges");
        assert!(triangles(&strict).len() > after);
    }

    #[test]
    fn paint_and_joint_borders_keep_their_vertices() {
        let striped = ball(48, 96, |p| {
            if p.y > 0.0 {
                Vec4::ONE
            } else {
                Vec4::new(0.2, 0.0, 0.0, 1.0)
            }
        });
        let near_line = |mesh: &Mesh| points(mesh).iter().filter(|p| p.y.abs() < 0.1).count();
        let plain = merged(&ball(48, 96, |_| Vec4::ONE), 0.01).unwrap();
        let small = merged(&striped, 0.01).unwrap();
        assert!(near_line(&small) > near_line(&plain));
        let Some(VertexAttributeValues::Float32x4(colors)) = small.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("colors");
        };
        for (p, c) in points(&small).iter().zip(colors) {
            assert_eq!(c[1] == 1.0, p.y > 0.0, "paint moved with its vertex");
        }
        let full = ball(48, 96, |_| Vec4::ONE);
        let n = full.count_vertices();
        let weights: Vec<_> = points(&full)
            .iter()
            .map(|p| {
                if p.x > 0.0 {
                    [1.0, 0.0, 0.0, 0.0]
                } else {
                    [0.0, 1.0, 0.0, 0.0]
                }
            })
            .collect();
        let soft = full
            .with_inserted_attribute(
                Mesh::ATTRIBUTE_JOINT_INDEX,
                VertexAttributeValues::Uint16x4(vec![[0, 1, 2, 3]; n]),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights);
        let soft = merged(&soft, 0.01).unwrap();
        let near_seam = |mesh: &Mesh| points(mesh).iter().filter(|p| p.x.abs() < 0.1).count();
        assert!(near_seam(&soft) > near_seam(&plain));
        assert!(super::super::soft_weights(&soft, soft.count_vertices()).is_some());
    }

    #[test]
    fn thinned_cloth_keeps_its_vertices_and_can_still_bend() {
        let sheet = super::super::tests::sheet_with_spacing(0.01);
        let corners = |indices: &Indices| {
            let list: Vec<_> = indices.iter().collect();
            list.as_chunks::<3>().0.to_vec()
        };
        let p = points(&sheet);
        let longest = |indices: &Indices| {
            corners(indices)
                .iter()
                .flat_map(|&[a, b, c]| [(a, b), (b, c), (c, a)])
                .map(|(a, b)| p[a].distance(p[b]))
                .fold(0.0, f32::max)
        };
        let short = thinned(&sheet, 0.01, 0.03).expect("cloth thins");
        let long = thinned(&sheet, 0.01, 1.0).expect("cloth thins");
        assert!(corners(&short).len() * 2 < corners(sheet.indices().unwrap()).len());
        assert!(corners(&long).len() < corners(&short).len());
        assert!(longest(&short) < 0.15 && longest(&long) > 0.15);
        // A flat sheet covers the same ground however few triangles it has.
        let area = |indices: &Indices| -> f32 {
            corners(indices)
                .iter()
                .map(|t| t.map(|i| p[i]))
                .map(|[a, b, c]| (b - a).cross(c - a).z / 2.0)
                .sum()
        };
        assert!((area(&short) - area(sheet.indices().unwrap())).abs() < 1e-4);
    }

    #[test]
    fn both_faces_of_a_cloth_thin() {
        let front = super::super::tests::sheet_with_spacing(0.01);
        let n = front.count_vertices();
        let twice = |attribute: MeshVertexAttribute, turn: f32| {
            let values = front.attribute(attribute).unwrap().as_float3().unwrap();
            let back = values.iter().map(|v| v.map(|x| x * turn));
            values.iter().copied().chain(back).collect::<Vec<_>>()
        };
        let one = front.indices().unwrap().iter().map(|i| i as u32);
        let one: Vec<_> = one.collect();
        let back = one.as_chunks::<3>().0.iter();
        let back = back.flat_map(|&[a, b, c]| [a, c, b].map(|v| v + n as u32));
        let cloth = |turn| {
            Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            )
            .with_inserted_attribute(
                Mesh::ATTRIBUTE_POSITION,
                twice(Mesh::ATTRIBUTE_POSITION, 1.0),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, twice(Mesh::ATTRIBUTE_NORMAL, turn))
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0; 4]; n * 2])
            .with_inserted_indices(Indices::U32(
                one.iter().copied().chain(back.clone()).collect(),
            ))
        };
        let thin = thinned(&cloth(-1.0), 0.01, 0.03).expect("two faces thin");
        assert!(thin.len() * 2 < one.len() * 2);
        let faces = thin.iter().filter(|&v| v < n).count();
        assert!(faces > 0 && faces < thin.len(), "a face vanished");
        // The same points facing one way are a seam in paint or shading.
        assert!(thinned(&cloth(1.0), 0.01, 0.03).is_none());
    }

    #[test]
    fn cloth_in_patches_thins_across_them_but_not_across_paint() {
        let sheet = super::super::tests::sheet_with_spacing(0.01);
        // Give every triangle its own corners.
        let patched = |paint: fn(usize) -> f32| {
            let p = points(&sheet);
            let corners: Vec<_> = sheet.indices().unwrap().iter().collect();
            let n = corners.len();
            let places: Vec<_> = corners.iter().map(|&i| p[i].to_array()).collect();
            let colors: Vec<_> = (0..n).map(|i| [paint(i / 3), 0.5, 0.5, 1.0]).collect();
            Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, places)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; n])
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
            .with_inserted_indices(Indices::U32((0..n as u32).collect()))
        };
        let full = sheet.indices().unwrap().len();
        let plain = thinned(&patched(|_| 0.5), 0.01, 0.03).expect("patches thin");
        assert!(plain.len() * 2 < full);
        let level = merged(&patched(|_| 0.5), 0.01).expect("patches merge");
        assert!(level.indices().unwrap().len() * 2 < full);
        assert!(thinned(&patched(|t| (t % 2) as f32), 0.01, 0.03).is_none());
    }

    #[test]
    fn later_levels_carry_on_from_earlier_ones() {
        let full = ball(48, 96, |_| Vec4::ONE);
        let [near, far] = levels(&full, [0.002, 0.01]).unwrap();
        let (near, far) = (near.unwrap(), far.unwrap());
        assert!(triangles(&far).len() < triangles(&near).len());
        let kept: Vec<_> = points(&near);
        assert!(points(&far).iter().all(|p| kept.contains(p)));
    }

    #[test]
    fn open_rims_and_seams_stay_and_unknown_data_is_refused() {
        // A flat sheet could be two triangles, but its rim must not move.
        let sheet = super::super::tests::sheet_with_spacing(0.01);
        let small = merged(&sheet, 0.01).expect("the inside merges");
        let extent = |mesh: &Mesh| {
            let p = points(mesh);
            (
                p.iter().copied().reduce(Vec3::min),
                p.iter().copied().reduce(Vec3::max),
            )
        };
        assert_eq!(extent(&sheet), extent(&small));
        let odd = sheet
            .clone()
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0; 2]; sheet.count_vertices()]);
        assert!(merged(&odd, 0.01).is_none());
        let ball = ball(24, 48, |_| Vec4::ONE);
        assert!(merged(&ball, 1e-9).is_none(), "nothing to save");
    }
}
