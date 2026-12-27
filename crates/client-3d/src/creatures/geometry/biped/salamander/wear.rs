//! Adapt shared equipment geometry in the joint frame. The forward pitch of
//! the ribcage and the raised heel are properties of the wearer, not the item.
use super::*;
use crate::creatures::outfit::outerwear::{DrapeCut, DrapeHem, OuterwearCut};

fn fit(p: &mut Parts, map: impl Fn(V) -> V + Copy) {
    for surface in [
        &mut p.matte,
        &mut p.satin,
        &mut p.metal,
        &mut p.skin,
        &mut p.wood,
        &mut p.chitin,
        &mut p.steel,
        &mut p.gold,
        &mut p.stone,
        &mut p.glass,
        &mut p.glow,
        &mut p.ghost,
        &mut p.sheer,
    ] {
        let source = std::mem::take(surface);
        surface.absorb_fitted(source, map);
    }
}

pub(super) fn crown(p: &mut Parts, f: &Figure) {
    let e = &f.look.equipment;
    if let Some(kind) = e.headwear() {
        equipment_headwear::emit_dyed(p, kind, e.finishes.head);
        // Leave the snout and forward-facing eye exposed below the brim.
        fit(p, |v| V::new(v.x * 1.13, v.y - 0.122, v.z * 1.09 - 0.046));
    } else if let Headwear::Hood { color, .. } = f.outfit.head {
        tube(
            &mut p.matte,
            &[
                V::new(0., -0.023, -0.179),
                V::ZERO,
                V::new(0., 0.016, 0.047),
            ],
            &[(0.146, 0.133), (0.155, 0.14), (0.152, 0.127)],
            color,
        );
    }
}

pub(super) fn coat(p: &mut Parts, f: &Figure, mass: f32) -> bool {
    let e = &f.look.equipment;
    let dressed = f.look.wardrobe != Wardrobe::Native
        || e.shirt.is_some()
        || e.body.is_some()
        || (e.back.is_some() && f.outfit.cloak.is_none());
    if dressed {
        torso_parts(p, f);
        let pitch = Quat::from_rotation_x(0.62);
        fit(p, |v| {
            pitch * V::new(v.x * mass, v.y * 0.82, v.z * 1.17) + V::new(0., -0.022, 0.012)
        });
    }
    if let Some(cloak) = f.outfit.cloak {
        let recipe = e.outerwear().map(|kind| kind.recipe_dyed(e.finishes.back));
        let cloth = recipe.map_or(cloak.exterior, |r| r.cloth);
        let trim = recipe.map_or(GILT, |r| r.trim);
        // The low-slung torso has a shared tail-safe open back pattern.
        // Adapt the selected garment to that support rather than reducing
        // every drape to the same shape with a different dye.
        let cut = recipe
            .and_then(|r| match r.cut {
                OuterwearCut::Drape(cut) => Some(cut),
                _ => None,
            })
            .unwrap_or(DrapeCut {
                length: cloak.length,
                fullness: 1.95,
                folds: 12,
                opening: 1.05,
                hem: if cloak.ragged {
                    DrapeHem::Torn
                } else {
                    DrapeHem::Rounded
                },
                shoulder_layer: false,
            });
        let sheet = if recipe.is_some_and(|r| r.satin) {
            &mut p.satin
        } else {
            &mut p.matte
        };
        let grid = drape_grid(cut);
        for i in 0..20 {
            for k in 0..12 {
                sheet.quad_out(
                    [
                        grid[i][k],
                        grid[i + 1][k],
                        grid[i + 1][k + 1],
                        grid[i][k + 1],
                    ],
                    V::ZERO,
                    if k == 11 || i == 0 || i == 19 {
                        trim
                    } else {
                        cloth
                    },
                );
            }
        }
    }
    dressed
}

/// Shared back pattern in the Salamander's ribcage frame. The full-length
/// envelope stops around the tail root; a short garment cuts the same
/// supported surface earlier. Full cloth may expand outward, but a narrow
/// cut cannot pull the fitted shoulder/haunch envelope into the body.
fn drape_grid(cut: DrapeCut) -> [[V; 13]; 21] {
    std::array::from_fn(|column| {
        let u = column as f32 / 10. - 1.;
        let angle = PI + u * (PI - cut.opening * 0.5);
        // Cuts shorten the existing supported surface; they never extend
        // into the animated tail. Keep all columns attached to the same yoke.
        let length = cut.length.min(1.0);
        let nick = cut.hem.hem_drop(angle).max(0.) * u.abs() * 0.45;
        let requested = (length - nick).max(0.);
        let at = |t: f32| drape_point(cut, u, angle, t);
        // Trim at the first encounter with the swept tail profile, not at
        // a per-item length or an arbitrary artist height. Sample only at
        // model construction, at a finer pitch than the emitted sheet.
        let end = (1..=64)
            .find(|&i| !above_tail(at(requested * i as f32 / 64.)))
            .map_or(requested, |i| requested * (i - 1) as f32 / 64.);
        std::array::from_fn(|row| at(row as f32 / 12. * end))
    })
}

fn drape_point(cut: DrapeCut, u: f32, angle: f32, t: f32) -> V {
    let top = V::new(0.169 * u, 0.418 - 0.065 * u * u, 0.148 + 0.053 * u * u);
    let fullness = (cut.fullness / 1.95).max(1.);
    let end = V::new(
        0.248 * u * fullness,
        0.142 - 0.331 * u.abs(),
        -0.331 + 0.11 * (1. - u.abs()).powi(3),
    );
    top.lerp(end, t)
        + V::new(0.073 * u, 0.07, -0.084) * (t * PI).sin()
        + V::Z * (0.012 * t * (angle * cut.folds as f32).sin())
}

/// Upper envelope of the proximal tail in the scaled torso frame. The
/// root radii, attachments and pose limits are shared with the emitted
/// anatomy and animation, so redressing has no contact budget per frame.
fn above_tail(point: V) -> bool {
    use crate::creatures::anatomy::{salamander_motion as limits, HIP_SCALE};
    let p = point * HIP_SCALE;
    let root = super::TAIL_MOUNT - super::CHEST_MOUNT;
    let (width, height) = super::TAIL_ROOT_RADII;
    let yaw = limits::TAIL_YAW_LIMIT + limits::CHEST_YAW;
    let pitch = limits::CHEST_PITCH_LIMIT;
    // Flexing the upper body moves the cutoff forward, and rotating the
    // elliptical root brings its widest side into the opening.
    let gap = 0.018;
    if p.z > root.z + super::TAIL_FRONT + height * pitch.sin() + width * yaw.sin() + gap {
        return true;
    }
    let depth = (root.z - p.z).max(0.);
    let sweep = depth * yaw.tan() + root.z.abs() * limits::CHEST_YAW.sin();
    let lateral = (p.x.abs() - sweep).max(0.) / (width + gap);
    if lateral >= 1. {
        return true;
    }
    let ceiling = root.y
        + height * (1. - lateral * lateral).max(0.).sqrt()
        + super::TAIL_RIDGE * 1.2
        + (depth + root.z.abs()) * pitch.sin()
        + gap;
    p.y >= ceiling
}

pub(super) fn boot(p: &mut Parts, f: &Figure, side: f32) {
    let e = &f.look.equipment;
    let last = BootLast {
        build: 1.59,
        heeled: e.footwear().is_some_and(|kind| kind.heeled()),
    };
    if let Some(kind) = e.footwear() {
        let (color, trim) = kind.colors(e.finishes.feet);
        equipment_footwear::emit_foot(p, kind, last, color, trim);
    } else {
        boot_parts::emit(p, last, f.boot);
    }
    // A long metatarsus occupies the gap from the hock to the shoe opening.
    let instep = V::new(side * 0.026, -0.287 - BootLast::FLOOR, 0.117);
    fit(p, |v| v + instep);
    tube(
        &mut p.satin,
        &[V::Y * 0.014, instep * 0.52, instep],
        &[(0.075, 0.076), (0.068, 0.073), (0.079, 0.081)],
        f.boot,
    );
    p.matte.torus(
        V::ZERO,
        instep.normalize(),
        0.074,
        0.01,
        14,
        5,
        f.boot * 1.34,
    );
}

#[cfg(test)]
fn emitted_drape(look: &Look) -> (Vec<[V; 3]>, bool) {
    let f = Figure::resolve(HumanoidBody::resolve(look), look);
    let mut parts = Parts::default();
    assert!(!coat(&mut parts, &f, if look.v.woman { 0.89 } else { 1. }));
    let shiny = parts.satin.surface_triangles().next().is_some();
    let cloth = parts
        .matte
        .surface_triangles()
        .chain(parts.satin.surface_triangles())
        .collect();
    (cloth, shiny)
}

#[test]
fn salamander_drapes_retain_their_authored_cut_and_surface() {
    let base = Look::of(CreatureModel::Salamander, 42);
    let mesh = |name| {
        let mut l = base.clone();
        l.equipment.select(name).unwrap();
        let (triangles, satin) = emitted_drape(&l);
        assert_eq!(triangles.len(), 20 * 12 * 2);
        assert!(triangles.iter().flatten().all(|v| v.is_finite()));
        let low = triangles
            .iter()
            .flatten()
            .map(|v| v.y)
            .fold(f32::INFINITY, f32::min);
        let wide = triangles
            .iter()
            .flatten()
            .map(|v| v.x.abs())
            .fold(0., f32::max);
        (triangles, low, wide, satin)
    };
    let (short, short_low, _, short_satin) = mesh("coarse-mantelet");
    let (hood, hood_low, hood_width, hood_satin) = mesh("hooded-cloak");
    let (opera, opera_low, opera_width, opera_satin) = mesh("opera-cloak");
    assert!(
        short_low > hood_low + 0.22,
        "a mantelet ends on the upper back"
    );
    assert!(
        opera_low < short_low - 0.22 && opera_width > hood_width + 0.05,
        "short low={short_low}, hood width={hood_width}, opera low={opera_low}, width={opera_width}"
    );
    assert!(!short_satin && !hood_satin && opera_satin);
    assert_ne!(short, hood);
    assert_ne!(hood, opera);
    assert_ne!(mesh("tattered-cape").0, mesh("faded-pall").0);
}

#[test]
fn salamander_drapes_clear_the_posed_tail() {
    use crate::creatures::skirt_contact_tests::{crossing, spawn_fixture, triangles};
    use std::time::Duration;
    let mut failures = Vec::new();
    for name in [
        "coarse-mantelet",
        "hooded-cloak",
        "opera-cloak",
        "tattered-cape",
        "ornamental-cope",
    ] {
        for woman in [false, true] {
            let mut look = Look::preview_adjusted(CreatureModel::Salamander, 42, |v| {
                v.woman = woman;
                v.build = if woman { 0 } else { 2 };
            });
            look.equipment.select(name).unwrap();
            let (cloth, _) = emitted_drape(&look);
            let (mut world, root) = spawn_fixture(&look, 42);
            let mut advance = crate::review_script::animation_schedule();
            for tick in 1..=45 {
                world
                    .resource_mut::<Time>()
                    .advance_by(Duration::from_millis(20));
                if tick < 24 {
                    world.get_mut::<Transform>(root).unwrap().translation += V::Z * 0.8 / 50.;
                }
                if tick == 26 {
                    world.get_mut::<Anim>(root).unwrap().action = Some((Move::Strike, 0.));
                }
                advance.run(&mut world);
                if ![1, 14, 24, 38, 43].contains(&tick) {
                    continue;
                }
                let rig = world.get::<Rig>(root).unwrap();
                let frame = world
                    .get::<GlobalTransform>(rig.joint(J::Torso).unwrap())
                    .unwrap()
                    .affine()
                    * Affine3A::from_scale(storybook_part(rig.plan, J::Torso));
                let clearance: Vec<_> = [J::Tail, J::TailTip]
                    .into_iter()
                    .flat_map(|j| triangles(&world, rig.joint(j).unwrap(), frame.inverse()))
                    .collect();
                assert!(!clearance.is_empty());
                let contact_count = cloth
                    .iter()
                    .filter(|&tri| clearance.iter().any(|&tail| crossing(*tri, tail).is_some()))
                    .count();
                if contact_count > 0 {
                    failures.push(format!(
                        "{name} woman={woman} tick={tick}: {contact_count} cloth facets cross tail"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
