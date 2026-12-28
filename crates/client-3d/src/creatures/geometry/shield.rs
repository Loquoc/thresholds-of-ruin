//! A strapped heater shield. Both placements share this local-space recipe.
//! Painted face points along +Z, hand sits behind the board at the handle.
use super::*;
use tor_protocol::livery::Livery;

pub(super) fn mount(kit: &mut Kit, grip: Entity, side: f32, look: &Look) {
    let Some(finish) = look.equipment.shield else {
        return;
    };
    let model = model(kit.library, kit.meshes, finish);
    // Cancel the fist's exaggerated storybook scale. Keep the grip in the
    // palm even while the forearm rolls into a block.
    let scale = kit
        .rig
        .humanoid
        .map_or(super::super::anatomy::HAND_SCALE, HumanoidBody::grip_scale);
    let at = Transform::from_xyz(0., 0., 0.11 / scale)
        .with_scale(Vec3::splat(1. / scale))
        .with_rotation(Quat::from_rotation_y(side * 0.08));
    let shield = kit
        .commands
        .spawn((at, Visibility::default()))
        .with_children(|p| model.attach(p))
        .id();
    kit.rig.shield = Some(shield);
    kit.commands.entity(grip).add_child(shield);
}

fn model(library: &mut PropLibrary, meshes: &mut Assets<Mesh>, finish: Livery) -> Model {
    let surfaces = library.surfaces.clone();
    library.get(format!("shield/{finish:?}"), meshes, || {
        let mut p = Parts::creature(surfaces);
        shield_mesh(&mut p, Some(finish));
        p
    })
}

impl Rig {
    /// Swapping boards leaves the animated grip intact. Equipping or removing
    /// one changes the fist, and spectral meshes need the full shadow pass.
    pub(crate) fn swap_shield(
        &self,
        commands: &mut Commands,
        library: &mut PropLibrary,
        meshes: &mut Assets<Mesh>,
        mut previous: Equipment,
        next: Equipment,
    ) -> bool {
        let (Some(mount), Some(old), Some(finish)) = (self.shield, previous.shield, next.shield)
        else {
            return false;
        };
        previous.shield = next.shield;
        if old == finish || previous != next || self.style == Style::Ghost {
            return false;
        }
        let board = model(library, meshes, finish);
        commands
            .entity(mount)
            .despawn_related::<Children>()
            .with_children(|p| board.attach(p));
        true
    }
}

pub(crate) fn shield_mesh(p: &mut Parts, livery: Option<Livery>) {
    let dye = livery.unwrap_or_default();
    let field = dye
        .primary
        .map_or(Vec3::new(0.28, 0.33, 0.4), insignia::rgb);
    let border = dye.secondary.map_or(CREAM, insignia::rgb);
    let trim = dye.trim.map_or(GILT, insignia::rgb);
    let iron = dye.metal.map_or(STEEL, insignia::metal);
    let strap = dye.leather.map_or(LEATHER, insignia::rgb);
    let edge = [
        (0., 0.368),
        (0.164, 0.35),
        (0.295, 0.303),
        (0.286, 0.08),
        (0.252, -0.087),
        (0.194, -0.224),
        (0.114, -0.34),
        (0., -0.435),
        (-0.114, -0.34),
        (-0.194, -0.224),
        (-0.252, -0.087),
        (-0.286, 0.08),
        (-0.295, 0.303),
        (-0.164, 0.35),
    ]
    .map(|(x, y)| Vec2::new(x, y));
    // Adjacent inset rings, no overlapping painted plates.
    let at = |q: Vec2, s: f32, z: f32| (q * s).extend(z);
    for (&a, &b) in edge.iter().zip(edge.iter().cycle().skip(1)) {
        p.wood.tri_out(
            [Vec3::NEG_Z * 0.02, at(a, 1., -0.02), at(b, 1., -0.02)],
            Vec3::ZERO,
            WOOD,
        );
        let band =
            |builder: &mut Builder, outer: f32, z: f32, inner: f32, depth: f32, color: Vec3| {
                builder.quad_out(
                    [
                        at(a, outer, z),
                        at(b, outer, z),
                        at(b, inner, depth),
                        at(a, inner, depth),
                    ],
                    Vec3::NEG_Z * 0.04,
                    color,
                );
            };
        let rim = insignia::plate(p, dye.metal);
        band(rim, 1., -0.02, 1., 0.014, iron);
        band(rim, 1., 0.014, 0.97, 0.029, iron);
        band(rim, 0.97, 0.029, 0.90, 0.029, trim);
        band(rim, 0.90, 0.029, 0.885, 0.018, iron);
        band(&mut p.matte, 0.885, 0.018, 0.84, 0.018, border);
        p.matte.tri_out(
            [Vec3::Z * 0.018, at(a, 0.84, 0.018), at(b, 0.84, 0.018)],
            Vec3::ZERO,
            field,
        );
    }
    for &corner in &[0usize, 2, 4, 7, 10, 12] {
        let q = edge[corner] * 0.935;
        p.metal
            .prism(q.extend(0.029), q.extend(0.038), 0.009, 0.006, 6, iron, 0.);
    }
    if let Some(mark) = dye.emblem {
        let ink = insignia::ink(dye, field);
        insignia::triangles(mark, |tri| {
            p.matte.tri_out(
                tri.map(|uv| (uv * 0.185 + Vec2::Y * 0.048).extend(0.021)),
                Vec3::ZERO,
                ink,
            );
        });
    }
    for side in [-1., 1.] {
        let end = Vec3::X * (side * 0.098);
        p.satin.prism(
            end - Vec3::Z * 0.11,
            end - Vec3::Z * 0.018,
            0.018,
            0.027,
            8,
            strap,
            0.,
        );
    }
    p.satin.prism(
        Vec3::new(-0.102, 0., -0.11),
        Vec3::new(0.102, 0., -0.11),
        0.019,
        0.019,
        8,
        strap,
        0.,
    );
}
