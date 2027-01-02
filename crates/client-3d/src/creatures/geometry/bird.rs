use super::*;

/// Seat sockets on the actual skull surface and return a local frame for
/// each eye. Animals look out to the sides as well as forward; a forward-only
/// eye can disappear behind a lateral brow or show through the opposite cheek.
pub(super) fn animal_eye_sockets(
    skull: &mut crate::sdf::Sculpt,
    center: Vec3,
    spread: f32,
    size: f32,
    outward: Vec3,
) -> [(Vec3, Vec3); 2] {
    use crate::sdf::Shape::Ellipsoid;
    [-1.0f32, 1.0].map(|side| {
        let normal = Vec3::new(side * outward.x, outward.y, outward.z).normalize();
        let hint = center + Vec3::X * side * spread;
        let at = skull.onto(hint + normal * 0.18, -normal);
        skull.carve(
            Ellipsoid(at + normal * size * 0.18, Vec3::splat(size * 1.02)),
            size * 0.16,
        );
        (at - normal * size * 0.12, normal)
    })
}

/// An ellipsoid expressed in an eye's tangent frame. The builder still owns
/// the part transform, so larger storybook skulls keep correctly oriented eyes.
#[allow(clippy::too_many_arguments)]
fn emit_eye_lobe(
    b: &mut Builder,
    center: Vec3,
    normal: Vec3,
    radii: Vec3,
    rows: usize,
    columns: usize,
    sample: impl Fn(usize, usize) -> Vec3,
    pigment: impl Fn(Vec3) -> Vec3,
) {
    let right = Vec3::Y.cross(normal).normalize_or(Vec3::X);
    let up = normal.cross(right).normalize();
    let point = |row: usize, column: usize| {
        let local = sample(row, column);
        let at = center
            + right * local.x * radii.x
            + up * local.y * radii.y
            + normal * local.z * radii.z;
        let n = (right * local.x / radii.x + up * local.y / radii.y + normal * local.z / radii.z)
            .normalize();
        (at, n, pigment(local))
    };
    // Neighboring faces share positions, normals and pigment. Sample
    // each ring once, retaining the legacy seam and pole coordinates.
    let mut samples = Vec::with_capacity((rows + 1) * (columns + 1));
    for row in 0..=rows {
        for column in 0..=columns {
            samples.push(point(row, column));
        }
    }
    let at = |row: usize, column: usize| samples[row * (columns + 1) + column];
    for row in 0..rows {
        for column in 0..columns {
            let a = at(row, column);
            let b0 = at(row + 1, column);
            let c = at(row + 1, column + 1);
            let d = at(row, column + 1);
            for (enabled, mut face) in [(row > 0, [a, b0, d]), (row < rows - 1, [b0, c, d])] {
                if enabled {
                    if (face[1].0 - face[0].0)
                        .cross(face[2].0 - face[0].0)
                        .dot(face[0].1 + face[1].1 + face[2].1)
                        < 0.0
                    {
                        face.swap(1, 2);
                    }
                    b.tri_smooth(face.map(|v| v.0), face.map(|v| v.1), face.map(|v| v.2));
                }
            }
        }
    }
}

fn animal_eye_lobe(b: &mut Builder, center: Vec3, normal: Vec3, radii: Vec3, color: Vec3) {
    emit_eye_lobe(
        b,
        center,
        normal,
        radii,
        8,
        12,
        |row, column| {
            let latitude = row as f32 * PI / 8.0;
            let longitude = column as f32 * TAU / 12.0;
            Vec3::new(
                latitude.sin() * longitude.cos(),
                latitude.cos(),
                latitude.sin() * longitude.sin(),
            )
        },
        |_| color,
    );
}

/// Eye presentation is a property of the anatomical plan. Keep the
/// original hooded animal eye for birds and reptiles; grazing equines
/// have a broader cornea, horizontal pupil, and lower-profile hood.
#[derive(Clone, Copy)]
pub(super) struct AnimalEyeProfile {
    pupil: Vec2,
    globe: Vec3,
    glow_forward: f32,
    glow_depth: f32,
    hood_forward: f32,
}

impl AnimalEyeProfile {
    const STANDARD: Self = Self {
        pupil: Vec2::new(0.34, 0.62),
        globe: Vec3::new(1.08, 0.86, 0.65),
        glow_forward: 0.54,
        glow_depth: 0.26,
        hood_forward: 0.36,
    };

    pub(super) const EQUINE: Self = Self {
        pupil: Vec2::new(0.64, 0.32),
        globe: Vec3::new(1.19, 0.82, 0.46),
        glow_forward: 0.35,
        glow_depth: 0.19,
        hood_forward: 0.23,
    };
}
const PUPIL_FEATHER: f32 = 0.14;
const IRIS_EDGE: f32 = 0.82;
const IRIS_FEATHER: f32 = 0.08;
const PAINTED_EYE_ROWS: usize = 8;
const PAINTED_EYE_COLUMNS: usize = 24;

/// Place rings at the pigment boundaries on the forward hemisphere. A
/// uniform latitude grid blurs a narrow pupil even when the globe itself is
/// smooth. The enclosed back needs only one intermediate support ring.
fn painted_eye_sample(row: usize, column: usize, pupil_radii: Vec2) -> Vec3 {
    let azimuth = column as f32 * TAU / PAINTED_EYE_COLUMNS as f32;
    let ray = Vec2::new(azimuth.cos(), azimuth.sin());
    let pupil = 1.0 / (ray / pupil_radii).length();
    let (radius, front) = match row {
        0 => (0.0, true),
        1 => (pupil * (1.0 - PUPIL_FEATHER), true),
        2 => (pupil * (1.0 + PUPIL_FEATHER), true),
        3 => (
            (pupil * (1.0 + PUPIL_FEATHER) + IRIS_EDGE - IRIS_FEATHER) * 0.5,
            true,
        ),
        4 => (IRIS_EDGE - IRIS_FEATHER, true),
        5 => (IRIS_EDGE + IRIS_FEATHER, true),
        6 => (1.0, true),
        7 => (std::f32::consts::FRAC_1_SQRT_2, false),
        8 => (0.0, false),
        _ => unreachable!("painted eye ring"),
    };
    let z = (1.0f32 - radius * radius).max(0.0).sqrt();
    (ray * radius).extend(if front { z } else { -z })
}

fn emit_painted_eye(
    b: &mut Builder,
    center: Vec3,
    normal: Vec3,
    radii: Vec3,
    iris: Vec3,
    pupil: Vec2,
) {
    emit_eye_lobe(
        b,
        center,
        normal,
        radii,
        PAINTED_EYE_ROWS,
        PAINTED_EYE_COLUMNS,
        |row, column| painted_eye_sample(row, column, pupil),
        |local| animal_eye_pigment(local, iris, pupil),
    );
}

/// Iris, pupil and catchlight belong to one continuous cornea, rather than
/// stacked painted balls. The tangent frame lets the same pigment follow
/// lateral eyes on birds and reptiles without changing their socket.
fn animal_eye_pigment(local: Vec3, iris: Vec3, pupil_radii: Vec2) -> Vec3 {
    use super::surface::pigment_edge;
    let dark = DARK * 1.4;
    if local.z <= 0.0 {
        return dark;
    }
    let xy = local.xy();
    let opening = pigment_edge(IRIS_EDGE - xy.length(), 0.0, IRIS_FEATHER);
    let pupil = pigment_edge(1.0 - (xy / pupil_radii).length(), 0.0, PUPIL_FEATHER);
    let glint = pigment_edge(1.0 - xy.distance(Vec2::new(0.34, 0.34)) / 0.09, 0.0, 0.22);
    dark.lerp(iris, opening)
        .lerp(DARK, pupil * opening)
        .lerp(Vec3::splat(1.40), glint * opening)
}

/// Bold, hooded animal eyes inside broad carved sockets. Their coloured iris
/// fills most of the opening, giving expression without exposed white spheres.
pub(super) fn animal_eyes(
    p: &mut Parts,
    frames: [(Vec3, Vec3); 2],
    size: f32,
    iris: Vec3,
    skin: Vec3,
    accent: Option<Accent>,
) {
    animal_eyes_with_profile(
        p,
        frames,
        size,
        iris,
        skin,
        accent,
        AnimalEyeProfile::STANDARD,
    );
}

pub(super) fn animal_eyes_with_profile(
    p: &mut Parts,
    frames: [(Vec3, Vec3); 2],
    size: f32,
    iris: Vec3,
    skin: Vec3,
    accent: Option<Accent>,
    profile: AnimalEyeProfile,
) {
    if let Some(accent) = accent {
        p.accent = Some(accent);
    }
    for (at, normal) in frames {
        let right = Vec3::Y.cross(normal).normalize_or(Vec3::X);
        let up = normal.cross(right).normalize();
        let radii = profile.globe * size;
        if accent.is_some() {
            // Emissive irises retain a dedicated glow material. The dark
            // socket stays opaque and keeps the visible glow face-local.
            animal_eye_lobe(&mut p.matte, at, normal, radii, DARK * 1.4);
            animal_eye_lobe(
                &mut p.glow,
                at + normal * size * profile.glow_forward,
                normal,
                Vec3::new(size * 0.8, size * 0.73, size * profile.glow_depth),
                Vec3::ONE,
            );
        } else {
            emit_painted_eye(&mut p.satin, at, normal, radii, iris, profile.pupil);
        }
        tube(
            &mut p.matte,
            &[
                at - right * size * 1.1 + up * size * 0.12,
                at + up * size * 0.8 + normal * size * profile.hood_forward,
                at + right * size * 1.1 + up * size * 0.12,
            ],
            &[
                (size * 0.2, size * 0.18),
                (size * 0.26, size * 0.2),
                (size * 0.2, size * 0.18),
            ],
            skin * 0.95,
        );
    }
}

/// Convert authored parent-mesh coordinates into a child joint's mesh frame.
/// The pivot is in unscaled parent-joint coordinates; baked mesh proportions
/// are applied independently of joint offsets. In neutral pose, pivot +
/// child_scale * this_transform * vertex equals parent_scale * vertex.
/// This is a rest-frame conversion, not a surface fit or animation transform.
pub(super) fn reparent_mesh_transform(plan: Plan, parent: J, terminal: J, pivot: Vec3) -> Affine3A {
    let parent_scale = storybook_part(plan, parent);
    let terminal_scale = storybook_part(plan, terminal);
    Affine3A::from_translation(-pivot / terminal_scale)
        * Affine3A::from_scale(parent_scale / terminal_scale)
}

/// Bone endpoint shared by the bird mesh and its support solver.
pub(in crate::creatures) const BIRD_ANKLE: Vec3 = super::anatomy::BirdBody::LOWER;

/// A tapered closed throat. The first rings sit inside the breast and the
/// last ring reaches into the skull; intermediate rings describe one gentle
/// S without bulges where capsule segments would otherwise overlap.
fn emu_throat(b: &mut Builder, pigment: Vec3) {
    // Height, forward offset, transverse radius, front-to-back radius.
    const PROFILE: [(f32, f32, f32, f32); 12] = [
        (-0.095, 0.026, 0.044, 0.056),
        (-0.060, 0.031, 0.087, 0.078),
        (-0.016, 0.035, 0.092, 0.079),
        (0.044, 0.044, 0.077, 0.069),
        (0.105, 0.059, 0.063, 0.058),
        (0.163, 0.066, 0.054, 0.050),
        (0.220, 0.062, 0.049, 0.043),
        (0.280, 0.051, 0.045, 0.040),
        (0.343, 0.049, 0.042, 0.037),
        (0.405, 0.062, 0.040, 0.036),
        (0.470, 0.084, 0.040, 0.037),
        (0.514, 0.101, 0.029, 0.030),
    ];
    let path = PROFILE.map(|(y, z, _, _)| Vec3::new(0.0, y, z));
    let radii = PROFILE.map(|(_, _, x, z)| Vec2::new(x, z));
    b.tube_framed(&path, &radii, 14, &|_, _, _| pigment, Some(Vec3::X));
}

#[cfg(test)]
#[test]
fn emu_throat_is_a_closed_lightweight_taper() {
    let mut builder = Builder::default();
    emu_throat(&mut builder, BONE);
    let triangles = builder.surface_triangles().count();
    assert!(
        (200..400).contains(&triangles),
        "unexpected throat cost: {triangles}"
    );
    for (height, expected_half_width) in [(0.0, 0.088), (0.17, 0.053), (0.36, 0.040)] {
        let bounds = [-1.0, 1.0].map(|side| {
            builder
                .outer_surface(Vec3::new(-side, height, 0.055), Vec3::X * side)
                .expect("continuous throat at sampled height")
                .x
        });
        let width = bounds[1] - bounds[0];
        assert!(
            (width * 0.5 - expected_half_width).abs() < 0.015,
            "{height}: {width}"
        );
    }
    for side in [-1.0, 1.0] {
        assert!(builder
            .outer_surface(Vec3::new(0.0, -side, 0.07), Vec3::Y * side)
            .is_some());
    }
}

pub(super) fn bird(kit: &mut Kit, lift: Entity, look: &Look) {
    use super::anatomy::BirdBody;
    let l = look.clone();
    kit.rig.ankle_floor = BirdBody::ANKLE_HEIGHT + 0.002;
    let body = kit.joint(
        J::Body,
        lift,
        Vec3::Y * BirdBody::BODY_HEIGHT,
        "body",
        |p| {
            p.matte.blob(
                Vec3::ZERO,
                Vec3::new(0.245, 0.26, 0.355),
                11,
                0.0,
                l.skin * 0.7,
            );
            // Each shingle travels down the ovoid, turning inward below its
            // widest latitude. Lower rows shorten toward the belly rather than
            // all flaring out into one horizontal skirt.
            for row in 0..7 {
                let latitude = 0.12 + row as f32 * 0.31;
                let count = 14 + row * 4;
                for k in 0..count {
                    let n = (row * 50 + k) as u32;
                    let longitude = (k as f32 + 0.5 * (row % 2) as f32 + rand(84, n) * 0.3)
                        / count as f32
                        * TAU;
                    let sweep = 0.5 + 0.08 * rand(81, n);
                    let path: [Vec3; 4] = std::array::from_fn(|i| {
                        let t = i as f32 / 3.0;
                        let a = latitude + sweep * t;
                        let normal = Vec3::new(
                            a.sin() * longitude.cos(),
                            a.cos(),
                            a.sin() * longitude.sin(),
                        );
                        let surface = normal * Vec3::new(0.245, 0.26, 0.355);
                        // Fine tips leave the surface only slightly. This retains
                        // shaggy texture around a connected body silhouette.
                        surface
                            + normal * (0.012 + 0.012 * (PI * t).sin())
                            + Vec3::NEG_Y * (0.024 * t * t)
                    });
                    let width = (0.052 + 0.004 * row as f32) * 0.5;
                    let radii = [
                        Vec2::new(width * 0.4, 0.006),
                        Vec2::new(width, 0.009),
                        Vec2::new(width * 0.62, 0.006),
                        Vec2::splat(0.0015),
                    ];
                    let across = Vec3::new(-longitude.sin(), 0.0, longitude.cos());
                    let shade = 0.82 + 0.05 * row as f32 / 6.0 + 0.26 * rand(82, n);
                    let pigment = l.skin * shade;
                    p.matte.tube_framed_gradient(
                        &path,
                        &radii,
                        6,
                        [pigment, pigment * 0.87],
                        across,
                    );
                }
            }
            for k in 0..7 {
                let a = (k as f32 - 3.0) * 0.28;
                feather(
                    p,
                    Vec3::new(a * 0.08, 0.08, -0.3),
                    Vec3::new(a * 0.4, 0.0, -1.0).normalize(),
                    0.24,
                    0.048,
                    l.skin * (0.85 + 0.05 * k as f32),
                );
            }
        },
    );
    let neck = kit.joint(J::Neck, body, Vec3::new(0.0, 0.12, 0.3), "neck", |p| {
        emu_throat(&mut p.matte, l.cloth);
        // A ruff of feathers where the neck meets the body.
        for k in 0..12 {
            let a = k as f32 * TAU / 12.0;
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            feather(
                p,
                out * 0.06 + Vec3::Y * 0.06,
                out,
                0.11,
                0.045,
                l.skin * (0.9 + 0.2 * rand(83, k)),
            );
        }
    });
    kit.joint(J::Head, neck, Vec3::new(0.0, 0.47, 0.08), "head", |p| {
        // Scale the complete authored skull/eye/beak assembly coherently;
        // the neck pivot stays fixed at the occipital attachment.
        p.set_transform(Affine3A::from_scale(Vec3::splat(1.5)));
        use crate::sdf::{Sculpt, Shape::*};
        let mut skull = Sculpt::default();
        skull
            .add(
                Ellipsoid(Vec3::new(0.0, 0.03, 0.02), Vec3::new(0.06, 0.058, 0.075)),
                0.0,
            )
            .add(
                Ellipsoid(Vec3::new(0.0, 0.005, -0.007), Vec3::new(0.047, 0.05, 0.055)),
                0.02,
            );
        let eye_frames = animal_eye_sockets(
            &mut skull,
            Vec3::new(0.0, 0.047, 0.043),
            0.048,
            0.014,
            Vec3::new(0.88, 0.08, 0.48),
        );
        skull.mesh(
            &mut p.matte,
            Vec3::new(-0.085, -0.06, -0.08),
            Vec3::new(0.085, 0.11, 0.115),
            0.0045,
            &|_, _| l.cloth,
        );
        p.chitin.prism(
            Vec3::new(0.0, 0.02, 0.07),
            Vec3::new(0.0, 0.0, 0.17),
            0.028,
            0.006,
            6,
            DARK * 2.5,
            0.0,
        );
        p.chitin.prism(
            Vec3::new(0.0, 0.005, 0.07),
            Vec3::new(0.0, -0.005, 0.15),
            0.018,
            0.004,
            5,
            DARK * 2.0,
            0.0,
        );
        animal_eyes(
            p,
            eye_frames,
            0.014,
            Vec3::new(0.72, 0.4, 0.08),
            l.cloth,
            None,
        );
        // Narrow, swept crest feathers grow out of the sculpted crown.
        // The same closed vane shape as the flight feathers keeps their tips
        // pointed instead of rendering a cluster of rounded hair locks.
        for (row, z) in [-0.025, 0.018].into_iter().enumerate() {
            let count = if row == 0 { 3 } else { 4 };
            for k in 0..count {
                let side = (k as f32 - (count - 1) as f32 * 0.5) * 0.014;
                let root = super::feather_parts::root_on_support(
                    &skull,
                    Vec3::new(side, 0.16, z),
                    Vec3::NEG_Y,
                    0.005,
                );
                let dir = Vec3::new(side * 9.0, 0.58 + 0.12 * row as f32, -1.0);
                super::feather_parts::vane(
                    &mut p.matte,
                    root,
                    dir,
                    0.065 + 0.012 * row as f32 - side.abs() * 0.2,
                    0.010,
                    Vec3::X,
                    l.skin * 0.55,
                    None,
                );
            }
        }
    });
    for (side, leg, shin, foot) in [
        (1.0f32, J::LegL, J::ShinL, J::FootL),
        (-1.0, J::LegR, J::ShinR, J::FootR),
    ] {
        let tag = if side > 0.0 { "l" } else { "r" };
        let thigh = kit.joint(leg, body, BirdBody::hip(side), &format!("leg{tag}"), |p| {
            p.matte.blob(
                Vec3::new(0.0, -0.065, 0.02),
                Vec3::new(0.105, 0.16, 0.12),
                3,
                0.15,
                l.skin * 0.85,
            );
            tube(
                &mut p.matte,
                &[
                    Vec3::new(0.0, -0.09, 0.02),
                    BirdBody::UPPER * 0.65,
                    BirdBody::UPPER,
                ],
                &[(0.066, 0.075), (0.058, 0.062), (0.046, 0.05)],
                l.trim,
            );
        });
        let lower = kit.joint(shin, thigh, BirdBody::UPPER, &format!("shin{tag}"), |p| {
            p.matte
                .blob(Vec3::ZERO, Vec3::new(0.056, 0.06, 0.06), 2, 0.0, l.trim);
            tube(
                &mut p.matte,
                &[
                    Vec3::Y * 0.025,
                    Vec3::ZERO,
                    BIRD_ANKLE * 0.35,
                    BIRD_ANKLE * 0.75,
                    BIRD_ANKLE,
                ],
                &[
                    (0.044, 0.048),
                    (0.05, 0.052),
                    (0.043, 0.045),
                    (0.034, 0.036),
                    (0.03, 0.033),
                ],
                l.trim * 0.95,
            );
            for k in 0..6 {
                let t = 0.15 + k as f32 * 0.13;
                p.matte.torus(
                    BIRD_ANKLE * t,
                    BIRD_ANKLE.normalize(),
                    0.05 - 0.02 * t,
                    0.0028,
                    8,
                    3,
                    l.trim * 0.8,
                );
            }
        });
        let foot_transform = reparent_mesh_transform(Plan::Bird, shin, foot, BIRD_ANKLE);
        kit.joint(foot, lower, BIRD_ANKLE, &format!("foot{tag}"), |p| {
            // A broad palm and three long curved toes share the articulated
            // ankle frame; the native sole stays independent of shin pitch.
            p.set_transform(foot_transform);
            p.matte.blob(
                BIRD_ANKLE + Vec3::new(0.0, -0.015, 0.025),
                Vec3::new(0.07, 0.025, 0.075),
                2,
                0.0,
                l.trim,
            );
            for k in -1..=1 {
                let a = k as f32 * 0.68;
                let toe = BIRD_ANKLE + Vec3::new(a.sin() * 0.15, -0.032, a.cos() * 0.17);
                let root = BIRD_ANKLE + Vec3::new(k as f32 * 0.035, -0.012, 0.025);
                tube(
                    &mut p.matte,
                    &[root, root.lerp(toe, 0.5) + Vec3::Y * 0.009, toe],
                    &[(0.028, 0.023), (0.024, 0.018), (0.017, 0.014)],
                    l.trim * 0.8,
                );
                p.matte.prism(
                    toe,
                    toe + Vec3::new(a.sin(), -0.2, a.cos()) * 0.04,
                    0.014,
                    0.0,
                    4,
                    DARK * 3.0,
                    0.0,
                );
            }
        });
    }
}

#[cfg(test)]
mod painted_animal_eye_tests {
    use super::*;
    #[test]
    fn serpent_skull_has_one_sparse_satin_eye_pair() {
        for species in [CreatureModel::Snake, CreatureModel::Rattlesnake] {
            let mut parts = Parts::default();
            super::super::serpent::serpent_skull(&mut parts, &Look::of(species, 42));
            let mut materials = Assets::<StandardMaterial>::default();
            let materials = crate::props::PropMaterials::new(&mut materials);
            let mut meshes = Assets::<Mesh>::default();
            let model = parts.finish(&mut meshes, &materials);
            let eyes: Vec<_> = model
                .parts
                .iter()
                .filter(|part| part.material == materials.satin())
                .collect();
            assert_eq!(eyes.len(), 1);
            let mesh = meshes.get(&eyes[0].mesh).expect("finished eye pair");
            // Both closed globes, excluding the chitin skull and brow.
            let triangles = mesh.indices().expect("indexed eyes").len() / 3;
            assert_eq!(triangles, 4 * PAINTED_EYE_COLUMNS * (PAINTED_EYE_ROWS - 1));
            assert!(triangles < 3 * 2 * 12 * 7 * 2); // former satin lobes
        }
    }

    #[test]
    fn eye_pigments_share_one_recessed_cornea() {
        let iris = Vec3::new(0.86, 0.57, 0.1);
        let pupil = AnimalEyeProfile::STANDARD.pupil;
        let dark = DARK * 1.4;
        assert_eq!(animal_eye_pigment(Vec3::NEG_Z, iris, pupil), dark);
        assert_eq!(animal_eye_pigment(Vec3::Z, iris, pupil), DARK);
        assert!(
            (animal_eye_pigment(Vec3::new(0.6, 0.0, 0.8), iris, pupil) - iris).length() < 0.001
        );
        // Verify actual mesh samples, not just the analytic pigment.
        let glint = painted_eye_sample(2, 3, pupil);
        assert!(animal_eye_pigment(glint, iris, pupil).max_element() > 1.2);
        for column in 0..PAINTED_EYE_COLUMNS {
            assert!(
                (animal_eye_pigment(painted_eye_sample(1, column, pupil), iris, pupil) - DARK)
                    .length()
                    < 0.01
            );
            // Away from the one painted catchlight, the pupil rim reaches
            // full iris pigment, before interpolating across the feather.
            if column.abs_diff(3) > 2 {
                assert!(
                    (animal_eye_pigment(painted_eye_sample(2, column, pupil), iris, pupil) - iris)
                        .length()
                        < 0.01
                );
            }
        }
        let normal = Vec3::new(0.8, 0.1, 0.6).normalize();
        let mut b = Builder::default();
        let radii = Vec3::new(1.08, 0.86, 0.65) * 0.022;
        emit_painted_eye(&mut b, Vec3::ZERO, normal, radii, iris, pupil);
        let triangles: Vec<_> = b.surface_triangles().collect();
        assert!(triangles.len() < 4 * 2 * 12 * 7);
        assert!(
            triangles
                .iter()
                .flatten()
                .all(|p| p.dot(normal) <= radii.z + 1e-6)
        );
        let mut edges = std::collections::BTreeMap::new();
        for tri in triangles {
            let key = tri.map(|p| p.to_array().map(|x| (x * 1_000_000.0).round() as i32));
            for (a, b) in [(key[0], key[1]), (key[1], key[2]), (key[2], key[0])] {
                let (pair, sign) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
                let count = edges.entry(pair).or_insert((0, 0));
                count.0 += 1;
                count.1 += sign;
            }
        }
        assert!(edges.values().all(|edge| *edge == (2, 0)));
    }
}
