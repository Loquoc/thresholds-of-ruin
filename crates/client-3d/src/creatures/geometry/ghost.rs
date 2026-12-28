//! Shrouded ghosts: an old pilgrim's loose winding cloth and a veiled woman's
//! cross-wrap share one legless rig. Solidity is a material choice.
use super::*;
use crate::creatures::ghost_motion::{Cloth, Flow};
use bevy::{
    camera::primitives::Aabb,
    mesh::{
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
        VertexAttributeValues,
    },
};

const MIST: Vec3 = Vec3::new(0.51, 0.73, 0.72);

// Shared bias lines and widths for the same robe in both optical modes.
const BIAS_FOLDS: [(f32, bool); 6] = [
    (0.39, true),
    (0.29, true),
    (0.19, true),
    (0.11, true),
    (0.33, false),
    (0.16, false),
];

fn fold_at(row: usize, t: f32, build: f32) -> (f32, f32) {
    let curve = (PI * t).sin();
    let height = BIAS_FOLDS[row].0 - (0.12 + 0.027 * row as f32) * t - 0.032 * curve;
    (height, (0.026 + 0.008 * curve) * build)
}

fn bias_direction(body: HumanoidBody) -> f32 {
    if body.woman {
        -1.0
    } else {
        1.0
    }
}

// Trace the same folded border on opaque and translucent linen.
fn bound_fold(body: HumanoidBody, row: usize) -> bool {
    body.woman && row == 1
}

/// Shade the folds on one continuous cloth exterior. Fitted strips over
/// this surface can interfere with translucent blending and pass through the
/// base cloth when the two are reduced together for distant rendering.
pub(super) fn linen(
    base: Vec3,
    body: HumanoidBody,
    binding: Vec3,
    at: Vec3,
    spectral: bool,
) -> Vec3 {
    let along = (0.20 - bias_direction(body) * at.x / body.build) / 0.36;
    let t = along.clamp(0.0, 1.0);
    let side = ease((0.09 - (along - t).abs()) / 0.09) * ease(at.z.abs() / 0.056);
    let mut border = 0.0;
    let mut lift = 0.0_f32;
    let mut shade = 0.0_f32;
    for (row, &(_, front)) in BIAS_FOLDS.iter().enumerate() {
        if front != (at.z > 0.0) {
            continue;
        }
        let (height, width) = fold_at(row, t, body.build);
        let edge = (at.y - height) / width;
        if bound_fold(body, row) {
            border = ease((1.15 - edge.abs()) / 0.4);
        }
        lift = lift.max((1.0 - (edge - 0.51).abs() / 0.84).max(0.0));
        shade = shade.max((1.0 - (edge + 0.65).abs() / 0.63).max(0.0));
    }
    let (ground, lit, shadow) = if spectral {
        (base.lerp(Vec3::new(0.93, 0.89, 0.78), 0.56), 0.22, 0.20)
    } else {
        (base, 0.16, 0.15)
    };
    ground.lerp(binding, side * border) * (1.0 + side * (lit * lift - shadow * shade))
}

/// Cloth sleeve bands terminate in uneven tapered pennants. Hands and the
/// forearm remain the same free hand and limb anatomy as other humanoids.
pub(super) fn sleeve(p: &mut Parts, body: HumanoidBody, side: f32, look: &Look) {
    let length = if body.woman {
        0.20
    } else {
        0.44 + side * 0.045
    };
    let root_y = if body.woman { -0.12 } else { -0.03 };
    let b = body.build;
    let at = |a: f32, t: f32| {
        let (s, c) = a.sin_cos();
        let nap = 0.5 + 0.5 * (a * 7.0 + side).sin();
        let flare = 0.085 + t * (0.025 + 0.026 * c.abs());
        let cut = length * (0.63 + 0.27 * nap - 0.18 * c);
        Vec3::new(
            s * flare * b + side * t * 0.023,
            root_y - cut * t,
            c * flare * b - t * 0.07,
        )
    };
    const ROWS: usize = 11;
    const SIDES: usize = 40;
    const STEP: f32 = 0.001;
    // The cut is jagged, not the lighting. Sample each section of the cloth
    // once and share its normal and pigment through the ring closure.
    let rings: [[(Vec3, Vec3, Vec3); SIDES]; ROWS + 1] = std::array::from_fn(|row| {
        let t = row as f32 / ROWS as f32;
        std::array::from_fn(|col| {
            let a = col as f32 * TAU / SIDES as f32;
            let around = at(a + STEP, t) - at(a - STEP, t);
            let down = at(a, (t + STEP).min(1.0)) - at(a, (t - STEP).max(0.0));
            let radial = Vec3::new(a.sin(), 0.0, a.cos());
            let normal = down.cross(around).normalize_or(radial);
            let thread = (7.0 * a + side + 0.9 * t).cos();
            (at(a, t), normal, look.cloth * (0.93 + 0.048 * thread))
        })
    });
    for pair in rings.windows(2) {
        for col in 0..SIDES {
            let next = (col + 1) % SIDES;
            let q = [pair[0][col], pair[1][col], pair[1][next], pair[0][next]];
            for indices in [[0, 1, 2], [0, 2, 3]] {
                let [a, b, c] = indices.map(|i| q[i]);
                p.matte
                    .tri_smooth([a.0, b.0, c.0], [a.1, b.1, c.1], [a.2, b.2, c.2]);
            }
        }
    }
}

/// A torn veil wraps around the back of the crown, keeping the face open.
pub(super) fn veil(kit: &mut Kit, head: Entity, look: &Look) {
    let model = kit.part_prepared(
        "ghost-veil",
        |p| emit_veil(&mut p.matte, look.cloth),
        |mesh| Flow::Veil.bind(mesh),
    );
    hang(kit, head, model, Flow::Veil);
}

fn emit_veil(builder: &mut Builder, pigment: Vec3) {
    let at = |u: f32, t: f32| {
        let a = (-0.70 + 1.40 * u) * PI;
        let (s, c) = a.sin_cos();
        let hem = 0.54 + 0.14 * (u * 21.0).sin().powi(2) + 0.06 * u;
        let r = 0.063 + 0.141 * ease(t * 5.3) + 0.020 * t;
        let drape = Vec3::new(
            s * r,
            0.362 + 0.032 * c - t * hem,
            -c * r - 0.070 - 0.16 * t,
        );
        // Tuck the leading edge inside the crown instead of making a
        // raised loop whose underside is visible above the hair. Blend
        // into the existing sheet before its free fall begins.
        let old_edge = Vec3::new(0.063 * s, 0.362 + 0.032 * c, -0.070 - 0.063 * c);
        let seated_edge = Vec3::new(0.052 * s, 0.314 + 0.010 * c, -0.026 - 0.047 * c);
        drape + (seated_edge - old_edge) * ease(1.0 - t / 0.18)
    };
    const COLS: usize = 24;
    const ROWS: usize = 16;
    let stations: [[(Vec3, Vec3, Vec3); COLS + 1]; ROWS + 1] = std::array::from_fn(|row| {
        let t = row as f32 / ROWS as f32;
        std::array::from_fn(|col| {
            let u = col as f32 / COLS as f32;
            // Sample the curve instead of the panel normals so the jagged
            // edge can stay torn without its lighting breaking into strips.
            let along = at((u + 0.001).min(1.0), t) - at((u - 0.001).max(0.0), t);
            let down = at(u, (t + 0.001).min(1.0)) - at(u, (t - 0.001).max(0.0));
            let n = along.cross(down).normalize_or(Vec3::NEG_Z);
            let tint = pigment * (0.84 + 0.05 * (u * 2.0 * TAU + 2.0 * t).sin() + 0.04 * t);
            (at(u, t), n, tint)
        })
    });
    for row in 0..ROWS {
        for col in 0..COLS {
            let q = [
                stations[row][col],
                stations[row][col + 1],
                stations[row + 1][col + 1],
                stations[row + 1][col],
            ];
            cloth_panel(builder, q);
        }
    }
}

type ClothStation = (Vec3, Vec3, Vec3);

fn cloth_panel(builder: &mut Builder, q: [ClothStation; 4]) {
    // Draw both exposed sides of the same thin sheet. A tapered panel can
    // collapse at its tip; do not emit its zero-area half.
    for indices in [[0, 1, 2], [0, 2, 3]] {
        let [a, b, c] = indices.map(|i| q[i]);
        if (b.0 - a.0).cross(c.0 - a.0) == Vec3::ZERO {
            continue;
        }
        builder.tri_smooth([a.0, b.0, c.0], [a.1, b.1, c.1], [a.2, b.2, c.2]);
        builder.tri_smooth(
            [c.0, b.0, a.0],
            [-c.1, -b.1, -a.1],
            [c.2 * 0.90, b.2 * 0.90, a.2 * 0.90],
        );
    }
}

/// A single curving vapor column goes all the way from the waist to its
/// taper. No filled pelvis, separate leg shapes or feet are beneath it.
pub(super) fn train(kit: &mut Kit, hips: Entity, body: HumanoidBody, look: &Look) {
    let flowing = kit.part_prepared(
        "ghost-train",
        |p| {
            let sweep = if body.woman { -1.0 } else { 1.0 };
            let center = |t: f32| {
                Vec3::new(
                    sweep * 0.32 * (t * 7.1).sin() * t,
                    0.096 - t * 1.12 + 0.25 * t.powi(5),
                    -0.43 * t.powi(2) - 0.25 * t.powi(4),
                )
            };
            let surface = |a: f32, t: f32| {
                let (s, c) = a.sin_cos();
                let fold = 1.0 + 0.11 * (a * 7.0 + t * 11.0).sin();
                let width = (0.15 * body.build * body.hips_width + 0.135 * t)
                    * (1.0 - t).powf(if body.woman { 0.76 } else { 0.94 });
                center(t) + Vec3::new(s * width * fold, 0.027 * c * t, c * width * fold * 0.73)
            };
            emit_train_column(&mut p.matte, look.cloth, center, surface);
            // Stagger the short torn tabs across the front of the waist.
            // Keep the longest strips at the rear so the solid silhouette
            // reads as a trailing shroud, not two hems hanging like legs.
            const HEMS: [f32; 7] = [0.37, 0.45, 0.69, 0.88, 0.93, 0.71, 0.53];
            let bias = bias_direction(body);
            let fringe = |mesh: &mut Builder| {
                for (k, end) in HEMS.into_iter().enumerate() {
                    let a = bias * k as f32 * TAU / HEMS.len() as f32;
                    let start = if k % 2 == 0 { 0.02 } else { 0.19 };
                    let at = |u: f32, across: f32| {
                        let t = start + u * (end - start);
                        let angle = a + bias * t * (1.25 + 0.28 * (k as f32).sin());
                        let away = Vec3::new(angle.sin(), 0.11, angle.cos());
                        let w = 0.115 * (1.0 - u).powf(0.76);
                        surface(angle + across * w * 5.0, t)
                            + away
                                * (0.016 + (PI * u * 0.83).sin() * (0.12 + 0.06 * (a * 2.0).sin()))
                    };
                    emit_train_strip(mesh, look.cloth, look.trim, at);
                }
            };
            if look.style == Style::Ghost {
                // The wispy fringe overlaps the coherent central train.
                // Its lower optical density preserves visible folds without
                // stacking equally opaque spectral layers.
                p.matte.with_opacity(0.58, fringe);
            } else {
                fringe(&mut p.matte);
            }
        },
        |mesh| {
            Flow::Train.bind(mesh);
            if look.style != Style::Ghost {
                return;
            }
            let Some(VertexAttributeValues::Float32x3(points)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                return;
            };
            let fade: Vec<_> = points
                .iter()
                .map(|p| 0.16 + 0.84 * ease((p[1] + 0.75) / 0.70))
                .collect();
            if let Some(VertexAttributeValues::Float32x4(colors)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
            {
                for (c, a) in colors.iter_mut().zip(fade) {
                    // Retain individually authored layer density and apply
                    // the continuous vertical fade to all spectral fabric.
                    c[3] *= a;
                }
            }
        },
    );
    hang(kit, hips, flowing, Flow::Train);
}

fn emit_train_strip(builder: &mut Builder, linen: Vec3, trim: Vec3, at: impl Fn(f32, f32) -> Vec3) {
    const ROWS: usize = 20;
    const STEP: f32 = 0.001;
    let rows: [[ClothStation; 2]; ROWS + 1] = std::array::from_fn(|row| {
        let t = row as f32 / ROWS as f32;
        let pigment = linen.lerp(trim, ease(t)) * (1.02 + 0.034 * (t * ROWS as f32).sin());
        [-1.0, 1.0].map(|edge| {
            // One position and normal where the two edges join. Sample just
            // above that point, where the ribbon still has a width.
            let (near, across) = if row == ROWS {
                (1.0 - STEP, 0.0)
            } else {
                (t, edge)
            };
            let lateral = at(near, 1.0) - at(near, -1.0);
            let forward = at((near + STEP).min(1.0), across) - at((near - STEP).max(0.0), across);
            (
                at(t, across),
                lateral.cross(forward).normalize_or(Vec3::Z),
                pigment,
            )
        })
    });
    for pair in rows.windows(2) {
        cloth_panel(builder, [pair[0][0], pair[0][1], pair[1][1], pair[1][0]]);
    }
}

fn emit_train_column(
    builder: &mut Builder,
    linen: Vec3,
    center: impl Fn(f32) -> Vec3,
    surface: impl Fn(f32, f32) -> Vec3,
) {
    const ROWS: usize = 30;
    const SIDES: usize = 44;
    const STEP: f32 = 0.001;

    // One lighting and pigment sample per station. The last panel wraps back
    // to column zero; it doesn't evaluate a second, slightly different seam.
    let rings: Vec<[(Vec3, Vec3, Vec3); SIDES]> = (0..=ROWS)
        .map(|row| {
            let t = row as f32 / ROWS as f32;
            let tint = linen.lerp(MIST, ease(t * 1.65));
            std::array::from_fn(|i| {
                let a = i as f32 * TAU / SIDES as f32;
                // At the pinched tip the two tangents can become collinear.
                // Carry the approaching surface normal to the edge instead.
                let near = t.min(1.0 - STEP);
                let around = surface(a + STEP, near) - surface(a - STEP, near);
                let down = surface(a, (near + STEP).min(1.0)) - surface(a, (near - STEP).max(0.0));
                let radial = Vec3::new(a.sin(), 0.0, a.cos());
                let normal = down.cross(around).normalize_or(radial);
                let pigment = tint * (0.91 + 0.08 * (a * 7.0 + t * 11.0).cos());
                (surface(a, t), normal, pigment)
            })
        })
        .collect();
    for (row, pair) in rings.windows(2).enumerate() {
        let inside = center((row as f32 + 0.5) / ROWS as f32);
        for i in 0..SIDES {
            let next = (i + 1) % SIDES;
            let quad = [pair[0][i], pair[0][next], pair[1][next], pair[1][i]];
            for indices in [[0, 1, 2], [0, 2, 3]] {
                let [a, mut b, mut c] = indices.map(|i| quad[i]);
                let face = (b.0 - a.0).cross(c.0 - a.0);
                if face == Vec3::ZERO {
                    continue;
                }
                let face = if face.dot((a.0 + b.0 + c.0) / 3.0 - inside) < 0.0 {
                    std::mem::swap(&mut b, &mut c);
                    -face
                } else {
                    face
                };
                // The local outward direction can flip at the folded tip;
                // preserve the visible side of that fold when it does.
                let normal = |n: Vec3| if n.dot(face) < 0.0 { -n } else { n };
                builder.tri_smooth(
                    [a.0, b.0, c.0],
                    [normal(a.1), normal(b.1), normal(c.1)],
                    [a.2, b.2, c.2],
                );
            }
        }
    }
}

/// Like the tailored veil, use one skin for every layer and its sheet.
/// Bevy's prepared-rig loader already remaps skin links and bind poses.
fn hang(kit: &mut Kit, parent: Entity, model: Model, flow: Flow) {
    let [mid, hem] = flow.pivots();
    let mut next = parent;
    let links = [Vec3::ZERO, mid, hem - mid].map(|offset| {
        let e = kit
            .commands
            .spawn((Transform::from_translation(offset), Visibility::Inherited))
            .id();
        kit.commands.entity(next).add_child(e);
        next = e;
        e
    });
    let layers: Vec<_> = model
        .parts
        .into_iter()
        .map(|part| {
            let mut layer = kit.commands.spawn((
                Mesh3d(part.mesh),
                MeshMaterial3d(part.material),
                Transform::IDENTITY,
            ));
            if let Some(bounds) = part.bounds {
                let center = Vec3::from(bounds.center);
                let half = Vec3::from(bounds.half_extents) + Vec3::splat(0.40);
                layer.insert(Aabb::from_min_max(center - half, center + half));
            }
            let e = layer.id();
            kit.commands.entity(links[0]).add_child(e);
            e
        })
        .collect();
    kit.commands.queue(move |world: &mut World| {
        let inverse_bindposes = world
            .get_resource_or_init::<Assets<SkinnedMeshInverseBindposes>>()
            .add(SkinnedMeshInverseBindposes::from(vec![
                Mat4::IDENTITY,
                Mat4::from_translation(-mid),
                Mat4::from_translation(-hem),
            ]));
        for e in layers {
            world.entity_mut(e).insert(SkinnedMesh {
                inverse_bindposes: inverse_bindposes.clone(),
                joints: links.to_vec(),
            });
        }
    });
    kit.rig.ghost_cloth.push(Cloth { links, flow });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::creatures::rogue_tests::{animate_look, spawn_one};
    use crate::PropMaterials;

    fn look(model: CreatureModel, woman: bool) -> Look {
        Look::with_choice(model, 42, Some(Variant { woman, ..default() }))
    }

    #[test]
    fn ghost_vapor_column_has_shared_normals_and_pigment_at_panel_edges() {
        // A curved specimen representative of the train, without its separate
        // peeled strips or the collapsed tip. Test the emitted indices.
        let center = |t: f32| Vec3::new(0.1 * t * t, -t, -0.4 * t * t);
        let surface = |a: f32, t: f32| {
            center(t) + Vec3::new(a.sin() * 0.2, 0.0, a.cos() * 0.17) * (1.0 - 0.75 * t)
        };
        let mut parts = Parts::default();
        emit_train_column(&mut parts.matte, Vec3::splat(0.8), center, surface);
        let mut assets = Assets::<Mesh>::default();
        let materials = PropMaterials::new(&mut Assets::<StandardMaterial>::default());
        let model = parts.finish(&mut assets, &materials);
        let mesh = assets.get(&model.parts[0].mesh).unwrap();
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("column vertices");
        };
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("column shading");
        };
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("column pigment");
        };
        let mut stations = std::collections::HashMap::new();
        for i in mesh.indices().unwrap().iter() {
            let p = Vec3::from_array(positions[i]);
            let n = Vec3::from_array(normals[i]);
            let outward = (p - center(-p.y)).with_y(0.0);
            assert!(n.dot(outward) > 0.0, "inward normal at {p:?}");
            let &(first_normal, first_color): &(Vec3, [f32; 4]) = stations
                .entry(p.to_array().map(f32::to_bits))
                .or_insert((n, colors[i]));
            assert!(first_normal.dot(n) > 0.9999, "normal breaks at {p:?}");
            assert_eq!(first_color, colors[i], "pigment breaks at {p:?}");
        }
        assert_eq!(
            stations.len(),
            31 * 44,
            "the column welds its circular seam"
        );
        assert_eq!(
            stations.len(),
            positions.len(),
            "stations reuse the finished vertices"
        );
    }

    #[test]
    fn ghost_train_ribbon_has_a_single_continuous_shade_on_each_face() {
        let mut parts = Parts::default();
        let ribbon = |t: f32, edge: f32| {
            Vec3::new(
                edge * 0.11 * (1.0 - t),
                -t,
                -t * t + 0.025 * edge * (1.0 - t),
            )
        };
        emit_train_strip(&mut parts.matte, Vec3::splat(0.85), MIST, ribbon);
        let mut assets = Assets::<Mesh>::default();
        let materials = PropMaterials::new(&mut Assets::<StandardMaterial>::default());
        let model = parts.finish(&mut assets, &materials);
        let mesh = assets.get(&model.parts[0].mesh).unwrap();
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("train ribbon vertices");
        };
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("train ribbon shading");
        };
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("train ribbon pigments");
        };
        let mut stations = std::collections::HashMap::new();
        for i in mesh.indices().unwrap().iter() {
            let p = Vec3::from_array(positions[i]);
            let n = Vec3::from_array(normals[i]);
            let face = n.z.is_sign_positive();
            let prior = stations
                .entry((p.to_array().map(f32::to_bits), face))
                .or_insert((n, colors[i]));
            assert!(
                prior.0.dot(n) > 0.9999,
                "train ribbon normal breaks at {p:?}"
            );
            assert_eq!(prior.1, colors[i], "train ribbon pigment breaks at {p:?}");
        }
        assert_eq!(stations.len(), 82, "41 stations, each shaded on two faces");
        assert_eq!(stations.len(), positions.len());
        let tip = ribbon(1.0, 0.0).to_array().map(f32::to_bits);
        let (front, _) = stations[&(tip, true)];
        let (back, _) = stations[&(tip, false)];
        assert!(
            front.dot(back) < -0.9999,
            "one shared tip with opposite normals"
        );
    }

    #[test]
    fn ghost_sleeves_share_shading_without_losing_the_torn_edge() {
        for woman in [false, true] {
            let look = look(CreatureModel::SolidGhost, woman);
            let body = HumanoidBody::resolve(&look);
            for side in [-1.0, 1.0] {
                let mut parts = Parts::default();
                sleeve(&mut parts, body, side, &look);
                let mut assets = Assets::<Mesh>::default();
                let materials = PropMaterials::new(&mut Assets::<StandardMaterial>::default());
                let model = parts.finish(&mut assets, &materials);
                let mesh = assets.get(&model.parts[0].mesh).unwrap();
                let Some(VertexAttributeValues::Float32x3(positions)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("sleeve vertices");
                };
                let Some(VertexAttributeValues::Float32x3(normals)) =
                    mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
                else {
                    panic!("sleeve shading");
                };
                let Some(VertexAttributeValues::Float32x4(colors)) =
                    mesh.attribute(Mesh::ATTRIBUTE_COLOR)
                else {
                    panic!("sleeve pigment");
                };

                let mut stations = std::collections::HashMap::new();
                for i in mesh.indices().unwrap().iter() {
                    let p = positions[i];
                    let n = Vec3::from_array(normals[i]);
                    let &(prior_normal, prior_color): &(Vec3, [f32; 4]) = stations
                        .entry(p.map(f32::to_bits))
                        .or_insert((n, colors[i]));
                    assert!(prior_normal.dot(n) > 0.9999, "sleeve panel seam at {p:?}");
                    assert_eq!(prior_color, colors[i], "sleeve pigment seam at {p:?}");
                }
                assert_eq!(
                    stations.len(),
                    12 * 40,
                    "the ring closes at the same station"
                );
                assert_eq!(
                    stations.len(),
                    positions.len(),
                    "the mesh welds those stations"
                );
                let mut edges = std::collections::HashMap::new();
                let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
                let (triangles, remainder) = indices.as_chunks::<3>();
                assert!(
                    remainder.is_empty(),
                    "sleeve index buffer is not triangular"
                );
                for &[a, b, c] in triangles {
                    for (a, b) in [(a, b), (b, c), (c, a)] {
                        *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
                    }
                }
                let root = if woman { -0.12 } else { -0.03 };
                let mut hem = std::collections::HashSet::new();
                for ((a, b), count) in edges {
                    if count == 1 && positions[a][1] < root - 0.01 {
                        hem.extend([a, b]);
                    }
                }
                assert_eq!(hem.len(), 40, "there is one continuous free hem");
                let (low, high) = hem
                    .iter()
                    .fold((root, f32::NEG_INFINITY), |(low, high), &i| {
                        let y = positions[i][1];
                        (low.min(y), high.max(y))
                    });
                assert!(high - low > 0.055, "the hem keeps the uneven cut");
            }
        }
    }

    #[test]
    fn ghost_veil_leading_edge_is_seated_within_the_crown() {
        let mut parts = Parts::default();
        emit_veil(&mut parts.matte, Vec3::splat(0.8));
        let mut assets = Assets::<Mesh>::default();
        let materials = PropMaterials::new(&mut Assets::<StandardMaterial>::default());
        let model = parts.finish(&mut assets, &materials);
        let mesh = assets.get(&model.parts[0].mesh).unwrap();
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("veil vertices");
        };

        // A conservative volume inside the veiled body's scaled scalp cap.
        // Each section across its leading edge must have cloth seated there,
        // rather than projecting a ring of visible lining above the hair.
        let center = Vec3::new(0.0, 0.25, -0.026);
        let radius = Vec3::new(0.100, 0.094, 0.104);
        for x in [-0.041_f32, 0.0, 0.041] {
            assert!(
                positions.iter().any(|&p| {
                    let p = Vec3::from_array(p);
                    (p.x - x).abs() < 0.007
                        && p.y > 0.305
                        && ((p - center) / radius).length_squared() < 1.0
                }),
                "the veil floats above the crown near x = {x}"
            );
        }
    }

    #[test]
    fn ghost_veil_has_continuous_cloth_shading_across_its_panels() {
        let mut parts = Parts::default();
        emit_veil(&mut parts.matte, Vec3::splat(0.8));
        let mut assets = Assets::<Mesh>::default();
        let materials = PropMaterials::new(&mut Assets::<StandardMaterial>::default());
        let model = parts.finish(&mut assets, &materials);
        let mesh = assets.get(&model.parts[0].mesh).unwrap();
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("veil vertices");
        };
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("veil shading");
        };
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("veil pigments");
        };

        let mut samples = std::collections::HashMap::new();
        let mut shared = 0;
        // After welding, adjacent triangles usually reference the same final
        // vertex. Walk the triangle indices to include those shared stations.
        for index in mesh.indices().unwrap().iter() {
            let p = positions[index];
            let n = Vec3::from_array(normals[index]);
            let c = colors[index];
            let c = Vec3::new(c[0], c[1], c[2]);
            let &(first_normal, first_color): &(Vec3, Vec3) =
                samples.entry(p.map(f32::to_bits)).or_insert((n, c));
            let facing = first_normal.dot(n);
            assert!(facing.abs() > 0.9999, "normal breaks at {p:?}: {facing}");
            if facing > 0.0 {
                assert!(
                    first_color.abs_diff_eq(c, 0.0001),
                    "pigment breaks at {p:?}"
                );
                shared += 1;
            }
        }
        assert!(shared > 500, "the test must sample shared panel edges");
    }

    #[test]
    fn ghost_variants_use_matching_legless_geometry_and_distinct_optics() {
        for woman in [false, true] {
            let inspect = |model| {
                let (world, rig, library, meshes) = spawn_one(&look(model, woman));
                for j in [J::LegL, J::LegR, J::ShinL, J::ShinR, J::FootL, J::FootR] {
                    assert!(rig.joint(j).is_none(), "a ghost never creates {j:?}");
                }
                for j in [J::Head, J::HandL, J::HandR] {
                    assert!(rig.joint(j).is_some(), "keep upper-body animation sockets");
                }
                let train = rig
                    .ghost_cloth
                    .iter()
                    .find(|p| p.flow == Flow::Train)
                    .unwrap();
                let mesh_part = world
                    .get::<Children>(train.links[0])
                    .unwrap()
                    .iter()
                    .find(|&e| world.get::<Mesh3d>(e).is_some())
                    .unwrap();
                let material = &world
                    .get::<MeshMaterial3d<StandardMaterial>>(mesh_part)
                    .unwrap()
                    .0;
                assert_eq!(
                    *material == library.materials.ghost(),
                    model == CreatureModel::Ghost
                );
                let mesh = meshes
                    .get(&world.get::<Mesh3d>(mesh_part).unwrap().0)
                    .unwrap();
                let Some(VertexAttributeValues::Float32x3(points)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("train vertices")
                };
                let Some(VertexAttributeValues::Float32x4(colors)) =
                    mesh.attribute(Mesh::ATTRIBUTE_COLOR)
                else {
                    panic!("train colors")
                };
                assert!(points.iter().any(|p| p[1] > 0.07), "train joins at waist");
                assert!(
                    points.iter().any(|p| p[1] < -0.5 && p[2] < -0.56),
                    "train trails"
                );
                assert!(
                    points.iter().all(|p| p[1] >= -0.50 || p[2] <= -0.06),
                    "long fabric trails behind the ghost, not below the front of its waist"
                );
                if model == CreatureModel::Ghost {
                    assert!(points
                        .iter()
                        .zip(colors)
                        .any(|(p, c)| p[2] < -0.57 && c[3] < 0.25));
                    // Authored fringe and core both retain the vertical
                    // fade, but the overlapping fringe has a lower optical
                    // density instead of doubling the core's opacity.
                    let mut samples = [0; 2];
                    for (p, c) in points.iter().zip(colors) {
                        let fade = 0.16 + 0.84 * ease((p[1] + 0.75) / 0.70);
                        let density = c[3] / fade;
                        if (density - 1.0).abs() < 0.001 {
                            samples[0] += 1;
                        } else {
                            assert!((0.45..=0.70).contains(&density));
                            samples[1] += 1;
                        }
                    }
                    assert!(
                        samples.iter().all(|&n| n > 100),
                        "spectral train must have coherent core and lower-density fringe: {samples:?}"
                    );
                } else {
                    assert!(colors.iter().all(|c| c[3] >= 1.0), "solid cloth");
                }
                points.clone()
            };
            // Conversion can remap vertex order when it combines material
            // batches, so compare occupied positions, not renderer indices.
            let points = |model| {
                let mut result = inspect(model);
                result.sort_unstable_by_key(|p| p.map(f32::to_bits));
                result
            };
            assert_eq!(
                points(CreatureModel::Ghost),
                points(CreatureModel::SolidGhost)
            );
        }
    }

    #[test]
    fn ghost_glides_without_feet_and_keeps_its_action_joints() {
        let (mut app, root) = animate_look(look(CreatureModel::Ghost, true), 18, |i| {
            Vec3::Z * 0.021 * i as f32
        });
        let pose = |app: &App, joint| {
            let rig = app.world().get::<Rig>(root).unwrap();
            *app.world()
                .get::<Transform>(rig.joint(joint).unwrap())
                .unwrap()
        };
        let rig = app.world().get::<Rig>(root).unwrap();
        let hover = pose(&app, J::Lift).translation.y / rig.scale;
        assert!((0.06..0.14).contains(&hover), "unscaled lift: {hover}");
        assert!(app
            .world()
            .get::<Anim>(root)
            .unwrap()
            .contacts
            .rig
            .is_none());
        let hand = pose(&app, J::ArmR).rotation;
        app.world_mut()
            .get_mut::<Anim>(root)
            .unwrap()
            .act(Move::Strike);
        for _ in 0..13 {
            app.update();
        }
        assert!(hand.angle_between(pose(&app, J::ArmR).rotation) > 0.25);
    }

    #[test]
    fn ghost_cloth_keeps_anchors_and_releases_the_hem_after_a_gliding_turn() {
        let (mut app, root) = animate_look(look(CreatureModel::Ghost, true), 18, |_| Vec3::ZERO);
        let rig = app.world().get::<Rig>(root).unwrap();
        assert_eq!(
            rig.ghost_cloth.len(),
            2,
            "train and veil each have an attachment"
        );
        let links: Vec<_> = rig.ghost_cloth.iter().map(|piece| piece.links).collect();
        let actual = |app: &App, entity| *app.world().get::<Transform>(entity).unwrap();
        let apply = |app: &App, links: [Entity; 3], p: Vec3, w: [f32; 4]| {
            let world = app.world();
            let attached = world
                .get::<Children>(links[0])
                .unwrap()
                .iter()
                .find_map(|e| world.get::<SkinnedMesh>(e))
                .expect("real mesh skin");
            assert_eq!(attached.joints, links);
            let inverse = world
                .resource::<Assets<SkinnedMeshInverseBindposes>>()
                .get(&attached.inverse_bindposes)
                .unwrap();
            let mid = actual(app, links[1]).to_matrix();
            let tip = mid * actual(app, links[2]).to_matrix();
            [Mat4::IDENTITY, mid, tip]
                .into_iter()
                .zip(w)
                .zip(inverse.iter())
                .map(|((at, weight), bind)| (at * *bind).transform_point3(p) * weight)
                .sum::<Vec3>()
        };
        let initial = links
            .iter()
            .map(|x| actual(&app, x[2]).rotation)
            .collect::<Vec<_>>();
        for frame in 1..=45 {
            let p = if frame <= 22 {
                Vec3::Z * frame as f32 * 0.024
            } else {
                Vec3::Z * 22.0 * 0.024 + Vec3::X * (frame - 22) as f32 * 0.022
            };
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation = p;
            app.update();
        }
        let peak = links
            .iter()
            .map(|x| actual(&app, x[2]).rotation)
            .collect::<Vec<_>>();
        for (initial, peak) in initial.into_iter().zip(&peak) {
            assert!(
                initial.angle_between(*peak) > 0.12,
                "free hem must follow travel"
            );
        }
        for (i, [fixed, middle, tip]) in links.iter().copied().enumerate() {
            let world = app.world();
            let mesh = world
                .get::<Children>(fixed)
                .unwrap()
                .iter()
                .find_map(|e| world.get::<Mesh3d>(e))
                .unwrap();
            let mesh = world.resource::<Assets<Mesh>>().get(&mesh.0).unwrap();
            let Some(VertexAttributeValues::Float32x3(points)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("cloth positions")
            };
            let Some(VertexAttributeValues::Float32x4(weights)) =
                mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
            else {
                panic!("cloth weights")
            };
            assert!(weights
                .iter()
                .all(|w| (w.iter().sum::<f32>() - 1.0).abs() < 1e-6));
            let anchor = weights
                .iter()
                .position(|w| *w == [1.0, 0.0, 0.0, 0.0])
                .unwrap();
            let hem = weights.iter().position(|w| w[2] > 0.98).unwrap();
            let pose = |k| {
                apply(
                    &app,
                    [fixed, middle, tip],
                    Vec3::from_array(points[k]),
                    weights[k],
                )
            };
            assert!(pose(anchor).abs_diff_eq(Vec3::from_array(points[anchor]), 1e-6));
            assert!(
                pose(hem).distance(Vec3::from_array(points[hem]))
                    > if i == 0 { 0.12 } else { 0.055 }
            );
        }
        let mut previous = peak.clone();
        for _ in 0..83 {
            app.update();
            for (piece, old) in links.iter().zip(&mut previous) {
                let current = actual(&app, piece[2]).rotation;
                assert!(
                    old.angle_between(current) < 0.055,
                    "the hem must not snap at the stop"
                );
                *old = current;
            }
        }
        assert!(
            previous
                .into_iter()
                .all(|rotation| rotation.angle_between(Quat::IDENTITY) < 0.11),
            "the hem settles to its idle drift rather than retaining travel lean"
        );
    }

    #[test]
    fn ghost_hems_follow_vertical_glide_but_not_an_abrupt_placement() {
        for model in [CreatureModel::Ghost, CreatureModel::SolidGhost] {
            let tips = |displacement| {
                let (app, root) = animate_look(look(model, true), 35, displacement);
                let world = app.world();
                let rig = world.get::<Rig>(root).unwrap();
                let direction = |flow| {
                    let tip = rig
                        .ghost_cloth
                        .iter()
                        .find(|p| p.flow == flow)
                        .unwrap()
                        .links[2];
                    world.get::<Transform>(tip).unwrap().rotation * Vec3::NEG_Y
                };
                [direction(Flow::Train).z, direction(Flow::Veil).z]
            };
            let idle = tips((|_| Vec3::ZERO) as fn(usize) -> Vec3);
            let rising = tips((|i| Vec3::Y * i as f32 * 0.024) as fn(usize) -> Vec3);
            let sinking = tips((|i| Vec3::NEG_Y * i as f32 * 0.024) as fn(usize) -> Vec3);
            let jumped =
                tips((|i| if i == 34 { Vec3::Y * 2.0 } else { Vec3::ZERO }) as fn(usize) -> Vec3);
            assert!(
                rising[0] > idle[0] + 0.045,
                "rising train hangs closer to the body"
            );
            assert!(
                sinking[0] < idle[0] - 0.085,
                "descending train sweeps behind"
            );
            assert!(
                rising[1] > idle[1] + 0.015 && sinking[1] < idle[1] - 0.032,
                "the veil follows altitude more gently"
            );
            assert_eq!(jumped, idle, "an abrupt placement should not pull the hems");
        }
    }

    #[test]
    fn ghost_linen_avoids_overlapping_wraps() {
        for (model, woman) in [CreatureModel::Ghost, CreatureModel::SolidGhost]
            .into_iter()
            .flat_map(|model| [false, true].map(|woman| (model, woman)))
        {
            let (world, rig, library, meshes) = spawn_one(&look(model, woman));
            let torso = rig.joint(J::Torso).unwrap();
            let layers: Vec<_> = world
                .get::<Children>(torso)
                .unwrap()
                .iter()
                .filter_map(|e| {
                    Some((
                        world.get::<Mesh3d>(e)?,
                        world.get::<MeshMaterial3d<StandardMaterial>>(e)?,
                    ))
                })
                .collect();
            assert_eq!(
                layers.len(),
                1,
                "the ghost torso must have authored exterior"
            );
            assert_eq!(
                layers[0].1 .0 == library.materials.ghost(),
                model == CreatureModel::Ghost
            );
            let mesh = meshes.get(&layers[0].0 .0).unwrap();
            let Some(VertexAttributeValues::Float32x3(points)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("torso positions")
            };
            let vertices: Vec<_> = mesh.indices().unwrap().iter().collect();
            let triangles: Vec<_> = vertices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|tri| tri.map(|i| Vec3::from_array(points[i])))
                .collect();

            // Look through the real emitted wrap in torso space. Opaque linen
            // also has raised neckline trim and a crossover seam near the
            // center, so probe its lateral cloth field below the neckline.
            // Keep the wider probe for the translucent form, where a second
            // surface would blend twice.
            let (xs, ys, minimum): (&[f32], &[f32], usize) = if model == CreatureModel::Ghost {
                (
                    &[-0.103, -0.071, -0.039, 0.008, 0.047, 0.078, 0.110],
                    &[0.081, 0.124, 0.162, 0.214, 0.251, 0.289, 0.322, 0.366],
                    42,
                )
            } else {
                (
                    &[-0.110, -0.078, 0.078, 0.110],
                    &[0.081, 0.124, 0.162, 0.214, 0.251],
                    16,
                )
            };
            let mut checked = 0;
            let mut doubled = 0;
            for &x in xs {
                for &y in ys {
                    let mut depths: Vec<f32> = triangles
                        .iter()
                        .filter_map(|&[a, b, c]| {
                            let u = (b - a).truncate();
                            let v = (c - a).truncate();
                            let relative = Vec2::new(x, y) - a.truncate();
                            let det = u.perp_dot(v);
                            if det.abs() < 1e-8 {
                                return None;
                            }
                            let a_weight = relative.perp_dot(v) / det;
                            let b_weight = u.perp_dot(relative) / det;
                            if a_weight < 0.0 || b_weight < 0.0 || a_weight + b_weight > 1.0 {
                                return None;
                            }
                            let z = a.z + (b.z - a.z) * a_weight + (c.z - a.z) * b_weight;
                            (z > 0.025).then_some(z)
                        })
                        .collect();
                    depths.sort_unstable_by(f32::total_cmp);
                    depths.dedup_by(|a, b| (*a - *b).abs() < 0.003);
                    checked += usize::from(!depths.is_empty());
                    doubled += usize::from(depths.len() > 1);
                }
            }
            assert!(
                checked >= minimum,
                "{model:?} {woman}: fixture missed the torso: {checked} rays"
            );
            if model == CreatureModel::Ghost {
                assert_eq!(doubled, 0, "{woman}: {doubled} rays would blend twice");
            } else {
                // The torso and its retained trim need not be a height field:
                // individual rays can pass through a fold or curved edge twice.
                // This checks for layers covering an appreciable part of the
                // waist, not the absence of every distinct front intersection.
                assert!(
                    doubled * 4 < checked,
                    "{woman}: overlapping cloth on {doubled} of {checked} waist rays"
                );
            }
        }
    }
}
