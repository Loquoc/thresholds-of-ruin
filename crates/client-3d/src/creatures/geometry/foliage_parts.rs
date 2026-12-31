//! Bowed leaves and blossoms shared by fitted ornaments and garments.
use super::*;
use bevy::prelude::Vec3 as V;

pub(super) const IVORY: V = V::new(1., 0.873, 0.634);

/// Vein and hem follow the same bowed blade, even at the curling tip.
pub(super) fn blade(p: &mut Parts, root: V, delta: V, across: V, width: f32, color: V, trim: V) {
    let normal = delta.cross(across).normalize_or(V::Z);
    let at = |i: usize, u: f32| {
        let t = i as f32 / 10.;
        let fullness = (PI * t).sin().max(0.).powf(0.7);
        root + delta * t
            + across * width * (u * (0.014 + fullness) + 0.25 * t * t)
            + normal * width * ((0.62 - 0.23 * u.abs()) * fullness - 0.23 * t * t)
    };
    emit_blade(p, at, |_| normal, color, trim);
}

/// Both free and fitted leaves use the same double-sided sheet and vein.
fn emit_blade(
    p: &mut Parts,
    at: impl Fn(usize, f32) -> V,
    outward: impl Fn(usize) -> V,
    color: V,
    trim: V,
) {
    for i in 0..10 {
        let normal = outward(i);
        let mid = at(i, 0.);
        let next = at(i + 1, 0.);
        for s in [-1., 1.] {
            let q = [mid, at(i, s), at(i + 1, s), next];
            let tint = color * (0.88 + 0.094 * s + 0.016 * i as f32);
            p.satin.quad_out(q, mid - normal, tint);
            p.satin.quad_out(q, mid + normal, tint * 0.83);
        }
        p.gold.prism(mid, next, 0.0031, 0.0026, 4, trim * 0.83, 0.);
    }
}

/// A leaf footprint along a retained limb, before storybook presentation.
/// The same taper and relief profile fits both upper and lower-arm foliage.
#[derive(Clone, Copy)]
struct RadialBlade {
    start: f32,
    span: f32,
    angle: f32,
    half_width: f32,
    sweep: f32,
    seat: f32,
    bow: f32,
    tip: f32,
    edge_drop: f32,
}

struct RadialFit<'a> {
    support: &'a Builder,
    side: f32,
    build: f32,
    length: f32,
}

impl RadialFit<'_> {
    fn outward(&self, angle: f32) -> V {
        V::new(self.side * angle.sin(), 0., angle.cos())
    }

    fn point(&self, y: f32, angle: f32, relief: f32) -> Option<V> {
        let out = self.outward(angle);
        self.support
            .outer_surface(V::Y * y, out)
            .map(|hit| hit + out * relief)
    }

    fn grid(&self, blade: RadialBlade) -> Option<[[V; 3]; 11]> {
        let mut points = [[V::ZERO; 3]; 11];
        for (row, columns) in points.iter_mut().enumerate() {
            let t = row as f32 / 10.;
            let fullness = (PI * t).sin().max(0.).powf(0.7);
            let y = (blade.start + blade.span * t) * self.length;
            for (j, at) in columns.iter_mut().enumerate() {
                let u = j as f32 - 1.;
                let a =
                    blade.angle + blade.half_width * (u * (0.014 + fullness) + blade.sweep * t * t);
                let relief = self.build
                    * (blade.seat + blade.bow * fullness + blade.tip * t * t
                        - blade.edge_drop * u.abs() * fullness);
                *at = self.point(y, a, relief)?;
            }
        }
        Some(points)
    }

    fn emit(&self, p: &mut Parts, blade: RadialBlade, leaf: V, trim: V) {
        if let Some(points) = self.grid(blade) {
            emit_blade(
                p,
                |row, u| points[row][(u + 1.) as usize],
                |_| self.outward(blade.angle),
                leaf,
                trim,
            );
        }
    }
}

/// Overlapping leaf cap fitted to the actual upper arm before any trim is
/// emitted. Every leaf follows the retained surface across its own footprint.
pub(super) fn shoulder_cap(p: &mut Parts, side: f32, build: f32, length: f32, leaf: V, trim: V) {
    let support =
        radial_parts::band_support_window(&[&p.skin, &p.matte], -0.14 * length, 0.02 * length);
    let fit = RadialFit {
        support: &support,
        side,
        build,
        length,
    };
    // Fit once at construction, leaving the independent armlet below the hem.
    for i in 0..6 {
        let angle = i as f32 * 0.58;
        fit.emit(
            p,
            RadialBlade {
                start: -0.018,
                span: -(0.082 + 0.012 * angle.sin()),
                angle,
                half_width: 0.47,
                sweep: 0.20,
                seat: 0.006,
                bow: 0.018,
                tip: 0.030,
                edge_drop: 0.006,
            },
            leaf * (0.78 + 0.24 * angle.sin()),
            trim,
        );
    }
    // The flower belongs to the same pinned sleeve, not the torso collar.
    if let Some(seat) = fit.point(-0.042 * length, 0., 0.005 * build) {
        let center = seat + V::Z * (0.021 * build);
        p.gold
            .prism(seat, center, 0.005 * build, 0.004 * build, 5, trim, 0.);
        blossom(p, center, 0.039 * build, trim);
    }
}

/// Three mirrored pointed leaves rise from the wrist band and flare towards
/// the elbow. Fit the actual forearm, never extend into the hand's grip.
pub(super) fn forearm_fan(p: &mut Parts, side: f32, build: f32, length: f32, leaf: V, trim: V) {
    let support = radial_parts::band_support_window(&[&p.skin, &p.matte], -0.26 * length, 0.0);
    let fit = RadialFit {
        support: &support,
        side,
        build,
        length,
    };
    for i in 0..3 {
        let angle = i as f32 * 0.86;
        fit.emit(
            p,
            RadialBlade {
                start: -0.255,
                span: 0.16 + 0.052 * angle.sin(),
                angle,
                half_width: 0.70,
                sweep: 0.20,
                seat: 0.0045,
                bow: 0.014,
                tip: 0.042,
                edge_drop: 0.005,
            },
            leaf * 0.66,
            trim,
        );
    }
}

pub(super) fn blossom(p: &mut Parts, at: V, r: f32, trim: V) {
    blossom_on_plane(p, at, r, trim, V::X, V::Z);
}

/// A five-petal flower in an orthonormal tangent frame.
pub(super) fn blossom_on_plane(p: &mut Parts, at: V, r: f32, trim: V, across: V, normal: V) {
    let up = normal.cross(across);
    for i in 0..5 {
        let a = TAU * i as f32 / 5.;
        let d = across * a.sin() + up * a.cos();
        blade(
            p,
            at,
            d * r + normal * r * 0.31,
            d.cross(normal),
            r * 0.345,
            IVORY,
            IVORY,
        );
    }
    p.gold
        .blob(at + normal * r * 0.28, V::splat(r * 0.32), 4, 0., trim);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::creatures::rogue_tests::spawn_one;
    use bevy::mesh::VertexAttributeValues;

    // Inspect the actual direct arm meshes, in the joint's presentation
    // frame; a detached child cannot masquerade as fitted sleeve geometry.
    #[test]
    fn fairy_shoulder_sleeves_own_fitted_arm_surfaces() {
        use crate::surface::SurfaceRecipe;
        for woman in [false, true] {
            for build in 0..3 {
                let native = Look::preview_adjusted(CreatureModel::Fairy, 42, |v| {
                    v.woman = woman;
                    v.build = build;
                });
                let sleeve = Outfit::worn(&native).details.shoulder_sleeve.unwrap();
                for base in [
                    native,
                    Look::preview_adjusted(CreatureModel::Human, 42, |v| {
                        v.woman = woman;
                        v.build = build;
                    }),
                ] {
                    let mut look = base.clone();
                    let mut outfit = Outfit::native(&look);
                    outfit.arms = Arms::Bare;
                    outfit.details.shoulder_sleeve = Some(sleeve);
                    look.outfit = Some(outfit);
                    let (world, rig, library, meshes) = spawn_one(&look);
                    for arm in [J::ArmL, J::ArmR] {
                        let joint = rig.joint(arm).unwrap();
                        let mut support = Builder::default();
                        let mut trim_triangles = Vec::new();
                        for child in world.get::<Children>(joint).unwrap().iter() {
                            let Some(mesh) =
                                world.get::<Mesh3d>(child).and_then(|m| meshes.get(&m.0))
                            else {
                                continue;
                            };
                            let material = world
                                .get::<MeshMaterial3d<StandardMaterial>>(child)
                                .unwrap();
                            let recipe = library
                                .materials
                                .model_surfaces()
                                .into_iter()
                                .find(|(handle, _)| **handle == material.0)
                                .map(|(_, recipe)| recipe);
                            let Some(VertexAttributeValues::Float32x3(points)) =
                                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                            else {
                                panic!("arm positions");
                            };
                            let at = world.get::<Transform>(child).unwrap().compute_affine();
                            let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
                            for tri in indices.as_chunks::<3>().0 {
                                let triangle = tri.map(|i| at.transform_point3(points[i].into()));
                                if recipe == Some(SurfaceRecipe::WOOL) {
                                    support.tri(triangle, V::ONE);
                                } else if recipe
                                    == Some(if woman {
                                        SurfaceRecipe::SHEER
                                    } else {
                                        SurfaceRecipe::LEATHER
                                    })
                                {
                                    trim_triangles.push(triangle);
                                }
                            }
                        }
                        assert!(
                            trim_triangles.len() >= if woman { 500 } else { 850 },
                            "entire sleeve belongs to {arm:?}: {:?} build {build}, {} triangles",
                            look.model,
                            trim_triangles.len(),
                        );
                        if woman {
                            continue;
                        }
                        let mut contact = f32::INFINITY;
                        let mut min_gap = f32::INFINITY;
                        let mut witnessed = 0;
                        for tri in trim_triangles {
                            let [a, b, c] = tri;
                            for v in [a, b, c, (a + b + c) / 3.] {
                                let out = v.with_y(0.).normalize_or(V::Z);
                                if let Some(hit) = support.outer_surface(V::Y * v.y, out) {
                                    let gap = (v - hit).dot(out);
                                    contact = contact.min(gap.abs());
                                    min_gap = min_gap.min(gap);
                                    witnessed += 1;
                                }
                            }
                        }
                        assert!(
                            witnessed > 2000 && contact < 0.015,
                            "seated full cap, {arm:?}: witnessed={witnessed} contact={contact}"
                        );
                        assert!(
                            min_gap >= -0.004,
                            "leaf cap crossed actual arm: {arm:?} {:?} build {build}: {min_gap}",
                            look.model
                        );
                    }
                }
            }
        }
    }
    /// The cuff is direct forearm geometry, follows the rendered wrist on
    /// both sides, and has one complete band rather than unsupported leaves.
    #[test]
    fn fairy_forearm_fans_follow_the_actual_wrist_and_keep_the_grip_clear() {
        use crate::surface::SurfaceRecipe;
        for woman in [false, true] {
            for build in 0..3 {
                let native = Look::preview_adjusted(CreatureModel::Fairy, 42, |v| {
                    v.woman = woman;
                    v.build = build;
                });
                let binding = Outfit::worn(&native).details.forearm_bindings.unwrap();
                for base in [
                    native,
                    Look::preview_adjusted(CreatureModel::Human, 42, |v| {
                        v.woman = woman;
                        v.build = build;
                    }),
                ] {
                    let mut look = base.clone();
                    let mut outfit = Outfit::native(&look);
                    outfit.arms = Arms::Bare;
                    outfit.cuffs = None;
                    outfit.details.forearm_bindings = Some(binding);
                    // A transfer without standalone jewelry still needs a
                    // fitted fastening; the cuff owns its one seam band.
                    outfit.trimmings.bracelets = None;
                    look.outfit = Some(outfit);
                    let (world, rig, library, meshes) = spawn_one(&look);
                    for (fore, hand, side) in [(J::ForeL, J::HandL, 1.), (J::ForeR, J::HandR, -1.)]
                    {
                        let joint = rig.joint(fore).unwrap();
                        let hand_y = world
                            .get::<Transform>(rig.joint(hand).unwrap())
                            .unwrap()
                            .translation
                            .y;
                        // The bracelet sits on the forearm above the palm
                        // pivot, not on the palm pivot itself.
                        let band_y = -0.255 * HumanoidBody::resolve(&look).arm_length
                            * storybook_part(rig.plan, fore).y;
                        let mut support = Builder::default();
                        let mut leaves = Vec::new();
                        let mut band_sectors = [false; 16];
                        for child in world.get::<Children>(joint).unwrap().iter() {
                            let Some(mesh) =
                                world.get::<Mesh3d>(child).and_then(|m| meshes.get(&m.0))
                            else {
                                continue;
                            };
                            let material = world
                                .get::<MeshMaterial3d<StandardMaterial>>(child)
                                .unwrap();
                            let recipe = library
                                .materials
                                .model_surfaces()
                                .into_iter()
                                .find(|(handle, _)| **handle == material.0)
                                .map(|(_, recipe)| recipe);
                            let Some(VertexAttributeValues::Float32x3(points)) =
                                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                            else {
                                panic!("forearm positions");
                            };
                            let at = world.get::<Transform>(child).unwrap().compute_affine();
                            let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
                            for tri in indices.as_chunks::<3>().0 {
                                let triangle = tri.map(|i| at.transform_point3(points[i].into()));
                                match recipe {
                                    Some(r) if r == SurfaceRecipe::WOOL => {
                                        support.tri(triangle, V::ONE)
                                    }
                                    Some(r) if r == SurfaceRecipe::LEATHER => leaves.push(triangle),
                                    Some(r) if r == SurfaceRecipe::GOLD => {
                                        for v in triangle {
                                            if (v.y - band_y).abs() < 0.012
                                                && v.xz().length() > 0.02
                                            {
                                                let a = v.x.atan2(v.z).rem_euclid(TAU);
                                                band_sectors
                                                    [(a / TAU * 16.).floor() as usize % 16] = true;
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                        assert_eq!(
                            leaves.len(),
                            240,
                            "three complete double-sided leaves on {fore:?}"
                        );
                        assert!(
                            band_sectors.into_iter().all(|seen| seen),
                            "complete wrist fastening on {fore:?} at {band_y}: {band_sectors:?}"
                        );
                        let mut contact = f32::INFINITY;
                        let mut min_gap = f32::INFINITY;
                        let mut witnessed = 0;
                        let mut outer = f32::NEG_INFINITY;
                        let mut inner = f32::INFINITY;
                        for [a, b, c] in leaves {
                            for v in [a, b, c, (a + b + c) / 3.] {
                                assert!(v.y >= hand_y - 0.006, "foliage entered the grip: {v:?}");
                                outer = outer.max(side * v.x);
                                inner = inner.min(side * v.x);
                                let out = v.with_y(0.).normalize_or(V::Z);
                                if let Some(hit) = support.outer_surface(V::Y * v.y, out) {
                                    let gap = (v - hit).dot(out);
                                    contact = contact.min(gap.abs());
                                    min_gap = min_gap.min(gap);
                                    witnessed += 1;
                                }
                            }
                        }
                        assert!(
                            outer > inner.abs() + 0.025,
                            "one mirrored fan must face outward: {fore:?} {outer} {inner}"
                        );
                        assert!(
                            witnessed >= 900 && contact < 0.012,
                            "fitted wrist seat: {fore:?} {witnessed} {contact}"
                        );
                        assert!(
                            min_gap >= -0.004,
                            "leaf cuff crossed actual arm: {fore:?} {:?} build {build}: {min_gap}",
                            look.model
                        );
                    }
                }
            }
        }
    }
}
