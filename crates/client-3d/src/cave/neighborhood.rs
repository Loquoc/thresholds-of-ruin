//! Local dependencies shared by chunk invalidation and terrain meshing.
use super::*;

// The edge of a cell is half a unit nearer than its center. Even a blocker
// two cells away can change the floor's 1.65-unit falloff at that edge.
const FLOOR_REACH: IVec3 = IVec3::new(2, 1, 2);

fn chunks(cell: IVec3, reach: IVec3) -> impl Iterator<Item = IVec3> {
    let lo = chunk_of(cell - reach);
    let hi = chunk_of(cell + reach);
    (lo.x..=hi.x).flat_map(move |x| {
        (lo.y..=hi.y).flat_map(move |y| (lo.z..=hi.z).map(move |z| IVec3::new(x, y, z)))
    })
}

/// The callback distinguishes changed values from a cell entering or
/// leaving the map. Only the latter can change the occupied volume.
pub(super) fn changed_cells<T: PartialEq>(
    old: &HashMap<IVec3, T>,
    new: &HashMap<IVec3, T>,
    mut changed: impl FnMut(IVec3, Option<(&T, &T)>),
) {
    for (&cell, value) in new {
        match old.get(&cell) {
            Some(previous) if previous == value => {}
            Some(previous) => changed(cell, Some((previous, value))),
            None => changed(cell, None),
        }
    }
    for &cell in old.keys() {
        if !new.contains_key(&cell) {
            changed(cell, None);
        }
    }
}

pub(super) fn changed_styles<T: PartialEq>(
    dirty: &mut HashSet<IVec3>,
    edges: &mut EdgeCache,
    old: &HashMap<IVec3, T>,
    new: &HashMap<IVec3, T>,
) {
    changed_cells(old, new, |cell, _| {
        edges.forget(cell);
        dirty.extend(chunks(cell, FLOOR_REACH));
    });
}

pub(super) fn geometry_change(dirty: &mut HashSet<IVec3>, edges: &mut EdgeCache, cell: IVec3) {
    edges.forget(cell);
    // Tall formations test clearance two cells away.
    dirty.extend(chunks(cell, IVec3::splat(2)));
}

/// Before face-specific relief, the shape of a shared vertex depends on
/// the cells touching it and the incoming material's displacement limit.
/// Floor pins have a wider reach and invalidate the whole cache separately.
#[derive(Default)]
pub(super) struct EdgeCache(pub(super) HashMap<IVec3, (f32, Vec3)>);

impl EdgeCache {
    fn forget(&mut self, cell: IVec3) {
        if self.0.is_empty() {
            return;
        }
        let center = cell * (2 * N);
        for a in [-N, N] {
            for b in [-N, N] {
                // Include corners once, then only the interiors of the
                // other eight edges. All coordinates are integer lattice units.
                for i in 0..=N {
                    let t = 2 * i - N;
                    self.0.remove(&(center + IVec3::new(a, b, t)));
                    if i != 0 && i != N {
                        self.0.remove(&(center + IVec3::new(t, a, b)));
                        self.0.remove(&(center + IVec3::new(b, t, a)));
                    }
                }
            }
        }
    }
}

/// Group blockers by horizontal chunk and exact floor level. Include a
/// two-cell border so queries on either side of a seam see the same pins.
#[derive(Default)]
pub(super) struct FloorPins(HashMap<IVec3, Vec<Vec2>>);

impl FloorPins {
    pub(super) fn update(
        &mut self,
        dirty: &mut HashSet<IVec3>,
        old: &HashSet<IVec3>,
        new: &HashSet<IVec3>,
    ) {
        if old == new {
            return;
        }
        for &cell in old.symmetric_difference(new) {
            dirty.extend(chunks(cell, FLOOR_REACH));
        }
        self.0.clear();
        for &cell in new {
            for tile in chunks(cell, IVec3::new(FLOOR_REACH.x, 0, FLOOR_REACH.z)) {
                self.0
                    .entry(IVec3::new(tile.x, cell.y, tile.z))
                    .or_default()
                    .push(cell.as_vec3().xz());
            }
        }
    }

    pub(super) fn near(&self, chunk: IVec3) -> bool {
        let y = chunk.y * CHUNK;
        !self.0.is_empty()
            && (y..=y + CHUNK)
                .any(|level| self.0.contains_key(&IVec3::new(chunk.x, level, chunk.z)))
    }

    pub(super) fn scale(&self, lattice: IVec3) -> f32 {
        if self.0.is_empty() {
            return 1.0;
        }
        let p = lattice.as_vec3() / (2 * N) as f32;
        let key = IVec3::new(
            (p.x.round() as i32).div_euclid(CHUNK),
            (p.y + 0.5).floor() as i32,
            (p.z.round() as i32).div_euclid(CHUNK),
        );
        let Some(pins) = self.0.get(&key) else {
            return 1.0;
        };
        let mut closest = f32::INFINITY;
        for &pin in pins {
            closest = closest.min(p.xz().distance_squared(pin));
        }
        ((closest.sqrt() - 0.85) / 0.80).clamp(0.0, 1.0)
    }
}

/// The four axial and four diagonal neighbors are shared by every sample
/// on a face. Only the interpolation weights vary across the grid.
pub(super) struct FaceLighting {
    sides: [[bool; 2]; 2],
    corners: [[bool; 2]; 2],
    tint: [[Option<Vec3>; 2]; 2],
}

impl FaceLighting {
    pub(super) fn new(
        world: &CaveWorld,
        cell: IVec3,
        d: IVec3,
        u: IVec3,
        v: IVec3,
        surface: CaveSurface,
        buried: bool,
    ) -> Self {
        let front = cell + d;
        let axes = [[-u, u], [-v, v]];
        let sides = axes.map(|axis| axis.map(|delta| world.solid(front + delta)));
        let corners = axes[0].map(|du| axes[1].map(|dv| world.solid(front + du + dv)));
        let mut tint = [[None; 2]; 2];
        if !buried {
            let own = surface.boundary_albedo().max(Vec3::splat(0.08));
            for (axis, offsets) in axes.into_iter().enumerate() {
                for (side, offset) in offsets.into_iter().enumerate() {
                    if sides[axis][side] {
                        continue;
                    }
                    if let Some(other) = world
                        .effective_face_surface(cell + offset, d)
                        .filter(|&other| other != surface)
                    {
                        tint[axis][side] = Some(
                            (other.boundary_albedo() / own)
                                .clamp(Vec3::splat(0.68), Vec3::splat(1.38)),
                        );
                    }
                }
            }
        }
        Self {
            sides,
            corners,
            tint,
        }
    }

    pub(super) fn sample(&self, u: f32, v: f32) -> (f32, Vec3) {
        let (i, j) = (usize::from(u > 0.0), usize::from(v > 0.0));
        let (wu, wv) = (u.abs().powi(2), v.abs().powi(2));
        let occ = f32::from(u8::from(self.sides[0][i])) * wu
            + f32::from(u8::from(self.sides[1][j])) * wv
            + f32::from(u8::from(self.corners[i][j])) * wu * wv * 0.6;
        let mut accum = Vec3::ZERO;
        let mut total = 0.0;
        for (coord, ratio) in [(u, self.tint[0][i]), (v, self.tint[1][j])] {
            let Some(ratio) = ratio else {
                continue;
            };
            let t = ((coord.abs() - 0.20) / 0.80).clamp(0.0, 1.0);
            let w = t * t * (3.0 - 2.0 * t);
            if w > 0.0 {
                accum += Vec3::ONE.lerp(ratio, 0.46 * w) * w;
                total += w;
            }
        }
        (
            (1.0 - 0.42 * occ).max(0.35),
            if total > 0.0 {
                accum / total
            } else {
                Vec3::ONE
            },
        )
    }
}
