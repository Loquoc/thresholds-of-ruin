//! Facial features carried by the head, with independent expression pivots.
//! Only the rest meshes are cached. A blink seats the lids over the existing
//! eyes, so neither the iris materials nor the portrait need to be rebuilt.
use super::*;
use bevy::math::Affine3A;
use CreatureModel::*;

pub(super) fn animated(l: &Look) -> bool {
    matches!(
        l.model,
        DarkAngel
            | DarkElf
            | Fairy
            | Giant
            | Drider
            | HornedReaper
            | BileDemon
            | Goblin
            | Skeleton
            | Imp
    )
}

pub(super) fn attach(kit: &mut Kit, head: Entity, l: &Look, woman: bool, wear: Headwear) {
    // Opaque eye plates own the visible eye surface. Do not attach
    // animated lids or brows which can protrude through that shell.
    if !animated(l) || wear.covers_eyes() {
        return;
    }
    // Joint children inherit the head pose but not its mesh-only scale.
    let fit = Affine3A::from_scale(storybook_part(kit.rig.plan, J::Head))
        * Affine3A::from_translation(Vec3::Y * 0.08)
        * Affine3A::from_scale(Vec3::splat(if woman { 1.1 } else { 1.14 }))
        * Affine3A::from_translation(-Vec3::Y * 0.08);
    let bare = matches!(wear, Headwear::Bare | Headwear::HoodDown(_));
    for (s, j, name) in [(1., J::BrowL, "brow-l"), (-1., J::BrowR, "brow-r")] {
        let x = match l.model {
            Imp => 0.078,
            Skeleton | Goblin => 0.051,
            _ => 0.042,
        };
        let pivot = fit.transform_point3(Vec3::new(s * x, 0.193, 0.10));
        kit.joint(j, head, pivot, name, |p| {
            p.set_transform(Affine3A::from_translation(-pivot) * fit);
            brow(p, l, s, bare);
        });
    }
    if l.model != Skeleton {
        kit.joint(J::Lids, head, Vec3::ZERO, "eyelids", |p| {
            p.set_transform(fit);
            lids(p, l, bare);
        });
    }
}

fn brow(p: &mut Parts, l: &Look, s: f32, bare: bool) {
    let v = |x, y, z| Vec3::new(s * x, y, z);
    let (points, thickness, tint) = match l.model {
        Skeleton => (
            [
                v(0.009, 0.173, 0.118),
                v(0.048, 0.19, 0.113),
                v(0.092, 0.188, 0.077),
            ],
            0.014,
            l.skin,
        ),
        Imp => {
            let z = if bare { 0.14 } else { 0.097 };
            (
                [
                    v(0.023, 0.18, z + 0.013),
                    v(0.073, 0.192, z + 0.011),
                    v(0.13, 0.173, z),
                ],
                0.012,
                l.skin * 0.62,
            )
        }
        Goblin => (
            [
                v(0.013, 0.163, 0.141),
                v(0.054, 0.179, 0.131),
                v(0.09, 0.18, 0.094),
            ],
            0.009,
            l.skin * 0.36,
        ),
        HornedReaper if !l.v.woman && bare => (
            [
                v(0.011, 0.161, 0.156),
                v(0.045, 0.179, 0.155),
                v(0.085, 0.186, 0.13),
            ],
            0.009,
            l.skin * 0.36,
        ),
        _ => {
            single_brow(
                p,
                l,
                &face_shape(l, !matches!(l.style, Style::Hobgoblin | Style::Troll)).form,
                s,
            );
            return;
        }
    };
    let radii = [0.63, 1., 0.2].map(|k| (thickness * k, thickness * k));
    tube(&mut p.matte, &points, &radii, tint);
}

fn lids(p: &mut Parts, l: &Look, bare: bool) {
    let fitted = (l.v.woman || l.style == Style::Hobgoblin) && !matches!(l.model, Imp | Goblin);
    let head =
        fitted.then(|| face_shape(l, !matches!(l.style, Style::Hobgoblin | Style::Troll)).form);
    for s in [-1., 1.] {
        let v = |x, y, z| Vec3::new(s * x, y, z);
        let seam = if let Some(head) = &head {
            let eye = EyeSurface::fitted(
                head,
                v(0.038, 0.16, 0.088),
                if l.v.woman { 0.0158 } else { 0.0145 },
                s,
                l,
            );
            eye_patch(&mut p.skin, &eye, None, 0.003, l.skin * 0.96);
            std::array::from_fn::<_, 13, _>(|k| {
                let x = eye.at.x + (k as f32 / 6. - 1.) * eye.half_width();
                let (low, high) = eye.opening(x);
                eye.point(Vec2::new(x, low + (high - low) * 0.22), 0.0034)
            })
        } else {
            // The imp and the two exaggerated demonic portraits have a
            // protruding globe and highlights beyond the human eye plane.
            let (center, r) = match l.model {
                Imp => (
                    v(0.078, 0.15, if bare { 0.14 } else { 0.097 }),
                    Vec3::new(0.074, 0.049, 0.043),
                ),
                Goblin => (v(0.049, 0.144, 0.111), Vec3::new(0.044, 0.029, 0.026)),
                HornedReaper if bare => (v(0.049, 0.152, 0.126), Vec3::new(0.038, 0.019, 0.023)),
                _ => (v(0.038, 0.16, 0.088), Vec3::new(0.021, 0.012, 0.017)),
            };
            // A coarse globe clips the catchlight at grazing angles.
            p.skin.res = (12, 20);
            p.skin.blob(center, r, 10, 0., l.skin * 0.96);
            std::array::from_fn(|k| {
                let u = (k as f32 / 6. - 1.) * 0.93;
                let y = 0.36 * u * u - 0.18;
                center + r * Vec3::new(u, y, (1. - u * u - y * y).sqrt())
            })
        };
        let radius = if l.model == Imp { 0.0035 } else { 0.0016 };
        tube(&mut p.matte, &seam, &[(radius, radius); 13], DARK);
    }
}

#[test]
fn dungeon_expression_meshes_cover_glints_and_keep_separate_brows() {
    for model in [
        Giant,
        DarkElf,
        Fairy,
        DarkAngel,
        HornedReaper,
        Drider,
        BileDemon,
        Skeleton,
        Imp,
        Goblin,
    ] {
        for woman in [false, true] {
            let l = Look::preview_adjusted(model, 7, |v| v.woman = woman);
            assert!(animated(&l));
            for s in [-1., 1.] {
                let mut p = Parts::default();
                brow(&mut p, &l, s, true);
                let (min, max) = p.matte.bounds();
                assert!(min.is_finite() && max.is_finite() && (min.x + max.x) * s > 0.);
            }
            if model == Skeleton {
                continue;
            }
            let mut p = Parts::default();
            lids(&mut p, &l, true);
            let (min, max) = p.skin.bounds();
            assert!(min.x < -0.038 && max.x > 0.038 && min.y < 0.16 && max.y > 0.16);
            let glint = match model {
                Goblin => Vec3::new(0.041, 0.143, 0.133),
                Imp => Vec3::new(0.066, 0.165, 0.177),
                HornedReaper if !l.v.woman => Vec3::new(0.049, 0.152, 0.146),
                _ if l.v.woman => {
                    let head =
                        face_shape(&l, !matches!(l.style, Style::Hobgoblin | Style::Troll)).form;
                    let eye =
                        EyeSurface::fitted(&head, Vec3::new(0.038, 0.16, 0.088), 0.0158, 1., &l);
                    eye.point(eye.at.truncate() + Vec2::new(-0.18, 0.1) * 0.0158, 0.00265)
                }
                _ => Vec3::new(0.042, 0.164, 0.102),
            };
            let front = p.skin.outer_surface(glint.with_z(0.), Vec3::Z).unwrap();
            assert!(
                front.z > glint.z && front.z - 0.055 < glint.z,
                "{model:?}: {front:?}"
            );
        }
    }
}
