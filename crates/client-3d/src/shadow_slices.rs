//! Limit directional shadow work to slices that can reach the visible room.
//! Never cull individual casters against the camera: an offscreen object can
//! cast onto the floor. Instead test the entire slice against receiver heights.
use bevy::{
    camera::{
        primitives::Aabb,
        visibility::{CascadesVisibleEntities, NoFrustumCulling, VisibleEntities},
    },
    light::CascadeShadowConfig,
    math::Vec3A,
    prelude::*,
};

pub(crate) fn trim(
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
        &mut CascadesVisibleEntities,
    )>,
) {
    for (sun, config, mut casters) in &mut suns {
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
            if lists.len() != config.bounds.len() {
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
            let mut near = 0.0;
            for (&far, list) in config.bounds.iter().zip(lists) {
                if !list.entities.is_empty()
                    && misses(projection, transform, near, far, bottom, top)
                {
                    list.entities.clear();
                }
                // The shader blends the next cascade inside the current one.
                near = far * (1.0 - config.overlap_proportion);
            }
        }
    }
}

fn misses(
    projection: &Projection,
    transform: &GlobalTransform,
    near: f32,
    far: f32,
    bottom: f32,
    top: f32,
) -> bool {
    // A frustum slice is convex. Only discard it if every corner falls on
    // the same side of the room, leaving slack for edge pixels and motion.
    let heights = projection
        .get_frustum_corners(-near, -far)
        .map(|corner| transform.affine().transform_point3a(corner).y);
    heights.iter().all(|&y| y < bottom - 0.25) || heights.iter().all(|&y| y > top + 0.25)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_slices_retain_blended_and_deep_receivers() {
        let projection = Projection::default();
        let view =
            GlobalTransform::from(Transform::from_xyz(0., 10., 0.).looking_at(Vec3::ZERO, Vec3::Z));
        assert!(misses(&projection, &view, 12., 24., 0., 2.));
        assert!(!misses(&projection, &view, 9.6, 24., 0., 2.));
        assert!(!misses(&projection, &view, 12., 24., -4., 2.));
        assert!(misses(&projection, &view, 0., 4., 0., 2.));
        assert!(!misses(&projection, &view, 0., 4., 0., 7.));
    }
}
