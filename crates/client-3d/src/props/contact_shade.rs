//! Ambient shading baked into a model part when its mesh is generated.
//!
//! Creatures and gear are assembled from many overlapping solids. Lit evenly,
//! a collar, a belt and the body under them read as one flat cut-out. Folds,
//! seams and overlaps receive less light from their surroundings, and that is
//! what separates the shapes at playing distance, so each vertex is darkened
//! by how much other surface faces it nearby.
//!
//! The cost is paid once, on the model worker, and stored in the vertex
//! colors every profile already draws, in the alpha that solid parts leave
//! unused, so the pigment itself is untouched. Surface area is gathered into a small
//! grid and read back just off each vertex, so the work grows with the size
//! of the mesh instead of with pairs of triangles.
use super::{Builder, MeshMap};
use bevy::prelude::*;

/// Edge of a grid cell, in model units: seams and trim, then limbs and folds.
const FINE: f32 = 0.030;
const BROAD: f32 = 0.085;
/// The most cells along a side. Larger parts use larger cells.
const MAX_SIDE: f32 = 28.0;
const FINE_WEIGHT: f32 = 0.75;
const BROAD_WEIGHT: f32 = 0.60;
/// How much a raised edge catches: the light a painter puts along a strap,
/// a lock of hair, a knuckle or the rim of a plate.
const RIDGE_WEIGHT: f32 = 1.10;
const BRIGHTEST: f32 = 1.45;
/// The darkest a vertex becomes, matching sculpted surfaces.
const DARKEST: f32 = 0.42;

/// Surface area per cell, and the sum of its normals weighted by area.
struct Grid {
    origin: Vec3,
    cell: f32,
    size: UVec3,
    area: Vec<Vec4>,
}

impl Grid {
    fn new(low: Vec3, high: Vec3, cell: f32) -> Self {
        let cell = cell.max((high - low).max_element() / MAX_SIDE);
        // A margin on every side keeps each lookup inside the grid.
        let origin = low - Vec3::splat(cell * 3.0);
        let size = ((high - origin) / cell).ceil().as_uvec3() + UVec3::splat(4);
        Self {
            origin,
            cell,
            size,
            area: vec![Vec4::ZERO; (size.x * size.y * size.z) as usize],
        }
    }

    fn index(&self, at: UVec3) -> usize {
        (at.x + self.size.x * (at.y + self.size.y * at.z)) as usize
    }

    /// The eight cells around a point with their weights.
    fn around(&self, point: Vec3) -> impl Iterator<Item = (usize, f32)> + '_ {
        let p = ((point - self.origin) / self.cell - 0.5)
            .clamp(Vec3::ZERO, (self.size - UVec3::splat(2)).as_vec3());
        let base = p.floor();
        let t = p - base;
        let base = base.as_uvec3();
        (0..8u32).map(move |corner| {
            let step = UVec3::new(corner & 1, corner >> 1 & 1, corner >> 2);
            let weight = Vec3::select(step.cmpeq(UVec3::ONE), t, Vec3::ONE - t);
            (self.index(base + step), weight.element_product())
        })
    }

    /// Spread a triangle over the cells it crosses.
    fn add(&mut self, [a, b, c]: [Vec3; 3], normal: Vec3) {
        let area = (b - a).cross(c - a).length() * 0.5;
        if area <= 0.0 || !area.is_finite() {
            return;
        }
        let longest = (b - a).length().max((c - b).length()).max((a - c).length());
        // Closer than a cell, so a flat sheet fills its cells evenly.
        let steps = ((longest / (self.cell * 0.75)).ceil() as u32).clamp(1, 64);
        let share = area / (self.cell * self.cell) / (steps * steps) as f32;
        let value = (normal * share).extend(share);
        let (u, v) = ((b - a) / steps as f32, (c - a) / steps as f32);
        for i in 0..steps {
            for j in 0..steps - i {
                let corner = a + u * i as f32 + v * j as f32;
                // Reading blends eight cells, so writing one is enough.
                let mut put = |at: Vec3| {
                    let index = self.index(((at - self.origin) / self.cell).as_uvec3());
                    self.area[index] += value;
                };
                put(corner + (u + v) / 3.0);
                if i + j + 1 < steps {
                    put(corner + (u + v) * (2.0 / 3.0));
                }
            }
        }
    }

    /// How much surface faces a point just off a surface with this normal.
    /// A sheet facing the same way is that surface itself and counts for
    /// nothing; one facing back counts in full, one at a right angle by half.
    fn facing(&self, position: Vec3, normal: Vec3) -> f32 {
        let sum: Vec4 = self
            .around(position + normal * self.cell * 1.6)
            .map(|(index, weight)| self.area[index] * weight)
            .sum();
        0.5 * (sum.w - sum.truncate().dot(normal)).max(0.0)
    }

    /// How sharply the surface turns away around a point, from zero on a flat
    /// sheet. Facing sides of a gap also disagree, so callers discount those.
    fn turning(&self, position: Vec3) -> f32 {
        let sum: Vec4 = self
            .around(position)
            .map(|(index, weight)| self.area[index] * weight)
            .sum();
        if sum.w <= 1.0e-6 {
            return 0.0;
        }
        (1.0 - sum.truncate().length() / sum.w).clamp(0.0, 1.0)
    }
}

/// Darken the vertices of one part where its surfaces crowd each other, and
/// brighten its open edges.
/// `builders` share one space; anything seen through belongs elsewhere.
pub(super) fn shade(builders: &mut [&mut Builder]) {
    let mut low = Vec3::INFINITY;
    let mut high = Vec3::NEG_INFINITY;
    for builder in builders.iter_mut() {
        // Shade the normals that will be drawn. Corners sharing a point and a
        // normal then share a shade too, and still merge into one vertex.
        builder.settle_normals();
        for position in &builder.positions {
            let position = Vec3::from_array(*position);
            low = low.min(position);
            high = high.max(position);
        }
    }
    if !(low.is_finite() && high.is_finite()) {
        return;
    }
    let mut fine = Grid::new(low, high, FINE);
    let mut broad = Grid::new(low, high, BROAD);
    for builder in builders.iter() {
        for (points, normals) in builder
            .positions
            .as_chunks::<3>()
            .0
            .iter()
            .zip(builder.normals.as_chunks::<3>().0)
        {
            let triangle = [0, 1, 2].map(|k| Vec3::from_array(points[k]));
            let normal = normals
                .iter()
                .map(|n| Vec3::from_array(*n))
                .sum::<Vec3>()
                .normalize_or_zero();
            fine.add(triangle, normal);
            broad.add(triangle, normal);
        }
    }
    for builder in builders.iter_mut() {
        let Builder {
            positions,
            normals,
            shades,
            contacts,
            ..
        } = &mut **builder;
        let surface = positions.iter().zip(normals.iter()).zip(shades.iter());
        contacts.clear();
        // About six triangles meet at a smooth vertex; look it up once.
        let mut known: MeshMap<[u32; 7], f32> = MeshMap::with_capacity(positions.len() / 5);
        contacts.extend(surface.map(|((position, normal), shade)| {
            let ([x, y, z], [i, j, k]) = (*position, *normal);
            let vertex = [x, y, z, i, j, k, *shade].map(f32::to_bits);
            if let Some(contact) = known.get(&vertex) {
                return *contact;
            }
            let (at, normal) = (Vec3::from_array(*position), Vec3::from_array(*normal));
            let hidden = FINE_WEIGHT * fine.facing(at, normal).min(1.0)
                + BROAD_WEIGHT * broad.facing(at, normal).min(1.0);
            // Sculpted surfaces already carry their own finer shading.
            let mut contact = (1.0 - hidden).max((DARKEST / shade.max(DARKEST)).min(1.0));
            if *shade >= 1.0 {
                // A gentle curve is form, not an edge.
                let ridge = (fine.turning(at) - 0.05).max(0.0) * (1.0 - 4.0 * hidden).max(0.0);
                contact = (contact + RIDGE_WEIGHT * ridge).min(BRIGHTEST);
            }
            known.insert(vertex, contact);
            contact
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(builder: &mut Builder, center: Vec3, u: Vec3, v: Vec3) {
        const N: i32 = 12;
        let at = |i: i32, j: i32| {
            center + u * (i as f32 / N as f32 - 0.5) + v * (j as f32 / N as f32 - 0.5)
        };
        for i in 0..N {
            for j in 0..N {
                let q = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                builder.tri([q[0], q[1], q[2]], Vec3::ONE);
                builder.tri([q[0], q[2], q[3]], Vec3::ONE);
            }
        }
    }

    fn shade_near(builder: &Builder, at: Vec3, facing: Vec3) -> f32 {
        let nearest = (0..builder.positions.len())
            .filter(|&i| Vec3::from_array(builder.normals[i]).dot(facing) > 0.9)
            .min_by(|&a, &b| {
                let distance = |i: usize| Vec3::from_array(builder.positions[i]).distance(at);
                distance(a).total_cmp(&distance(b))
            })
            .unwrap();
        builder.contacts[nearest]
    }

    #[test]
    fn open_surfaces_stay_bright_and_inside_corners_darken() {
        let mut floor = Builder::default();
        sheet(&mut floor, Vec3::ZERO, Vec3::Z, Vec3::X);
        shade(&mut [&mut floor]);
        assert!(floor.contacts.iter().all(|shade| *shade > 0.99));

        // A wall in another material still shades the floor it stands on.
        let mut floor = Builder::default();
        sheet(&mut floor, Vec3::ZERO, Vec3::Z, Vec3::X);
        let mut wall = Builder::default();
        sheet(&mut wall, Vec3::new(-0.2, 0.5, 0.0), Vec3::Y, Vec3::Z);
        shade(&mut [&mut floor, &mut wall]);
        let corner = shade_near(&floor, Vec3::new(-0.17, 0.0, 0.0), Vec3::Y);
        let open = shade_near(&floor, Vec3::new(0.42, 0.0, 0.0), Vec3::Y);
        assert!(corner < open - 0.08, "corner {corner} open {open}");
        assert!(corner >= DARKEST);
        assert!(open > 0.97);
    }

    #[test]
    fn a_raised_edge_catches_light_and_an_inside_corner_does_not() {
        // The same two sheets, seen from outside the corner and from inside.
        let corner = |outside: bool| {
            let mut b = Builder::default();
            let (u, v) = (Vec3::Z * 0.3, Vec3::X * 0.3);
            let up = Vec3::Y * 0.3;
            if outside {
                sheet(&mut b, Vec3::new(0.15, 0.0, 0.0), u, v);
                sheet(&mut b, Vec3::new(0.0, -0.15, 0.0), u, up);
            } else {
                sheet(&mut b, Vec3::new(0.15, 0.0, 0.0), u, v);
                sheet(&mut b, Vec3::new(0.0, 0.15, 0.0), up, u);
            }
            shade(&mut [&mut b]);
            let edge = shade_near(&b, Vec3::new(0.0, 0.0, 0.0), Vec3::Y);
            let open = shade_near(&b, Vec3::new(0.2, 0.0, 0.0), Vec3::Y);
            assert!((open - 1.0).abs() < 0.03, "open {open}");
            edge
        };
        let (raised, inside) = (corner(true), corner(false));
        assert!(raised > 1.1, "raised {raised}");
        assert!(raised <= BRIGHTEST);
        assert!(inside < 0.95, "inside {inside}");
    }

    #[test]
    fn a_convex_solid_is_not_darkened_by_itself() {
        let mut ball = Builder {
            res: (16, 24),
            smooth: true,
            ..default()
        };
        ball.blob(Vec3::ZERO, Vec3::splat(0.3), 0, 0.0, Vec3::ONE);
        shade(&mut [&mut ball]);
        let darkest = ball.contacts.iter().copied().fold(1.0, f32::min);
        assert!(darkest > 0.94, "{darkest}");
    }

    #[test]
    fn corners_that_shared_a_vertex_still_share_it() {
        let ball = || {
            let mut ball = Builder {
                res: (10, 14),
                smooth: true,
                ..default()
            };
            ball.blob(Vec3::ZERO, Vec3::splat(0.3), 0, 0.0, Vec3::ONE);
            ball
        };
        let vertices = |ball: Builder| ball.finish().unwrap().count_vertices();
        let plain = vertices(ball());
        let mut shaded = ball();
        shade(&mut [&mut shaded]);
        assert_eq!(vertices(shaded), plain);
    }

    #[test]
    fn an_already_sculpted_shade_is_kept_and_not_darkened_twice() {
        let mut floor = Builder::default();
        sheet(&mut floor, Vec3::ZERO, Vec3::Z, Vec3::X);
        floor.shades.fill(0.4);
        shade(&mut [&mut floor]);
        assert!(floor.shades.iter().all(|shade| *shade == 0.4));
        assert!(floor.contacts.iter().all(|contact| *contact == 1.0));
    }
}
