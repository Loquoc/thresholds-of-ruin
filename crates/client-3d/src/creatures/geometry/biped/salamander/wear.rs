//! Adapt shared equipment geometry in the joint frame. The forward pitch of
//! the ribcage and the raised heel are properties of the wearer, not the item.
use super::super::static_drape::StaticDrape;
use super::*;
use crate::creatures::outfit::outerwear::DrapeCut;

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
    if let Some(drape) = StaticDrape::resolve(f) {
        drape.emit(p, drape_grid(drape.cut));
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
        let (angle, requested) = StaticDrape::section(cut, u);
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
    let fullness = StaticDrape::fullness(cut);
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

/// Fit the transferred shoe's bands to the actual skin in the raised-tarsus
/// frame, so a sandal retains its bindings without importing a human shin.
fn shoe_bands(skin: &Builder, last: BootLast, shoes: Shoes, side: f32) -> Vec<Builder> {
    let instep = tarsus_section(side, 1.).0;
    let length = instep.length();
    let frame = Quat::from_rotation_arc(V::Y, instep / length);
    let low = length - boot_parts::shoe_upper_top(last) - 0.014;
    let bands = shoes.band_count();
    let high = (low - 0.05 * (bands - 1) as f32).max(0.04);
    (0..bands)
        .filter_map(|k| {
            let profile = radial_parts::RoundedBandProfile {
                height: low + (high - low) * k as f32 / (bands - 1).max(1) as f32,
                half_height: 0.006,
                clearance: 0.002,
                radial_half: 0.006,
                sides: 16,
                sections: 4,
            };
            profile.resolve(
                |height, angle, gap| {
                    let center = tarsus_section(side, height / length).0;
                    let outward = frame * V::new(angle.sin(), 0., angle.cos());
                    let radius = (skin.outer_surface(center, outward)? - center).dot(outward);
                    Some(center + outward * (radius / (PI / profile.sides as f32).cos() + gap))
                },
                shoes.color,
            )
        })
        .collect()
}

pub(super) fn boot(p: &mut Parts, f: &Figure, side: f32) {
    let e = &f.look.equipment;
    let appearance = e.footwear();
    let last = BootLast {
        build: 1.59,
        heeled: appearance.map_or_else(
            || f.shoes.is_some_and(|s| s.heel) || f.boots.is_some_and(|b| b.heel),
            |kind| kind.heeled(),
        ),
    };
    let material = f.boots.map_or(BootMaterial::Soft, |boot| boot.material);
    let finish = f
        .look
        .livery
        .and_then(|dye| dye.metal)
        .filter(|_| material == BootMaterial::Plate);
    let (color, coverage) = if let Some(kind) = appearance {
        let (color, trim) = kind.colors(e.finishes.feet);
        equipment_footwear::emit_foot(p, kind, last, color, trim);
        (color, kind.coverage())
    } else if let Some(shoes) = f.shoes {
        let upper = if shoes.sandal { f.look.skin } else { shoes.color };
        boot_parts::emit_shoe(p, last, upper, shoes.color);
        (shoes.color, 0.)
    } else {
        boot_parts::emit_with_material(p, last, f.boot, material, finish);
        (f.boot, 1. - f.boot_shape.top / f.boot_shape.bottom)
    };

    // The last stays on the same sole plane for all these cuts. Its opening is
    // reached by the actual raised tarsus, not an independent humanoid shin.
    let instep = tarsus_section(side, 1.).0;
    fit(p, |v| v + instep);
    let opening = 1. - coverage;
    let sections = |start: f32, end: f32| {
        let middle = if start < 0.5 && end > 0.5 {
            0.5
        } else {
            (start + end) * 0.5
        };
        [start, middle, end].map(|t| tarsus_section(side, t))
    };
    if opening > 0. {
        let skin = sections(0., (opening + 0.035).min(1.));
        p.skin.blob(V::ZERO, V::splat(0.069), 8, 0., f.look.skin);
        hide(
            p,
            &f.look,
            skin.map(|(at, _)| at),
            skin.map(|(_, r)| (r.x, r.y)),
            -V::X * side,
        );
    }
    if let Some(shoes) = f.shoes.filter(|_| appearance.is_none()) {
        for band in shoe_bands(&p.skin, last, shoes, side) {
            p.satin.absorb(band);
        }
    }
    if coverage > 0. {
        let shaft = sections(opening, 1.);
        tube(
            boot_parts::material_surface(p, material, finish),
            &shaft.map(|(at, _)| at),
            &shaft.map(|(_, r)| (r.x + 0.012, r.y + 0.012)),
            color,
        );
        let (top, radius) = shaft[0];
        p.matte.torus(
            top,
            (shaft[2].0 - top).normalize(),
            radius.max_element() + 0.012,
            0.006,
            14,
            5,
            color * 1.34,
        );
    }
}

#[test]
fn digitigrade_wardrobe_shoes_keep_their_fitted_bands() {
    for side in [-1., 1.] {
        for wardrobe in [Wardrobe::Goddess, Wardrobe::Juliet, Wardrobe::RoyalPrincess] {
            let look = Look::preview_adjusted(CreatureModel::Salamander, 42, |v| {
                v.woman = true;
            })
            .dressed(wardrobe);
            let f = Figure::resolve(HumanoidBody::resolve(&look), &look);
            let shoes = f.shoes.expect("resolved wardrobe shoes");
            let last = BootLast {
                build: 1.59,
                heeled: shoes.heel,
            };
            let mut p = Parts::default();
            boot(&mut p, &f, side);
            let bands = shoe_bands(&p.skin, last, shoes, side);
            assert_eq!(bands.len(), shoes.band_count(), "{wardrobe:?}/{side}");
            let triangles = || bands.iter().flat_map(Builder::surface_triangles);
            assert!(triangles().flatten().all(|v| v.is_finite()));
            let mut unbound = Parts::default();
            let upper = if shoes.sandal { f.look.skin } else { shoes.color };
            boot_parts::emit_shoe(&mut unbound, last, upper, shoes.color);
            assert_eq!(
                p.satin.surface_triangles().count(),
                unbound.satin.surface_triangles().count() + triangles().count(),
                "fitted bands must be emitted onto the worn shoe: {wardrobe:?}/{side}"
            );
            let low_y = p
                .matte
                .surface_triangles()
                .flatten()
                .map(|v| v.y)
                .fold(f32::INFINITY, f32::min);
            assert!((low_y + 0.287).abs() < 0.002, "{wardrobe:?}: {low_y}");
        }
    }
}

#[test]
fn digitigrade_footwear_retains_the_authored_coverage_and_floor() {
    use equipment_footwear::FootwearAppearance;
    for side in [-1., 1.] {
        let axis = tarsus_section(side, 1.).0.normalize();
        let mut low = None;
        let mut tall = None;
        for kind in FootwearAppearance::ALL {
            let mut look = Look::of(CreatureModel::Salamander, 42);
            look.equipment.select(kind.name()).unwrap();
            let f = Figure::resolve(HumanoidBody::resolve(&look), &look);
            let mut p = Parts::default();
            boot(&mut p, &f, side);
            let skin: Vec<_> = p.skin.surface_triangles().flatten().collect();
            let worn: Vec<_> = p
                .matte
                .surface_triangles()
                .chain(p.satin.surface_triangles())
                .chain(p.metal.surface_triangles())
                .flatten()
                .collect();
            assert!(!skin.is_empty() && !worn.is_empty(), "{kind:?}");
            assert!(skin.iter().chain(&worn).all(|v| v.is_finite()), "{kind:?}");
            let low_y = worn.iter().map(|v| v.y).fold(f32::INFINITY, f32::min);
            assert!((low_y + 0.287).abs() < 0.002, "{kind:?}: {low_y}");
            let top = worn
                .iter()
                .map(|v| v.dot(axis))
                .fold(f32::INFINITY, f32::min);
            let opening = tarsus_section(side, 1. - kind.coverage()).0.dot(axis);
            assert!(top >= opening - 0.045, "{kind:?}: top {top}, opening {opening}");
            if kind == FootwearAppearance::WalkingShoes {
                low = Some(top);
            } else if kind == FootwearAppearance::RidingBoots {
                tall = Some(top);
            }
        }
        assert!(low.unwrap() - tall.unwrap() > 0.12);
    }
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
