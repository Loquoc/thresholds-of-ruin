//! Closed cross sections let the same mask clip colour, depth and light.
use super::*;

// All vertices of each triangle carry the same x/z source column. Quarter
// units tag caps. Half units tag the newly exposed side of an uncut neighbour;
// its direction is packed in the z fraction. See discard_cutaway in cave.wesl.
pub(super) fn owner(cell: IVec3, neighbour: Option<IVec3>) -> [f32; 2] {
    let [x, z] = [cell.x as f32, cell.z as f32];
    match neighbour {
        None => [x, z],
        Some(d) => {
            let side = SIDES
                .iter()
                .position(|&dir| dir == d)
                .expect("lateral wall face");
            [x + 0.5, z + side as f32 * 0.125]
        }
    }
}

/// Tag an exposed exterior face whose adjacent cell has never been observed
/// (`!open.contains_key(&(cell + d))`), such as the outer vertical skirt below
/// a floor slab. Keeps `tag.x == 0.0` for cutaway clipping while `tag.y == 0.5`
/// tells `cave.wesl` to shade it as neutral cross-section rock.
pub(super) fn inferred_owner(cell: IVec3) -> [f32; 2] {
    [cell.x as f32, cell.z as f32 + 0.5]
}

/// Fractional tags retain the clipping column while identifying fitted wood
/// and its grain direction. Zero coverage is the surrounding wall in a relief.
pub(super) fn timber(owner: [f32; 2], coverage: f32, horizontal: bool) -> [f32; 2] {
    [
        owner[0] + if horizontal { 0.0625 } else { 0.0 },
        owner[1] + 0.625 + coverage * 0.25,
    ]
}

pub(super) fn iron(owner: [f32; 2]) -> [f32; 2] {
    [owner[0], owner[1] + 0.9375]
}

/// Intersect the actual sculpted triangles (including attached relief) with
/// the cut plane. This closes the irregular edge without overlapping the skin.
pub(super) fn slice_edges(positions: &[[f32; 3]], height: f32, edges: &mut Vec<[Vec3; 2]>) {
    for tri in positions.as_chunks::<3>().0 {
        let p = tri.map(Vec3::from_array);
        let mut points = [Vec3::ZERO; 2];
        let mut n = 0;
        for (a, b) in [(p[0], p[1]), (p[1], p[2]), (p[2], p[0])] {
            if (a.y < height) != (b.y < height) {
                // Use identical arithmetic whichever direction the adjoining
                // triangle traverses this edge.
                let (lo, hi) = if a.y < b.y { (a, b) } else { (b, a) };
                let mut cut = lo.lerp(hi, (height - lo.y) / (hi.y - lo.y));
                cut.y = height;
                points[n] = cut;
                n += 1;
            }
        }
        if n == 2 {
            edges.push(points);
        }
    }
}

pub(super) fn cap(rock: &mut Builder, cell: IVec3, edges: &[[Vec3; 2]], tint: Vec3) {
    rock.owner = [cell.x as f32 + 0.25, cell.z as f32];
    let center = cell.as_vec3() - Vec3::Y * 0.15;
    for &[a, b] in edges {
        rock.tri_out([center, a, b], center - Vec3::Y, tint);
    }
}

/// A cropped, observed ceiling underside resting on a disclosed wall. Only
/// these shallow ledges rise past the usual open-room cutaway.
#[derive(Clone, Copy, PartialEq)]
pub struct RoofLip {
    pub wall_dir: IVec3,
    pub(super) surface: CaveSurface,
    marks: FaceMarks,
    key: u64,
    lit: bool,
}

impl RoofLip {
    pub(crate) fn bounds(&self, cell: IVec3) -> (Vec3, Vec3) {
        let wall = self.wall_dir.as_vec3();
        let along = Vec3::Y.cross(wall).abs() * 0.5;
        let center = cell.as_vec3() + wall * 0.335 - Vec3::Y * 0.5;
        let half = along + wall.abs() * 0.165;
        (
            center - half - Vec3::Y * 0.30,
            center + half + Vec3::Y * 0.12,
        )
    }

    pub fn new(
        wall_dir: IVec3,
        surface: CaveSurface,
        key: u64,
        lit: bool,
        tokens: &[&str],
    ) -> Option<Self> {
        let mut marks = FaceMarks::default();
        for &token in tokens {
            if matches!(
                token,
                "formation.stalactite"
                    | "formation.lava_drip"
                    | "formation.icicle"
                    | "relief.coffer"
                    | "relief.beams"
            ) {
                marks.add(token);
            }
        }
        (!marks.is_empty()).then_some(Self {
            wall_dir,
            surface,
            marks,
            key,
            lit,
        })
    }

    pub(super) fn mesh(self, cell: IVec3, out: &mut Builder) {
        let wall = self.wall_dir.as_vec3();
        let along = Vec3::Y.cross(wall);
        let bottom = cell.as_vec3() - Vec3::Y * 0.5;
        out.owner = owner(cell + self.wall_dir, None);
        out.coverage = Appearance::terrain(true, self.lit);
        let mut grid = [[Vec3::ZERO; (N + 1) as usize]; (N + 1) as usize];
        for i in 0..=N {
            for j in 0..=N {
                grid[i as usize][j as usize] = bottom
                    + along * (i as f32 / N as f32 - 0.5)
                    + wall * (0.17 + 0.33 * j as f32 / N as f32);
            }
        }
        self.marks.mesh(
            out,
            &grid,
            &[[1.0; (N + 1) as usize]; (N + 1) as usize],
            &[[Vec3::ONE; (N + 1) as usize]; (N + 1) as usize],
            Vec3::ONE,
            Vec3::NEG_Y,
            Vec2::NEG_Y,
            self.surface == CaveSurface::MineRock,
            self.key,
            0.30,
        );
        // The broken-away section has a top and fascia. Its inner edge is only
        // one third of a cell from the wall, leaving the playable room open.
        let k = N as usize;
        let lower = [grid[0][0], grid[k][0], grid[k][k], grid[0][k]];
        let upper = lower.map(|p| p + Vec3::Y * 0.12);
        let inside = bottom + wall * 0.335 + Vec3::Y * 0.06;
        let tint = Vec3::splat(0.66);
        for i in 0..4 {
            let j = (i + 1) % 4;
            out.tri_out([lower[i], lower[j], upper[j]], inside, tint);
            out.tri_out([lower[i], upper[j], upper[i]], inside, tint);
        }
        out.tri_out([upper[0], upper[2], upper[1]], inside, tint);
        out.tri_out([upper[0], upper[3], upper[2]], inside, tint);
    }
}

impl CaveWorld {
    /// Where walls that hide the character open, as `discard_cutaway` has it.
    pub fn cut_height(&self) -> Option<f32> {
        self.cut_level.map(|level| level as f32 - 0.15)
    }

    pub fn update_cutaway(&mut self, level: i32, lips: HashMap<IVec3, RoofLip>) -> HashSet<IVec3> {
        let mut dirty = HashSet::new();
        if self.cut_level != Some(level) {
            let base = self.cut_level.map_or(level, |old| old.min(level));
            dirty.extend(
                self.solids
                    .keys()
                    .filter(|p| p.y >= base)
                    .copied()
                    .map(chunk_of),
            );
            self.cut_level = Some(level);
        }
        for (at, shape) in &lips {
            if self.roof_lips.get(at) != Some(shape) {
                dirty.insert(chunk_of(*at));
            }
        }
        for at in self.roof_lips.keys() {
            if !lips.contains_key(at) {
                dirty.insert(chunk_of(*at));
            }
        }
        self.roof_lips = lips;
        dirty
    }
}
