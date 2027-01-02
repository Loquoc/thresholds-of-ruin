//! Jointed insects and the lower body shared by spiders and driders.
use super::*;
pub(super) mod drider;
pub(in super::super) fn arthropod(kit: &mut Kit, lift: Entity, l: &Look) {
    let h = if dungeon::airborne(l.model) {
        1.23
    } else {
        0.41
    };
    let body = kit.joint(J::Body, lift, V::Y * h, "thorax", |p| shell(p, l));
    legs(kit, body, l);
    let spider = l.model == Spider;
    let head = kit.joint(J::Head, body, V::Z * 0.33, "mandibles", |p| {
        let fly = l.model == Fly;
        let beetle = l.model == Beetle;
        if beetle {
            oval(
                &mut p.chitin,
                V::new(0., 0.087, 0.016),
                V::new(0.241, 0.16, 0.232),
                l.skin,
            );
            sweep(
                &mut p.satin,
                [-1_f32, -0.72, 0., 0.72, 1.]
                    .map(|u| V::new(0.21 * u, 0.044, 0.245 - 0.12 * u * u)),
                [0.005, 0.014, 0.015, 0.014, 0.005],
                l.trim,
            );
        }
        oval(&mut p.chitin, V::ZERO, V::new(0.216, 0.18, 0.197), l.cloth);
        for s in [-1.0_f32, 1.] {
            let v = |x, y, z| V::new(s * x, y, z);
            if beetle {
                // On the domed crown, forward-facing eyes buried below the
                // lip disappear at ordinary elevated gameplay camera angles.
                shell_gaze(
                    p,
                    V::new(0., 0.04, 0.016),
                    v(0.62, 0.21, 0.76).normalize(),
                    0.053,
                    GILT,
                );
            } else {
                gaze(
                    p,
                    v(0.129, 0.05, 0.123),
                    if fly { 0.15 } else { 0.06 },
                    V::new(0.89, 0.12, 0.05),
                );
            }
            if spider {
                for (x, y, z) in [
                    (0.045, 0.093, 0.162),
                    (0.074, 0.012, 0.188),
                    (0.172, 0.116, 0.062),
                ] {
                    gaze(p, v(x, y, z), 0.034, V::new(1., 0.18, 0.04));
                }
            } else if !beetle {
                let start = v(0.08, 0.14, 0.06);
                let arch = v(0.17, 0.43, 0.17);
                let tip = v(0.31, 0.32, 0.28);
                let point = |t: f32| start.lerp(arch, t).lerp(arch.lerp(tip, t), t);
                sweep(
                    &mut p.chitin,
                    [start, point(0.25), point(0.5), point(0.75), tip],
                    [0.025, 0.019, 0.014, 0.009, 0.003],
                    l.skin,
                );
                if fly {
                    for i in 1..10 {
                        let t = i as f32 / 10.;
                        let root = point(t);
                        let end = root + v(-0.031, 0.093 - 0.05 * t, -0.023);
                        claw(&mut p.matte, root, root.lerp(end, 0.6), end, 0.008, l.trim);
                    }
                }
            }
            if fly {
                // The corneal highlights sit on a domed array of facets.
                let eye = v(0.129, 0.05, 0.123);
                oval(
                    &mut p.satin,
                    eye + V::Z * 0.04,
                    V::splat(0.114),
                    V::new(0.65, 0.041, 0.012),
                );
                for i in 0..34 {
                    let a = i as f32 * 2.4;
                    let r = (i as f32 / 34.).sqrt();
                    let n = v(a.cos() * r, a.sin() * r, (1. - r * r).sqrt());
                    let center = eye + V::new(0., 0., 0.04) + n * 0.104;
                    oval(
                        &mut p.satin,
                        center,
                        V::splat(0.019),
                        V::new(0.74, 0.055, 0.033) * (0.76 + 0.46 * rand(81, i)),
                    );
                }
            }
        }
    });
    for (side, j) in [(1_f32, J::MandibleL), (-1., J::MandibleR)] {
        let origin = V::new(side * 0.112, -0.052, 0.129);
        kit.joint(j, head, origin, &format!("pincer{side}"), |p| {
            let v = |x, y, z| V::new(side * x, y, z);
            let (length, girth) = match l.model {
                Beetle if l.v.woman => (0.239, 0.078),
                Beetle => (0.29, 0.09),
                Spider => (0.134, 0.068),
                Fly => (0.177, 0.046),
                _ => (0.119, 0.039),
            };
            let mid = v(girth * 1.34, -0.034, length * 0.59);
            let end = match l.model {
                Beetle => v(-0.04, -0.221, length),
                Spider => v(-0.036, -0.23, length),
                _ => v(-0.054, -0.133, length),
            };
            claw(&mut p.chitin, V::ZERO, mid, end, girth, l.skin * 1.14);
            if l.model == Beetle {
                claw(
                    &mut p.chitin,
                    mid * 0.73,
                    mid * 0.68 - v(0.057, 0., 0.),
                    v(-0.044, -0.046, length * 0.57),
                    girth * 0.42,
                    l.cloth,
                );
                oval(&mut p.chitin, V::ZERO, V::splat(girth * 1.09), l.cloth);
            }
        });
    }
    if dungeon::airborne(l.model) {
        wings(kit, body, l, V::new(0.125, 0.13, 0.015));
        kit.joint(J::Tail, body, V::new(0., 0., -0.211), "abdomen", |p| {
            p.set_transform(Affine3A::from_translation(V::Z * 0.211));
            lantern(p, l);
        });
    }
}
fn shell(p: &mut Parts, l: &Look) {
    let m = l.model;
    oval(&mut p.chitin, V::ZERO, V::new(0.287, 0.22, 0.34), l.cloth);
    if m == Spider {
        let r = abdomen_radius(m, l.v.woman);
        let center = V::new(0., 0.174, -0.463);
        spider_abdomen(&mut p.chitin, center, r, l.skin * 1.24);
    } else if m == Beetle {
        let r = abdomen_radius(m, l.v.woman);
        oval(
            &mut p.chitin,
            V::new(0., 0.07, -0.24),
            V::new(r, r * 0.91, 0.53),
            l.skin,
        );
        for s in [-1., 1.] {
            oval(
                &mut p.chitin,
                V::new(s * r * 0.35, 0.091, -0.24),
                V::new(r * 0.69, r * 0.99, 0.536),
                l.skin * 1.16,
            );
        }
        sweep(
            &mut p.chitin,
            [
                V::new(0., 0.323, 0.109),
                V::new(0., 0.086 + r, -0.23),
                V::new(0., 0.075 + 0.815 * r, -0.53),
                V::new(0., 0.163, -0.74),
            ],
            [0.02, 0.016, 0.013, 0.006],
            l.trim,
        );
        oval(
            &mut p.chitin,
            V::new(0., 0.176, 0.169),
            V::new(0.33, 0.225, 0.222),
            l.skin,
        );
    }
    if l.model == Fly {
        for i in 0..24 {
            let a = i as f32 * TAU / 24.;
            let d = V::new(a.cos(), a.sin(), 0.);
            let root = d * V::new(0.24, 0.18, 0.) + V::Z * 0.14;
            claw(
                &mut p.matte,
                root,
                root + d * 0.073,
                root + d * (0.078 + 0.076 * rand(31, i)) - V::Z * 0.092,
                0.032,
                l.trim * (0.62 + 0.33 * rand(46, i)),
            );
        }
    }
}
/// Three branching dorsal bars, with a narrow central spine. The caller
/// supplies lateral distance, longitudinal position and its own dorsal
/// mask so the pattern follows the actual shell rather than floating over
/// it. Drider and spider preserve distinct geometry and native palettes.
fn branching_bars(u: f32, t: f32) -> f32 {
    let bar = t - 0.21 * (u * 3.35).sin();
    let stripe = (bar - 0.33)
        .abs()
        .min((bar - 0.543).abs())
        .min((bar - 0.753).abs());
    let spine = (u - 0.071) * 0.66;
    (0.53 - spine.min(stripe - 0.053 + u * 0.021) * 36.).clamp(0., 1.)
}

/// Preserve the ellipsoid, joint and support samples exactly. Only the
/// pigmentation varies across its dorsal surface.
fn spider_abdomen(builder: &mut Builder, center: V, radius: f32, base: V) {
    let radii = V::new(radius, radius * 0.96, radius * 1.12);
    let marking = base * V::new(0.83, 0.48, 0.50);
    builder.blob_painted(center, radii, 7, 0., &|dir, _| {
        let dorsal = ease(((dir.y - 0.08) / 0.48).clamp(0., 1.));
        let t = (1. - dir.z) * 0.5;
        base.lerp(marking, dorsal * branching_bars(dir.x.abs(), t))
    });
}

#[test]
fn spider_abdomen_pigment_preserves_original_triangles_at_each_resolution() {
    for radius in [abdomen_radius(Spider, false), abdomen_radius(Spider, true)] {
        for res in [(5, 8), (9, 16), (12, 20), (18, 32)] {
            let center = V::new(0., 0.174, -0.463);
            let base = V::new(0.35, 0.20, 0.24);
            let mut original = Builder::default();
            original.res = res;
            oval(
                &mut original,
                center,
                V::new(radius, radius * 0.96, radius * 1.12),
                base,
            );
            let mut revised = Builder::default();
            revised.res = res;
            spider_abdomen(&mut revised, center, radius, base);
            assert!(original.surface_triangles().eq(revised.surface_triangles()));
            assert!(!original.same_pigments(&revised));
        }
    }
}

fn abdomen_radius(model: CreatureModel, female: bool) -> f32 {
    let base = match model {
        Drider => 0.394,
        Spider => 0.352,
        Beetle => 0.382,
        Fly => 0.224,
        _ => 0.183,
    };
    if female {
        base * 1.13
    } else {
        base
    }
}

#[test]
fn dungeon_abdomen_variants_clear_the_floor() {
    for model in [Drider, Spider, Beetle, Fly, Firefly] {
        let large = abdomen_radius(model, true);
        assert!(large > abdomen_radius(model, false));
        assert!(large < 0.41 + 0.07);
    }
}

#[test]
fn beetle_eyes_are_visible_from_elevated_gameplay_views() {
    use super::super::test_support::{front_ray_depth, joint_meshes};
    use bevy::mesh::VertexAttributeValues;

    let mut failures = Vec::new();
    let linear = Color::srgb(GILT.x, GILT.y, GILT.z).to_linear();
    let iris_color = V::new(linear.red, linear.green, linear.blue).normalize();
    for woman in [false, true] {
        let look = Look::preview_adjusted(Beetle, 42, |v| v.woman = woman);
        let (world, rig, _, meshes) = crate::creatures::rogue_tests::spawn_one(&look);
        let head = rig.joint(J::Head).unwrap();
        let mut faces = Vec::new();
        for part in joint_meshes(&world, &rig, &meshes, head) {
            let Some(VertexAttributeValues::Float32x3(points)) =
                part.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("positions")
            };
            let Some(VertexAttributeValues::Float32x4(colors)) =
                part.mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!("colors")
            };
            let indices: Vec<_> = part.mesh.indices().unwrap().iter().collect();
            for triangle in indices.as_chunks::<3>().0 {
                let is_iris = triangle.iter().all(|&i| {
                    let [r, g, b, _] = colors[i];
                    V::new(r, g, b).normalize_or_zero().distance(iris_color) < 0.015
                });
                faces.push((
                    triangle.map(|i| part.transform.transform_point3(points[i].into())),
                    is_iris,
                ));
            }
        }
        for side in [-1.0_f32, 1.0] {
            for oblique in [0.0, 0.55] {
                let view = V::new(side * oblique, 0.65, 1.0).normalize();
                let right = V::Y.cross(view).normalize();
                let up = view.cross(right);
                let project = |p: V| V::new(p.dot(right), p.dot(up), p.dot(view));
                let projected: Vec<_> = faces.iter().map(|(t, _)| t.map(project)).collect();
                let mut total = 0.0;
                let mut visible = 0.0;
                for (i, (triangle, iris)) in faces.iter().enumerate() {
                    if !iris || side * triangle.iter().map(|p| p.x).sum::<f32>() <= 0.0 {
                        continue;
                    }
                    let [a, b, c] = projected[i];
                    let area = ((b - a).cross(c - a)).z.abs() * 0.5;
                    let at = (a + b + c) / 3.0;
                    total += area;
                    let front = projected
                        .iter()
                        .filter_map(|&tri| front_ray_depth(tri, at.truncate()))
                        .fold(f32::NEG_INFINITY, f32::max);
                    if at.z + 0.0005 >= front {
                        visible += area;
                    }
                }
                let fraction = visible / total.max(1e-9);
                // The iris is a closed sphere, so at most half its two-sided
                // projected area is on the visible hemisphere. Require at
                // least half of that hemisphere to remain readable.
                if visible < 0.001 || fraction < 0.25 {
                    failures.push(format!("woman={woman} side={side} oblique={oblique}: projected iris area {total:.6}, visible area {visible:.6}, fraction {fraction:.3}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn lantern(p: &mut Parts, l: &Look) {
    let m = l.model;
    for i in 0..6 {
        let t = i as f32 / 5.;
        let r = abdomen_radius(m, l.v.woman) * (1. - 0.356 * t * t);
        let at = V::new(0., -0.09 * t, -0.227 - 0.48 * t);
        oval(
            &mut p.chitin,
            at,
            V::new(r, r, 0.175),
            if i % 2 == 0 { l.skin } else { l.skin * 0.83 },
        );
        p.chitin.torus(at, V::Z, r, 0.008, 16, 5, l.trim * 0.82);
    }
    if m == Firefly {
        p.accent = Some(Accent::Amber);
        oval(
            &mut p.glow,
            V::new(0., -0.096, -0.839),
            V::new(0.147, 0.147, 0.215),
            V::new(1., 0.54, 0.045),
        );
    }
}
fn legs(kit: &mut Kit, parent: Entity, l: &Look) {
    for (
        i,
        hip,
        knee,
        dungeon::Leg {
            root: at,
            bend,
            foot,
            ..
        },
    ) in dungeon::legs(l.model)
    {
        let r = if dungeon::airborne(l.model) {
            if l.model == Fly {
                0.052
            } else {
                0.034
            }
        } else {
            if l.model == Spider {
                0.062
            } else {
                0.081
            }
        };
        let upper = kit.joint(hip, parent, at, &format!("coxa{i}"), |p| {
            if l.model == Drider {
                return drider::upper(p, bend, l.trim);
            }
            sweep(
                &mut p.chitin,
                [V::ZERO, bend * 0.36, bend * 0.82, bend],
                [r, r * 1.21, r * 0.82, r * 0.67],
                l.skin,
            );
            oval(&mut p.chitin, bend, V::splat(r * 1.06), l.cloth);
            let axis = bend.normalize();
            p.chitin
                .torus(bend * 0.87, axis, r * 0.82, r * 0.13, 12, 4, l.trim);
        });
        kit.joint(knee, upper, bend, &format!("tarsus{i}"), |p| {
            if l.model == Drider {
                return drider::lower(p, foot);
            }
            sweep(
                &mut p.chitin,
                [V::ZERO, foot * 0.46, foot * 0.86, foot],
                [r * 0.91, r * 0.72, r * 0.38, 0.011],
                l.cloth,
            );
            p.chitin.torus(
                foot * 0.45,
                foot.normalize(),
                r * 0.71,
                r * 0.12,
                10,
                4,
                l.trim,
            );
            claw(
                &mut p.chitin,
                foot * 0.88,
                foot + V::Z * 0.015 + V::Y * 0.025,
                foot + V::Z * 0.075,
                r * 0.46,
                l.trim,
            );
        });
    }
}

#[test]
fn spider_dorsal_abdomen_has_branched_pigment_and_plain_ventral_shell() {
    use super::super::test_support::joint_meshes;
    use bevy::mesh::VertexAttributeValues;
    let mut failures = Vec::new();
    for woman in [false, true] {
        for build in 0..3 {
            let look = Look::preview_adjusted(Spider, 42, |v| {
                v.woman = woman;
                v.build = build;
            });
            let (world, rig, _, meshes) = crate::creatures::rogue_tests::spawn_one(&look);
            let r = abdomen_radius(Spider, woman);
            let center = V::new(0., 0.174, -0.463);
            let extent = V::new(r, r * 0.96, r * 1.12);
            let color = look.skin * 1.24;
            let linear = Color::srgb(color.x, color.y, color.z).to_linear();
            let base = V::new(linear.red, linear.green, linear.blue).normalize();
            let (mut painted, mut plain, mut ventral, mut ventral_painted) = (0, 0, 0, 0);
            for part in joint_meshes(&world, &rig, &meshes, rig.joint(J::Body).unwrap()) {
                let Some(VertexAttributeValues::Float32x3(points)) =
                    part.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("abdomen positions");
                };
                let Some(VertexAttributeValues::Float32x4(colors)) =
                    part.mesh.attribute(Mesh::ATTRIBUTE_COLOR)
                else {
                    panic!("abdomen colors");
                };
                for (&point, &[red, green, blue, _]) in points.iter().zip(colors) {
                    // Undo the emitted storybook proportion to test the
                    // actual shell's normalized recipe coordinates.
                    let position = part.transform.transform_point3(point.into())
                        / storybook_part(rig.plan, J::Body);
                    let local = (position - center) / extent;
                    if (local.length() - 1.0).abs() > 0.001 || local.z > 0.2 {
                        continue;
                    }
                    let delta = V::new(red, green, blue).normalize_or_zero().distance(base);
                    if local.y > 0.35 {
                        if delta > 0.025 {
                            painted += 1;
                        } else {
                            plain += 1;
                        }
                    } else if local.y < -0.35 {
                        ventral += 1;
                        ventral_painted += usize::from(delta > 0.025);
                    }
                }
            }
            eprintln!("{woman}/{build}: dorsal painted {painted}, plain {plain}, ventral {ventral}, ventral painted {ventral_painted}");
            // Current deduplicated geometry contributes 30 dorsal
            // and 45 ventral samples per body. Require both pigment
            // and original ground colour on at least a fifth of the
            // dorsal surface witnesses, plus unmarked ventral control.
            let dorsal = painted + plain;
            if dorsal < 25
                || painted * 5 < dorsal
                || plain * 5 < dorsal
                || ventral < 20
                || ventral_painted != 0
            {
                failures.push(format!(
                    "{woman}/{build}: dorsal painted {painted}, plain {plain}, ventral {ventral}, ventral painted {ventral_painted}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
