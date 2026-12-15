//! Limit directional shadow work to slices that can reach the visible room.
//! Never cull individual casters against the camera: an offscreen object can
//! cast onto the floor. Compare in the plane perpendicular to the light.
use bevy::{
    camera::{
        primitives::Aabb,
        visibility::{CascadesVisibleEntities, NoFrustumCulling, VisibleEntities},
    },
    light::CascadeShadowConfig,
    math::Vec3A,
    prelude::*,
};

/// Last frame's individual rejections inside nonempty shadow slices.
#[derive(Resource, Default)]
pub(crate) struct Rejected(pub usize);

pub(crate) fn trim(
    mut rejected: Option<ResMut<Rejected>>,
    views: Query<
        (
            Entity,
            &Camera,
            &Projection,
            &GlobalTransform,
            &VisibleEntities,
        ),
        crate::portrait::ExplorationCamera,
    >,
    receivers: Query<(&Aabb, &GlobalTransform), Without<NoFrustumCulling>>,
    mut suns: Query<(
        &DirectionalLight,
        &CascadeShadowConfig,
        &bevy::light::Cascades,
        &mut CascadesVisibleEntities,
    )>,
) {
    if let Some(count) = rejected.as_deref_mut() {
        count.0 = 0;
    }
    for (sun, config, cascades, mut casters) in &mut suns {
        if !sun.shadow_maps_enabled {
            continue;
        }
        'view: for (id, camera, projection, transform, visible) in &views {
            if !camera.is_active
                || camera.sub_camera_view.is_some()
                || !matches!(projection, Projection::Perspective(_))
            {
                continue;
            }
            let Some(lists) = casters.entities.get_mut(&id) else {
                continue;
            };
            let Some(maps) = cascades.cascades.get(&id) else {
                continue;
            };
            if lists.len() != config.bounds.len() || maps.len() != lists.len() {
                continue;
            }
            // Use the same conservative bounds as Bevy visibility, including
            // the expanded envelopes on animated clothing and hair.
            let mut bottom = f32::INFINITY;
            let mut top = f32::NEG_INFINITY;
            for &entity in visible.get(std::any::TypeId::of::<Mesh3d>()) {
                let Ok((bounds, world)) = receivers.get(entity) else {
                    continue 'view;
                };
                let affine = world.affine();
                let y = affine.transform_point3a(bounds.center).y;
                let r = bounds.relative_radius(&Vec3A::Y, &affine.matrix3);
                if !y.is_finite() || !r.is_finite() {
                    continue 'view;
                }
                bottom = bottom.min(y - r);
                top = top.max(y + r);
            }
            if bottom > top {
                continue;
            }
            let (bottom, top) = (bottom - 0.25, top + 0.25);
            let mut near = 0.0;
            for ((&far, list), map) in config.bounds.iter().zip(lists).zip(maps) {
                let start = near;
                // The shader blends the next cascade inside the current one.
                near = far * (1.0 - config.overlap_proportion);
                if list.entities.is_empty() {
                    continue;
                }
                let corners = projection
                    .get_frustum_corners(-start, -far)
                    .map(|corner| transform.affine().transform_point3a(corner));
                if misses(&corners, bottom, top) {
                    list.entities.clear();
                    continue;
                }
                // Reserve filter taps, normal bias and sub-texel movement.
                let pad = (8.0 + sun.shadow_normal_bias.abs()) * map.texel_size + 0.01;
                let light = Vec3A::from(map.world_from_cascade.z_axis.truncate());
                let Some(area) = Footprint::clipped(corners, bottom, top, light, pad) else {
                    continue;
                };
                let before = list.entities.len();
                list.entities.retain(|&entity| {
                    receivers
                        .get(entity)
                        .ok()
                        .is_none_or(|(bounds, world)| area.overlaps(bounds, world))
                });
                if let Some(count) = rejected.as_deref_mut() {
                    count.0 += before - list.entities.len();
                }
            }
        }
    }
}

/// Bounds of all possible shadow receivers in the plane perpendicular to
/// the sun. A caster can be anywhere along a light ray, including offscreen.
struct Footprint {
    axes: [Vec3A; 2],
    min: Vec2,
    max: Vec2,
}

impl Footprint {
    fn clipped(corners: [Vec3A; 8], bottom: f32, top: f32, light: Vec3A, pad: f32) -> Option<Self> {
        // Align one axis with the projected far edge. The other then
        // separates near and far receivers even for an oblique sun.
        let across = (corners[4] - corners[7]).normalize_or_zero();
        let depth = light.cross(across).try_normalize()?;
        let axes = [depth, depth.cross(light).try_normalize()?];
        let mut min = Vec2::INFINITY;
        let mut max = Vec2::NEG_INFINITY;
        let mut include = |point: Vec3A| {
            let xy = Vec2::from_array(axes.map(|axis| axis.dot(point)));
            min = min.min(xy);
            max = max.max(xy);
        };
        // Clipping a convex frustum by two parallel planes leaves only
        // original corners and intersections on the twelve original edges.
        for corner in corners {
            if (bottom..=top).contains(&corner.y) {
                include(corner);
            }
        }
        for i in 0..4 {
            let j = (i + 1) % 4;
            for (a, b) in [(i, j), (i + 4, j + 4), (i, i + 4)] {
                let (a, b) = (corners[a], corners[b]);
                for y in [bottom, top] {
                    if (a.y < y && y < b.y) || (b.y < y && y < a.y) {
                        include(a.lerp(b, (y - a.y) / (b.y - a.y)));
                    }
                }
            }
        }
        (min.is_finite() && max.is_finite()).then_some(Self {
            axes,
            min: min - pad,
            max: max + pad,
        })
    }

    fn overlaps(&self, bounds: &Aabb, world: &GlobalTransform) -> bool {
        let affine = world.affine();
        let center = affine.transform_point3a(bounds.center);
        for i in 0..2 {
            let axis = self.axes[i];
            let c = axis.dot(center);
            let r = bounds.relative_radius(&axis, &affine.matrix3);
            if c + r < self.min[i] || c - r > self.max[i] {
                return false;
            }
        }
        true
    }
}

fn misses(corners: &[Vec3A; 8], bottom: f32, top: f32) -> bool {
    corners.iter().all(|p| p.y < bottom) || corners.iter().all(|p| p.y > top)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_footprint_keeps_offscreen_casters_and_excludes_empty_space() {
        // Camera straight down, depth 10 at the floor. Neither end of
        // this slice intersects the slab, only the four connecting edges.
        let view = Transform::from_xyz(0., 10., 0.).looking_at(Vec3::ZERO, Vec3::Z);
        let corners = Projection::Perspective(PerspectiveProjection {
            fov: std::f32::consts::FRAC_PI_2,
            aspect_ratio: 1.0,
            ..default()
        })
        .get_frustum_corners(-5., -20.)
        .map(|p| view.compute_affine().transform_point3a(p));
        let light = Vec3A::new(1., 1., 0.).normalize();
        let area = Footprint::clipped(corners, 0., 2., light, 0.1).unwrap();
        let bounds = Aabb {
            center: Vec3A::ZERO,
            half_extents: Vec3A::splat(0.1),
        };
        let hits = |x, y, z| area.overlaps(&bounds, &GlobalTransform::from_xyz(x, y, z));
        assert!(hits(14., 5., 0.), "projects onto floor at x=9");
        assert!(hits(0., 0., 10.15), "filter footprint overlaps the edge");
        assert!(!hits(0., 0., 12.), "inside full slice, beyond the floor");
        assert!(!hits(17., 5., 0.), "projects past the room");
        let stretched = Transform::from_xyz(0., 0., 12.)
            .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2))
            .with_scale(Vec3::new(25., 1., 1.));
        assert!(area.overlaps(&bounds, &GlobalTransform::from(stretched)));
    }

    #[test]
    fn shadow_slices_retain_blended_and_deep_receivers() {
        let projection = Projection::default();
        let view =
            GlobalTransform::from(Transform::from_xyz(0., 10., 0.).looking_at(Vec3::ZERO, Vec3::Z));
        let misses = |near: f32, far: f32, bottom: f32, top: f32| {
            let corners = projection
                .get_frustum_corners(-near, -far)
                .map(|corner| view.affine().transform_point3a(corner));
            super::misses(&corners, bottom - 0.25, top + 0.25)
        };
        assert!(misses(12., 24., 0., 2.));
        assert!(!misses(9.6, 24., 0., 2.));
        assert!(!misses(12., 24., -4., 2.));
        assert!(misses(0., 4., 0., 2.));
        assert!(!misses(0., 4., 0., 7.));
    }
}
