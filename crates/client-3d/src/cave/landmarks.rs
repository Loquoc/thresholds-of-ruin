//! Seeded wall-foot landmarks. Coordinates are local to the wall: x runs along
//! it, y rises from the floor, and positive z projects into the room.
use super::*;

/// Fallen plates overlap at the foot of a broken wall, grading into small chips
/// where the fan runs out. The head stays inside the source floor tile.
pub(super) fn scree_bank(
    out: &mut Builder,
    foot: Vec3,
    runout: Vec3,
    share: f32,
    seed: u64,
    tint: Vec3,
) {
    let along = Vec3::Y.cross(runout);
    let scale = 0.67 + 0.50 * share;
    let hand = if rand(seed, 247) < 0.5 { -1.0 } else { 1.0 };
    let head = foot + along * (rand(seed, 231) - 0.5) * 0.10;
    angular_boulder(
        out,
        head - Vec3::Y * 0.025,
        0.14 * scale,
        0.19 * scale,
        0.14 * scale,
        seed,
        tint * 0.75,
    );
    // Large plates dip downhill over each other; fragments at the toe lie flatter.
    for (i, (u, z, y, length, width, thick, dip)) in [
        (-0.11, 0.085, 0.043, 0.24, 0.14, 0.082, 0.29),
        (0.082, 0.026, 0.124, 0.22, 0.13, 0.081, 0.60),
        (0.15, 0.17, 0.028, 0.17, 0.11, 0.056, 0.32),
        (-0.068, 0.25, 0.017, 0.12, 0.092, 0.044, 0.19),
        (0.05, 0.34, 0.008, 0.078, 0.060, 0.032, 0.11),
        (-0.09, 0.43, 0.002, 0.045, 0.034, 0.020, 0.06),
    ]
    .into_iter()
    .enumerate()
    {
        let index = i as u32;
        let angle = (rand(seed, 250 + index) - 0.5) * 1.17;
        let strike = along * angle.cos() + runout * angle.sin();
        let dip_axis = runout * angle.cos() - along * angle.sin() - Vec3::Y * dip;
        let at = head + (along * (u * hand) + runout * z + Vec3::Y * y) * scale;
        boundary_slab(
            out,
            at,
            strike,
            dip_axis,
            length * scale,
            width * scale,
            thick * scale,
            seed.wrapping_add(u64::from(index) + 13),
            tint * (0.79 + 0.27 * rand(seed, 265 + index)),
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Frequency {
    Uncommon,
    Rare,
}

pub(super) fn frequency(seed: u64) -> Option<Frequency> {
    let r = rand(seed, 955);
    if r < 0.035 {
        Some(Frequency::Rare)
    } else if r < 0.18 {
        Some(Frequency::Uncommon)
    } else {
        None
    }
}

struct Frame {
    at: Vec3,
    across: Vec3,
    out: Vec3,
    height: f32,
    tint: Vec3,
}
impl Frame {
    fn point(&self, x: f32, y: f32, z: f32) -> Vec3 {
        self.at + self.across * x + Vec3::Y * (self.height * y) + self.out * z
    }
    /// A tabular raft with a chipped nose and a narrow rim of exposed frost.
    fn ice_sheet(&self, mesh: &mut Builder, length: f32, width: f32, seed: u64) {
        let chip = 0.22 + 0.44 * rand(seed, 81);
        let thickness = length * (0.16 + 0.09 * rand(seed, 82));
        let outline = [
            (-0.76, -1.0),
            (0.48, -0.94),
            (1.0, -0.38),
            (0.84, 0.70),
            (chip, 1.0),
            (-0.48, 0.80),
            (-1.0, 0.15),
        ];
        let edge = |i: usize| {
            let (x, z) = outline[i % outline.len()];
            let side = x * width;
            let along = z * length;
            (
                self.point(side * 0.94, -0.006, along * 0.94),
                self.point(side, thickness * 0.72, along),
                self.point(side * 0.91, thickness, along * 0.95),
            )
        };
        let crown = self.point(0.0, thickness, 0.0);
        let inside = self.point(0.0, thickness * 0.30, 0.0);
        for i in 0..outline.len() {
            let (a, b, c) = edge(i);
            let (d, e, f) = edge(i + 1);
            let cheek = self.tint * Vec3::new(0.57, 0.81, 1.04);
            mesh.tri_out([a, d, e], inside, cheek);
            mesh.tri_out([a, e, b], inside, cheek);
            let lip = self.tint * if (2..=4).contains(&i) { 1.23 } else { 1.02 };
            mesh.tri_out([b, e, f], inside, lip);
            mesh.tri_out([b, f, c], inside, lip);
            mesh.tri_out([c, f, crown], inside, self.tint);
        }
    }

    fn block(&self, mesh: &mut Builder, xyz: [f32; 3], half: [f32; 3], light: f32) {
        oriented_box(
            mesh,
            self.point(xyz[0], xyz[1], xyz[2]),
            self.out,
            self.across,
            half[2],
            half[0],
            half[1] * self.height,
            self.tint * light,
        );
    }
    // A tapering faceted strut between arbitrary points. Both ends are closed so a
    // broken rib, beam or cut pipe retains a silhouette from oblique viewpoints.
    fn strut(&self, mesh: &mut Builder, a: [f32; 3], b: [f32; 3], ra: f32, rb: f32, light: f32) {
        let a = self.point(a[0], a[1], a[2]);
        let b = self.point(b[0], b[1], b[2]);
        let axis = (b - a).normalize_or_zero();
        let (u, v) = basis(axis);
        let inside = (a + b) * 0.5;
        let ring = |i: usize| {
            let angle = i as f32 * std::f32::consts::TAU / 6.0;
            u * angle.cos() + v * angle.sin()
        };
        for i in 0..6 {
            let d = ring(i);
            let e = ring(i + 1);
            let tint = self.tint * light;
            mesh.tri_out([a + d * ra, a + e * ra, b + e * rb], inside, tint);
            mesh.tri_out([a + d * ra, b + e * rb, b + d * rb], inside, tint);
            mesh.tri_out([a, a + e * ra, a + d * ra], inside, tint * 0.84);
            mesh.tri_out([b, b + d * rb, b + e * rb], inside, tint * 1.10);
        }
    }
    /// A chipped, tapered slab. The long front and back remain recognisably
    /// split planes; truncated corners and an uneven crown show their thickness.
    fn standing_slab(
        &self,
        mesh: &mut Builder,
        foot: [f32; 3],
        half: [f32; 2],
        height: f32,
        lean: f32,
        seed: u64,
    ) {
        let outline: [(f32, f32); 8] = [
            (-0.81, -1.0),
            (0.64, -1.0),
            (1.0, -0.51),
            (0.95, 0.72),
            (0.58, 1.0),
            (-0.70, 1.0),
            (-1.0, 0.59),
            (-0.98, -0.63),
        ];
        let mut lower = [Vec3::ZERO; 8];
        let mut shoulder = [Vec3::ZERO; 8];
        let mut upper = [Vec3::ZERO; 8];
        let scar = if rand(seed, 1247) < 0.5 { -1.0 } else { 1.0 };
        for (i, (u, v)) in outline.iter().copied().enumerate() {
            let grain = rand(seed, 1251 + i as u32);
            // The flank bearing the scar falls away at the crown; the intact
            // flank keeps a flat bearing for the capstone.
            let broken = (u * scar).max(0.0);
            lower[i] = self.point(
                foot[0] + u * half[0] * 0.89,
                foot[1],
                foot[2] + v * half[1] * 0.92,
            );
            shoulder[i] = self.point(
                foot[0] + lean * 0.52 + u * half[0] * (1.04 + 0.11 * grain),
                foot[1] + height * (0.48 + 0.17 * grain),
                foot[2] + v * half[1] * (1.0 + 0.12 * grain),
            );
            upper[i] = self.point(
                foot[0] + lean + u * half[0] * (0.93 - 0.31 * broken),
                foot[1] + height * (0.97 - 0.13 * broken + 0.03 * grain),
                foot[2] + v * half[1] * (0.88 + 0.09 * grain),
            );
        }
        let inside = self.point(foot[0] + lean * 0.48, foot[1] + height * 0.46, foot[2]);
        for i in 0..outline.len() {
            let j = (i + 1) % outline.len();
            let grain = rand(seed, 1271 + i as u32);
            let shade = self.tint * (0.78 + 0.20 * grain);
            mesh.tri_out([lower[i], lower[j], shoulder[j]], inside, shade);
            mesh.tri_out([lower[i], shoulder[j], shoulder[i]], inside, shade);
            let shoulder_shade = self.tint * (0.89 + 0.25 * grain);
            mesh.tri_out([shoulder[i], shoulder[j], upper[j]], inside, shoulder_shade);
            mesh.tri_out([shoulder[i], upper[j], upper[i]], inside, shoulder_shade);
        }
        for i in 1..outline.len() - 1 {
            mesh.tri_out([upper[0], upper[i], upper[i + 1]], inside, self.tint * 1.12);
            mesh.tri_out([lower[0], lower[i], lower[i + 1]], inside, self.tint * 0.73);
        }
    }

    /// A rough lintel still has a single bedding face where it meets both
    /// uprights. Its exposed crown tilts toward the broken, overhanging end.
    fn megalith_lintel(&self, mesh: &mut Builder, hand: f32, seed: u64) {
        let silhouette = [
            (-0.298, 0.71),
            (-0.249, 0.694),
            (0.196, 0.694),
            (0.287, 0.716),
            (0.282, 0.779),
            (0.178, 0.846),
            (0.128, 0.905),
            (-0.095, 0.962),
            (-0.242, 0.911),
            (-0.288, 0.849),
        ];
        let mut front = [Vec3::ZERO; 10];
        let mut rear = [Vec3::ZERO; 10];
        for (i, (x, y)) in silhouette.into_iter().enumerate() {
            let grain = rand(seed, 1290 + i as u32);
            front[i] = self.point(hand * x, y, 0.112 + grain * 0.027);
            rear[i] = self.point(
                hand * x * 0.965,
                y - (y - 0.694) * 0.12,
                -0.047 + grain * 0.017,
            );
        }
        let core = self.point(0.0, 0.796, 0.038);
        let face = self.point(hand * -0.058, 0.82, 0.164);
        for i in 0..silhouette.len() {
            let j = (i + 1) % silhouette.len();
            let shade = self.tint * (0.87 + 0.19 * rand(seed, 1301 + i as u32));
            mesh.tri_out([rear[i], rear[j], front[j]], core, shade);
            mesh.tri_out([rear[i], front[j], front[i]], core, shade);
            mesh.tri_out([face, front[i], front[j]], core, shade * 1.02);
        }
        for i in 1..rear.len() - 1 {
            mesh.tri_out([rear[0], rear[i + 1], rear[i]], core, self.tint * 0.86);
        }
    }

    fn opening(&self, mesh: &mut Builder, width: f32, crown: f32, foot: f32, thickness: f32) {
        let mut prev = [-width, 0.0, 0.06];
        for i in 0..=8 {
            let angle = std::f32::consts::PI * i as f32 / 8.0;
            let p = [
                -width * angle.cos(),
                foot + (crown - foot) * angle.sin(),
                0.06,
            ];
            self.strut(
                mesh,
                prev,
                p,
                thickness,
                thickness,
                0.91 + 0.10 * angle.sin(),
            );
            prev = p;
        }
        self.strut(mesh, prev, [width, 0.0, 0.06], thickness, thickness, 0.92);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    mesh: &mut Builder,
    style: CaveStyle,
    tier: Frequency,
    at: Vec3,
    toward: Vec3,
    height: f32,
    seed: u64,
    tint: Vec3,
) {
    use CaveSurface::*;
    let surface = style.surface;
    let rare = tier == Frequency::Rare;
    let f = Frame {
        at,
        across: Vec3::new(toward.z, 0.0, -toward.x),
        out: -toward,
        height: height * if rare { 0.94 } else { 0.63 },
        tint,
    };
    let hand = if rand(seed, 959) < 0.5 { -1.0 } else { 1.0 };
    match surface {
        Ancient if style.finish == CaveFinish::Damp => {
            // Sunken vault: paired spillways stand proud of the ancient wall.
            f.opening(mesh, 0.21, 0.54, 0.20, 0.042);
            for x in [-0.16, 0.16] {
                f.block(mesh, [x, 0.13, 0.11], [0.035, 0.12, 0.14], 0.82);
            }
            if rare {
                f.block(mesh, [0.0, 0.66, 0.035], [0.26, 0.075, 0.080], 1.07);
                for x in [-0.17, 0.0, 0.17] {
                    f.strut(mesh, [x, 0.57, 0.085], [x, 0.36, 0.115], 0.034, 0.012, 1.17);
                }
            }
        }
        Granite if style.form == CaveForm::Coursed || style.form == CaveForm::Cut => {
            // The granite crypt carries carved tomb furniture on a low dais.
            f.block(mesh, [0.0, 0.075, 0.11], [0.25, 0.075, 0.135], 0.80);
            f.block(mesh, [0.0, 0.24, 0.12], [0.19, 0.105, 0.095], 0.95);
            f.block(
                mesh,
                [if rare { 0.052 } else { 0.0 }, 0.38, 0.13],
                [0.214, 0.042, 0.12],
                1.12,
            );
            if rare {
                f.block(mesh, [-0.14, 0.66, 0.03], [0.075, 0.28, 0.036], 0.95);
                f.strut(
                    mesh,
                    [-0.18, 0.93, 0.04],
                    [-0.092, 0.93, 0.04],
                    0.047,
                    0.047,
                    1.08,
                );
            }
        }
        Stone | Ancient | Catacomb | Sewer => {
            // Recessed windows, stelae, stacked burial slots, or a barred culvert.
            let (width, foot, crown, thickness) = match surface {
                Ancient => (0.24, 0.61, 0.91, 0.055),
                Catacomb => (0.22, 0.22, 0.52, 0.037),
                Sewer => (0.20, 0.12, 0.58, 0.043),
                _ => (0.16, 0.38, 0.80, 0.044),
            };
            f.opening(
                mesh,
                width,
                if rare { crown } else { crown * 0.78 },
                foot * 0.8,
                thickness,
            );
            f.block(
                mesh,
                [0.0, 0.065, 0.07],
                [width + 0.045, 0.065, 0.115],
                0.77,
            );
            if surface == Sewer {
                for i in -2..=2 {
                    f.strut(
                        mesh,
                        [i as f32 * 0.063, 0.08, 0.07],
                        [i as f32 * 0.063, 0.35, 0.07],
                        0.011,
                        0.011,
                        0.57,
                    );
                }
                if rare {
                    f.block(mesh, [0.0, 0.12, 0.14], [0.23, 0.035, 0.10], 1.10);
                }
            } else if rare && surface == Catacomb {
                f.block(mesh, [0.0, 0.62, 0.04], [0.26, 0.045, 0.105], 1.08);
                f.strut(
                    mesh,
                    [-0.14, 0.71, 0.07],
                    [0.11, 0.74, 0.09],
                    0.028,
                    0.018,
                    1.23,
                );
            } else if rare {
                f.block(mesh, [0.0, crown, 0.077], [0.077, 0.09, 0.083], 1.15);
                if surface == Ancient {
                    f.block(mesh, [0.0, 0.32, 0.10], [0.064, 0.19, 0.048], 0.95);
                }
            }
        }
        Wood | MineRock | Talus => {
            // Intact portal, braced timber set, or a slipped and partially buried frame.
            let slip = match surface {
                Talus => 0.16,
                MineRock => 0.054,
                _ => 0.0,
            };
            let top = if rare { 0.91 } else { 0.64 };
            let owner = mesh.owner;
            if surface == MineRock {
                mesh.owner = super::cutaway::timber(owner, 1.0, false);
            }
            for side in [-1.0, 1.0] {
                f.strut(
                    mesh,
                    [side * 0.20, 0.02, 0.09],
                    [side * 0.20 + hand * slip, top - slip * side, 0.025],
                    0.053,
                    0.042,
                    0.82,
                );
            }
            if surface == MineRock {
                mesh.owner = super::cutaway::timber(owner, 1.0, true);
            }
            f.strut(
                mesh,
                [-0.25 + hand * slip, top + slip, 0.025],
                [0.25 + hand * slip, top - slip, 0.025],
                0.052,
                0.052,
                1.13,
            );
            if surface == MineRock {
                mesh.owner = super::cutaway::timber(owner, 1.0, false);
            }
            if rare || surface == MineRock {
                f.strut(
                    mesh,
                    [-0.20, 0.08, 0.09],
                    [0.11 + hand * slip, top, 0.07],
                    0.032,
                    0.026,
                    0.92,
                );
            }
            mesh.owner = owner;
            if surface == Talus {
                for i in 0..if rare { 6 } else { 3 } {
                    let t = i as f32 * 0.07;
                    angular_boulder(
                        mesh,
                        f.point(hand * (0.22 - t), 0.0, 0.07 + t * 0.38),
                        0.12 - t * 0.13,
                        0.12 - t * 0.21,
                        0.105,
                        seed.wrapping_add(i),
                        f.tint * 0.85,
                    );
                }
            }
        }
        Fungal => {
            // Shelf fungi sprout at different levels on one decaying fruiting log.
            let foot = [hand * 0.095, 0.0, 0.055];
            let middle = [hand * 0.018, 0.44, 0.066];
            f.strut(mesh, foot, middle, 0.080, 0.062, 0.65);
            f.strut(
                mesh,
                middle,
                [hand * -0.065, 0.87, 0.039],
                0.061,
                0.031,
                0.75,
            );
            for (i, (x, y, radius)) in [
                (0.062, 0.16, 0.187),
                (-0.050, 0.41, 0.163),
                (-0.017, 0.67, 0.135),
            ]
            .into_iter()
            .enumerate()
            {
                let normal =
                    (f.out + f.across * (hand * if i == 1 { -0.57 } else { 0.29 })).normalize();
                let root = f.point(hand * x, y, 0.075);
                fungal_bracket(
                    mesh,
                    root,
                    normal,
                    radius * (0.94 + 0.11 * rand(seed, 975 + i as u32)),
                    seed.wrapping_add(i as u64),
                    tint * Vec3::new(0.88, 1.14, 1.05),
                );
            }
            if rare {
                fungal_bracket(
                    mesh,
                    f.point(hand * -0.11, 0.81, 0.055),
                    (f.out - f.across * hand * 0.50).normalize(),
                    0.11,
                    seed.wrapping_add(8),
                    tint * Vec3::new(1.12, 0.88, 1.18),
                );
            }
        }
        Rootwork | Earth => {
            let count = if rare { 5 } else { 3 };
            for i in 0..count {
                let t = i as f32 / (count - 1) as f32;
                let x = (t - 0.5) * 0.41;
                f.strut(
                    mesh,
                    [hand * 0.06, 0.96, 0.015],
                    [x * 0.52, 0.43, 0.10],
                    0.050,
                    0.035,
                    0.82,
                );
                f.strut(
                    mesh,
                    [x * 0.52, 0.43, 0.10],
                    [x, 0.06, 0.20],
                    0.035,
                    0.019,
                    0.92,
                );
                if rare {
                    f.strut(
                        mesh,
                        [x, 0.06, 0.20],
                        [x + hand * 0.065, 0.025, 0.28],
                        0.019,
                        0.008,
                        0.9,
                    );
                }
            }
            if surface == Earth {
                f.opening(mesh, 0.14, 0.42, 0.09, 0.052);
            }
        }
        Metal => {
            // Twin risers on a flanged pump body and an overhead return elbow.
            for x in [-0.135, 0.135] {
                f.strut(mesh, [x, 0.0, 0.10], [x, 0.76, 0.10], 0.044, 0.044, 0.9);
                for y in [0.22, 0.68] {
                    f.strut(mesh, [x, y, 0.10], [x, y + 0.04, 0.10], 0.061, 0.061, 1.18);
                }
            }
            f.strut(
                mesh,
                [-0.135, 0.76, 0.10],
                [0.135, 0.76, 0.10],
                0.046,
                0.046,
                1.0,
            );
            if rare {
                f.block(mesh, [0.0, 0.19, 0.13], [0.22, 0.18, 0.11], 0.78);
                f.strut(
                    mesh,
                    [0.0, 0.30, 0.14],
                    [0.0, 0.30, 0.27],
                    0.065,
                    0.09,
                    1.12,
                );
            }
        }
        Megalith => {
            if rare {
                // The lintel bears on the broad flat summits of two orthostats.
                for side in [-1.0, 1.0] {
                    f.standing_slab(
                        mesh,
                        [side * 0.177, 0.0, 0.038],
                        [0.072, 0.075],
                        0.76,
                        side * 0.010,
                        seed.wrapping_add(if side < 0.0 { 31 } else { 63 }),
                    );
                }
                f.megalith_lintel(mesh, hand, seed.wrapping_add(97));
            } else {
                let lean = hand * (0.016 + rand(seed, 1282) * 0.034);
                f.standing_slab(
                    mesh,
                    [-lean * 0.45, 0.0, 0.035],
                    [0.136, 0.082],
                    0.96,
                    lean,
                    seed,
                );
                // A packing stone remains partly visible at the uphill foot.
                f.standing_slab(
                    mesh,
                    [-hand * 0.105, 0.0, 0.093],
                    [0.067, 0.045],
                    0.135,
                    -lean * 0.16,
                    seed.wrapping_add(83),
                );
            }
        }
        GreyMist => {
            // A broken blind arcade: squat bases carry paired shafts and two
            // surviving springers. Fog remains visible through the open crown.
            for side in [-1.0, 1.0] {
                let x = side * 0.18;
                let spring = if rare || hand == side { 0.72 } else { 0.46 };
                f.block(mesh, [x, 0.052, 0.052], [0.088, 0.052, 0.078], 0.78);
                f.block(mesh, [x, 0.124, 0.048], [0.070, 0.025, 0.069], 1.06);
                for rib in [-1.0, 1.0] {
                    f.strut(
                        mesh,
                        [x + rib * 0.024, 0.14, 0.061],
                        [x + rib * 0.021, spring, 0.048],
                        0.032,
                        0.027,
                        0.92 + 0.07 * rib,
                    );
                }
                f.block(mesh, [x, spring, 0.054], [0.077, 0.026, 0.073], 1.14);
                let bend = [x - side * 0.041, spring + 0.095, 0.052];
                f.strut(mesh, [x, spring, 0.048], bend, 0.048, 0.040, 0.96);
                if rare || hand == side {
                    f.strut(
                        mesh,
                        bend,
                        [x - side * 0.112, spring + 0.16, 0.052],
                        0.040,
                        0.029,
                        1.13,
                    );
                }
            }
        }
        Geode | Ice | Obsidian | Threshold => {
            // Mineral habit changes the silhouette: druse fans, long glacier blades,
            // narrow glass splinters, and paired threshold sentinels.
            let (count, lean, radius, h) = match surface {
                Geode => (7, 0.92, 0.045, 0.61),
                Ice => (4, 0.56, 0.066, 0.91),
                Obsidian => (3, 0.29, 0.067, 0.86),
                Threshold => (2, 0.10, 0.085, 0.94),
                _ => (5, 0.46, 0.023, 0.63),
            };
            for i in 0..count {
                let t = i as f32 / (count - 1) as f32 - 0.5;
                let axis = (Vec3::Y + f.across * t * lean + f.out * 0.18).normalize();
                ice_shard(
                    mesh,
                    f.point(t * 0.38, 0.0, 0.083),
                    axis,
                    f.height * h * (0.67 + rand(seed, 981 + i) * 0.33),
                    radius * (1.0 - t.abs() * 0.48),
                    f.tint * (0.92 + t * 0.21),
                );
            }
            if rare {
                match surface {
                    Threshold => f.strut(
                        mesh,
                        [-0.20, 0.68, 0.05],
                        [0.20, 0.74, 0.05],
                        0.058,
                        0.042,
                        1.12,
                    ),
                    Obsidian => ice_shard(
                        mesh,
                        f.point(-0.14, 0.21, 0.11),
                        (f.out * 0.48 + f.across * hand * 0.22 + Vec3::Y).normalize(),
                        f.height * 0.69,
                        0.073,
                        tint * 0.79,
                    ),
                    Geode => {
                        // Broken vug: an asymmetric rind with a missing upper quadrant.
                        let lip = [
                            [-0.23, 0.04, 0.067],
                            [-0.21, 0.40, 0.060],
                            [-0.09, 0.64, 0.035],
                            [0.075, 0.61, 0.040],
                            [0.15, 0.46, 0.055],
                        ];
                        for edge in lip.windows(2) {
                            f.strut(mesh, edge[0], edge[1], 0.057, 0.048, 0.84);
                        }
                    }
                    Ice => f.strut(
                        mesh,
                        [-0.18, 0.43, 0.04],
                        [0.18, 0.09, 0.16],
                        0.058,
                        0.024,
                        1.17,
                    ),
                    _ => f.opening(mesh, 0.20, 0.55, 0.15, 0.027),
                }
            }
        }
        Watercourse => {
            // A scour notch beneath an overhanging meander bank. Bedrock
            // projects from the wall and gravel collects at its downstream toe.
            let bank = f.point(-hand * 0.07, 0.0, -0.025);
            angular_boulder(mesh, bank, 0.25, f.height * 0.42, 0.13, seed, tint * 0.78);
            angular_boulder(
                mesh,
                bank + Vec3::Y * f.height * 0.28 + f.out * 0.035,
                0.28,
                f.height * 0.17,
                0.145,
                seed.wrapping_add(31),
                tint * 1.12,
            );
            biome_deposit(
                mesh,
                Watercourse,
                f.point(hand * 0.09, 0.0, 0.13),
                toward,
                f.height,
                seed,
                tint,
            );
            if rare {
                // A stranded snag bridges the notch; its broken fork points into the stream.
                f.strut(
                    mesh,
                    [-hand * 0.23, 0.36, 0.025],
                    [hand * 0.22, 0.12, 0.20],
                    0.036,
                    0.019,
                    0.65,
                );
                f.strut(
                    mesh,
                    [hand * 0.05, 0.21, 0.13],
                    [hand * 0.11, 0.32, 0.19],
                    0.022,
                    0.009,
                    0.72,
                );
            }
        }
        Limestone => {
            // Joined calcite folds hang from a projecting lip, with uneven
            // free tips and shorter upward candles below.
            let crown = if rare { 0.86 } else { 0.52 };
            angular_boulder(
                mesh,
                f.point(0.0, crown, -0.035),
                0.23,
                0.083,
                0.15,
                seed,
                tint * 0.98,
            );
            for i in 0..if rare { 7 } else { 4 } {
                let x = -0.18 + i as f32 * if rare { 0.055 } else { 0.10 };
                let length = 0.11 + rand(seed, 870 + i) * 0.33;
                f.strut(
                    mesh,
                    [x, crown + 0.035, 0.044],
                    [x + 0.012, crown - length, 0.078],
                    0.043,
                    0.006,
                    1.08,
                );
            }
            stalagmite(
                mesh,
                f.point(0.07, 0.0, 0.13),
                f.height * 0.32,
                0.055,
                seed,
                tint,
            );
            if rare {
                stalagmite(
                    mesh,
                    f.point(-0.10, 0.0, 0.095),
                    f.height * 0.46,
                    0.078,
                    seed.wrapping_add(8),
                    tint,
                );
            }
        }
        Sandstone => {
            // A softer pedestal erodes beneath a wider, darker cap.
            let h = if rare { 0.64 } else { 0.48 };
            f.strut(
                mesh,
                [-hand * 0.08, 0.0, 0.09],
                [hand * 0.015, h, 0.085],
                0.13,
                0.071,
                0.88,
            );
            angular_boulder(
                mesh,
                f.point(hand * 0.025, h - 0.035, 0.08),
                0.191,
                0.075,
                0.131,
                seed,
                tint * 1.09,
            );
            if rare {
                f.strut(
                    mesh,
                    [hand * 0.16, 0.0, 0.07],
                    [hand * 0.19, 0.34, 0.09],
                    0.092,
                    0.054,
                    0.82,
                );
                angular_boulder(
                    mesh,
                    f.point(hand * 0.18, 0.31, 0.09),
                    0.123,
                    0.062,
                    0.086,
                    seed.wrapping_add(3),
                    tint,
                );
            }
        }
        Sinter => {
            let at = f.point(-hand * 0.055, 0.0, 0.08);
            biome_deposit(mesh, Sinter, at, toward, f.height, seed, tint);
            if rare {
                biome_deposit(
                    mesh,
                    Sinter,
                    f.point(hand * 0.16, 0.0, 0.12),
                    toward,
                    f.height * 0.44,
                    seed.wrapping_add(41),
                    tint * 0.87,
                );
                angular_boulder(
                    mesh,
                    f.point(-hand * 0.15, 0.0, 0.15),
                    0.12,
                    0.069,
                    0.10,
                    seed.wrapping_add(6),
                    tint * 1.12,
                );
            }
        }
        Basalt | Granite | Sculpted => {
            let count = if rare { 5 } else { 3 };
            for i in 0..count {
                let t = i as f32 / (count - 1) as f32;
                let p = f.point((t - 0.5) * 0.47, 0.0, 0.06 + rand(seed, 987 + i) * 0.08);
                let h = f.height * (0.28 + 0.65 * (1.0 - t) + 0.07 * rand(seed, 990 + i));
                match surface {
                    Basalt => hex_column(mesh, p, h, 0.085, tint * (0.8 + 0.24 * t)),
                    Granite => {
                        angular_boulder(mesh, p, 0.10, h, 0.095, seed.wrapping_add(i.into()), tint)
                    }
                    _ => stalagmite(mesh, p, h, 0.082, seed.wrapping_add(i.into()), tint),
                }
            }
            if rare && surface == Sculpted {
                f.opening(mesh, 0.18, 0.83, 0.34, 0.06);
            }
        }
    }
}

// At an exposed side of a mixed wall, both materials contribute to the
// silhouette. The substrate stays attached behind the younger deposit.
/// Deposit and substrate use the same seeded centers so their relief interlocks.
fn deposit_contact(
    f: &Frame,
    mesh: &mut Builder,
    hero: HeroPair,
    substrate: bool,
    seed: u64,
) -> bool {
    let hand = if rand(seed, 1135) < 0.5 { -1.0 } else { 1.0 };
    let shift = (rand(seed, 1180) - 0.5) * 0.065;
    let size = 0.86 + 0.23 * rand(seed, 1181);
    let x = |u: f32| shift + hand * size * u;
    match hero {
        HeroPair::SewerOutfall => {
            // Two coping stones leave a broken lip. The stream falls between them
            // then splays across the sill, projecting away from the brick.
            if substrate {
                for (side, width) in [(-1.0, 0.067), (1.0, 0.047)] {
                    f.block(
                        mesh,
                        [x(side * 0.14), 0.47, 0.04],
                        [width, 0.13, 0.065],
                        0.86,
                    );
                }
                f.block(
                    mesh,
                    [x(-0.03), 0.72, 0.042],
                    [0.14 * size, 0.068, 0.064],
                    1.02,
                );
            } else {
                for (offset, foot) in [(-0.04, -0.11), (0.014, 0.01), (0.044, 0.089)] {
                    f.strut(
                        mesh,
                        [x(offset), 0.56, 0.098],
                        [x(offset * 0.76), 0.18, 0.122],
                        0.024,
                        0.016,
                        1.07,
                    );
                    f.strut(
                        mesh,
                        [x(offset * 0.76), 0.18, 0.122],
                        [x(foot), 0.10, 0.19],
                        0.017,
                        0.005,
                        1.12,
                    );
                }
            }
        }
        HeroPair::RootedStone => {
            // A thick root slips between displaced courses and divides below the gap.
            if substrate {
                f.block(mesh, [x(-0.13), 0.69, 0.033], [0.108, 0.12, 0.057], 0.90);
                f.block(mesh, [x(0.12), 0.46, 0.036], [0.10, 0.145, 0.063], 1.02);
                f.block(mesh, [x(-0.13), 0.24, 0.018], [0.085, 0.096, 0.064], 0.83);
            } else {
                let knot = [x(-0.038), 0.40, 0.112];
                f.strut(
                    mesh,
                    [x(0.10), 0.84, 0.044],
                    [x(0.018), 0.64, 0.084],
                    0.044,
                    0.039,
                    0.96,
                );
                f.strut(mesh, [x(0.018), 0.64, 0.084], knot, 0.039, 0.031, 1.02);
                for (knee, toe, z) in [(-0.14, -0.21, 0.12), (0.028, 0.092, 0.17)] {
                    let bend = [x(knee), 0.19, z];
                    f.strut(mesh, knot, bend, 0.028, 0.018, 1.02);
                    f.strut(mesh, bend, [x(toe), 0.07, z + 0.014], 0.018, 0.006, 0.91);
                }
                f.strut(
                    mesh,
                    [x(0.018), 0.64, 0.084],
                    [x(0.17), 0.70, 0.101],
                    0.014,
                    0.004,
                    0.92,
                );
            }
        }
        HeroPair::MineGeode => {
            // The lower shell cups a radial fan; leave the upper lip fractured.
            for (i, (u, y)) in [
                (-0.15, 0.50),
                (-0.092, 0.29),
                (0.014, 0.23),
                (0.12, 0.31),
                (0.168, 0.48),
            ]
            .into_iter()
            .enumerate()
            {
                if substrate {
                    angular_boulder(
                        mesh,
                        f.point(x(u), y, 0.041),
                        0.065,
                        0.056,
                        0.063,
                        seed.wrapping_add(i as u64),
                        f.tint * 0.84,
                    );
                } else {
                    let axis =
                        (f.out * 0.56 + f.across * (hand * u * 3.8) + Vec3::Y * 0.66).normalize();
                    let height =
                        (0.14 - u.abs() * 0.21) * (0.90 + 0.17 * rand(seed, 1184 + i as u32));
                    ice_shard(
                        mesh,
                        f.point(x(u * 0.80), y + 0.015, 0.083),
                        axis,
                        height,
                        0.038 * size,
                        f.tint * (1.05 + 0.05 * i as f32),
                    );
                }
            }
        }
        HeroPair::MineFall => {
            if substrate {
                // Broken ledge with one surviving abutment.
                f.block(mesh, [x(-0.14), 0.57, 0.032], [0.071, 0.20, 0.061], 0.78);
                f.strut(
                    mesh,
                    [x(-0.18), 0.70, 0.037],
                    [x(0.11), 0.52, 0.063],
                    0.058,
                    0.031,
                    0.99,
                );
            } else {
                // A large slab lodged at the high side, finer scree at its toe.
                for (i, (u, y, radius)) in [
                    (-0.09, 0.44, 0.082),
                    (0.022, 0.28, 0.059),
                    (0.12, 0.19, 0.048),
                    (0.194, 0.11, 0.030),
                    (0.065, 0.10, 0.036),
                ]
                .into_iter()
                .enumerate()
                {
                    angular_boulder(
                        mesh,
                        f.point(x(u), y, 0.09 + u * 0.18),
                        radius * 1.20,
                        radius * 0.67,
                        radius,
                        seed.wrapping_add(i as u64),
                        f.tint * (0.89 + 0.05 * i as f32),
                    );
                }
            }
        }
        HeroPair::MegalithIce | HeroPair::MegalithEarth | HeroPair::MegalithRoots => {
            if substrate {
                // Two shoulders frame an open socket; the uphill stone leans away.
                f.standing_slab(
                    mesh,
                    [x(-0.14), 0.05, 0.025],
                    [0.085, 0.065],
                    0.66,
                    -hand * 0.030,
                    seed,
                );
                f.standing_slab(
                    mesh,
                    [x(0.11), 0.03, 0.034],
                    [0.057, 0.060],
                    0.42,
                    hand * 0.025,
                    seed.wrapping_add(1),
                );
            } else if hero == HeroPair::MegalithIce {
                // Pressure ice splays out from the cleft and feathers at its lip.
                for (u, y, length, width) in [
                    (-0.062, 0.24, 0.19, 0.046),
                    (0.026, 0.19, 0.14, 0.039),
                    (0.078, 0.14, 0.085, 0.028),
                ] {
                    ice_shard(
                        mesh,
                        f.point(x(u), y, 0.066),
                        (f.out * 0.48 + f.across * hand * u * 4.0 + Vec3::Y).normalize(),
                        length * size,
                        width,
                        f.tint * 1.11,
                    );
                }
            } else if hero == HeroPair::MegalithEarth {
                // Bank highest against the standing stone, thinning into fallen clods.
                for (i, (u, y, r)) in [
                    (-0.08, 0.11, 0.14),
                    (0.031, 0.08, 0.11),
                    (0.13, 0.042, 0.067),
                    (0.21, 0.023, 0.034),
                ]
                .into_iter()
                .enumerate()
                {
                    angular_boulder(
                        mesh,
                        f.point(x(u), y, 0.065),
                        r,
                        r * 0.53,
                        r * 0.71,
                        seed.wrapping_add(i as u64),
                        f.tint * (0.85 + i as f32 * 0.055),
                    );
                }
            } else {
                // A woody collar grips the shoulder before bending along the sill.
                let elbow = [x(-0.065), 0.46, 0.104];
                let fork = [x(-0.012), 0.19, 0.107];
                f.strut(mesh, [x(-0.18), 0.73, 0.042], elbow, 0.041, 0.036, 0.92);
                f.strut(mesh, elbow, fork, 0.036, 0.028, 1.04);
                for (u, z) in [(0.175, 0.12), (-0.095, 0.17)] {
                    let knee = [x(u * 0.55), 0.09, z];
                    f.strut(mesh, fork, knee, 0.026, 0.016, 0.96);
                    f.strut(mesh, knee, [x(u), 0.04, z + 0.015], 0.016, 0.005, 1.07);
                }
            }
        }
        HeroPair::ThawVent => {
            if substrate {
                // A wedge survives on each side of the open melt channel.
                for (side, y) in [(-1.0, 0.33), (1.0, 0.50)] {
                    ice_shard(
                        mesh,
                        f.point(x(side * 0.14), y, 0.045),
                        (f.out * 0.53 + Vec3::Y * 0.81 + f.across * (side * 0.24)).normalize(),
                        0.115 * size,
                        0.058,
                        f.tint * 1.04,
                    );
                }
            } else {
                // Crescent sinter rims grow outward as the water spills down.
                for (y, half_width, lip) in [
                    (0.63, 0.072, 0.10),
                    (0.42, 0.116, 0.14),
                    (0.21, 0.165, 0.19),
                ] {
                    let mut prev = [x(-half_width), y, 0.045];
                    for i in 1..=4 {
                        let a = std::f32::consts::PI * i as f32 * 0.25;
                        let next = [
                            x(-half_width * a.cos()),
                            y - 0.045 * a.sin(),
                            0.045 + (lip - 0.045) * a.sin(),
                        ];
                        f.strut(mesh, prev, next, 0.022, 0.022, 0.97 + 0.12 * a.sin());
                        prev = next;
                    }
                }
            }
        }
        _ => return false,
    }
    true
}

pub(super) fn contact(
    mesh: &mut Builder,
    key: MixKey,
    substrate: bool,
    center: Vec3,
    normal: Vec3,
    seed: u64,
    tint: Vec3,
) {
    use mix::ResolvedMixStyle::*;
    let f = Frame {
        at: center - Vec3::Y * 0.20,
        across: Vec3::Y.cross(normal),
        out: normal,
        height: 0.38,
        tint,
    };
    if deposit_contact(&f, mesh, key.hero, substrate, seed) {
        return;
    }
    let hand = if rand(seed, 1135) < 0.5 { -1.0 } else { 1.0 };
    if substrate {
        match key.resolved_style {
            Ruined => {
                f.block(mesh, [-hand * 0.12, 0.27, 0.020], [0.12, 0.25, 0.043], 0.89);
                f.block(
                    mesh,
                    [hand * 0.085, 0.56, 0.018],
                    [0.082, 0.13, 0.055],
                    0.96,
                );
            }
            Encrusted => {
                angular_boulder(
                    mesh,
                    f.point(0.0, 0.10, 0.006),
                    0.16,
                    0.13,
                    0.11,
                    seed,
                    tint * 0.82,
                );
            }
            Veined => {
                f.strut(
                    mesh,
                    [-0.19, 0.15, 0.012],
                    [0.16, 0.64, 0.016],
                    0.052,
                    0.033,
                    0.84,
                );
            }
            Layered => {
                f.block(mesh, [0.0, 0.26, 0.024], [0.23, 0.12, 0.058], 0.85);
            }
        }
        return;
    }
    match key.hero {
        HeroPair::SewerStone | HeroPair::SewerEarth => {
            let spread = 0.095;
            f.opening(mesh, spread, 0.74, 0.18, 0.028);
            f.block(
                mesh,
                [0.0, 0.12, 0.103],
                [spread + 0.03, 0.048, 0.059],
                1.07,
            );
            if key.hero == HeroPair::SewerStone {
                f.strut(
                    mesh,
                    [0.0, 0.15, 0.09],
                    [0.0, 0.66, 0.09],
                    0.014,
                    0.014,
                    0.69,
                );
            }
        }
        HeroPair::WoodEarth | HeroPair::FungalStone => {
            for i in 0..3 {
                let t = i as f32 - 1.0;
                let x = t * 0.116;
                if key.hero == HeroPair::FungalStone {
                    angular_boulder(
                        mesh,
                        f.point(x, 0.42 + t * 0.23, 0.078),
                        0.079,
                        0.026,
                        0.085,
                        seed.wrapping_add(i),
                        tint * 1.14,
                    );
                } else {
                    let r = 0.019;
                    f.strut(
                        mesh,
                        [hand * 0.064, 0.87, 0.044],
                        [x * 0.53, 0.40, 0.090],
                        r,
                        r * 0.80,
                        0.90,
                    );
                    f.strut(
                        mesh,
                        [x * 0.53, 0.40, 0.090],
                        [x, 0.06, 0.104],
                        r * 0.80,
                        r * 0.34,
                        0.99,
                    );
                }
            }
        }
        HeroPair::ObsidianIce | HeroPair::BasaltIce | HeroPair::MetalIce => {
            let downward = key.hero == HeroPair::MetalIce || key.hero == HeroPair::ObsidianIce;
            for i in 0..4 {
                let t = i as f32 / 3.0 - 0.5;
                let axis =
                    (normal * 0.77 + Vec3::Y * if downward { -0.76 } else { 0.54 } + f.across * t)
                        .normalize();
                ice_shard(
                    mesh,
                    f.point(t * 0.30, 0.40 + t * 0.46, 0.04),
                    axis,
                    0.10 + rand(seed, 1033 + i) * 0.10,
                    0.031 + rand(seed, 1043 + i) * 0.013,
                    tint * 1.10,
                );
            }
        }
        HeroPair::StoneEarth | HeroPair::AncientSand => {
            // Tilted fragments jut out from the torn face at unequal heights.
            f.strut(
                mesh,
                [-0.17, 0.12, 0.062],
                [0.04, 0.42, 0.095],
                0.047,
                0.032,
                0.87,
            );
            f.strut(
                mesh,
                [0.01, 0.51, 0.047],
                [0.16, 0.69, 0.084],
                0.057,
                0.035,
                1.05,
            );
        }
        HeroPair::LimestoneBasalt => {
            for i in 0..3 {
                let y = i as f32 * 0.19;
                f.block(
                    mesh,
                    [hand * (0.10 - y * 0.31), 0.14 + y, 0.07 - y * 0.08],
                    [0.19 - y * 0.16, 0.046, 0.092 - y * 0.11],
                    0.92 + y * 0.35,
                );
            }
        }
        HeroPair::SewerOutfall
        | HeroPair::RootedStone
        | HeroPair::MineGeode
        | HeroPair::MineFall
        | HeroPair::MegalithEarth
        | HeroPair::MegalithRoots
        | HeroPair::MegalithIce
        | HeroPair::ThawVent => unreachable!("handled by deposit_contact"),
        HeroPair::None => match key.resolved_style {
            Ruined => f.strut(
                mesh,
                [-0.16, 0.10, 0.065],
                [0.07, 0.52, 0.10],
                0.046,
                0.025,
                1.03,
            ),
            Encrusted => {
                for i in 0..3 {
                    let t = i as f32 * 0.09;
                    angular_boulder(
                        mesh,
                        f.point(t - 0.11, 0.32 + t, 0.078),
                        0.071,
                        0.052,
                        0.057,
                        seed.wrapping_add(i),
                        tint * 1.06,
                    );
                }
            }
            Veined => {
                f.strut(
                    mesh,
                    [-0.16, 0.20, 0.061],
                    [0.14, 0.66, 0.069],
                    0.018,
                    0.033,
                    1.11,
                );
                f.strut(
                    mesh,
                    [0.015, 0.47, 0.071],
                    [0.11, 0.30, 0.080],
                    0.018,
                    0.008,
                    1.13,
                );
            }
            Layered => f.block(
                mesh,
                [-hand * 0.05, 0.41, 0.070],
                [0.17, 0.044, 0.077],
                1.07,
            ),
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Intrusion {
    Root,
    Calcite,
}

impl Intrusion {
    pub(super) fn at(key: MixKey) -> Option<Self> {
        use CaveSurface::*;
        match (key.primary, key.secondary) {
            (Earth, Rootwork) => Some(Self::Root),
            (Limestone, Sandstone) => Some(Self::Calcite),
            _ => None,
        }
    }
    pub(super) fn material(self) -> CaveSurface {
        match self {
            Self::Root => CaveSurface::Rootwork,
            Self::Calcite => CaveSurface::Limestone,
        }
    }
    pub(super) fn wall(
        self,
        mesh: &mut Builder,
        center: Vec3,
        normal: Vec3,
        seed: u64,
        tint: Vec3,
    ) {
        let f = Frame {
            at: center,
            across: Vec3::Y.cross(normal),
            out: normal,
            height: 1.0,
            tint,
        };
        let hand = if rand(seed, 1180) < 0.5 { -1.0 } else { 1.0 };
        let offset = (rand(seed, 1181) - 0.5) * 0.12;
        match self {
            Self::Root => {
                let knot = [offset, -0.03, 0.08];
                f.strut(mesh, [-0.20 * hand, 0.34, -0.015], knot, 0.049, 0.040, 0.76);
                f.strut(mesh, knot, [hand * 0.16, -0.33, 0.024], 0.040, 0.017, 0.92);
                f.strut(
                    mesh,
                    knot,
                    [-hand * 0.26, -0.24, -0.004],
                    0.030,
                    0.010,
                    0.82,
                );
            }
            Self::Calcite => {
                // Travertine follows a bedding-plane seep. Drips grow from
                // its lower lip, so the whole deposit reads as one formation.
                f.strut(
                    mesh,
                    [-0.26, offset, -0.014],
                    [0.055, offset + 0.068, 0.072],
                    0.058,
                    0.045,
                    1.18,
                );
                f.strut(
                    mesh,
                    [0.055, offset + 0.068, 0.072],
                    [0.24, offset + 0.087, -0.006],
                    0.045,
                    0.018,
                    1.16,
                );
                for i in 0..3 {
                    let x = -0.13 + i as f32 * 0.075;
                    f.strut(
                        mesh,
                        [x, offset + 0.035, 0.045],
                        [
                            x + 0.016,
                            offset - 0.066 - rand(seed, 1183 + i) * 0.080,
                            0.057,
                        ],
                        0.025,
                        0.006,
                        1.21,
                    );
                }
            }
        }
    }
    pub(super) fn floor(
        self,
        mesh: &mut Builder,
        at: Vec3,
        seed: u64,
        tint: Vec3,
        seat: impl Fn(Vec3) -> Vec3,
    ) {
        let angle = rand(seed, 1188) * std::f32::consts::TAU;
        let along = Vec3::new(angle.cos(), 0.0, angle.sin());
        let f = Frame {
            at,
            across: along,
            out: Vec3::Y.cross(along),
            height: 1.0,
            tint,
        };
        match self {
            Self::Root => {
                f.strut(
                    mesh,
                    [-0.27, -0.008, -0.13],
                    [-0.04, 0.047, 0.015],
                    0.012,
                    0.031,
                    0.78,
                );
                f.strut(
                    mesh,
                    [-0.04, 0.047, 0.015],
                    [0.22, -0.012, 0.086],
                    0.031,
                    0.012,
                    0.94,
                );
                f.strut(
                    mesh,
                    [-0.04, 0.047, 0.015],
                    [0.076, -0.006, -0.16],
                    0.020,
                    0.007,
                    0.84,
                );
            }
            Self::Calcite => {
                // A low outer ramp leads to a chipped lip overlooking a basin.
                // Both wings die back into the bed instead of ending in flat caps.
                let span = 0.23 + 0.10 * rand(seed, 1194);
                let rise = 0.087 + 0.045 * rand(seed, 1195);
                // A shallow seep follows the bedding almost straight. Around a pool
                // the lip turns outward; an overflow can wear one wing down to its toe.
                let bend = 0.008 + 0.21 * rand(seed, 1215).powi(2);
                let sweep = (rand(seed, 1216) - 0.5) * 0.14;
                let apron = 0.064 + rand(seed, 1217) * 0.090;
                let spill = match rand(seed, 1218) {
                    v if v < 0.24 => 2,
                    v if v > 0.76 => 5,
                    _ => 8,
                };
                let section = |i: u32| {
                    let t = i as f32 / 7.0;
                    let arch = (std::f32::consts::PI * t).sin().max(0.0);
                    let x = (2.0 * t - 1.0) * span;
                    let z = arch
                        * (bend + sweep * (2.0 * t - 1.0) + 0.030 * (rand(seed, 1196 + i) - 0.5));
                    let height = if i == spill { 0.08 } else { 1.0 };
                    let h = height * arch * rise * (0.71 + 0.29 * rand(seed, 1205 + i));
                    [
                        f.point(x, -0.012, z + apron * arch),
                        f.point(x, h - 0.006, z),
                        f.point(x, h * 0.79 - 0.011, z - 0.032 * arch),
                        f.point(x, -0.018, z - 0.052 * arch),
                    ]
                    .map(&seat)
                };
                let mut left = section(0);
                for i in 1..=7 {
                    let right = section(i);
                    let inside = (left[0] + left[3] + right[0] + right[3]) * 0.25;
                    for (k, shade) in [0.94, 1.17, 0.72].into_iter().enumerate() {
                        mesh.tri_out([left[k], right[k], right[k + 1]], inside, tint * shade);
                        mesh.tri_out([left[k], right[k + 1], left[k + 1]], inside, tint * shade);
                    }
                    left = right;
                }
            }
        }
    }
}

/// A mixed floor site samples the same axis and footprint for both materials.
/// The loose material trails along `runout` onto the exposed substrate.
#[allow(clippy::too_many_arguments)]
pub(super) fn floor_deposit(
    mesh: &mut Builder,
    hero: HeroPair,
    substrate: bool,
    deposit_share: f32,
    bed: &[[f32; 3]],
    at: Vec3,
    runout: Vec3,
    seed: u64,
    tint: Vec3,
) {
    let f = Frame {
        at,
        across: Vec3::Y.cross(runout),
        out: runout,
        height: 1.0,
        tint,
    };
    let size = 0.78 + 0.24 * rand(seed, 1190);
    let hand = if rand(seed, 1191) < 0.5 { -1.0 } else { 1.0 };
    match (hero, substrate) {
        (HeroPair::SewerOutfall | HeroPair::RootedStone, true) => {
            // A tilted paving stone exposes the broken bank or the crown of a root.
            boundary_slab(
                mesh,
                f.point(hand * 0.075, 0.002, -0.085),
                runout,
                f.across,
                0.12 * size,
                0.092 * size,
                0.058 * size,
                seed,
                tint * 0.92,
            );
        }
        (HeroPair::SewerOutfall, false) => {
            // Gravel grades away from the broken coping, with a gap in the bank.
            for (i, (x, z, r)) in [
                (-0.052, -0.017, 0.073),
                (-0.08, 0.064, 0.041),
                (0.046, 0.022, 0.052),
                (0.09, 0.096, 0.031),
                (0.108, 0.164, 0.019),
            ]
            .into_iter()
            .enumerate()
            {
                angular_boulder(
                    mesh,
                    f.point(x * hand, -0.009, z),
                    r * size,
                    r * 0.57,
                    r * 1.12,
                    seed.wrapping_add(i as u64),
                    tint * (0.82 + 0.10 * rand(seed, 1194 + i as u32)),
                );
            }
        }
        (HeroPair::RootedStone, false) => {
            let knee = [hand * -0.047, 0.052, 0.010];
            f.strut(
                mesh,
                [hand * 0.081, 0.008, -0.21],
                knee,
                0.019,
                0.038 * size,
                0.86,
            );
            for (x, z) in [(-0.172, 0.179), (0.085, 0.236)] {
                let bend = [hand * x * 0.46, 0.035, z * 0.61];
                f.strut(mesh, knee, bend, 0.028 * size, 0.018, 0.98);
                f.strut(mesh, bend, [hand * x, -0.007, z], 0.018, 0.006, 0.89);
            }
        }
        (HeroPair::MineGeode, true) => {
            for (i, (x, z)) in [(-0.092, -0.082), (0.012, -0.136), (0.101, -0.065)]
                .into_iter()
                .enumerate()
            {
                angular_boulder(
                    mesh,
                    f.point(x * size, -0.016, z * size),
                    0.092 * size,
                    0.075 * size,
                    0.074 * size,
                    seed.wrapping_add(i as u64),
                    tint * 0.82,
                );
            }
        }
        (HeroPair::MineGeode, false) => {
            for (i, (x, z, h)) in [
                (-0.080, -0.045, 0.13),
                (-0.028, -0.074, 0.19),
                (0.038, -0.070, 0.158),
                (0.081, -0.012, 0.119),
                (0.112, 0.066, 0.066),
            ]
            .into_iter()
            .enumerate()
            {
                let axis = (runout * 0.39 + f.across * (x * 6.7) + Vec3::Y * 0.82).normalize();
                ice_shard(
                    mesh,
                    f.point(x, 0.008, z),
                    axis,
                    h * size,
                    (0.032 + h * 0.084) * size,
                    tint * (1.04 + rand(seed, 1194 + i as u32) * 0.16),
                );
            }
        }
        (HeroPair::MegalithIce | HeroPair::MegalithEarth | HeroPair::MegalithRoots, true) => {
            // Show the same chipped shoulders as the uprights, with one
            // broken lip levering out of the bed toward the deposit.
            let center = f.point(-0.047 * hand, 0.0, -0.10);
            let exposed = 1.0 - deposit_share;
            let half_length = size * (0.145 + 0.052 * exposed);
            let half_width = size * (0.079 + 0.031 * rand(seed, 1310) + 0.018 * exposed);
            let flag = Frame {
                at: center + Vec3::Y * ground_relief::facet_offset(bed, center, Vec3::Y),
                out: runout + Vec3::Y * (0.15 + 0.09 * rand(seed, 1311)),
                ..f
            };
            flag.standing_slab(
                mesh,
                [0.0, -0.028, 0.0],
                [half_width, half_length],
                size * (0.055 + 0.063 * exposed),
                hand * 0.010,
                seed,
            );
        }
        (HeroPair::MegalithIce, false) => {
            // Low overlapping ice rafts jam against the raised flag.
            for (i, (x, z, r)) in [
                (-0.084, 0.008, 0.15),
                (0.078, 0.065, 0.112),
                (0.025, 0.16, 0.078),
            ]
            .into_iter()
            .enumerate()
            {
                let length = r * size * (0.71 + 0.82 * deposit_share);
                let width = length * (0.50 + 0.22 * rand(seed, 1280 + i as u32));
                let axis =
                    (runout + f.across * (rand(seed, 1290 + i as u32) - 0.5) * 0.68).normalize();
                let side = Vec3::Y.cross(axis);
                let center = f.point(x * hand, 0.0, z);
                let support = |p| ground_relief::facet_offset(bed, p, Vec3::Y);
                // Three points carry a rigid plate. Two sit on its back edge
                // and the third reaches onto the next flag or into the joint.
                let back = center - axis * (0.7 * length);
                let left = support(back - side * (0.7 * width));
                let right = support(back + side * (0.7 * width));
                let front = support(center + axis * (0.7 * length));
                let pitch = ((front - 0.5 * (left + right)) / (1.4 * length)).clamp(-0.8, 0.8);
                let roll = ((right - left) / (1.4 * width)).clamp(-0.8, 0.8);
                let rear_support = (left + roll * 0.7 * width).max(right - roll * 0.7 * width);
                let lift = (front - pitch * 0.7 * length).max(rear_support + pitch * 0.7 * length);
                let raft = Frame {
                    at: center + Vec3::Y * (lift + 0.002 + i as f32 * 0.005),
                    out: axis + Vec3::Y * pitch,
                    across: side + Vec3::Y * roll,
                    height: 1.0,
                    tint: tint * Vec3::new(0.93, 1.03, 1.10),
                };
                raft.ice_sheet(mesh, length, width, seed.wrapping_add(i as u64 + 3));
            }
        }
        (HeroPair::MegalithEarth, false) => {
            // The bank is thick against the stone. Break its toe into low,
            // increasingly separated clods along the direction of runoff.
            let count = 2 + (3.0 * deposit_share + 2.3 * rand(seed, 1230)) as u32;
            let reach = (0.105 + 0.21 * deposit_share) * (0.86 + 0.27 * rand(seed, 1231));
            let head = (0.062 + 0.105 * deposit_share) * size;
            let bend = hand * (0.024 + 0.061 * rand(seed, 1232));
            for i in 0..count {
                let t = i as f32 / (count - 1) as f32;
                let radius = head * (1.0 - 0.79 * t) * (0.90 + 0.17 * rand(seed, 1234 + i));
                let x = bend * (2.8 * t).sin() + (rand(seed, 1242 + i) - 0.5) * radius;
                let z = -0.035 + reach * t * (0.66 + 0.34 * t);
                let base = ground_relief::dressed_support(bed, f.point(x, 0.0, z), Vec3::Y);
                angular_boulder(
                    mesh,
                    base - Vec3::Y * 0.004,
                    radius * (1.0 + 0.34 * rand(seed, 1250 + i)),
                    radius * (0.32 + 0.21 * deposit_share),
                    radius * (0.75 + 0.30 * rand(seed, 1258 + i)),
                    seed.wrapping_add(u64::from(i)),
                    tint * (0.83 + 0.14 * t),
                );
            }
        }
        (HeroPair::MegalithRoots, false) => {
            // A thick knee rides the flag. Unequal runners taper and settle
            // independently as they leave the coping and reach the earth.
            let seated = |x, rise, z| {
                let lift = ground_relief::facet_offset(bed, f.point(x, 0.0, z), Vec3::Y);
                [x, lift + rise, z]
            };
            let spread = 0.73 + 0.35 * deposit_share;
            let girth = 0.74 + 0.25 * deposit_share + 0.12 * rand(seed, 1300);
            let knee = seated(
                -hand * (0.04 + 0.045 * rand(seed, 1301)),
                0.068 * girth,
                -0.065,
            );
            let fork = seated(
                hand * (0.012 + 0.033 * rand(seed, 1302)),
                0.032 * girth,
                0.018,
            );
            let heel = seated(-0.15 * hand, 0.002, -0.18 * size);
            f.strut(mesh, heel, knee, 0.029 * girth, 0.043 * girth, 0.93);
            f.strut(mesh, knee, fork, 0.043 * girth, 0.029 * girth, 1.09);
            for (x, z, width) in [(0.17, 0.16, 0.022), (-0.106, 0.245, 0.029)] {
                let x = hand * x * spread;
                let z = z * spread * (0.96 + 0.12 * rand(seed, 1303));
                let bend = seated(x * (0.42 + 0.20 * rand(seed, 1304)), width * 0.85, z * 0.50);
                let tip = seated(x, -0.003, z);
                f.strut(mesh, fork, bend, width * girth, width * 0.60, 1.02);
                f.strut(mesh, bend, tip, width * 0.60, 0.004, 0.93);
            }
        }
        (HeroPair::MineFall, true) => {
            angular_boulder(
                mesh,
                f.point(hand * -0.058, -0.009, -0.099),
                0.126 * size,
                0.144 * size,
                0.104 * size,
                seed,
                tint * 0.79,
            );
        }
        (HeroPair::MineFall, false) => {
            for (i, (x, z, r)) in [
                (-0.055, -0.028, 0.091),
                (0.045, -0.040, 0.083),
                (0.094, 0.045, 0.059),
                (-0.008, 0.083, 0.054),
                (-0.076, 0.114, 0.042),
                (0.012, 0.173, 0.027),
                (0.058, 0.222, 0.019),
            ]
            .into_iter()
            .enumerate()
            {
                angular_boulder(
                    mesh,
                    f.point(x * hand, -0.008, z),
                    r * 1.32 * size,
                    r * 0.84 * size,
                    r * size,
                    seed.wrapping_add(i as u64 + 8),
                    tint * (0.87 + rand(seed, 1194 + i as u32) * 0.21),
                );
            }
        }
        (HeroPair::ThawVent, true) => {
            // Low ice plates leave an open outlet at the toe of the spring.
            for (i, (x, z)) in [(-0.096, -0.057), (0.115, -0.013)].into_iter().enumerate() {
                boundary_slab(
                    mesh,
                    f.point(x, 0.002, z),
                    runout,
                    f.across,
                    0.113 * size,
                    0.066 * size,
                    0.038 * size,
                    seed.wrapping_add(i as u64),
                    tint * 1.04,
                );
            }
        }
        (HeroPair::ThawVent, false) => {
            // An incomplete crescent of travertine follows the ice shelf.
            let mut prev = [hand * -0.145 * size, 0.018, -0.084];
            for i in 1..=6 {
                let angle = std::f32::consts::PI * i as f32 / 6.0;
                let next = [
                    hand * -0.145 * size * angle.cos(),
                    0.018 + 0.027 * angle.sin(),
                    -0.084 + 0.205 * size * angle.sin(),
                ];
                f.strut(
                    mesh,
                    prev,
                    next,
                    0.026 * size,
                    0.026 * size,
                    0.95 + 0.13 * angle.sin(),
                );
                prev = next;
            }
        }
        _ => unreachable!("floor deposit requires a geological contact"),
    }
}

#[cfg(test)]
mod contact_tests {
    use super::*;

    #[test]
    fn exposed_megalith_flags_have_a_lifted_lip_and_recede_as_cover_grows() {
        let bed = [[-1.0, 0.10, -1.0], [1.0, 0.10, -1.0], [0.0, 0.10, 1.0]];
        for pair in [
            HeroPair::MegalithIce,
            HeroPair::MegalithEarth,
            HeroPair::MegalithRoots,
        ] {
            for seed in 0..8 {
                let build = |share, support: &[[f32; 3]]| {
                    let mut mesh = Builder::default();
                    floor_deposit(
                        &mut mesh,
                        pair,
                        true,
                        share,
                        support,
                        Vec3::ZERO,
                        Vec3::Z,
                        seed,
                        Vec3::ONE,
                    );
                    mesh.positions
                };
                let light = build(0.16, &[]);
                let high =
                    |pts: &[[f32; 3]]| pts.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max);
                assert!(
                    (high(&build(0.16, &bed)) - high(&light) - 0.10).abs() < 0.001,
                    "exposed flag disappears into dressed floor"
                );
                assert!(
                    high(&light) > high(&build(0.84, &[])) + 0.018,
                    "deposit fails to bury broken stone"
                );
                let lip = light
                    .iter()
                    .filter(|p| p[2] > -0.05)
                    .map(|p| p[1])
                    .fold(f32::NEG_INFINITY, f32::max);
                let heel = light
                    .iter()
                    .filter(|p| p[2] < -0.17)
                    .map(|p| p[1])
                    .fold(f32::NEG_INFINITY, f32::max);
                assert!(
                    lip.is_finite() && heel.is_finite() && lip > heel + 0.018,
                    "flat fracture lip"
                );
            }
        }
    }

    #[test]
    fn fractured_ice_sheets_have_flat_crowns_and_blue_break_faces() {
        let mut mesh = Builder::default();
        floor_deposit(
            &mut mesh,
            HeroPair::MegalithIce,
            false,
            0.84,
            &[],
            Vec3::ZERO,
            Vec3::Z,
            9,
            Vec3::ONE,
        );
        let mut crown_area = 0.0;
        let mut blue_area = 0.0;
        for (tri, colors) in mesh
            .positions
            .as_chunks::<3>()
            .0
            .iter()
            .zip(mesh.colors.as_chunks::<3>().0.iter())
        {
            let [a, b, c] = tri.map(Vec3::from_array);
            let cross = (b - a).cross(c - a);
            let normal = cross.normalize_or_zero();
            if normal.y > 0.999 {
                crown_area += cross.length() * 0.5;
            }
            if normal.y.abs() < 0.65 && colors[0][2] > colors[0][0] * 1.18 {
                blue_area += cross.length() * 0.5;
            }
        }
        assert!(
            crown_area > 0.05 && blue_area > 0.005,
            "ice sheets lack exposed planar crowns or fractured edges"
        );
    }

    #[test]
    fn glacial_plates_follow_the_pitch_of_the_stone_in_both_directions() {
        let lift = |x: f32, z: f32| 0.15 + 0.24 * x - 0.17 * z;
        let corner = |x, z| [x, lift(x, z), z];
        let stone = [
            corner(-0.5, -0.5),
            corner(0.5, -0.5),
            corner(-0.5, 0.5),
            corner(-0.5, 0.5),
            corner(0.5, -0.5),
            corner(0.5, 0.5),
        ];
        for direction in [Vec3::X, Vec3::Z, Vec3::new(0.6, 0.0, 0.8)] {
            let plates = |bed: &[[f32; 3]]| {
                let mut mesh = Builder::default();
                floor_deposit(
                    &mut mesh,
                    HeroPair::MegalithIce,
                    false,
                    0.64,
                    bed,
                    Vec3::ZERO,
                    direction,
                    8,
                    Vec3::ONE,
                );
                mesh.positions
            };
            let flat = plates(&[]);
            let pitched = plates(&stone);
            assert!(!flat.is_empty());
            assert_eq!(flat.len(), pitched.len());
            for (a, b) in flat.iter().zip(pitched) {
                assert!(
                    (b[1] - a[1] - lift(a[0], a[2])).abs() < 1e-4,
                    "ice plate cuts through its sloping stone bed"
                );
            }
        }
    }

    #[test]
    fn root_knees_climb_flags_and_their_tips_return_to_the_floor() {
        let flag = [
            [-0.5, 0.10, -0.5],
            [0.5, 0.10, -0.5],
            [-0.5, 0.10, 0.04],
            [-0.5, 0.10, 0.04],
            [0.5, 0.10, -0.5],
            [0.5, 0.10, 0.04],
        ];
        for seed in 0..16 {
            let build = |bed: &[[f32; 3]], share| {
                let mut mesh = Builder::default();
                floor_deposit(
                    &mut mesh,
                    HeroPair::MegalithRoots,
                    false,
                    share,
                    bed,
                    Vec3::ZERO,
                    Vec3::Z,
                    seed,
                    Vec3::ONE,
                );
                mesh.positions
            };
            let on_stone = build(&flag, 0.64);
            assert!(
                on_stone.iter().any(|p| p[2] < 0.0 && p[1] > 0.14),
                "knee buried in stone, seed {seed}"
            );
            assert!(
                on_stone.iter().any(|p| p[2] > 0.12 && p[1] < 0.005),
                "tips float above floor, seed {seed}"
            );
            let reach = |share| build(&[], share).iter().map(|p| p[2]).fold(0.0, f32::max);
            assert!(
                reach(0.84) > reach(0.16) + 0.04,
                "fork does not spread with cover, seed {seed}"
            );
        }
    }

    #[test]
    fn clay_clods_rest_on_the_flags_and_reach_into_the_lower_bed() {
        // The head sits on a raised flag. Its fine tail reaches the exposed
        // bed beyond z = 0.08 and must descend independently of the head.
        let flag = [
            [-0.5, 0.12, -0.5],
            [0.5, 0.12, -0.5],
            [-0.5, 0.12, 0.08],
            [-0.5, 0.12, 0.08],
            [0.5, 0.12, -0.5],
            [0.5, 0.12, 0.08],
        ];
        let mut mesh = Builder::default();
        floor_deposit(
            &mut mesh,
            HeroPair::MegalithEarth,
            false,
            0.84,
            &flag,
            Vec3::ZERO,
            Vec3::Z,
            8,
            Vec3::ONE,
        );
        assert!(
            mesh.positions.iter().any(|p| p[2] < 0.0 && p[1] > 0.13),
            "the clay head is buried in the flag"
        );
        assert!(
            mesh.positions.iter().any(|p| p[2] > 0.14 && p[1] < 0.02),
            "the clay toe hangs above the exposed bed"
        );
    }

    #[test]
    fn clay_runout_breaks_into_different_numbers_of_clods() {
        let mut sizes = std::collections::BTreeSet::new();
        for seed in 0..32 {
            let mut clay = Builder::default();
            floor_deposit(
                &mut clay,
                HeroPair::MegalithEarth,
                false,
                0.40,
                &[],
                Vec3::ZERO,
                Vec3::Z,
                seed,
                Vec3::ONE,
            );
            sizes.insert(clay.positions.len());
        }
        assert!(
            sizes.len() >= 3,
            "the same five-clod group repeats at every clay bank"
        );
    }

    #[test]
    fn clay_runout_grows_at_the_stone_and_tapers_downhill() {
        for seed in 0..32 {
            let bounds = |share| {
                let mut mesh = Builder::default();
                floor_deposit(
                    &mut mesh,
                    HeroPair::MegalithEarth,
                    false,
                    share,
                    &[],
                    Vec3::ZERO,
                    Vec3::Z,
                    seed,
                    Vec3::ONE,
                );
                let mut head = 0.0f32;
                let mut toe = 0.0f32;
                let mut reach = 0.0f32;
                for &[_, y, z] in &mesh.positions {
                    if z < 0.05 {
                        head = head.max(y);
                    }
                    if z > 0.15 {
                        toe = toe.max(y);
                    }
                    reach = reach.max(z);
                }
                (head, toe, reach)
            };
            let (thin, _, short) = bounds(0.16);
            let (thick, toe, long) = bounds(0.84);
            assert!(thick > thin * 1.6 && long > short + 0.075);
            assert!(toe > 0.0 && thick > toe * 1.3);
        }
    }

    #[test]
    fn mine_frame_keeps_wood_separate_from_ore() {
        let mut mesh = Builder::default();
        draw(
            &mut mesh,
            CaveStyle {
                surface: CaveSurface::MineRock,
                ..Default::default()
            },
            Frequency::Rare,
            Vec3::ZERO,
            -Vec3::Z,
            1.0,
            49,
            Vec3::ONE,
        );
        assert!(!mesh.owners.is_empty());
        assert!(
            mesh.owners.iter().all(|uv| uv[1] == 0.875),
            "ore-bearing terrain material on a mine timber"
        );
    }

    #[test]
    fn misty_nave_keeps_its_ruined_opening_and_fungal_caps_project_in_tiers() {
        let build = |surface, tier| {
            let mut mesh = Builder::default();
            draw(
                &mut mesh,
                CaveStyle {
                    surface,
                    ..Default::default()
                },
                tier,
                Vec3::ZERO,
                -Vec3::Z,
                1.0,
                49,
                Vec3::ONE,
            );
            mesh.positions
        };
        let nave = build(CaveSurface::GreyMist, Frequency::Rare);
        assert!(
            nave.iter()
                .all(|p| !(p[0].abs() < 0.085 && (0.16..0.55).contains(&p[1]))),
            "the two piers leave an opening"
        );
        for side in [-1.0, 1.0] {
            assert!(
                nave.iter().any(|p| p[0] * side > 0.12 && p[1] > 0.57),
                "opposed arch springers survive"
            );
        }
        for tier in [Frequency::Uncommon, Frequency::Rare] {
            let fungus = build(CaveSurface::Fungal, tier);
            let lamps: Vec<_> = fungus.iter().filter(|p| p[2] > 0.16).collect();
            assert!(
                lamps.iter().any(|p| p[1] > 0.20) && lamps.iter().any(|p| p[1] < 0.18),
                "caps project over one another at different heights"
            );
            assert!(
                lamps.iter().any(|p| p[2] > 0.22),
                "cap margins project beyond the stem"
            );
        }
    }

    #[test]
    fn megalith_orthostats_and_trilithons_stand_at_the_wall_and_leave_the_passage_clear() {
        let view = tor_protocol::AtmosphereView {
            surface: Some("stone.megalith".into()),
            form: Some("shell.coursed".into()),
            ..Default::default()
        };
        let mut style = CaveStyle::from_atmosphere(Some(&view));
        assert_eq!(style.surface.index(), 23, "separate megalith material");
        assert_eq!(style.surface.cave_params().light.w, 23.0);
        assert_eq!(style.form, CaveForm::Coursed);
        // Isolate the landmark from ordinary scatter in the actual decoration path.
        style.formations = true;
        let build = |key, narrow| {
            let cell = IVec3::ZERO;
            let solid = Solid {
                key,
                lit: true,
                seen: true,
            };
            let mut solids = HashMap::from([
                (cell, solid),
                (IVec3::Y + IVec3::Z, solid),
                (2 * IVec3::Y + IVec3::Z, solid),
            ]);
            if narrow {
                solids.insert(IVec3::Y - IVec3::Z, solid);
            }
            let mut world = CaveWorld::default();
            world.update(
                solids,
                HashMap::from([(IVec3::Y, Appearance::Lit)]),
                HashSet::new(),
            );
            let mut mesh = Builder::default();
            world.decorate_biome_wall_features(&mut mesh, cell, solid, style);
            mesh
        };
        assert_eq!(frequency(0), Some(Frequency::Uncommon));
        assert_eq!(frequency(28), Some(Frequency::Rare));
        let single = build(0, false);
        let frame = build(28, false);
        assert!(single
            .positions
            .iter()
            .all(|p| p[2] > 0.18 && p[0].abs() < 0.38));
        assert!(frame
            .positions
            .iter()
            .all(|p| p[2] > 0.18 && p[0].abs() < 0.38));
        assert!(single.positions.iter().any(|p| p[1] > 0.83));
        // Two spaced uprights leave a void beneath the transverse capstone.
        assert!(frame
            .positions
            .iter()
            .all(|p| !(p[0].abs() < 0.063 && (0.70..1.17).contains(&p[1]))));
        for side in [-1.0, 1.0] {
            assert!(frame
                .positions
                .iter()
                .any(|p| p[0] * side > 0.12 && p[1] > 1.15));
        }
        assert!(frame.positions.as_chunks::<3>().0.iter().any(|tri| tri
            .iter()
            .all(|p| p[1] > 1.16)
            && tri.iter().any(|p| p[0] < -0.11)
            && tri.iter().any(|p| p[0] > 0.11)));
        let end_top = |side| {
            frame
                .positions
                .iter()
                .filter(|p| p[0] * side > 0.238)
                .map(|p| p[1])
                .fold(0.0f32, f32::max)
        };
        assert!(
            (end_top(-1.0) - end_top(1.0)).abs() > 0.043,
            "the broken end of the lintel descends below its broad shoulder"
        );
        assert!(
            build(28, true).positions.is_empty(),
            "a single-cell throat has no megalith"
        );
    }

    #[test]
    fn outfall_geode_and_vent_have_directional_relief() {
        use CaveSurface::*;
        let build = |base, deposit| {
            let (key, _) = MixKey::canonical(
                base,
                CaveForm::Sculpted,
                deposit,
                CaveForm::Sculpted,
                0.5,
                MixStyle::Auto,
            )
            .unwrap();
            let mut mesh = Builder::default();
            contact(&mut mesh, key, false, Vec3::ZERO, Vec3::Z, 13, Vec3::ONE);
            mesh.positions
        };
        // Falling water flares out over the sill only at the foot of the wall.
        let water = build(Sewer, Watercourse);
        let edge: Vec<_> = water.iter().filter(|p| p[2] > 0.17).collect();
        assert!(edge.len() >= 6 && edge.iter().all(|p| p[1] < -0.13));
        // Geode tips extend from both sides of the mineral pocket and above its lip.
        let crystal = build(MineRock, Geode);
        for side in [-1.0, 1.0] {
            assert!(crystal
                .iter()
                .any(|p| side * p[0] > 0.105 && p[2] > 0.125 && p[1] > 0.015));
        }
        // Each successive mineral rim spills further from the wall.
        let rim = build(Ice, Sinter);
        let front = |y: f32| {
            rim.iter()
                .filter(|p| (p[1] - y).abs() < 0.038)
                .map(|p| p[2])
                .fold(0.0_f32, f32::max)
        };
        let [upper, middle, lower] = [0.025, -0.060, -0.142].map(front);
        assert!(
            upper > 0.08 && middle > upper + 0.022 && lower > middle + 0.022,
            "{upper} {middle} {lower}"
        );
    }

    #[test]
    fn mixed_floor_sites_group_both_materials_and_leave_space_between_deposits() {
        use CaveSurface::*;
        let floors: Vec<_> = (-4..4)
            .flat_map(|z| (-6..6).map(move |x| IVec3::new(x, 0, z)))
            .collect();
        for (host, deposit) in [
            (Sewer, Watercourse),
            (Stone, Rootwork),
            (MineRock, Geode),
            (MineRock, Talus),
            (Ice, Sinter),
            (Megalith, Ice),
            (Megalith, Earth),
            (Megalith, Rootwork),
        ] {
            let style = CaveStyle {
                surface: host,
                form: CaveForm::Sculpted,
                ..Default::default()
            }
            .with_mix(BiomeMix::new(deposit, CaveForm::Sculpted, 0.5));
            let solid = Solid {
                seen: true,
                lit: true,
                key: 0,
            };
            let mut world = CaveWorld::default();
            world.update(
                floors
                    .iter()
                    .enumerate()
                    .map(|(i, &c)| {
                        (
                            c,
                            Solid {
                                key: i as u64,
                                ..solid
                            },
                        )
                    })
                    .collect(),
                floors
                    .iter()
                    .map(|&c| (c + IVec3::Y, Appearance::Lit))
                    .collect(),
                HashSet::new(),
            );
            world.update_styles(floors.iter().map(|&c| (c, style)).collect(), HashMap::new());
            let mut occupied = HashSet::new();
            for (key, &floor) in floors.iter().enumerate() {
                let solid = world.solids[&floor];
                let mut meshes = std::array::from_fn(|_| Builder::default());
                world.decorate_biome_mix_features(
                    &mut meshes,
                    floor,
                    solid,
                    Appearance::Lit,
                    None,
                    &[],
                );
                let host_mesh = &meshes[host.index()];
                let deposit_mesh = &meshes[deposit.index()];
                assert_eq!(
                    host_mesh.positions.is_empty(),
                    deposit_mesh.positions.is_empty(),
                    "{host:?}/{deposit:?}, {key}"
                );
                if !deposit_mesh.positions.is_empty() {
                    occupied.insert(floor);
                    for &p in host_mesh.positions.iter().chain(&deposit_mesh.positions) {
                        let floor_y =
                            floor.y as f32 + 0.5 + world.floor_y_offset(p[0], p[2], floor);
                        assert!(
                            (p[0] - floor.x as f32).abs() < 0.50
                                && (p[2] - floor.z as f32).abs() < 0.50
                                && p[1] - floor_y < 0.28,
                            "{host:?}/{deposit:?}, {key}: {p:?} in {floor:?} at height {floor_y}"
                        );
                    }
                }
            }
            for &p in &occupied {
                for axis in [IVec3::X, IVec3::Z] {
                    assert!(
                        !(occupied.contains(&(p + axis)) && occupied.contains(&(p + 2 * axis))),
                        "{host:?}/{deposit:?}: three deposits in a row at {p:?}"
                    );
                }
            }
            let occupied = occupied.len();
            assert!(
                (8..40).contains(&occupied),
                "{host:?}/{deposit:?}: {occupied} occupied"
            );
        }
    }

    #[test]
    fn new_hero_reliefs_vary_both_materials_and_fit_the_open_face() {
        use CaveSurface::*;
        for (base, deposit) in [
            (Sewer, Watercourse),
            (Stone, Rootwork),
            (MineRock, Geode),
            (MineRock, Talus),
            (Ice, Sinter),
        ] {
            let (key, _) = MixKey::canonical(
                base,
                CaveForm::Sculpted,
                deposit,
                CaveForm::Sculpted,
                0.5,
                MixStyle::Auto,
            )
            .unwrap();
            for substrate in [true, false] {
                let vertices = |seed| {
                    let mut mesh = Builder::default();
                    contact(
                        &mut mesh,
                        key,
                        substrate,
                        Vec3::ZERO,
                        Vec3::Z,
                        seed,
                        Vec3::ONE,
                    );
                    mesh.positions
                };
                let first = vertices(6);
                assert_ne!(
                    first,
                    vertices(49),
                    "{base:?}/{deposit:?}, substrate={substrate}"
                );
                assert_eq!(first, vertices(6));
                assert!(first.iter().any(|p| p[2] > 0.07));
                for seed in 0..32 {
                    assert!(
                        vertices(seed).iter().all(|p| p[0].abs() < 0.37
                            && (-0.23..0.18).contains(&p[1])
                            && (-0.12..0.30).contains(&p[2])),
                        "{base:?}/{deposit:?}, substrate={substrate}, seed={seed}"
                    );
                }
            }
        }
    }
}
