//! Interchangeable head-local equipment. Authored silhouettes are fitted to
//! the uncovered cranium; callers apply the resolved head frame, never world offsets.
use super::super::outfit::CrownClearance;
use super::*;
mod feathers;
mod shell;
use feathers::FeatherStyle;
#[cfg(test)]
use feathers::{
    cream_covert_path, emit_feather_vane, feather_fraction, feather_section, plume_path,
    FEATHER_STATIONS,
};
#[cfg(test)]
use feathers::{cream_coverts, plume_feather};
use shell::{compact_rim, rim, ring_point, CrownRecipe};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum HeadwearKind {
    LeatherHat,
    IronSkullCap,
    HardHat,
    Fedora,
    ConicalHat,
    DentedPot,
    CrystalHelmet,
    Plumed,
    Etched,
    Crested,
    Visored,
}

impl HeadwearKind {
    pub(crate) const ALL: [Self; 11] = [
        Self::LeatherHat,
        Self::IronSkullCap,
        Self::HardHat,
        Self::Fedora,
        Self::ConicalHat,
        Self::DentedPot,
        Self::CrystalHelmet,
        Self::Plumed,
        Self::Etched,
        Self::Crested,
        Self::Visored,
    ];
    pub(crate) const NAMES: [&'static str; 11] = [
        "leather-hat",
        "iron-skull-cap",
        "hard-hat",
        "fedora",
        "conical-hat",
        "dented-pot",
        "crystal-helmet",
        "plumed-helmet",
        "etched-helmet",
        "crested-helmet",
        "visored-helmet",
    ];

    pub(crate) fn parse(name: &str) -> Option<Self> {
        Self::NAMES
            .iter()
            .position(|candidate| *candidate == name)
            .map(|index| Self::ALL[index])
    }

    pub(crate) const fn covers_scalp(self) -> bool {
        true
    }

    pub(crate) const fn covers_face(self) -> bool {
        matches!(self, Self::Visored)
    }

    pub(crate) const fn covers_ears(self) -> bool {
        matches!(
            self,
            Self::CrystalHelmet | Self::Plumed | Self::Etched | Self::Crested | Self::Visored
        )
    }
}

const BROW: f32 = 0.245;
const IRON: Vec3 = Vec3::new(0.30, 0.34, 0.39);
const BRASS: Vec3 = Vec3::new(0.76, 0.56, 0.25);
const LEATHER: Vec3 = Vec3::new(0.39, 0.22, 0.10);
const RED: Vec3 = Vec3::new(0.66, 0.09, 0.06);

fn dome(p: &mut Parts, color: Vec3, pointed: bool) {
    CrownRecipe {
        profile: &[
            (BROW, 0.145),
            (0.29, 0.14),
            (0.335, 0.108),
            (if pointed { 0.405 } else { 0.365 }, 0.012),
        ],
        facets: 24,
        color,
        faceted: false,
        dented: false,
    }
    .emit(&mut p.metal);
    rim(&mut p.metal, BROW, 0.146, 0.008, color * 1.25);
}

fn rivets(p: &mut Parts, color: Vec3) {
    for i in 0..12 {
        p.metal.blob(
            ring_point(i as f32 * TAU / 12.0, BROW + 0.013, 0.149),
            Vec3::splat(0.005),
            1,
            0.0,
            color,
        );
    }
}

// Crown-to-jaw envelope: y, lateral radius, forward radius, front edge angle.
// The eye-height opening stays wide; below it the plates turn toward the cheeks.
const CHEEK_ROWS: [(f32, f32, f32, f32); 5] = [
    (BROW, 0.145, 0.1508, 0.80),
    (0.195, 0.140, 0.154, 0.83),
    (0.155, 0.137, 0.150, 0.78),
    (0.115, 0.125, 0.140, 0.67),
    (0.085, 0.110, 0.125, 0.70),
];
const CHEEK_COLUMNS: usize = 8;

fn cheek_point(side: f32, row: usize, column: usize, inner: bool, top: f32) -> Vec3 {
    let (mut y, mut rx, mut rz, mut front) = CHEEK_ROWS[row];
    if row == 0 && top != BROW {
        let (base_y, base_rx, base_rz, base_front) = CHEEK_ROWS[1];
        let rise = (top - base_y) / (BROW - base_y);
        y = top;
        rx = base_rx + (rx - base_rx) * rise;
        rz = base_rz + (rz - base_rz) * rise;
        front = base_front + (front - base_front) * rise;
    }
    let angle = front + (2.05 - front) * column as f32 / CHEEK_COLUMNS as f32;
    let inset = if inner { 0.006 } else { 0.0 };
    Vec3::new(
        side * angle.sin() * (rx - inset),
        y,
        angle.cos() * (rz - inset) - 0.012,
    )
}

/// Closed curved plates frame the cheeks and taper around the jaw, without
/// covering the eyes or mouth. Their top edge shares the crown's outer surface.
const NAPE_BOTTOM: f32 = 0.175;

/// Lower rear opening, shared with the nape-band recipe. Open caps retain
/// the lowest rim allowance; ornaments never determine hair emergence.
pub(super) fn rear_hair_edge(kind: HeadwearKind) -> f32 {
    match kind {
        HeadwearKind::Plumed
        | HeadwearKind::Etched
        | HeadwearKind::Crested
        | HeadwearKind::Visored => seated_point(Vec3::Y * NAPE_BOTTOM).y,
        _ => seated_point(Vec3::Y * (BROW - 0.010)).y,
    }
}

fn guards(p: &mut Parts, color: Vec3, trim: Vec3) {
    guards_to(p, color, trim, BROW);
}

fn guards_to(p: &mut Parts, color: Vec3, trim: Vec3, top: f32) {
    for side in [-1.0, 1.0] {
        for row in 0..CHEEK_ROWS.len() - 1 {
            for column in 0..CHEEK_COLUMNS {
                for inner in [false, true] {
                    let q = [
                        cheek_point(side, row, column, inner, top),
                        cheek_point(side, row, column + 1, inner, top),
                        cheek_point(side, row + 1, column + 1, inner, top),
                        cheek_point(side, row + 1, column, inner, top),
                    ];
                    let center = (q[0] + q[2]) * 0.5;
                    let axis = Vec3::new(0.0, center.y, -0.012);
                    p.metal.quad_out(
                        q,
                        if inner { center * 2.0 - axis } else { axis },
                        color * if inner { 0.68 } else { 1.0 },
                    );
                }
            }
            for column in [0, CHEEK_COLUMNS] {
                p.metal.quad_out(
                    [
                        cheek_point(side, row, column, false, top),
                        cheek_point(side, row + 1, column, false, top),
                        cheek_point(side, row + 1, column, true, top),
                        cheek_point(side, row, column, true, top),
                    ],
                    cheek_point(
                        side,
                        row,
                        if column == 0 { 1 } else { column - 1 },
                        false,
                        top,
                    ),
                    color,
                );
            }
        }
        for row in [0, CHEEK_ROWS.len() - 1] {
            for column in 0..CHEEK_COLUMNS {
                let q = [
                    cheek_point(side, row, column, false, top),
                    cheek_point(side, row, column + 1, false, top),
                    cheek_point(side, row, column + 1, true, top),
                    cheek_point(side, row, column, true, top),
                ];
                p.metal.quad_out(
                    q,
                    q[0] + Vec3::Y * if row == 0 { -0.01 } else { 0.01 },
                    color,
                );
            }
        }
        let edge: Vec<_> = (0..CHEEK_ROWS.len())
            .map(|row| cheek_point(side, row, 0, false, top))
            .collect();
        tube(
            &mut p.metal,
            &edge,
            &vec![(0.0035, 0.0035); edge.len()],
            trim,
        );
        p.metal.blob(
            cheek_point(side, 0, 4, false, top) + Vec3::new(side * 0.003, -0.012, 0.0),
            Vec3::new(0.009, 0.014, 0.014),
            2,
            0.0,
            trim,
        );
    }
    // Continue the crown and cheek guards around the occiput. A flat nape
    // rectangle could meet at its center yet leave its outer corners detached.
    // Rows share the adjacent cheek edge, including the interpolated lower end.
    let top_row = if top == BROW {
        (BROW, 0.145, 0.1508)
    } else {
        let rise = (top - 0.195) / (BROW - 0.195);
        (
            top,
            0.140 + (0.145 - 0.140) * rise,
            0.154 + (0.1508 - 0.154) * rise,
        )
    };
    let rows = [top_row, (0.195, 0.140, 0.154), (NAPE_BOTTOM, 0.1385, 0.152)];
    const COLUMNS: usize = 16;
    let point = |row: usize, col: usize, inner: bool| {
        let (y, rx, rz) = rows[row];
        let angle = 2.05 + (TAU - 4.10) * col as f32 / COLUMNS as f32;
        let inset = if inner { 0.006 } else { 0.0 };
        Vec3::new(
            angle.sin() * (rx - inset),
            y,
            angle.cos() * (rz - inset) - 0.012,
        )
    };
    for row in 0..rows.len() - 1 {
        for col in 0..COLUMNS {
            for inner in [false, true] {
                let q = [
                    point(row, col, inner),
                    point(row, col + 1, inner),
                    point(row + 1, col + 1, inner),
                    point(row + 1, col, inner),
                ];
                let axis = Vec3::new(0.0, (q[0].y + q[2].y) * 0.5, -0.012);
                p.metal.quad_out(
                    q,
                    if inner { q[0] + q[2] - axis } else { axis },
                    color * if inner { 0.68 } else { 1.0 },
                );
            }
        }
        for col in [0, COLUMNS] {
            p.metal.quad_out(
                [
                    point(row, col, false),
                    point(row + 1, col, false),
                    point(row + 1, col, true),
                    point(row, col, true),
                ],
                point(row, if col == 0 { 1 } else { COLUMNS - 1 }, false),
                color,
            );
        }
    }
    for row in [0, rows.len() - 1] {
        for col in 0..COLUMNS {
            let q = [
                point(row, col, false),
                point(row, col, true),
                point(row, col + 1, true),
                point(row, col + 1, false),
            ];
            p.metal.quad_out(
                q,
                q[0] + Vec3::Y * if row == 0 { -0.01 } else { 0.01 },
                color,
            );
        }
    }
}

fn leather_hat(p: &mut Parts, dye: crate::props::Finish) {
    // The open mouth starts horizontally in the band. A capped, tilted
    // tube both cut through the scalp and left a visible gap above the rim.
    p.matte.tube_open_start(
        &[
            Vec3::new(0.0, BROW, -0.012),
            Vec3::new(0.0, 0.27, -0.012),
            Vec3::new(0.0, 0.32, -0.025),
            Vec3::new(0.03, 0.395, -0.055),
            Vec3::new(0.12, 0.395, -0.075),
            Vec3::new(0.18, 0.305, -0.085),
        ],
        &[
            Vec2::new(0.15, 0.153),
            Vec2::splat(0.146),
            Vec2::splat(0.13),
            Vec2::splat(0.075),
            Vec2::splat(0.032),
            Vec2::splat(0.004),
        ],
        10,
        &|_, _, _| dye.leather(LEATHER),
    );
    rim(
        &mut p.matte,
        BROW,
        0.152,
        0.012,
        dye.leather(LEATHER) * 1.25,
    );
    for side in [-1.0, 1.0] {
        p.matte.extrude(
            &[
                Vec2::new(-0.045, 0.0),
                Vec2::new(0.055, 0.0),
                Vec2::new(0.025, -0.07),
            ],
            Vec3::new(side * 0.14, BROW, -0.04),
            Vec3::Z,
            Vec3::Y,
            0.009,
            dye.leather(LEATHER),
        );
        for i in 0..4 {
            let root = Vec3::new(
                side * (0.095 + i as f32 * 0.01),
                0.27 + i as f32 * 0.012,
                0.112 - i as f32 * 0.008,
            );
            ornament_parts::leaf(
                &mut p.metal,
                root,
                Vec3::new(side * 0.3, 1.0, 0.0),
                0.026,
                0.007,
                dye.trim(BRASS),
            );
        }
    }
}

fn fedora_top(a: f32) -> Vec3 {
    // A low felt crown, tapered sides and paired front pinches distinguish a
    // fedora from a tall straight-sided top hat. The crease stays above the
    // actual head-local cranium, whose crown is at approximately y=0.284.
    Vec3::new(
        a.sin() * (0.115 - 0.055 * a.cos().max(0.0).powi(2)),
        0.335 + 0.025 * a.sin().abs(),
        a.cos() * 0.125 - 0.012,
    )
}

fn fedora(p: &mut Parts, dye: crate::props::Finish) {
    let brown = dye.primary(Vec3::new(0.36, 0.24, 0.15));
    annular_brim(
        &mut p.matte,
        BROW,
        Vec2::new(0.140, 0.1456),
        Vec2::new(0.235, 0.215),
        0.0,
        brown,
    );
    for i in 0..32 {
        let a = i as f32 * TAU / 32.0;
        let b = (i + 1) as f32 * TAU / 32.0;
        let upper = [fedora_top(a), fedora_top(b)];
        p.matte.quad_out(
            [
                ring_point(a, BROW, 0.144),
                ring_point(b, BROW, 0.144),
                upper[1],
                upper[0],
            ],
            Vec3::new(0.0, 0.30, -0.012),
            brown,
        );
        // A long center crease, rather than a single conical indentation.
        let crease = |v: Vec3| Vec3::new(0.0, 0.312 + 0.016 * ((v.z + 0.012) / 0.125).abs(), v.z);
        p.matte.quad_out(
            [upper[0], upper[1], crease(upper[1]), crease(upper[0])],
            Vec3::Y * 0.30,
            brown * 0.78,
        );
    }
    rim(
        &mut p.matte,
        BROW + 0.022,
        0.143,
        0.014,
        dye.secondary(DARK * 2.0),
    );
}

/// Sample the emitted cone rather than guessing its forward plane. Its bent
/// axis makes a constant-z ornament disappear into the cloth.
fn cone_inlay(p: &Parts, at: Vec2) -> Vec3 {
    p.matte
        .outer_surface(Vec3::new(at.x, at.y, -0.4), Vec3::Z)
        .expect("conical ornament lies on the crown")
        + Vec3::Z * 0.005
}

fn conical_hat(p: &mut Parts, dye: crate::props::Finish) {
    let blue = dye.primary(Vec3::new(0.09, 0.20, 0.43));
    headwear_parts::open_witch_hat(p, blue, dye.trim(BRASS) * 0.7);
    let gold = dye.trim(Vec3::new(0.98, 0.78, 0.26));
    for (x, y, size) in [
        (-0.045, 0.34, 0.03),
        (0.0, 0.495, 0.021),
        (0.05, 0.30, 0.021),
    ] {
        let center = cone_inlay(p, Vec2::new(x, y));
        let points: Vec<_> = (0..10)
            .map(|i| {
                let a = i as f32 * TAU / 10.0;
                let r = if i % 2 == 0 { size } else { size * 0.43 };
                cone_inlay(p, Vec2::new(x + a.sin() * r, y + a.cos() * r))
            })
            .collect();
        for i in 0..10 {
            p.gold.tri_out(
                [center, points[i], points[(i + 1) % 10]],
                center - Vec3::Z,
                gold,
            );
        }
    }
    // A wide crescent has actual negative space between its horns.
    let crescent = |t: f32, inner: bool| {
        let a = -PI * 0.5 + t * PI;
        Vec2::new(
            0.047 - a.cos() * if inner { 0.008 } else { 0.043 },
            0.405 + a.sin() * 0.038,
        )
    };
    for i in 0..16 {
        let a = i as f32 / 16.0;
        let b = (i + 1) as f32 / 16.0;
        // Project a fine grid, not just the outline: a broad flat quad
        // between fitted edges cuts through the curved crown in its middle.
        // Keep the same 5 mm surface offset rather than floating the entire
        // crescent forward to conceal that chord-intersection defect.
        for column in 0..8 {
            let left = column as f32 / 8.0;
            let right = (column + 1) as f32 / 8.0;
            let at = |t, across| crescent(t, false).lerp(crescent(t, true), across);
            let q = [
                cone_inlay(p, at(a, left)),
                cone_inlay(p, at(b, left)),
                cone_inlay(p, at(b, right)),
                cone_inlay(p, at(a, right)),
            ];
            p.gold.quad_out(q, q[0] - Vec3::Z, gold);
        }
    }
}

fn pot(p: &mut Parts, dye: crate::props::Finish) {
    CrownRecipe {
        profile: &[(BROW, 0.157), (0.32, 0.148), (0.378, 0.142), (0.388, 0.012)],
        facets: 16,
        color: dye.metal(IRON) * 0.8,
        faceted: false,
        dented: true,
    }
    .emit(&mut p.metal);
    rim(&mut p.metal, BROW, 0.16, 0.009, dye.metal(IRON) * 1.35);
    for side in [-1.0, 1.0] {
        tube(
            &mut p.metal,
            &[
                Vec3::new(side * 0.151, 0.31, -0.055),
                Vec3::new(side * 0.21, 0.30, -0.055),
                Vec3::new(side * 0.21, 0.26, 0.035),
                Vec3::new(side * 0.151, 0.27, 0.035),
            ],
            &[(0.009, 0.009); 4],
            dye.metal(IRON),
        );
    }
    for i in 0..7 {
        let a = 0.35 + i as f32 * 0.85;
        p.metal.blob(
            ring_point(a, 0.28 + (i % 3) as f32 * 0.035, 0.148),
            Vec3::new(0.014, 0.02, 0.008),
            1,
            0.0,
            dye.leather(Vec3::new(0.43, 0.22, 0.10)),
        );
    }
}

fn crystal(p: &mut Parts, dye: crate::props::Finish) {
    let ice = Vec3::new(0.77, 0.88, 0.98);
    let profile = [(BROW, 0.15), (0.315, 0.145), (0.37, 0.09), (0.405, 0.012)];
    // Broad differently angled glass facets carry the material. Continuous
    // opaque longitude ribs made the transparent shell read as a wire cage.
    for row in 0..profile.len() - 1 {
        for column in 0..10 {
            let a = column as f32 * TAU / 10.0;
            let b = (column + 1) as f32 * TAU / 10.0;
            let q = [
                ring_point(a, profile[row].0, profile[row].1),
                ring_point(b, profile[row].0, profile[row].1),
                ring_point(b, profile[row + 1].0, profile[row + 1].1),
                ring_point(a, profile[row + 1].0, profile[row + 1].1),
            ];
            let radial = Vec3::new(((a + b) * 0.5).sin(), 0.0, ((a + b) * 0.5).cos());
            let center = (q[0] + q[1] + q[2] + q[3]) * 0.25 + radial * 0.006;
            let inside = Vec3::new(0.0, center.y, -0.012);
            for face in 0..4 {
                let pigment = match (column + row + face) % 4 {
                    0 => Vec3::new(0.58, 0.75, 0.96),
                    1 => Vec3::new(0.84, 0.90, 1.0),
                    2 => Vec3::new(0.69, 0.74, 0.94),
                    _ => ice,
                };
                let opacity = if face == 1 { 0.62 } else { 0.40 };
                let triangle = [q[face], q[(face + 1) % 4], center];
                p.ghost
                    .with_opacity(opacity, |glass| glass.tri_out(triangle, inside, pigment));
                // Sparse small plane-shaped gleams, rather than a painted
                // outline around every pane, keep the glass visibly faceted.
                if (column + row * 3) % 4 == 0 && face == 2 {
                    let glint = [
                        center.lerp(q[face], 0.72),
                        center.lerp(q[(face + 1) % 4], 0.35),
                        center.lerp(q[face], 0.25),
                    ]
                    .map(|v| v + radial * 0.001);
                    p.glass.tri_out(glint, inside, ice * 1.12);
                }
            }
        }
    }
    // Close the tiny summit without introducing a second overlapping wall.
    for column in 0..10 {
        let a = column as f32 * TAU / 10.0;
        let b = (column + 1) as f32 * TAU / 10.0;
        p.ghost.with_opacity(0.4, |glass| {
            glass.tri_out(
                [
                    ring_point(a, 0.405, 0.012),
                    ring_point(b, 0.405, 0.012),
                    Vec3::new(0.0, 0.409, -0.012),
                ],
                Vec3::Y * 0.38,
                ice,
            )
        });
    }

    for side in [-1.0, 1.0] {
        p.ghost.with_opacity(0.40, |glass| {
            glass.extrude(
                &[
                    Vec2::new(-0.07, 0.0),
                    Vec2::new(0.05, 0.0),
                    Vec2::new(0.06, -0.09),
                    Vec2::new(0.0, -0.065),
                    Vec2::new(-0.08, -0.10),
                ],
                Vec3::new(side * 0.142, BROW, -0.015),
                Vec3::Z,
                Vec3::Y,
                0.012,
                ice,
            )
        });
    }
    rim(&mut p.glass, BROW, 0.15, 0.0025, dye.trim(ice));
}

fn plume(p: &mut Parts, dye: crate::props::Finish) {
    dome(p, dye.metal(IRON), false);
    guards(p, dye.metal(IRON), dye.trim(BRASS));
    // Three overlapping broad layers make a supported red-and-white plume,
    // arching over the crown and sweeping down behind it, not upright quills.
    for layer in 0..3 {
        for feather in 0..9 {
            feathers::plume_feather_dyed(
                &mut p.matte,
                feather as f32 / 4.0 - 1.0,
                layer as f32,
                FeatherStyle::TrailingRed,
                dye,
            );
        }
    }
    for feather in 0..7 {
        feathers::plume_feather_dyed(
            &mut p.matte,
            feather as f32 / 3.0 - 1.0,
            0.7,
            FeatherStyle::CurledCream,
            dye,
        );
    }
    feathers::cream_coverts_dyed(&mut p.matte, dye);
    p.metal.blob(
        Vec3::new(0.0, 0.36, 0.015),
        Vec3::new(0.026, 0.025, 0.026),
        2,
        0.0,
        dye.trim(BRASS),
    );
}

// Angle/height motifs are authored independently of the helmet tessellation.
// A curling stem and two pointed leaves make each group legible at portrait scale.
fn etched_motifs() -> Vec<Vec<Vec2>> {
    let mut paths = Vec::new();
    for side in [-1.0, 1.0] {
        for (angle, y, spread, height) in [
            (0.42, 0.292, 0.20, 0.021),
            (1.15, 0.312, 0.23, 0.024),
            (2.15, 0.292, 0.24, 0.022),
            (1.20, 0.130, 0.18, 0.022),
        ] {
            paths.push(
                (0..=24)
                    .map(|i| {
                        let t = i as f32 / 24.0;
                        let turn = t * PI * 2.4;
                        let radius = 1.0 - t * 0.82;
                        Vec2::new(
                            side * (angle + spread * radius * turn.cos()),
                            y + height * radius * turn.sin(),
                        )
                    })
                    .collect(),
            );
            for sign in [-1.0, 1.0] {
                // Closed pointed leaf, with a bent midrib joining the stem.
                paths.push(
                    (0..=16)
                        .map(|i| {
                            let t = i as f32 / 16.0;
                            let along = (PI * t).sin();
                            Vec2::new(
                                side * (angle - spread * 0.60 + sign * spread * 0.65 * along),
                                y - height * 0.5 - height * 0.65 * along
                                    + height * 0.19 * (TAU * t).sin(),
                            )
                        })
                        .collect(),
                );
            }
        }
    }
    paths
}

fn etched(p: &mut Parts, dye: crate::props::Finish) {
    let green = dye.metal(Vec3::new(0.12, 0.35, 0.28));
    dome(p, green, true);
    guards(p, green, dye.trim(BRASS));
    // Resolve every support against the undecorated emitted triangles first.
    // Querying after adding inlay would stack later strokes on earlier strokes.
    let fitted: Vec<Vec<(Vec3, Vec3)>> = etched_motifs()
        .iter()
        .map(|path| {
            path.iter()
                .map(|uv| {
                    let ray = Vec3::new(uv.x.sin(), 0.0, uv.x.cos());
                    let origin = Vec3::new(0.0, uv.y, -0.012);
                    let surface = p
                        .metal
                        .outer_surface(origin, ray)
                        .expect("etched motif must stay on its crown or cheek plate");
                    (surface, ray)
                })
                .collect()
        })
        .collect();
    for path in fitted {
        let groove: Vec<_> = path
            .iter()
            .map(|(surface, ray)| *surface + *ray * 0.0008)
            .collect();
        let highlight: Vec<_> = path
            .iter()
            .map(|(surface, ray)| *surface + *ray * 0.0022)
            .collect();
        tube(
            &mut p.matte,
            &groove,
            &vec![(0.0024, 0.0024); groove.len()],
            green * 0.28,
        );
        tube(
            &mut p.metal,
            &highlight,
            &vec![(0.0009, 0.0009); highlight.len()],
            dye.trim(BRASS) * 0.83,
        );
    }
    tube(
        &mut p.metal,
        &[
            Vec3::new(0.0, 0.18, 0.145),
            Vec3::new(0.0, BROW, 0.145),
            Vec3::new(0.0, 0.335, 0.10),
            Vec3::new(0.0, 0.405, -0.012),
        ],
        &[(0.006, 0.006); 4],
        dye.trim(BRASS),
    );
}

fn crest_bundle(station: usize, lane: i32) -> ([Vec3; 3], [(f32, f32); 3]) {
    let a = -0.85 + (station as f32 + lane as f32 * 0.18) * 1.75 / 44.0;
    let x = lane as f32 * 0.006;
    let root = Vec3::new(x, 0.285 + a.cos() * 0.085, -0.02 + a.sin() * 0.115);
    let length = 0.245 + (station as f32 * 2.4 + lane as f32).sin() * 0.004;
    let tip = Vec3::new(
        x * 1.2,
        0.285 + a.cos() * length,
        -0.02 + a.sin() * (length - 0.005),
    );
    (
        [root, root.lerp(tip, 0.70), tip],
        [(0.004, 0.0035), (0.003, 0.0025), (0.00045, 0.0004)],
    )
}

// A brush is a dense mass below its fine fringe, not separated long rods.
// This closed backing prevents background/shadow holes between tapered fibers.
fn crest_brush_body(b: &mut Builder, dye: crate::props::Finish) {
    let point = |station: usize, outer: bool, side: f32| {
        let (path, _) = crest_bundle(station, 0);
        let mut p = if outer {
            path[0].lerp(path[2], 0.94)
        } else {
            path[0]
        };
        p.x = side * if outer { 0.007 } else { 0.009 };
        p
    };
    for station in 0..44 {
        for side in [-1.0, 1.0] {
            let q = [
                point(station, false, side),
                point(station + 1, false, side),
                point(station + 1, true, side),
                point(station, true, side),
            ];
            b.quad_out(
                q,
                Vec3::new(0.0, 0.40, -0.02),
                dye.primary(RED) * (0.87 + (station % 5) as f32 * 0.018),
            );
        }
        for outer in [false, true] {
            let q = [
                point(station, outer, -1.0),
                point(station + 1, outer, -1.0),
                point(station + 1, outer, 1.0),
                point(station, outer, 1.0),
            ];
            b.quad_out(
                q,
                (point(station, !outer, -1.0) + point(station, !outer, 1.0)) * 0.5,
                dye.primary(RED) * 0.90,
            );
        }
    }
    for station in [0, 44] {
        b.quad_out(
            [
                point(station, false, -1.0),
                point(station, true, -1.0),
                point(station, true, 1.0),
                point(station, false, 1.0),
            ],
            point(if station == 0 { 1 } else { 43 }, false, 0.0),
            dye.primary(RED) * 0.90,
        );
    }
}

fn crested(p: &mut Parts, dye: crate::props::Finish) {
    dome(p, dye.metal(IRON), false);
    guards(p, dye.metal(IRON), dye.trim(BRASS));
    crest_brush_body(&mut p.matte, dye);
    // Individual fibers texture the supported body and taper into its fringe.
    for i in 0..45 {
        for lane in -1..=1 {
            let (path, radii) = crest_bundle(i, lane);
            tube(
                &mut p.matte,
                &path,
                &radii,
                dye.primary(RED) * (0.88 + (i % 5) as f32 * 0.025),
            );
        }
    }
    let path: Vec<_> = (0..=20)
        .map(|i| {
            let a = -0.9 + i as f32 * 1.85 / 20.0;
            Vec3::new(0.0, 0.285 + a.cos() * 0.087, -0.02 + a.sin() * 0.118)
        })
        .collect();
    tube(
        &mut p.metal,
        &path,
        &vec![(0.025, 0.012); path.len()],
        dye.trim(BRASS),
    );
}

fn visor(p: &mut Parts, dye: crate::props::Finish) {
    dome(p, dye.metal(IRON), true);
    guards(p, dye.metal(IRON), dye.trim(BRASS));
    visor_face(p, dye, 0.255, false);
}

fn visor_face(p: &mut Parts, dye: crate::props::Finish, brow: f32, opaque_slit: bool) {
    // The shared human/centaur face has eyes at y=0.16, not at the
    // eyebrow ridge (y~0.196). Keep the brass lips outside the eye opening.
    for (bottom, top) in [(0.085, 0.14), (0.18, brow)] {
        for i in 0..10 {
            let a = -1.0 + i as f32 * 0.2;
            let b = a + 0.2;
            let point =
                |angle: f32, y| Vec3::new(angle.sin() * 0.151, y, angle.cos() * 0.173 + 0.005);
            p.metal.quad_out(
                [
                    point(a, bottom),
                    point(b, bottom),
                    point(b, top),
                    point(a, top),
                ],
                Vec3::new(0.0, 0.17, 0.0),
                dye.metal(IRON) * 1.15,
            );
        }
    }
    if opaque_slit {
        for i in 0..10 {
            let a = -1.0 + i as f32 * 0.2;
            let b = a + 0.2;
            let point =
                |angle: f32, y| Vec3::new(angle.sin() * 0.151, y, angle.cos() * 0.173 + 0.004);
            p.matte.quad_out(
                [
                    point(a, 0.14),
                    point(b, 0.14),
                    point(b, 0.18),
                    point(a, 0.18),
                ],
                Vec3::new(0.0, 0.17, 0.0),
                DARK,
            );
        }
    }
    for y in [0.14, 0.18] {
        let path: Vec<_> = (0..=16)
            .map(|i| {
                let a = -1.0 + i as f32 / 8.0;
                Vec3::new(a.sin() * 0.151, y, a.cos() * 0.173 + 0.005)
            })
            .collect();
        tube(
            &mut p.metal,
            &path,
            &vec![(0.004, 0.004); path.len()],
            dye.trim(BRASS),
        );
    }
    for x in [-0.05, -0.025, 0.0, 0.025, 0.05] {
        for y in [0.10, 0.115, 0.13] {
            p.matte.blob(
                Vec3::new(x, y, 0.179 - x * x * 3.9),
                Vec3::new(0.004, 0.006, 0.002),
                1,
                0.0,
                DARK,
            );
        }
    }
}

const OPEN_CROWN_TOP: f32 = 0.205;
const OPEN_CROWN_RADIUS: f32 = 0.142;

/// A separate drape can sew into the lower edge of the open crown without
/// reintroducing a cap over the permanent appendages. Return the same fitted
/// head-local point used by the shell itself, before the head presentation.
pub(super) fn open_crown_veil_mount(angle: f32) -> Vec3 {
    seated_point(ring_point(angle, 0.182, OPEN_CROWN_RADIUS))
}

/// The shared lined lower shell for headwear that cannot occupy the crown.
fn open_crown_band(b: &mut Builder, facets: usize, color: Vec3, trim: Vec3, lower_trim: Vec3) {
    CrownRecipe {
        profile: &[
            (0.18, OPEN_CROWN_RADIUS),
            (OPEN_CROWN_TOP, OPEN_CROWN_RADIUS),
        ],
        facets,
        color,
        faceted: false,
        dented: false,
    }
    .emit_open_top(b);
    compact_rim(b, OPEN_CROWN_TOP, OPEN_CROWN_RADIUS, 0.003, trim);
    compact_rim(b, 0.182, OPEN_CROWN_RADIUS, 0.003, lower_trim);
}

/// The issued finish and lower-face/ear claims remain independent of the open crown.
fn open_crown(p: &mut Parts, kind: HeadwearKind, dye: crate::props::Finish, opaque_slit: bool) {
    use HeadwearKind::*;
    const TOP: f32 = OPEN_CROWN_TOP;
    const RADIUS: f32 = OPEN_CROWN_RADIUS;
    let (color, trim, facets, soft, brim) = match kind {
        LeatherHat => (dye.leather(LEATHER), dye.trim(BRASS), 16, true, 0.015),
        Fedora => (
            dye.primary(Vec3::new(0.36, 0.24, 0.15)),
            dye.secondary(DARK * 2.0),
            32,
            true,
            0.065,
        ),
        ConicalHat => (
            dye.primary(Vec3::new(0.09, 0.20, 0.43)),
            dye.trim(BRASS),
            24,
            true,
            0.055,
        ),
        HardHat => (dye.metal(IRON) * 0.85, dye.trim(BRASS), 24, false, 0.035),
        DentedPot => (
            dye.metal(IRON) * 0.8,
            dye.metal(IRON) * 1.35,
            16,
            false,
            0.0,
        ),
        CrystalHelmet => (
            Vec3::new(0.77, 0.88, 0.98),
            dye.trim(Vec3::new(0.77, 0.88, 0.98)),
            10,
            false,
            0.0,
        ),
        Plumed | Crested => (dye.metal(IRON), dye.primary(RED), 24, false, 0.0),
        Etched => (
            dye.metal(Vec3::new(0.12, 0.35, 0.28)),
            dye.trim(BRASS),
            24,
            false,
            0.0,
        ),
        IronSkullCap | Visored => (dye.metal(IRON), dye.trim(BRASS), 24, false, 0.0),
    };
    let builder = if soft {
        &mut p.matte
    } else if kind == CrystalHelmet {
        &mut p.glass
    } else {
        &mut p.metal
    };
    let lower_trim = if kind == Plumed {
        dye.secondary(Vec3::new(0.90, 0.84, 0.65))
    } else {
        trim
    };
    open_crown_band(builder, facets, color, trim, lower_trim);
    if brim > 0.0 {
        // A front bill retains the visual character of brimmed gear without
        // threading a rigid full brim through the lateral crown.
        fore_brim(builder, 0.18, RADIUS, brim, color);
    }
    if kind.covers_ears() {
        if kind == CrystalHelmet {
            for side in [-1.0, 1.0] {
                p.ghost.with_opacity(0.40, |glass| {
                    glass.extrude(
                        &[
                            Vec2::new(-0.055, 0.0),
                            Vec2::new(0.045, 0.0),
                            Vec2::new(0.05, -0.07),
                            Vec2::new(0.0, -0.055),
                            Vec2::new(-0.065, -0.08),
                        ],
                        Vec3::new(side * RADIUS, TOP, -0.015),
                        Vec3::Z,
                        Vec3::Y,
                        0.012,
                        color,
                    );
                });
            }
        } else {
            guards_to(p, color, dye.trim(BRASS), TOP);
        }
    }
    if kind.covers_face() {
        visor_face(p, dye, TOP + 0.015, opaque_slit);
    }
}

/// Dress headwear uses the same proven collar around permanent cranial
/// anatomy as issued helmets. Its identity is carried by the material,
/// color, frontal silhouette and ornament rather than by a solid dome.
/// Keep crown decorations in the frontal, lower band instead of forcing
/// them between independent animated appendages.
pub(super) fn emit_wardrobe_open_crown(p: &mut Parts, headwear: Headwear) -> bool {
    use Headwear::*;
    #[derive(Clone, Copy)]
    enum Ornament {
        None,
        Brim { width: f32, folded: bool },
        Jewel { stone: Vec3, count: usize },
        Leaves,
        Winged(Vec3),
        Veil(Vec3),
    }
    let (color, trim, soft, ornament) = match headwear {
        Tricorn { color, trim } => (
            color,
            trim,
            true,
            Ornament::Brim {
                width: 0.058,
                folded: true,
            },
        ),
        WitchHat { color, band } => (
            color,
            band,
            true,
            Ornament::Brim {
                width: 0.080,
                folded: false,
            },
        ),
        WingedHelm { metal, feathers } => (metal, GILT, false, Ornament::Winged(feathers)),
        Crown { metal, gem } => (
            metal,
            metal * 1.2,
            false,
            Ornament::Jewel {
                stone: gem,
                count: 3,
            },
        ),
        Circlet { color, gem, .. } => (
            color,
            color * 1.2,
            false,
            gem.map_or(Ornament::None, |stone| Ornament::Jewel { stone, count: 1 }),
        ),
        Diadem { metal, trim, .. } => (
            metal,
            trim,
            false,
            Ornament::Jewel {
                stone: trim,
                count: 1,
            },
        ),
        Wreath(color) | LeafCrown(color) => (color * 0.8, color, false, Ornament::Leaves),
        FlowerSprig { leaf, trim } => (
            leaf,
            trim,
            false,
            Ornament::Jewel {
                stone: trim,
                count: 1,
            },
        ),
        FoldedCap(color) => (color, color * 0.9, true, Ornament::None),
        Veiled { cap, veil } => (cap, GILT, true, Ornament::Veil(veil)),
        _ => return false,
    };
    let mut authored = Parts::default();
    for (source, target) in [
        (&mut authored.matte, &p.matte),
        (&mut authored.metal, &p.metal),
        (&mut authored.satin, &p.satin),
        (&mut authored.sheer, &p.sheer),
    ] {
        source.res = target.res;
        source.sides_mul = target.sides_mul;
        source.smooth = target.smooth;
    }
    let builder = if soft {
        &mut authored.matte
    } else {
        &mut authored.metal
    };
    open_crown_band(builder, 24, color, trim, trim);
    match ornament {
        Ornament::None => {}
        Ornament::Brim { width, folded } => {
            fore_brim(builder, 0.18, OPEN_CROWN_RADIUS, width, color);
            // The turned-up pirate brim retains its two folded panels and
            // gold edge; the witch's broader bill retains a contrasting bow.
            let edge: Vec<_> = (0..=12)
                .map(|i| {
                    let t = i as f32 / 12.0;
                    ring_point(
                        (t * 2.0 - 1.0) * 1.05,
                        0.184,
                        OPEN_CROWN_RADIUS + 0.005 + width * (PI * t).sin(),
                    )
                })
                .collect();
            let trim_edge: Vec<_> = edge
                .iter()
                .enumerate()
                .map(|(i, &p)| {
                    let t = i as f32 / 12.0;
                    let rise = if folded {
                        0.037 * (1.0 - (2.0 * t - 1.0).abs()).max(0.0)
                    } else {
                        0.0
                    };
                    p + Vec3::Y * rise
                })
                .collect();
            if folded {
                for i in 0..edge.len() - 1 {
                    let span = edge[i + 1] - edge[i];
                    let width = span.length();
                    let start = (trim_edge[i] - edge[i]).y;
                    let end = (trim_edge[i + 1] - edge[i + 1]).y;
                    let mut profile = vec![Vec2::ZERO, Vec2::new(width, 0.0)];
                    if end > 0.0001 {
                        profile.push(Vec2::new(width, end));
                    }
                    if start > 0.0001 {
                        profile.push(Vec2::new(0.0, start));
                    }
                    builder.extrude(&profile, edge[i], span.normalize(), Vec3::Y, 0.004, color);
                }
            } else {
                let at = ring_point(0.0, 0.198, OPEN_CROWN_RADIUS + width * 0.8);
                for side in [-1.0f32, 1.0] {
                    builder.blob(
                        at + Vec3::X * side * 0.017,
                        Vec3::new(0.019, 0.010, 0.009),
                        1,
                        0.0,
                        trim,
                    );
                }
                builder.blob(at, Vec3::splat(0.009), 1, 0.0, trim * 1.15);
            }
            tube(builder, &trim_edge, &[(0.0025, 0.0025); 13], trim);
        }
        Ornament::Jewel { stone, count } => {
            for i in 0..count {
                let angle = (i as f32 - (count - 1) as f32 * 0.5) * 0.37;
                let out = Vec3::new(angle.sin(), 0.0, angle.cos());
                let center = ring_point(
                    angle,
                    if count > 1 { 0.215 } else { 0.202 },
                    OPEN_CROWN_RADIUS,
                );
                let size = if i * 2 + 1 == count { 1.0 } else { 0.75 };
                radial_parts::mounted_oval(
                    &mut authored.metal,
                    center + out * 0.003,
                    out,
                    Vec3::new(0.016, if count > 1 { 0.029 } else { 0.021 }, 0.007) * size,
                    trim,
                );
                radial_parts::mounted_oval(
                    &mut authored.satin,
                    center + out * 0.009,
                    out,
                    Vec3::new(0.011, if count > 1 { 0.017 } else { 0.013 }, 0.006) * size,
                    stone,
                );
            }
        }
        Ornament::Leaves => {
            for i in 0..6 {
                let a = (i as f32 - 2.5) * 0.29;
                let root = ring_point(a, 0.194, OPEN_CROWN_RADIUS + 0.006);
                let along = Vec3::new(a.cos(), 0.0, -a.sin()) * a.signum();
                ornament_parts::leaf(
                    &mut authored.metal,
                    root,
                    (along + Vec3::Y * 0.21).normalize(),
                    0.041,
                    0.014,
                    trim,
                );
            }
        }
        Ornament::Winged(feathers) => {
            guards_to(&mut authored, color, trim, OPEN_CROWN_TOP);
            // A low feather motif on each temple keeps the helmet's livery
            // while the permanent crown occupies the usual raised wings.
            for side in [-1.0f32, 1.0] {
                for i in 0..4 {
                    let a = side * (0.50 + 0.17 * i as f32);
                    let root = ring_point(a, 0.195, OPEN_CROWN_RADIUS + 0.005);
                    let direction = Vec3::new(side * a.cos(), -0.22, -side * a.sin());
                    ornament_parts::leaf(
                        &mut authored.matte,
                        root,
                        direction.normalize(),
                        0.028,
                        0.009,
                        if i < 2 { feathers } else { CREAM },
                    );
                }
            }
        }
        Ornament::Veil(veil) => {
            // A narrow rear attachment descends beside the lower head before
            // the sheer cloth opens over the neck, under the mobile crown.
            authored.sheer.extrude(
                &[
                    Vec2::new(-0.07, 0.0),
                    Vec2::new(0.07, 0.0),
                    Vec2::new(0.13, 0.42),
                    Vec2::new(-0.13, 0.42),
                ],
                Vec3::new(0.0, 0.18, -0.142),
                Vec3::X,
                Vec3::new(0.0, -1.0, -0.12).normalize(),
                0.004,
                veil,
            );
        }
    }
    for (target, source) in [
        (&mut p.matte, authored.matte),
        (&mut p.metal, authored.metal),
        (&mut p.satin, authored.satin),
        (&mut p.sheer, authored.sheer),
    ] {
        target.absorb_fitted(source, seated_point);
    }
    true
}

fn fore_brim(b: &mut Builder, y: f32, radius: f32, width: f32, color: Vec3) {
    const FACETS: usize = 24;
    let point = |i: usize, outer: bool, top: bool| {
        let t = i as f32 / FACETS as f32;
        let a = (t * 2.0 - 1.0) * 1.05;
        let projection = if outer {
            0.005 + width * (PI * t).sin()
        } else {
            0.0
        };
        ring_point(a, y + if top { 0.004 } else { -0.004 }, radius + projection)
    };
    for i in 0..FACETS {
        for top in [false, true] {
            let q = [
                point(i, false, top),
                point(i, true, top),
                point(i + 1, true, top),
                point(i + 1, false, top),
            ];
            b.quad_out(q, Vec3::Y * (y + if top { -0.02 } else { 0.02 }), color);
        }
        for outer in [false, true] {
            let q = [
                point(i, outer, false),
                point(i + 1, outer, false),
                point(i + 1, outer, true),
                point(i, outer, true),
            ];
            let center = Vec3::new(0.0, y, -0.012);
            b.quad_out(q, if outer { center } else { q[0] + q[2] - center }, color);
        }
    }
    for i in [0, FACETS] {
        let q = [
            point(i, false, false),
            point(i, false, true),
            point(i, true, true),
            point(i, true, false),
        ];
        b.quad_out(q, Vec3::new(0.0, y, -0.012), color);
    }
}

fn emit_authored(p: &mut Parts, kind: HeadwearKind, dye: crate::props::Finish) {
    match kind {
        HeadwearKind::LeatherHat => leather_hat(p, dye),
        HeadwearKind::IronSkullCap => {
            dome(p, dye.metal(IRON), false);
            rivets(p, dye.metal(IRON) * 1.5);
        }
        HeadwearKind::HardHat => {
            dome(p, dye.metal(IRON) * 0.85, false);
            annular_brim(
                &mut p.metal,
                BROW,
                Vec2::new(0.140, 0.1456),
                Vec2::new(0.18, 0.20),
                0.018,
                dye.metal(IRON),
            );
            tube(
                &mut p.metal,
                &[
                    Vec3::new(0.0, BROW, -0.163),
                    Vec3::new(0.0, 0.36, -0.075),
                    Vec3::new(0.0, 0.385, -0.012),
                    Vec3::new(0.0, 0.34, 0.115),
                ],
                &[(0.018, 0.012); 4],
                dye.metal(IRON) * 1.4,
            );
            p.metal.torus(
                Vec3::new(0.0, 0.30, 0.149),
                Vec3::Z,
                0.043,
                0.009,
                20,
                6,
                dye.trim(BRASS),
            );
            p.satin.blob(
                Vec3::new(0.0, 0.30, 0.15),
                Vec3::new(0.037, 0.037, 0.015),
                2,
                0.0,
                Vec3::new(1.0, 0.83, 0.40),
            );
            rivets(p, dye.trim(BRASS));
        }
        HeadwearKind::Fedora => fedora(p, dye),
        HeadwearKind::ConicalHat => conical_hat(p, dye),
        HeadwearKind::DentedPot => pot(p, dye),
        HeadwearKind::CrystalHelmet => crystal(p, dye),
        HeadwearKind::Plumed => plume(p, dye),
        HeadwearKind::Etched => etched(p, dye),
        HeadwearKind::Crested => crested(p, dye),
        HeadwearKind::Visored => visor(p, dye),
    }
}

/// The authored catalog included a large scalp-hair allowance even though
/// equipment suppresses that hair. Fit the crown to the actual 96 by 102 mm
/// cranium instead. Keep the eye opening's height and the lower-face allowance;
/// taper into the snug brow band rather than uniformly shrinking through ears
/// and noses. Both fitted equipment and skin inherit the same head frame.
fn seated_point(at: Vec3) -> Vec3 {
    let t = ((at.y - 0.18) / (BROW - 0.18)).clamp(0.0, 1.0);
    let lateral = 0.91 + (0.74 - 0.91) * t;
    let depth = 0.88 + (0.76 - 0.88) * t;
    let y = if at.y <= 0.18 {
        at.y
    } else if at.y < BROW {
        0.18 + (at.y - 0.18) * (0.216 - 0.18) / (BROW - 0.18)
    } else {
        0.216 + (at.y - BROW) * 0.80
    };
    Vec3::new(at.x * lateral, y, -0.012 + (at.z + 0.012) * depth)
}

#[cfg(test)]
pub(super) fn emit(p: &mut Parts, kind: HeadwearKind) {
    emit_dyed(p, kind, None);
}

pub(super) fn emit_dyed(
    p: &mut Parts,
    kind: HeadwearKind,
    finish: Option<tor_protocol::livery::Livery>,
) {
    emit_dyed_for_crown(p, kind, finish, CrownClearance::Standard);
}

pub(super) fn emit_dyed_for_crown(
    p: &mut Parts,
    kind: HeadwearKind,
    finish: Option<tor_protocol::livery::Livery>,
    crown: CrownClearance,
) {
    emit_fitted(p, kind, finish, crown, false);
}

pub(super) fn emit_open_native_helm(p: &mut Parts, finish: tor_protocol::livery::Livery) {
    emit_fitted(
        p,
        HeadwearKind::Visored,
        Some(finish),
        CrownClearance::PermanentCrown,
        true,
    );
}

fn emit_fitted(
    p: &mut Parts,
    kind: HeadwearKind,
    finish: Option<tor_protocol::livery::Livery>,
    crown: CrownClearance,
    opaque_slit: bool,
) {
    let mut authored = Parts::default();
    for (source, target) in [
        (&mut authored.matte, &p.matte),
        (&mut authored.metal, &p.metal),
        (&mut authored.satin, &p.satin),
        (&mut authored.glass, &p.glass),
        (&mut authored.ghost, &p.ghost),
        (&mut authored.sheer, &p.sheer),
        (&mut authored.glow, &p.glow),
    ] {
        source.res = target.res;
        source.sides_mul = target.sides_mul;
        source.smooth = target.smooth;
    }
    let dye = crate::props::Finish(finish.unwrap_or_default());
    match crown {
        // Lateral horns keep the authored crown, with local side openings
        // cut after the normal face and brow fit.
        CrownClearance::Standard | CrownClearance::LateralHorns => {
            emit_authored(&mut authored, kind, dye)
        }
        CrownClearance::PermanentCrown => open_crown(&mut authored, kind, dye, opaque_slit),
    }
    let clearance = if kind == HeadwearKind::Visored {
        // Measure the actual seated visor surface before adding it to the
        // wearer. Item previews have no facial support and keep the default.
        let mut shell = Builder::default();
        for tri in authored.metal.surface_triangles() {
            shell.tri(tri.map(seated_point), IRON);
        }
        headwear_parts::FaceClearance::resolve(p, &shell)
    } else {
        headwear_parts::FaceClearance::default()
    };
    for (target, source) in [
        (&mut p.matte, authored.matte),
        (&mut p.metal, authored.metal),
        (&mut p.satin, authored.satin),
        (&mut p.glass, authored.glass),
        (&mut p.ghost, authored.ghost),
        (&mut p.sheer, authored.sheer),
        (&mut p.glow, authored.glow),
    ] {
        let fit = |mut at: Vec3| {
            // This reused cone was authored with a 255 mm brim and a
            // narrower mouth, unlike the 245 mm equipment dome recipes.
            if crown != CrownClearance::PermanentCrown && kind == HeadwearKind::ConicalHat {
                at.y -= 0.010;
                at.x *= 1.06;
                at.z = -0.012 + (at.z + 0.012) * 1.06;
            }
            let mut fitted = seated_point(at);
            if crown != CrownClearance::PermanentCrown && kind == HeadwearKind::Fedora && at.y > BROW {
                fitted.y = 0.216 + (at.y - BROW) * 1.20;
            }
            clearance.point(fitted)
        };
        target.absorb_fitted(source, fit);
    }
}

#[test]
fn lateral_horn_apertures_reserve_actual_anatomy_and_keep_headwear() {
    for model in [CreatureModel::HornedReaper, CreatureModel::BileDemon] {
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::preview_adjusted(model, 42, |v| {
                    v.woman = woman;
                    v.build = build;
                });
                let detail = Parts::creature(None);
                let apertures = dungeon_parts::lateral_horn_apertures(&look, &detail);
                let area = |tri: [Vec3; 3]| (tri[1] - tri[0]).cross(tri[2] - tri[0]).length() * 0.5;
                for kind in HeadwearKind::ALL {
                    let mut face = Parts::creature(None);
                    let wear = Headwear::Equipment(kind);
                    if !dungeon_parts::head(&mut face, &look, wear) {
                        human_face(&mut face, &look, true);
                    }
                    for side in [-1.0, 1.0] {
                        let horn: Vec<_> = face
                            .chitin
                            .surface_triangles()
                            .flatten()
                            .filter(|p| side * p.x > 0.17)
                            .collect();
                        assert!(
                            horn.iter().any(|p| side * p.x > 0.3),
                            "{model:?}/{woman}/{kind:?}: lateral horn missing"
                        );
                        assert!(horn.iter().all(|p| apertures.iter().any(|aperture| {
                            aperture.iter().all(|(n, d)| n.dot(*p) <= *d + 1e-5)
                        })));
                    }
                    let builders = |p: &Parts| {
                        [
                            p.matte.surface_triangles().count(),
                            p.metal.surface_triangles().count(),
                            p.satin.surface_triangles().count(),
                            p.glass.surface_triangles().count(),
                            p.ghost.surface_triangles().count(),
                            p.sheer.surface_triangles().count(),
                            p.glow.surface_triangles().count(),
                        ]
                    };
                    let prefix = builders(&face);
                    face.with_local_apertures(&apertures, |p| {
                        emit_dyed_for_crown(p, kind, None, CrownClearance::LateralHorns);
                    });
                    let gear = [
                        &face.matte,
                        &face.metal,
                        &face.satin,
                        &face.glass,
                        &face.ghost,
                        &face.sheer,
                        &face.glow,
                    ];
                    let mut surface_area = 0.0;
                    for (builder, skip) in gear.into_iter().zip(prefix) {
                        for tri in builder.surface_triangles().skip(skip) {
                            surface_area += area(tri);
                            for aperture in &apertures {
                                // Every retained triangle is wholly outside at
                                // least one plane of each reserved horn volume.
                                assert!(
                                    aperture
                                        .iter()
                                        .any(|(n, d)| tri.iter().all(|p| n.dot(*p) >= *d - 1e-5)),
                                    "{model:?}/{woman}/{kind:?}: aperture contact"
                                );
                            }
                        }
                    }
                    let mut baseline = Parts::creature(None);
                    emit(&mut baseline, kind);
                    let baseline_area: f32 = [
                        &baseline.matte,
                        &baseline.metal,
                        &baseline.satin,
                        &baseline.glass,
                        &baseline.ghost,
                        &baseline.sheer,
                        &baseline.glow,
                    ]
                    .into_iter()
                    .flat_map(Builder::surface_triangles)
                    .map(area)
                    .sum();
                    assert!(
                        surface_area > 0.50 * baseline_area,
                        "{model:?}/{woman}/{kind:?}: retained {surface_area}/{baseline_area}"
                    );
                }
            }
        }
    }
}

/// Local comparison of the actual issued headgear clipping, not frame time.
#[test]
#[ignore = "manual construction comparison for coarse and sectioned horn openings"]
fn measure_sectioned_horn_aperture_fit() {
    use std::time::Instant;
    for model in [CreatureModel::HornedReaper, CreatureModel::BileDemon] {
        for woman in [false, true] {
            let look = Look::preview_adjusted(model, 42, |v| v.woman = woman);
            if look.woman() != woman {
                continue;
            }
            for kind in [
                HeadwearKind::Visored,
                HeadwearKind::Fedora,
                HeadwearKind::ConicalHat,
            ] {
                let mut areas = [0.; 2];
                let mut times = [Vec::new(), Vec::new()];
                for round in 0..6 {
                    for mode in [round % 2, 1 - round % 2] {
                        let mut face = Parts::creature(None);
                        let wear = Headwear::Equipment(kind);
                        if !dungeon_parts::head(&mut face, &look, wear) {
                            human_face(&mut face, &look, true);
                        }
                        let starts = face.all_builders().map(|b| b.surface_triangles().count());
                        let start = Instant::now();
                        let apertures = if mode == 0 {
                            dungeon_parts::lateral_horn_aperture_sections::<1>(&look, &face)
                        } else {
                            dungeon_parts::lateral_horn_apertures(&look, &face)
                        };
                        face.with_local_apertures(&apertures, |p| {
                            emit_dyed_for_crown(p, kind, None, CrownClearance::LateralHorns);
                        });
                        times[mode].push(start.elapsed().as_micros());
                        areas[mode] = face
                            .all_builders()
                            .into_iter()
                            .zip(starts)
                            .flat_map(|(builder, skip)| builder.surface_triangles().skip(skip))
                            .map(|[a, b, c]| (b - a).cross(c - a).length() * 0.5)
                            .sum::<f32>();
                    }
                }
                assert!(areas[1] + 1e-5 >= areas[0]);
                for timings in &mut times {
                    timings.sort_unstable();
                }
                println!(
                    "{model:?}/{woman}/{kind:?}: area {:?}; median us {:?}",
                    areas,
                    [times[0][3], times[1][3]],
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    fn test_feather_style(white: bool) -> FeatherStyle {
        if white {
            FeatherStyle::CurledCream
        } else {
            FeatherStyle::TrailingRed
        }
    }

    fn allocated_plume_path(lane: f32, layer: f32, white: bool) -> Vec<Vec3> {
        // Different lengths and asymmetric arches prevent adjacent feather tips
        // from joining into the straight edge of a rigid folding fan.
        let stagger = (lane * 5.7 + layer * 2.3).sin();
        let arch = 0.17 + layer * 0.035 - 0.05 * lane.abs() + stagger * 0.018;
        (0..=16)
            .map(|i| {
                let t = i as f32 / 16.0;
                if white {
                    // Short cream feathers curl outward over the mount, rather
                    // than reproducing the red allocated_plume as a tall pale folding fan.
                    // Leave headroom for outer-lane vane width, which tilts upward
                    // by about 0.02 above its centerline near the shoulder.
                    let angle = lane * 1.30;
                    let radius = 0.015 + 0.155 * (t * PI * 0.5).sin();
                    return Vec3::new(
                        angle.sin() * radius,
                        0.375 + (0.08 + stagger * 0.008) * (t * PI * 0.85).sin() - 0.075 * t,
                        angle.cos() * radius + 0.045 * (1.0 - t),
                    );
                }
                // Outer/foreground feathers bend early; the central rear sweep
                // bends later. Height variation alone left all broad vanes folded
                // at the same station, creating the straight cut-paper fan edge.
                let bend = t.powf(0.75 + 0.90 * (1.0 - lane.abs()) + 0.20 * (layer - 1.0));
                Vec3::new(
                    lane * (0.02 + 0.105 * (bend * PI * 0.65).sin() + 0.05 * bend.powi(3))
                        + stagger * 0.015 * t * t,
                    0.365 + arch * (bend * PI * 0.95).sin() - t * t * (0.035 + lane.abs() * 0.025),
                    0.025 - t * (0.235 + layer * 0.035 + stagger * 0.028),
                )
            })
            .collect()
    }

    // Explicit vanes keep a visible center ridge and pointed, asymmetric barbs.
    // A flattened tube rotates its frame around the bend and reads as folded ribbon.
    fn allocated_feather_section(path: &[Vec3], i: usize, lane: f32, white: bool) -> [Vec3; 3] {
        let t = i as f32 / (path.len() - 1) as f32;
        let tangent = (path[(i + 1).min(path.len() - 1)] - path[i.saturating_sub(1)]).normalize();
        let across = (Vec3::X - tangent * tangent.x).normalize();
        // Fan the outer red vanes in three dimensions instead of aligning every
        // width with X. The smooth roll vanishes at root and tip, retaining the
        // mount and pointed silhouette while exposing actual area from the side.
        let across = if white {
            across
        } else {
            Quat::from_axis_angle(tangent, 0.50 * lane * (PI * t).sin()) * across
        };
        // The cream fan curls forward, while the red allocated_plume trails backward.
        // Reverse the red frame so its ridge rises on the exposed upper side
        // instead of carving a trough below the vane's shoulder centerline.
        let normal = tangent.cross(across).normalize() * if white { 1.0 } else { -1.0 };
        let width = (PI * t.powf(0.72)).sin().max(0.0) * if white { 0.022 } else { 0.029 };
        let left = width * if i % 4 == 1 { 0.72 } else { 1.0 };
        let right = width * if i % 4 == 3 { 0.74 } else { 0.94 };
        let lean = lane * 0.002 * (PI * t).sin();
        [
            path[i] - across * left.max(0.0002),
            path[i] + normal * (width * 0.13 + 0.0005) + across * lean,
            path[i] + across * right.max(0.0002),
        ]
    }

    fn allocated_plume_feather(b: &mut Builder, lane: f32, layer: f32, white: bool) {
        let mut path = allocated_plume_path(lane, layer, white);
        // Cluster roots around the mount rather than gathering every vane into
        // one fan apex. Cream feathers sit as shorter overlapping shoulder tufts.
        for (i, point) in path.iter_mut().enumerate() {
            let t = i as f32 / 16.0;
            point.x += (layer - 1.0) * 0.009 * (1.0 - t);
            point.z += (lane * 9.0 + layer).sin() * 0.012 * (1.0 - t);
        }
        allocated_emit_feather_vane(b, &path, lane, layer, white);
    }

    fn allocated_emit_feather_vane(
        b: &mut Builder,
        path: &[Vec3],
        lane: f32,
        layer: f32,
        white: bool,
    ) {
        let pigment =
            (if white { CREAM } else { RED }) * (0.90 + 0.10 * (lane * 7.0 + layer).cos());
        // Adjacent panels and the ridge own the same section coordinates. Resolve
        // each station once, retaining only the current pair and the ridge points.
        let mut a = allocated_feather_section(path, 0, lane, white);
        let mut ridge = Vec::with_capacity(path.len());
        ridge.push(a[1]);
        for i in 0..path.len() - 1 {
            let z = allocated_feather_section(path, i + 1, lane, white);
            let normal = (a[2] - a[0]).cross(z[1] - a[1]).normalize();
            for half in 0..2 {
                let q = [a[half], z[half], z[half + 1], a[half + 1]];
                let center = (q[0] + q[2]) * 0.5;
                b.quad_out(
                    q,
                    center - normal,
                    pigment * if half == 0 { 0.92 } else { 1.06 },
                );
                // A separate back surface makes each vane visible from behind.
                b.quad_out(
                    q.map(|v| v - normal * 0.0006),
                    center + normal,
                    pigment * 0.78,
                );
            }
            ridge.push(z[1]);
            a = z;
        }
        let radii: Vec<_> = (0..path.len())
            .map(|i| {
                let r = 0.0012 * (1.0 - i as f32 / (path.len() - 1) as f32) + 0.0002;
                (r, r)
            })
            .collect();
        tube(b, &ridge, &radii, pigment * 0.72);
    }

    // Short overlapping coverts hide the exposed roots between the long cream
    // feathers. Their staggered curved tips stop above the outer collar's points.
    fn allocated_cream_covert_path(lane: f32) -> Vec<Vec3> {
        let root = Vec3::new(lane * 0.012, 0.368, 0.055);
        let shoulder = Vec3::new(lane * 0.045, 0.418, 0.090);
        let bend = Vec3::new(lane * 0.095, 0.411, 0.125 - lane.abs() * 0.035);
        let tip = Vec3::new(
            lane * 0.120,
            0.363 + 0.006 * (lane * 7.0).cos(),
            0.145 - lane.abs() * 0.055,
        );
        (0..=16)
            .map(|i| {
                let t = i as f32 / 16.0;
                let u = 1.0 - t;
                root * u.powi(3)
                    + shoulder * (3.0 * u * u * t)
                    + bend * (3.0 * u * t * t)
                    + tip * t.powi(3)
            })
            .collect()
    }

    fn allocated_cream_coverts(b: &mut Builder) {
        for i in 0..9 {
            let lane = i as f32 / 4.0 - 1.0;
            allocated_emit_feather_vane(b, &allocated_cream_covert_path(lane), lane, 0.25, true);
        }
    }

    fn allocated_plume(p: &mut Parts) {
        dome(p, IRON, false);
        guards(p, IRON, BRASS);
        // Three overlapping broad layers make a supported red-and-white allocated_plume,
        // arching over the crown and sweeping down behind it, not upright quills.
        for layer in 0..3 {
            for feather in 0..9 {
                allocated_plume_feather(
                    &mut p.matte,
                    feather as f32 / 4.0 - 1.0,
                    layer as f32,
                    false,
                );
            }
        }
        for feather in 0..7 {
            allocated_plume_feather(&mut p.matte, feather as f32 / 3.0 - 1.0, 0.7, true);
        }
        allocated_cream_coverts(&mut p.matte);
        p.metal.blob(
            Vec3::new(0.0, 0.36, 0.015),
            Vec3::new(0.026, 0.025, 0.026),
            2,
            0.0,
            BRASS,
        );
    }

    fn original_crown(
        b: &mut Builder,
        profile: &[(f32, f32)],
        facets: usize,
        color: Vec3,
        crystal: bool,
        dent: bool,
    ) {
        let point = |row: usize, column: usize, inner: bool| {
            let (y, radius) = profile[row];
            let a = column as f32 * TAU / facets as f32;
            let damage = if dent && row > 0 {
                0.018 * ((a - 0.8).cos().max(0.0)).powi(12)
            } else {
                0.0
            };
            ring_point(
                a,
                y - damage * 0.5,
                radius - damage - if inner { 0.006 } else { 0.0 },
            )
        };
        for row in 0..profile.len() - 1 {
            for col in 0..facets {
                for inner in [false, true] {
                    if crystal && inner {
                        continue;
                    }
                    let q = [
                        point(row, col, inner),
                        point(row, col + 1, inner),
                        point(row + 1, col + 1, inner),
                        point(row + 1, col, inner),
                    ];
                    let middle = (q[0] + q[2]) * 0.5;
                    let reference = if inner {
                        middle + Vec3::new(middle.x, 0.0, middle.z + 0.012)
                    } else {
                        Vec3::new(0.0, middle.y, -0.012)
                    };
                    let pigment = color
                        * if inner {
                            0.68
                        } else if crystal {
                            0.75 + ((col * 3 + row) % 5) as f32 * 0.09
                        } else {
                            1.0
                        };
                    b.quad_out(q, reference, pigment);
                }
            }
        }
        for col in 0..facets {
            b.quad_out(
                [
                    point(0, col, false),
                    point(0, col, true),
                    point(0, col + 1, true),
                    point(0, col + 1, false),
                ],
                Vec3::Y * (BROW + 0.02),
                color,
            );
            let row = profile.len() - 1;
            let center = Vec3::new(0.0, profile[row].0, -0.012);
            b.tri_out(
                [point(row, col, false), point(row, col + 1, false), center],
                center - Vec3::Y,
                color,
            );
            if !crystal {
                b.tri_out(
                    [point(row, col, true), center, point(row, col + 1, true)],
                    center + Vec3::Y,
                    color * 0.68,
                );
            }
        }
    }

    #[test]
    fn crown_recipe_preserves_original_emission() {
        for profile in [
            vec![(BROW, 0.145), (0.29, 0.14), (0.335, 0.108), (0.365, 0.012)],
            vec![(BROW, 0.145), (0.29, 0.14), (0.335, 0.108), (0.405, 0.012)],
            vec![(BROW, 0.157), (0.32, 0.148), (0.378, 0.142), (0.388, 0.012)],
        ] {
            for facets in [16, 24] {
                for color in [IRON, BRASS, IRON * 0.8] {
                    for faceted in [false, true] {
                        for dented in [false, true] {
                            let mut actual = Builder::default();
                            let mut expected = Builder::default();
                            CrownRecipe {
                                profile: &profile,
                                facets,
                                color,
                                faceted,
                                dented,
                            }
                            .emit(&mut actual);
                            original_crown(&mut expected, &profile, facets, color, faceted, dented);
                            assert_builder_exact(&actual, &expected);
                        }
                    }
                }
            }
        }
    }

    fn original_rim(b: &mut Builder, y: f32, radius: f32, width: f32, color: Vec3) {
        // This is a closed ellipse, not an open tube with two coincident caps.
        // Periodic frames share the exact seam positions and normals, avoiding the
        // visible front notch caused by mismatched endpoint tangents and cap disks.
        const AROUND: usize = 64;
        const SIDES: usize = 12;
        let vertex = |i: usize, j: usize| {
            let a = (i % AROUND) as f32 * TAU / AROUND as f32;
            let cross = (j % SIDES) as f32 * TAU / SIDES as f32;
            let outward = Vec3::new(a.sin() * 1.04, 0.0, a.cos()).normalize();
            let normal = outward * cross.cos() + Vec3::Y * cross.sin();
            (ring_point(a, y, radius) + normal * width, normal)
        };
        for i in 0..AROUND {
            for j in 0..SIDES {
                let q = [
                    vertex(i, j),
                    vertex(i + 1, j),
                    vertex(i + 1, j + 1),
                    vertex(i, j + 1),
                ];
                for ids in [[0, 1, 2], [0, 2, 3]] {
                    b.tri_smooth(ids.map(|k| q[k].0), ids.map(|k| q[k].1), [color; 3]);
                }
            }
        }
    }

    #[test]
    fn shared_rim_vertices_preserve_periodic_recipe() {
        for y in [0.0, BROW, 0.36] {
            for radius in [0.08, 0.14, 0.21] {
                for width in [0.001, 0.006, 0.018] {
                    for color in [IRON, BRASS, LEATHER] {
                        let mut actual = Builder::default();
                        let mut expected = Builder::default();
                        rim(&mut actual, y, radius, width, color);
                        original_rim(&mut expected, y, radius, width, color);
                        assert_builder_exact(&actual, &expected);
                    }
                }
            }
        }
    }

    #[test]
    #[ignore = "manual rim construction benchmark, not GPU or whole-character timing"]
    fn measure_shared_rim_vertices() {
        use std::{hint::black_box, time::Instant};
        let measure = |emit: fn(&mut Builder, f32, f32, f32, Vec3)| {
            let start = Instant::now();
            for _ in 0..1000 {
                let mut b = Builder::default();
                emit(
                    black_box(&mut b),
                    black_box(BROW),
                    black_box(0.14),
                    black_box(0.006),
                    black_box(BRASS),
                );
                black_box(b);
            }
            start.elapsed().as_nanos()
        };
        for round in 0..10 {
            let (old, new) = if round % 2 == 0 {
                (measure(original_rim), measure(rim))
            } else {
                let new = measure(rim);
                (measure(original_rim), new)
            };
            println!("rim round={round} original_ns={old} resolved_ns={new}");
        }
    }

    use super::*;

    fn bounds(p: &Parts) -> (Vec3, Vec3) {
        [&p.matte, &p.metal, &p.satin, &p.ghost, &p.sheer]
            .into_iter()
            .filter(|b| !b.is_empty())
            .map(|b| b.bounds())
            .fold(
                (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
                |(lo, hi), (a, b)| (lo.min(a), hi.max(b)),
            )
    }

    fn original_emit_feather_vane(
        b: &mut Builder,
        path: &[Vec3],
        lane: f32,
        layer: f32,
        white: bool,
    ) {
        let pigment =
            (if white { CREAM } else { RED }) * (0.90 + 0.10 * (lane * 7.0 + layer).cos());
        for i in 0..path.len() - 1 {
            let a = feather_section(path, i, lane, test_feather_style(white));
            let z = feather_section(path, i + 1, lane, test_feather_style(white));
            let normal = (a[2] - a[0]).cross(z[1] - a[1]).normalize();
            for half in 0..2 {
                let q = [a[half], z[half], z[half + 1], a[half + 1]];
                let center = (q[0] + q[2]) * 0.5;
                b.quad_out(
                    q,
                    center - normal,
                    pigment * if half == 0 { 0.92 } else { 1.06 },
                );
                // A separate back surface makes each vane visible from behind.
                b.quad_out(
                    q.map(|v| v - normal * 0.0006),
                    center + normal,
                    pigment * 0.78,
                );
            }
        }
        let ridge: Vec<_> = (0..path.len())
            .map(|i| feather_section(path, i, lane, test_feather_style(white))[1])
            .collect();
        let radii: Vec<_> = (0..path.len())
            .map(|i| {
                let r = 0.0012 * (1.0 - i as f32 / (path.len() - 1) as f32) + 0.0002;
                (r, r)
            })
            .collect();
        tube(b, &ridge, &radii, pigment * 0.72);
    }

    fn original_plume_feather(b: &mut Builder, lane: f32, layer: f32, white: bool) {
        let mut path = allocated_plume_path(lane, layer, white);
        // Cluster roots around the mount rather than gathering every vane into
        // one fan apex. Cream feathers sit as shorter overlapping shoulder tufts.
        for (i, point) in path.iter_mut().enumerate() {
            let t = i as f32 / 16.0;
            point.x += (layer - 1.0) * 0.009 * (1.0 - t);
            point.z += (lane * 9.0 + layer).sin() * 0.012 * (1.0 - t);
        }
        original_emit_feather_vane(b, &path, lane, layer, white);
    }

    fn original_cream_coverts(b: &mut Builder) {
        for i in 0..9 {
            let lane = i as f32 / 4.0 - 1.0;
            original_emit_feather_vane(b, &allocated_cream_covert_path(lane), lane, 0.25, true);
        }
    }

    fn original_plume(p: &mut Parts) {
        dome(p, IRON, false);
        guards(p, IRON, BRASS);
        // Three overlapping broad layers make a supported red-and-white plume,
        // arching over the crown and sweeping down behind it, not upright quills.
        for layer in 0..3 {
            for feather in 0..9 {
                original_plume_feather(
                    &mut p.matte,
                    feather as f32 / 4.0 - 1.0,
                    layer as f32,
                    false,
                );
            }
        }
        for feather in 0..7 {
            original_plume_feather(&mut p.matte, feather as f32 / 3.0 - 1.0, 0.7, true);
        }
        original_cream_coverts(&mut p.matte);
        p.metal.blob(
            Vec3::new(0.0, 0.36, 0.015),
            Vec3::new(0.026, 0.025, 0.026),
            2,
            0.0,
            BRASS,
        );
    }

    #[test]
    fn fixed_feather_topology_matches_allocated_paths_and_plume() {
        assert_eq!(FEATHER_STATIONS, 17);
        for i in 0..FEATHER_STATIONS {
            assert_eq!(feather_fraction(i).to_bits(), (i as f32 / 16.0).to_bits());
        }
        let bits = |v: &[Vec3]| {
            v.iter()
                .map(|p| p.to_array().map(f32::to_bits))
                .collect::<Vec<_>>()
        };
        for lane in [-1.0, -0.5, 0.0, 0.5, 1.0] {
            assert_eq!(
                bits(&cream_covert_path(lane)),
                bits(&allocated_cream_covert_path(lane))
            );
            for layer in [0.0, 0.25, 0.7, 1.0, 2.0] {
                for white in [false, true] {
                    assert_eq!(
                        bits(&plume_path(lane, layer, test_feather_style(white))),
                        bits(&allocated_plume_path(lane, layer, white))
                    );
                }
            }
        }
        let mut actual = Parts::default();
        let mut expected = Parts::default();
        plume(&mut actual, default());
        allocated_plume(&mut expected);
        assert_builder_exact(&actual.matte, &expected.matte);
        assert_builder_exact(&actual.satin, &expected.satin);
        assert_builder_exact(&actual.metal, &expected.metal);
    }
    #[test]
    #[ignore = "manual complete-plume construction benchmark, not GPU or whole-character timing"]
    fn measure_fixed_feather_topology() {
        use std::{hint::black_box, time::Instant};
        let measure = |emit: fn(&mut Parts)| {
            let start = Instant::now();
            for _ in 0..200 {
                let mut parts = Parts::default();
                emit(black_box(&mut parts));
                black_box(parts);
            }
            start.elapsed().as_nanos()
        };
        for round in 0..10 {
            let (old, new) = if round % 2 == 0 {
                (measure(allocated_plume), measure(|p| plume(p, default())))
            } else {
                let new = measure(|p| plume(p, default()));
                (measure(allocated_plume), new)
            };
            println!("plume round={round} original_ns={old} resolved_ns={new}");
        }
    }
    fn assert_builder_exact(actual: &Builder, expected: &Builder) {
        actual.assert_same_recipe(expected);
        let bits = |b: &Builder| {
            b.surface_triangles()
                .flatten()
                .map(|p| p.to_array().map(f32::to_bits))
                .collect::<Vec<_>>()
        };
        assert_eq!(bits(actual), bits(expected));
    }

    #[test]
    fn shared_feather_sections_preserve_complete_plume_recipe() {
        let mut actual = Parts::default();
        let mut expected = Parts::default();
        plume(&mut actual, default());
        original_plume(&mut expected);
        assert_builder_exact(&actual.matte, &expected.matte);
        assert_builder_exact(&actual.satin, &expected.satin);
        assert_builder_exact(&actual.metal, &expected.metal);
        for white in [false, true] {
            for lane in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                for layer in [0.0, 0.25, 0.7, 1.0, 2.0] {
                    let mut actual = Builder::default();
                    let mut expected = Builder::default();
                    plume_feather(&mut actual, lane, layer, test_feather_style(white));
                    original_plume_feather(&mut expected, lane, layer, white);
                    assert_builder_exact(&actual, &expected);
                }
            }
        }
    }

    #[test]
    #[ignore = "manual complete-plume construction benchmark, not GPU or whole-character timing"]
    fn measure_shared_feather_sections() {
        use std::{hint::black_box, time::Instant};
        let measure = |emit: fn(&mut Parts)| {
            let start = Instant::now();
            for _ in 0..200 {
                let mut parts = Parts::default();
                emit(black_box(&mut parts));
                black_box(parts);
            }
            start.elapsed().as_nanos()
        };
        for round in 0..10 {
            let (old, new) = if round % 2 == 0 {
                (measure(original_plume), measure(|p| plume(p, default())))
            } else {
                let new = measure(|p| plume(p, default()));
                (measure(original_plume), new)
            };
            println!("plume round={round} original_ns={old} resolved_ns={new}");
        }
    }
    #[test]
    fn fitted_crowns_seat_on_the_actual_brow_without_a_hair_sized_gap() {
        for kind in HeadwearKind::ALL {
            let mut hat = Parts::default();
            emit(&mut hat, kind);
            for woman in [false, true] {
                for (model, build) in [CreatureModel::Human, CreatureModel::Centaur]
                    .into_iter()
                    .flat_map(|model| (0..3).map(move |build| (model, build)))
                {
                    let look = Look::with_choice(
                        model,
                        22,
                        Some(Variant {
                            woman,
                            build,
                            ..default()
                        }),
                    );
                    let skin = face_support(&look);
                    for angle in [1.2_f32, PI * 0.5, 2.0, 2.7, PI] {
                        let direction = Vec3::new(angle.sin(), 0.0, angle.cos());
                        let origin = Vec3::new(0.0, 0.216, -0.012);
                        let head = skin.outer_surface(origin, direction).unwrap();
                        let shell = [&hat.matte, &hat.metal, &hat.satin, &hat.ghost]
                            .into_iter()
                            .filter_map(|b| b.inner_surface(origin, direction))
                            .min_by(|a, b| a.distance(origin).total_cmp(&b.distance(origin)))
                            .unwrap_or_else(|| panic!("{kind:?}: no crown at the actual brow"));
                        let gap = (shell - head).dot(direction);
                        assert!(
                            (0.004..0.030).contains(&gap),
                            "{kind:?}: brow gap {gap}, woman={woman}, build={build}, angle={angle}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn open_conical_crown_meets_its_horizontal_brim_in_front() {
        let mut hat = Parts::default();
        headwear_parts::open_witch_hat(&mut hat, Vec3::ONE, Vec3::ONE);
        // Above the brim, outside the lower band's front reach, below the old
        // tilted tube mouth. A band-only intersection cannot satisfy this ray.
        assert!(hat
            .matte
            .inner_surface(Vec3::new(0.0, 0.265, 0.118), Vec3::Z)
            .is_some());
    }

    #[test]
    fn nape_band_top_joins_the_crown_across_its_whole_rear_arc() {
        let mut guard = Parts::default();
        guards(&mut guard, IRON, BRASS);
        let mut crown = Parts::default();
        dome(&mut crown, IRON, false);
        // Side-of-rear witnesses catch a flat panel that contacts only at its
        // center while its corners project independently behind the helmet.
        for angle in [2.2_f32, 2.45, 2.7, PI, 3.6, 3.85, 4.0] {
            let ray = Vec3::new(angle.sin(), 0.0, angle.cos());
            let band = guard
                .metal
                .outer_surface(Vec3::new(0.0, BROW - 0.001, -0.012), ray)
                .expect("rear band exists across its top arc");
            let shell = crown
                .metal
                .outer_surface(Vec3::new(0.0, BROW + 0.001, -0.012), ray)
                .expect("crown fixture");
            assert!(
                band.distance(shell) < 0.012,
                "rear band corner detaches at angle={angle}: band={band:?}, crown={shell:?}"
            );
        }
    }

    #[test]
    fn fitted_crown_roofs_clear_the_real_scalp_not_just_the_rim() {
        let look = Look::with_choice(CreatureModel::Human, 22, None);
        let skin = face_support(&look);
        let mut failures = Vec::new();
        for kind in HeadwearKind::ALL {
            let mut hat = Parts::default();
            emit(&mut hat, kind);
            for x in [-0.04, 0.0, 0.04] {
                for z in [-0.05, -0.012, 0.025] {
                    let origin = Vec3::new(x, 0.235, z);
                    let head = skin.outer_surface(origin, Vec3::Y).unwrap();
                    let roof = [&hat.matte, &hat.metal, &hat.satin, &hat.ghost]
                        .into_iter()
                        .filter_map(|b| b.inner_surface(origin, Vec3::Y))
                        .min_by(|a, b| a.y.total_cmp(&b.y));
                    if let Some(roof) = roof {
                        if roof.y < head.y + 0.003 {
                            failures.push(format!(
                                "{kind:?} roof cuts scalp at {x},{z}: roof={} skin={}",
                                roof.y, head.y
                            ));
                        }
                        if kind == HeadwearKind::IronSkullCap && roof.y > head.y + 0.055 {
                            failures.push(format!("skullcap roof floats at {x},{z}"));
                        }
                    } else {
                        failures.push(format!("{kind:?} missing roof at {x},{z}"));
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn fitted_guards_clear_actual_cheeks_and_keep_the_head_frame() {
        for woman in [false, true] {
            for (model, build) in [CreatureModel::Human, CreatureModel::Centaur]
                .into_iter()
                .flat_map(|model| (0..3).map(move |build| (model, build)))
            {
                let look = Look::with_choice(
                    model,
                    7,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let face = face_support(&look);
                for kind in [
                    HeadwearKind::CrystalHelmet,
                    HeadwearKind::Plumed,
                    HeadwearKind::Etched,
                    HeadwearKind::Crested,
                    HeadwearKind::Visored,
                ] {
                    for frame in [
                        Affine3A::IDENTITY,
                        Affine3A::from_scale_rotation_translation(
                            Vec3::new(1.18, 1.15, 1.16),
                            Quat::from_rotation_y(0.7),
                            Vec3::new(0.2, 1.1, -0.4),
                        ),
                    ] {
                        let mut hat = Parts::default();
                        hat.set_transform(frame);
                        emit(&mut hat, kind);
                        for side in [-1.0, 1.0] {
                            for y in [0.10, 0.13, 0.17, 0.21] {
                                // Crystal has short faceted temple tabs, not full jaw plates.
                                if kind == HeadwearKind::CrystalHelmet && y < 0.21 {
                                    continue;
                                }
                                for angle in [1.25_f32, 1.6] {
                                    let ray = Vec3::new(side * angle.sin(), 0.0, angle.cos());
                                    let origin = Vec3::new(0.0, y, -0.012);
                                    let skin = face.outer_surface(origin, ray).unwrap();
                                    let shell = [&hat.metal, &hat.satin, &hat.ghost]
                                        .into_iter()
                                        .filter_map(|b| b.inner_surface(origin, ray))
                                        .min_by(|a, b| {
                                            a.distance(origin).total_cmp(&b.distance(origin))
                                        })
                                        .unwrap_or_else(|| panic!("{kind:?}: missing fitted guard at y={y}, angle={angle}, side={side}"));
                                    let gap = (shell - skin).dot(ray);
                                    assert!((0.002..0.038).contains(&gap),
                                        "{kind:?}: cheek gap={gap} y={y} angle={angle} woman={woman} build={build}");
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn closed_rims_have_no_internal_end_caps_or_front_seam() {
        for (radius, width) in [
            (0.143, 0.014),
            (0.146, 0.008),
            (0.160, 0.009),
            (0.152, 0.012),
            (0.150, 0.0025),
        ] {
            let mut p = Parts::default();
            rim(&mut p.matte, BROW, radius, width, Vec3::ONE);
            let mut meshes = Assets::<Mesh>::default();
            let mut materials = Assets::<StandardMaterial>::default();
            let model = p.finish(
                &mut meshes,
                &crate::props::PropMaterials::new(&mut materials),
            );
            let mut count = 0;
            for part in &model.parts {
                let mesh = meshes.get(&part.mesh).unwrap();
                let bevy::mesh::VertexAttributeValues::Float32x3(vertices) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
                else {
                    panic!("rim positions");
                };
                for vertex in vertices {
                    let v = Vec3::from_array(*vertex);
                    // Independent ellipse coordinates: a closed trim has only
                    // its tube wall, never a cap center on the centerline.
                    let angle = v.x.atan2((v.z + 0.012) / 1.04);
                    let center = Vec3::new(
                        radius * angle.sin(),
                        BROW,
                        radius * 1.04 * angle.cos() - 0.012,
                    );
                    assert!(
                        (v.distance(center) - width).abs() < 0.0003,
                        "closed rim contains an end-cap/seam vertex: {v:?}"
                    );
                    count += 1;
                }
            }
            assert!(
                count >= 64 * 12,
                "inspect the complete deduplicated ring grid"
            );
        }
    }

    #[test]
    fn disclosed_names_resolve_exactly_and_reject_unknown_equipment() {
        for (name, kind) in HeadwearKind::NAMES.into_iter().zip(HeadwearKind::ALL) {
            assert_eq!(HeadwearKind::parse(name), Some(kind));
            assert!(kind.covers_scalp());
        }
        assert_eq!(HeadwearKind::parse("helmet"), None);
        assert_eq!(HeadwearKind::parse("visored helmet"), None);
        assert!(!HeadwearKind::IronSkullCap.covers_ears());
        assert!(HeadwearKind::Visored.covers_ears());
    }

    #[test]
    fn every_study_has_finite_head_local_geometry() {
        assert_eq!(HeadwearKind::ALL.len(), HeadwearKind::NAMES.len());
        for kind in HeadwearKind::ALL {
            let mut p = Parts::default();
            emit_authored(&mut p, kind, default());
            let (lo, hi) = bounds(&p);
            assert!(lo.is_finite() && hi.is_finite(), "{kind:?}");
            assert!(
                lo.x < -0.10 && hi.x > 0.10 && hi.y > 0.32,
                "{kind:?}: {lo:?}..{hi:?}"
            );
            assert!(
                lo.y > -0.2 && hi.y < 0.75 && hi.x < 0.4 && lo.x > -0.4,
                "{kind:?}"
            );
        }
    }

    #[test]
    fn study_silhouettes_retain_their_defining_features() {
        let get = |kind| {
            let mut p = Parts::default();
            emit_authored(&mut p, kind, default());
            bounds(&p)
        };
        let cap = get(HeadwearKind::IronSkullCap);
        let fedora = get(HeadwearKind::Fedora);
        let pot = get(HeadwearKind::DentedPot);
        assert!(fedora.1.x > cap.1.x + 0.06, "fedora has a broad brim");
        assert!(pot.1.x > cap.1.x + 0.04, "pot has side handles");
        assert!(get(HeadwearKind::ConicalHat).1.y > cap.1.y + 0.20);
        assert!(get(HeadwearKind::Crested).1.y > cap.1.y + 0.12);
        assert!(
            get(HeadwearKind::LeatherHat).1.x > -get(HeadwearKind::LeatherHat).0.x + 0.015,
            "leather tip bends sideways"
        );
    }

    #[test]
    fn cheek_plates_wrap_forward_taper_and_join_the_crown() {
        let mut plates = Parts::default();
        guards(&mut plates, IRON, BRASS);
        let mut crown = Parts::default();
        dome(&mut crown, IRON, false);
        for side in [-1.0, 1.0] {
            // A front-facing cheek plane, not an edge-on vertical side bar.
            for y in [0.10, 0.115, 0.13] {
                assert!(plates
                    .metal
                    .outer_surface(Vec3::new(side * 0.09, y, 0.0), Vec3::Z)
                    .is_some());
            }
            let temple = plates
                .metal
                .outer_surface(Vec3::new(0.0, 0.195, -0.012), Vec3::X * side)
                .unwrap();
            let jaw = plates
                .metal
                .outer_surface(Vec3::new(0.0, 0.09, -0.012), Vec3::X * side)
                .unwrap();
            assert!(
                temple.x.abs() - jaw.x.abs() > 0.02,
                "plate follows the narrowing jaw"
            );
            for angle in [1.0f32, 1.4, 1.8] {
                let ray = Vec3::new(side * angle.sin(), 0.0, angle.cos());
                let root = plates
                    .metal
                    .outer_surface(Vec3::new(0.0, BROW - 0.001, -0.012), ray)
                    .unwrap();
                let cap = crown
                    .metal
                    .outer_surface(Vec3::new(0.0, BROW + 0.001, -0.012), ray)
                    .unwrap();
                assert!(
                    (root - cap).length() < 0.012,
                    "plate must join the crown rim"
                );
            }
        }
    }

    #[test]
    fn cheek_plates_clear_actual_faces_without_detached_side_bar_spacing() {
        let mut plates = Parts::default();
        guards(&mut plates, IRON, BRASS);
        for kind in [CreatureModel::Human, CreatureModel::Centaur] {
            for woman in [false, true] {
                for build in 0..3 {
                    let look = Look::with_choice(
                        kind,
                        7,
                        Some(Variant {
                            woman,
                            build,
                            ..default()
                        }),
                    );
                    let face = face_support(&look);
                    for side in [-1.0, 1.0] {
                        for y in [0.10, 0.13, 0.17, 0.21] {
                            for angle in [0.95f32, 1.25, 1.6] {
                                let ray = Vec3::new(side * angle.sin(), 0.0, angle.cos());
                                let origin = Vec3::new(0.0, y, -0.012);
                                let skin = face
                                    .outer_surface(origin, ray)
                                    .expect("actual cheek/temple support");
                                let outer = plates
                                    .metal
                                    .outer_surface(origin, ray)
                                    .expect("continuous cheek plate");
                                // Include the 6 mm lining thickness, plus clearance.
                                let gap = (outer - skin).dot(ray);
                                assert!(gap > 0.010 && gap < 0.065,
                                    "{kind:?}, woman={woman}, build={build}: cheek gap {gap} at y={y}, angle={angle}");
                            }
                        }
                        for y in [0.154, 0.16, 0.166] {
                            assert!(
                                plates
                                    .metal
                                    .outer_surface(Vec3::new(side * 0.044, y, 0.0), Vec3::Z)
                                    .is_none(),
                                "cheek plate must not cover eyes"
                            );
                        }
                    }
                    assert!(
                        plates
                            .metal
                            .outer_surface(Vec3::new(0.0, 0.08, 0.0), Vec3::Z)
                            .is_none(),
                        "mouth stays open"
                    );
                }
            }
        }
    }

    #[test]
    fn visor_opens_at_actual_human_and_centaur_eyes_and_clears_faces() {
        for kind in [CreatureModel::Human, CreatureModel::Centaur] {
            for woman in [false, true] {
                for build in 0..3 {
                    let look = Look::with_choice(
                        kind,
                        7,
                        Some(Variant {
                            woman,
                            build,
                            ..default()
                        }),
                    );
                    let face = face_support(&look);
                    let mut helmet = Parts::default();
                    emit(&mut helmet, HeadwearKind::Visored);
                    // Independent fixtures from human_face/soft_eyes, shared by
                    // both rigs. Face and equipment use the same head transform.
                    // Check a pupil-sized window, not merely one assumed slit ray.
                    for side in [-1.0, 1.0] {
                        for dx in [-0.006, 0.0, 0.006] {
                            for dy in [-0.006, 0.0, 0.006] {
                                let origin = Vec3::new(side * 0.038 + dx, 0.16 + dy, 0.0);
                                let eye = face
                                    .outer_surface(origin, Vec3::Z)
                                    .expect("actual emitted eye-region fixture");
                                assert!(eye.z > 0.05, "fixture must reach the front of the face");
                                for material in [&helmet.metal, &helmet.matte] {
                                    assert!(material.outer_surface(eye, Vec3::Z).is_none(),
                                        "{kind:?}, woman={woman}, build={build}: blocked eye ray at {origin:?}");
                                }
                            }
                        }
                    }
                    // Preserve lower-face protection and an air gap in front of
                    // cheeks/nose/brows, including the former erroneous slit oracle.
                    for y in [0.10, 0.12, 0.196, 0.22] {
                        for x in [-0.038, 0.0, 0.038] {
                            let origin = Vec3::new(x, y, 0.0);
                            let skin = face
                                .outer_surface(origin, Vec3::Z)
                                .expect("actual face fixture under plate");
                            let plate = helmet
                                .metal
                                .outer_surface(origin, Vec3::Z)
                                .expect("visor retains upper and lower plates");
                            assert!(plate.z - skin.z > 0.006,
                                "{kind:?}, woman={woman}, build={build}: plate meets face at {origin:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn fedora_has_raised_shoulders_and_a_long_center_crease() {
        let mut p = Parts::default();
        fedora(&mut p, default());
        for z in [-0.06, 0.04] {
            let center = p
                .matte
                .outer_surface(Vec3::new(0.0, 0.30, z), Vec3::Y)
                .unwrap();
            let shoulder = p
                .matte
                .outer_surface(Vec3::new(0.075, 0.30, z), Vec3::Y)
                .unwrap();
            assert!(center.y >= 0.312, "crease retains the fitted crown floor");
            assert!(shoulder.y > center.y + 0.018, "crease must read from above");
            assert!(
                shoulder.y < 0.362,
                "fedora shoulders must not become a tall top-hat crown"
            );
        }
    }

    #[test]
    fn low_fedora_clears_actual_human_and_centaur_scalps() {
        for kind in [CreatureModel::Human, CreatureModel::Centaur] {
            for woman in [false, true] {
                for build in 0..3 {
                    let look = Look::with_choice(
                        kind,
                        7,
                        Some(Variant {
                            woman,
                            build,
                            ..default()
                        }),
                    );
                    let face = face_support(&look);
                    let mut hat = Parts::default();
                    fedora(&mut hat, default());
                    // Face and hat share the same head-local transform in both
                    // rigs, so compare their emitted surfaces in that frame.
                    for x in [-0.06, 0.0, 0.06] {
                        for z in [-0.06, -0.012, 0.04] {
                            let origin = Vec3::new(x, 0.08, z);
                            let scalp = face.outer_surface(origin, Vec3::Y).unwrap();
                            let crown = hat.matte.outer_surface(origin, Vec3::Y).unwrap();
                            assert!(crown.y - scalp.y > 0.015, "{kind:?}, woman={woman}, build={build}: crown meets scalp at {x}, {z}");
                        }
                    }
                    for y in [0.26, 0.275] {
                        for column in 0..12 {
                            let a = column as f32 * TAU / 12.0;
                            let out = Vec3::new(a.sin(), 0.0, a.cos());
                            let origin = Vec3::new(0.0, y, -0.012);
                            let scalp = face.outer_surface(origin, out).unwrap();
                            let wall = hat.matte.outer_surface(origin, out).unwrap();
                            assert!(
                                (wall - scalp).dot(out) > 0.012,
                                "taper must clear the side of the scalp"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn fedora_has_a_low_tapered_crown_and_paired_front_pinches() {
        let mut p = Parts::default();
        fedora(&mut p, default());
        let (lo, hi) = p.matte.bounds();
        assert!(
            hi.y - BROW < 0.12,
            "crown is no longer a tall top-hat cylinder"
        );
        assert!(hi.x - lo.x > 0.44, "the broad felt brim is retained");
        for side in [-1.0, 1.0] {
            let front = fedora_top(side * PI * 0.25);
            let rear = fedora_top(side * PI * 0.75);
            assert!(
                front.x.abs() + 0.018 < rear.x.abs(),
                "paired front pinches narrow the felt crown"
            );
        }
    }

    #[test]
    fn wizard_stars_and_crescent_are_above_the_actual_cone() {
        let mut p = Parts::default();
        conical_hat(&mut p, default());
        for (x, y) in [(-0.045, 0.34), (0.0, 0.495), (0.05, 0.30), (0.022, 0.405)] {
            let origin = Vec3::new(x, y, -0.4);
            let cloth = p.matte.outer_surface(origin, Vec3::Z).unwrap();
            let inlay = p.gold.outer_surface(origin, Vec3::Z).unwrap();
            assert!(inlay.z > cloth.z + 0.001, "ornament buried at {x}, {y}");
            assert!(inlay.z < cloth.z + 0.015, "ornament floats off the cone");
        }
        // These points are inside the crescent's broad central strip,
        // away from both its outline and the triangulation's fitted corners.
        // In particular (0.022, 0.405) lies between x=0.004 and x=0.039:
        // surface-fitting only the outline must not bury its interior.
        for x in [0.014, 0.022, 0.030] {
            for y in [0.397, 0.405, 0.413] {
                let origin = Vec3::new(x, y, -0.4);
                let cloth = p.matte.outer_surface(origin, Vec3::Z).unwrap();
                let inlay = p.gold.outer_surface(origin, Vec3::Z).unwrap();
                assert!(
                    inlay.z > cloth.z + 0.001,
                    "crescent interior buried at {x}, {y}"
                );
                assert!(
                    inlay.z < cloth.z + 0.015,
                    "crescent interior floats at {x}, {y}"
                );
            }
        }
        assert!(
            p.metal
                .outer_surface(Vec3::new(0.045, 0.405, -0.4), Vec3::Z)
                .is_none(),
            "crescent's opening stays unfilled"
        );
    }

    #[test]
    fn etched_scrolls_cover_crown_and_cheeks_and_remain_surface_fitted() {
        let mut base = Parts::default();
        dome(&mut base, IRON, true);
        guards(&mut base, IRON, BRASS);
        let mut decorated = Parts::default();
        etched(&mut decorated, default());
        // Independent fixed witnesses at the outer ends of four authored curls.
        // The previous two crown arcs had no engraved cheek/back pattern.
        for side in [-1.0, 1.0] {
            for (angle, y) in [(0.62f32, 0.292), (1.38, 0.312), (2.39, 0.292), (1.38, 0.13)] {
                let ray = Vec3::new(side * angle.sin(), 0.0, angle.cos());
                let origin = Vec3::new(0.0, y, -0.012);
                let support = base
                    .metal
                    .outer_surface(origin, ray)
                    .expect("base plate fixture");
                let groove = decorated
                    .matte
                    .outer_surface(origin, ray)
                    .expect("engraved motif at fixed witness");
                let highlight = decorated
                    .metal
                    .outer_surface(origin, ray)
                    .expect("metallic motif edge");
                let gap = (groove - support).dot(ray);
                assert!(
                    gap > 0.0002 && gap < 0.006,
                    "engraving must contact the plate, gap={gap}"
                );
                assert!(
                    (highlight - support).dot(ray) > 0.001,
                    "fine metallic edge is present"
                );
            }
        }
        // Every authored stroke has a real support and stays below the modest
        // relief budget, including points on sloping triangular crown facets.
        for path in etched_motifs() {
            for uv in path.iter().step_by(4) {
                let ray = Vec3::new(uv.x.sin(), 0.0, uv.x.cos());
                let origin = Vec3::new(0.0, uv.y, -0.012);
                let support = base.metal.outer_surface(origin, ray).unwrap();
                let stroke = decorated.matte.outer_surface(origin, ray).unwrap();
                assert!((stroke - support).dot(ray).abs() < 0.006);
            }
        }
        for side in [-1.0, 1.0] {
            assert!(
                decorated
                    .matte
                    .outer_surface(Vec3::new(side * 0.038, 0.16, 0.0), Vec3::Z)
                    .is_none(),
                "engraving stays away from the eyes"
            );
        }
    }

    #[test]
    fn cream_coverts_overlap_roots_without_enlarging_outer_spikes() {
        let mut coverts = Builder::default();
        cream_coverts(&mut coverts);
        let (lo, hi) = coverts.bounds();
        assert!(hi.y < 0.445 && lo.y > 0.325);
        assert!(
            hi.x - lo.x < 0.27,
            "short coverts stay within the existing collar"
        );
        // Fixed frontal witnesses target the previously exposed central wedge,
        // not just each authored feather's own centerline.
        for y in [0.385, 0.395] {
            for x in [-0.04, -0.02, 0.0, 0.02, 0.04] {
                assert!(
                    coverts
                        .outer_surface(Vec3::new(x, y, 0.3), Vec3::NEG_Z)
                        .is_some(),
                    "overlapping coverts must fill root wedge at {x}, {y}"
                );
            }
        }
        let mut helmet = Parts::default();
        dome(&mut helmet, IRON, false);
        for lane in [-1.0, -0.5, 0.0, 0.5, 1.0] {
            let path = cream_covert_path(lane);
            assert!(
                path[8].y > path[16].y + 0.02,
                "covert curves down after its shoulder"
            );
            assert!(
                path[16].y > plume_path(lane, 0.7, FeatherStyle::CurledCream)[16].y + 0.015,
                "shorter overlapping tier must not duplicate long pointed tips"
            );
            for i in 0..path.len() {
                for point in feather_section(&path, i, lane, FeatherStyle::CurledCream) {
                    let origin = Vec3::new(0.0, point.y, -0.012);
                    let ray = (point - origin).normalize();
                    if let Some(shell) = helmet.metal.outer_surface(origin, ray) {
                        assert!(
                            (point - shell).dot(ray) > 0.008,
                            "entire covert vane clears the crown"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn cream_plume_is_a_low_outward_collar_below_the_red_sweep() {
        let mut cream = Builder::default();
        let mut red = Builder::default();
        for lane in [-1.0, -0.5, 0.0, 0.5, 1.0] {
            let path = plume_path(lane, 0.7, FeatherStyle::CurledCream);
            let peak = path.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
            let tip = *path.last().unwrap();
            assert!(
                peak < 0.44 && peak > 0.395,
                "cream is a low curled shoulder cluster"
            );
            assert!(
                tip.y < path[0].y - 0.02 && tip.y > 0.325,
                "tips droop above the helmet, not upright fan edges"
            );
            assert!(
                tip.x.hypot(tip.z) > 0.16,
                "drooping tips spread outside the crown"
            );
            plume_feather(&mut cream, lane, 0.7, FeatherStyle::CurledCream);
            plume_feather(&mut red, lane, 2.0, FeatherStyle::TrailingRed);
        }
        let (lo, hi) = cream.bounds();
        assert!(
            hi.y < 0.445,
            "emitted cream vane height {}, not just centerline height, must stay below 0.445",
            hi.y
        );
        assert!(
            hi.x - lo.x > 0.30,
            "cream collar width {} must remain broad",
            hi.x - lo.x
        );
        assert!(
            red.bounds().1.y > hi.y + 0.12,
            "red sweep remains the tall silhouette"
        );
        // Independent frontal witnesses: white mass has moved from the old
        // tall fan into a low collar, while retaining real visible vane area.
        for x in [-0.045, 0.0, 0.045] {
            assert!(cream
                .outer_surface(Vec3::new(x, 0.40, -0.5), Vec3::Z)
                .is_some());
            assert!(cream
                .outer_surface(Vec3::new(x, 0.48, -0.5), Vec3::Z)
                .is_none());
        }
        let mut helmet = Parts::default();
        dome(&mut helmet, IRON, false);
        for lane in [-1.0, -0.5, 0.0, 0.5, 1.0] {
            for point in plume_path(lane, 0.7, FeatherStyle::CurledCream) {
                let origin = Vec3::new(0.0, point.y, -0.012);
                let ray = (point - origin).normalize();
                if let Some(shell) = helmet.metal.outer_surface(origin, ray) {
                    assert!(
                        (point - shell).dot(ray) > 0.018,
                        "cream collar clears the actual crown"
                    );
                }
            }
        }
    }

    #[test]
    fn feather_vanes_have_pointed_tips_asymmetric_barbs_and_a_raised_ridge() {
        for white in [false, true] {
            let path = plume_path(0.5, 1.0, test_feather_style(white));
            let width = |i| {
                let q = feather_section(&path, i, 0.5, test_feather_style(white));
                q[0].distance(q[2])
            };
            assert!(width(5) > 0.03, "feather has a substantial vane");
            assert!(width(16) < width(5) * 0.03, "tip must narrow to a point");
            assert!(width(14) < width(5) * 0.5, "last quarter tapers");
            let q = feather_section(&path, 5, 0.5, test_feather_style(white));
            assert!(
                path[5].distance(q[0]) < path[5].distance(q[2]) * 0.85,
                "barb breaks must not be symmetric ribbon notches"
            );
            // Independent head-local up at these known shoulder fixtures.
            // Repeating the generator's tangent cross-product blessed a
            // downward trough on the backward-sweeping red feathers.
            assert!(
                (q[1] - path[5]).y > 0.002,
                "center ridge must stand above the vane: white={white} rise={}",
                (q[1] - path[5]).y
            );
            let mut b = Builder::default();
            plume_feather(&mut b, 0.5, 1.0, test_feather_style(white));
            let (lo, hi) = b.bounds();
            assert!(lo.is_finite() && hi.is_finite());
            // Actual emitted surfaces, viewed from either side of the plume.
            for x in [0.025, 0.045] {
                assert!(
                    b.outer_surface(Vec3::new(x, if white { 0.40 } else { 0.46 }, -0.5), Vec3::Z)
                        .is_some(),
                    "vane must have area, not merely a thin rachis"
                );
            }
        }
    }

    #[test]
    fn crest_side_profile_has_no_between_bundle_voids() {
        let mut p = Parts::default();
        crested(&mut p, default());
        // Independent profile witnesses halfway between authored stations.
        // Direct hits on fiber centerlines cannot detect the previous gaps.
        for station in 2..42 {
            let angle = -0.85 + (station as f32 + 0.5) * 1.75 / 44.0;
            for radius in [0.12, 0.17, 0.21, 0.225] {
                let z_radius = 0.115 + (radius - 0.085) * 0.125 / 0.160;
                let at = Vec3::new(
                    0.0,
                    0.285 + angle.cos() * radius,
                    -0.02 + angle.sin() * z_radius,
                );
                for side in [-1.0, 1.0] {
                    let hit = p
                        .matte
                        .outer_surface(at - Vec3::X * side * 0.10, Vec3::X * side)
                        .expect("dense brush must cover between-station side rays");
                    assert!(hit.x.abs() < 0.02, "brush remains a narrow sagittal crest");
                }
            }
        }
        assert!(
            p.matte
                .outer_surface(Vec3::new(-0.1, 0.56, -0.02), Vec3::X)
                .is_none(),
            "filling the body must not inflate the crest above its arch"
        );
    }

    #[test]
    fn crest_is_dense_tapered_bundles_seated_in_the_comb() {
        let mut p = Parts::default();
        crested(&mut p, default());
        for station in [0, 11, 22, 33, 44] {
            for lane in -1..=1 {
                let (path, radii) = crest_bundle(station, lane);
                assert!(path.iter().all(|v| v.is_finite()));
                assert!(path[0].x.abs() < 0.01, "root remains inside comb width");
                assert!(
                    radii[0].0 <= 0.004 && radii[2].0 < radii[0].0 * 0.15,
                    "fine tapered tips replace broad capped rods"
                );
                assert!(radii[1].0 < radii[0].0);
                let middle = path[0].lerp(path[1], 0.5);
                assert!(
                    p.matte
                        .outer_surface(middle - Vec3::X * 0.1, Vec3::X)
                        .is_some(),
                    "bundle has an emitted supported middle"
                );
            }
        }
        let (a, _) = crest_bundle(21, 0);
        let (b, _) = crest_bundle(22, 0);
        assert!(a[0].distance(b[0]) < 0.006, "roots form a dense comb");
        assert!(
            a[2].distance(b[2]) < 0.012,
            "tip spacing preserves coherent fan"
        );
    }

    #[test]
    fn red_feather_vanes_bend_at_different_stations_and_sweep_outward() {
        let mut peak_stations = Vec::new();
        let mut helmet = Parts::default();
        dome(&mut helmet, IRON, false);
        for layer in [0.0, 1.0, 2.0] {
            for lane in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                let path = plume_path(lane, layer, FeatherStyle::TrailingRed);
                let peak = path
                    .iter()
                    .enumerate()
                    .max_by(|(_, a), (_, b)| a.y.total_cmp(&b.y))
                    .unwrap()
                    .0;
                peak_stations.push(peak);
                let mut feather = Builder::default();
                plume_feather(&mut feather, lane, layer, FeatherStyle::TrailingRed);
                // Probe the emitted vane at its curved shoulder, including the
                // root offset applied during emission, not just its centerline.
                let mut emitted_path = path;
                for (i, point) in emitted_path.iter_mut().enumerate() {
                    let t = i as f32 / 16.0;
                    point.x += (layer - 1.0) * 0.009 * (1.0 - t);
                    point.z += (lane * 9.0 + layer).sin() * 0.012 * (1.0 - t);
                }
                let at = emitted_path[peak];
                let surface = feather
                    .outer_surface(Vec3::new(at.x, 0.36, at.z), Vec3::Y)
                    .expect("staggered shoulder has an actual emitted vane");
                assert!(surface.y >= at.y - 0.002 && surface.y < at.y + 0.035, "vane shoulder layer={layer} lane={lane} peak={peak} center={at:?} surface={surface:?}");
                // Full vane crown clearance at the new early/late bends.
                for i in 2..emitted_path.len() {
                    for point in feather_section(&emitted_path, i, lane, FeatherStyle::TrailingRed)
                    {
                        let origin = Vec3::new(0.0, point.y, -0.012);
                        let ray = (point - origin).normalize();
                        if let Some(shell) = helmet.metal.outer_surface(origin, ray) {
                            assert!((point - shell).dot(ray) > 0.008);
                        }
                    }
                }
            }
        }
        assert!(
            peak_stations.iter().max().unwrap() - peak_stations.iter().min().unwrap() >= 5,
            "red vanes must not share one aligned fold station"
        );
        for side in [-1.0, 1.0] {
            let path = plume_path(side, 2.0, FeatherStyle::TrailingRed);
            assert!(
                side * (path[16].x - path[12].x) > 0.01,
                "outer final thirds turn sideways instead of hanging as parallel strips"
            );
            assert!(path[16].z < -0.25, "outward tips retain the back sweep");
        }
    }

    #[test]
    fn outer_red_vanes_present_surface_area_in_side_views() {
        // Independent straight backward shoulder fixture: parallel X vanes
        // otherwise disappear edge-on even when their center ridge is raised.
        let path: [_; 17] = std::array::from_fn(|i| Vec3::new(0.0, 0.50, -0.30 * i as f32 / 16.0));
        for lane in [-1.0, 1.0] {
            let mut vane = Builder::default();
            emit_feather_vane(&mut vane, &path, lane, 1.0, FeatherStyle::TrailingRed);
            for side in [-1.0, 1.0] {
                assert!(
                    vane.outer_surface(Vec3::new(-0.2, 0.50 + side * 0.008, -0.15), Vec3::X)
                        .is_some(),
                    "outer red vane must show actual side area: lane={lane} side={side}"
                );
            }
        }
    }

    #[test]
    fn plume_is_a_broad_connected_sweep_rather_than_sparse_shafts() {
        let mut p = Parts::default();
        plume(&mut p, default());
        let (lo, hi) = p.matte.bounds();
        assert!(hi.x - lo.x > 0.22);
        assert!(
            lo.z < -0.25 && hi.y > 0.56,
            "plume arches then sweeps behind the helmet"
        );
        for i in -4..=4 {
            assert!(
                p.matte
                    .outer_surface(Vec3::new(i as f32 * 0.02, 0.46, -0.4), Vec3::Z)
                    .is_some(),
                "plume has a gap in its broad mass at {i}"
            );
        }
    }

    #[test]
    fn plume_feathers_have_staggered_arches_and_individual_swept_tips() {
        let paths = [-1.0, -0.5, 0.0, 0.5, 1.0]
            .map(|lane| plume_path(lane, 2.0, FeatherStyle::TrailingRed));
        let peaks = paths
            .each_ref()
            .map(|path| path.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max));
        let low = peaks.iter().copied().fold(f32::INFINITY, f32::min);
        let high = peaks.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        assert!(
            high - low > 0.035,
            "a straight shared top edge reads as a rigid fan"
        );
        for path in paths {
            assert!(path.last().unwrap().z < -0.24);
            assert!(path.last().unwrap().y < 0.38, "tips fall behind the helmet");
        }
    }

    #[test]
    fn glass_panels_are_not_hidden_by_continuous_opaque_cage_ribs() {
        let mut p = Parts::default();
        crystal(&mut p, default());
        for column in 0..10 {
            let a = column as f32 * TAU / 10.0;
            let direction = Vec3::new(a.sin(), 0.0, a.cos());
            let origin = Vec3::new(0.0, 0.29, -0.012);
            assert!(p.ghost.outer_surface(origin, direction).is_some());
            assert!(
                p.satin.outer_surface(origin, direction).is_none(),
                "continuous opaque rib at column {column}"
            );
        }
    }

    #[test]
    fn crystal_uses_translucent_facets_and_solid_facet_edges() {
        let mut p = Parts::default();
        emit_authored(&mut p, HeadwearKind::CrystalHelmet, default());
        assert!(!p.ghost.is_empty());
        assert!(!p.glass.is_empty());
        assert!(p.metal.is_empty());
        let mut iron = Parts::default();
        emit_authored(&mut iron, HeadwearKind::IronSkullCap, default());
        assert!(iron.ghost.is_empty());
        assert!(!iron.metal.is_empty());
    }
}
