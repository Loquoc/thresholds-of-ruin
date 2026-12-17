//! Soft grounding for live scenes without shadow maps. The floor follows
//! the actor root. Jump height and lunges belong to its separate Lift joint.
use super::{Anim, Parked, Plan, Rig, J};
use crate::{lighting::Appearance, ActorBody, GroundDecoration};
use bevy::{light::NotShadowCaster, mesh::Indices, prelude::*};
use std::f32::consts::TAU;

#[derive(Component)]
pub(crate) struct Contact;

pub(crate) fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (attach, follow)
            .chain()
            .before(bevy::transform::TransformSystems::Propagate)
            .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
    );
}

// A shared, feathered fan. Vertex opacity avoids sampling a texture and
// the transparent perimeter prevents a sharp circle on the cave floor.
fn footprint() -> Mesh {
    const SIDES: u32 = 16;
    let mut vertices = vec![[0.0; 3]];
    let mut colors = vec![[0.0, 0.0, 0.0, 0.53]];
    let mut indices = Vec::new();
    for (radius, opacity) in [(0.48, 0.27), (1.0, 0.0)] {
        let first = vertices.len() as u32;
        for i in 0..SIDES {
            let (sin, cos) = (TAU * i as f32 / SIDES as f32).sin_cos();
            // Raise the fading rim over shallow relief. A flat fan
            // intersects uphill faces and leaves a hard line under hooves.
            vertices.push([radius * cos, radius, -radius * sin]);
            colors.push([0.0, 0.0, 0.0, opacity]);
            let a = first + i;
            let b = first + (i + 1) % SIDES;
            if first == 1 {
                indices.extend([0, a, b]);
            } else {
                indices.extend([a - SIDES, a, b, a - SIDES, b, b - SIDES]);
            }
        }
    }
    let normals = vec![[0., 1., 0.]; vertices.len()];
    crate::graphics::painted_triangles(vertices, normals, colors)
        .with_inserted_indices(Indices::U32(indices))
}

fn attach(
    mut commands: Commands,
    actors: Query<Entity, Added<ActorBody>>,
    mut assets: Local<Option<(Mesh3d, MeshMaterial3d<StandardMaterial>)>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for actor in &actors {
        let shared = assets.get_or_insert_with(|| {
            (
                Mesh3d(meshes.add(footprint())),
                MeshMaterial3d(materials.add(StandardMaterial {
                    unlit: true,
                    alpha_mode: AlphaMode::Blend,
                    ..default()
                })),
            )
        });
        commands.spawn((
            Contact,
            GroundDecoration,
            NotShadowCaster,
            shared.clone(),
            Visibility::Hidden,
            ChildOf(actor),
        ));
    }
}

fn placement(rig: &Rig, anim: &Anim, lift: Vec3) -> Transform {
    let (width, depth) = match rig.plan {
        Plan::Centaur | Plan::Quadruped => (0.53, 0.90),
        Plan::Serpent => (0.53, 0.60),
        Plan::Rooted => (0.49, 0.49),
        _ => (0.51, 0.41),
    };
    // Draw just above the relief, keeping the centre under the feet
    // through a crouch. Shrink smoothly as the figure leaves the ground.
    let rise = (lift.y / rig.scale.max(0.1)).max(0.0);
    let size = rig.scale / (1.0 + 0.85 * rise * rise);
    Transform::from_xyz(lift.x * 0.5, 0.035, lift.z * 0.5)
        .with_rotation(Quat::from_rotation_y(anim.yaw))
        .with_scale(Vec3::new(width, 0.15 * width.max(depth), depth) * size)
}

type ActiveActor = (With<ActorBody>, Without<Parked>);

fn follow(
    actors: Query<(&Rig, &Anim, &Appearance), ActiveActor>,
    lifts: Query<&Transform, Without<Contact>>,
    mut contacts: Query<(&ChildOf, &mut Transform, &mut Visibility), With<Contact>>,
) {
    for (parent, mut transform, mut visibility) in &mut contacts {
        let pose = actors
            .get(parent.parent())
            .ok()
            .and_then(|(rig, anim, light)| {
                if *light != Appearance::Lit
                    || anim.dead.is_some()
                    || rig.style.ghostly()
                    || rig.style.flies()
                    || matches!(rig.plan, Plan::Floater | Plan::Marker)
                {
                    return None;
                }
                let lift = lifts.get(rig.joint(J::Lift)?).ok()?;
                Some(placement(rig, anim, lift.translation))
            });
        visibility.set_if_neq(if let Some(pose) = pose {
            transform.set_if_neq(pose);
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::creatures::{rogue_tests::spawn_one, BodyAppearance, CreatureModel, Look};
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn footprint_faces_up_and_fades_to_clear() {
        let mesh = footprint();
        let Some(VertexAttributeValues::Float32x3(xyz)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!()
        };
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!()
        };
        let ids: Vec<_> = mesh.indices().unwrap().iter().collect();
        assert_eq!(ids.len(), 48 * 3);
        for face in ids.as_chunks::<3>().0 {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from_array(xyz[face[i]]));
            assert!((b - a).cross(c - a).y > 0.0);
        }
        assert!(colors[0][3] > colors[1][3] && colors[1][3] > 0.0);
        assert!(colors[17..].iter().all(|c| c[3] == 0.0));
        // The feathered edge must clear a shallow rise in the rock.
        let (_, rig, _, _) = spawn_one(&Look::of(CreatureModel::Quagga, 7));
        let stand = placement(&rig, &Anim::new(7, Vec3::ZERO), Vec3::ZERO);
        for &vertex in &xyz[1..] {
            let p = stand.transform_point(Vec3::from_array(vertex));
            assert!(p.y > p.xz().length() * 0.12);
        }
    }

    #[test]
    fn shadow_stays_on_floor_and_respects_actor_lifetime() {
        let look = Look::of(CreatureModel::Human, 7);
        let (mut world, rig, _, meshes) = spawn_one(&look);
        let lift = rig.joint(J::Lift).unwrap();
        let actor = world.get::<ChildOf>(lift).unwrap().parent();
        world.entity_mut(actor).insert((
            rig,
            Anim::new(7, Vec3::ZERO),
            Appearance::Lit,
            ActorBody {
                appearance: BodyAppearance::new(CreatureModel::Human, None, None),
                appearance_key: String::new(),
                wearing: default(),
                hostile: false,
                goal: Vec3::ZERO,
                walk: default(),
                own: true,
                label: Entity::PLACEHOLDER,
                ring: Entity::PLACEHOLDER,
                name: String::new(),
                height: look.height(),
            },
        ));
        world.insert_resource(meshes);
        world.init_resource::<Assets<StandardMaterial>>();
        let mut schedule = Schedule::default();
        schedule.add_systems((attach, follow).chain());
        schedule.run(&mut world);
        let contact = world
            .query_filtered::<Entity, With<Contact>>()
            .single(&world)
            .unwrap();
        assert!(world.get::<GroundDecoration>(contact).is_some());
        assert!(world.get::<NotShadowCaster>(contact).is_some());
        let visible =
            |world: &World| *world.get::<Visibility>(contact).unwrap() == Visibility::Inherited;
        assert!(visible(&world));
        let rest = *world.get::<Transform>(contact).unwrap();
        world.get_mut::<Transform>(lift).unwrap().translation = Vec3::new(0.2, 0.6, 0.0);
        schedule.run(&mut world);
        let air = world.get::<Transform>(contact).unwrap();
        assert_eq!(air.translation.y, rest.translation.y);
        assert!(air.scale.x < rest.scale.x && air.translation.x > 0.0);
        world.entity_mut(actor).insert(Appearance::Unlit);
        schedule.run(&mut world);
        assert!(!visible(&world));
        world.entity_mut(actor).insert((Appearance::Lit, Parked));
        schedule.run(&mut world);
        assert!(!visible(&world));
        world.entity_mut(actor).remove::<Parked>();
        schedule.run(&mut world);
        assert!(visible(&world));
        world.get_mut::<Anim>(actor).unwrap().dead = Some(1.0);
        schedule.run(&mut world);
        assert!(!visible(&world));
        world.despawn(actor);
        assert!(world.get_entity(contact).is_err());
    }
}
