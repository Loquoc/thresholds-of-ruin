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

/// Overlapping leaf cap fitted to the actual upper arm before any trim is
/// emitted. Every leaf follows the retained surface across its own footprint.
pub(super) fn shoulder_cap(p: &mut Parts, side: f32, build: f32, length: f32, leaf: V, trim: V) {
    let support =
        radial_parts::band_support_window(&[&p.skin, &p.matte], -0.14 * length, 0.02 * length);
    let ray = |y: f32, angle: f32, relief: f32| {
        let out = V::new(side * angle.sin(), 0., angle.cos());
        support
            .outer_surface(V::Y * y, out)
            .map(|hit| hit + out * relief)
    };
    // Fit once at construction, leaving the independent armlet below the hem.
    for i in 0..6 {
        let angle = i as f32 * 0.58;
        let mut points = [[V::ZERO; 3]; 11];
        let mut complete = true;
        for (row, columns) in points.iter_mut().enumerate() {
            let t = row as f32 / 10.;
            let fullness = (PI * t).sin().max(0.).powf(0.7);
            let y = (-0.018 - (0.082 + 0.012 * angle.sin()) * t) * length;
            for (j, at) in columns.iter_mut().enumerate() {
                let u = j as f32 - 1.;
                let a = angle + 0.47 * (u * (0.014 + fullness) + 0.20 * t * t);
                let relief =
                    build * (0.006 + 0.018 * fullness + 0.030 * t * t - 0.006 * u.abs() * fullness);
                if let Some(point) = ray(y, a, relief) {
                    *at = point;
                } else {
                    complete = false;
                }
            }
        }
        if complete {
            emit_blade(
                p,
                |row, u| points[row][(u + 1.) as usize],
                |_| V::new(side * angle.sin(), 0., angle.cos()),
                leaf * (0.78 + 0.24 * angle.sin()),
                trim,
            );
        }
    }
    // The flower belongs to the same pinned sleeve, not the torso collar.
    if let Some(seat) = ray(-0.042 * length, 0., 0.005 * build) {
        let center = seat + V::Z * (0.021 * build);
        p.gold
            .prism(seat, center, 0.005 * build, 0.004 * build, 5, trim, 0.);
        blossom(p, center, 0.039 * build, trim);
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
}
