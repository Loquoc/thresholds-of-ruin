//! Shared silhouettes for painted shields and embroidered tabards.
//! Outlines run clockwise in hundredths of the badge radius, Y up.
//! Triangulate once at compile time so a spawn only projects the faces.

use super::*;
use tor_protocol::livery::{Emblem, Livery, Metal, Rgb};

/// A guard's uniform supplies its own dye. Costume replacements and items
/// use their own recipes, even when worn by a guard.
pub(super) fn uniform(look: &Look) -> Livery {
    match (look.style, look.outfit.as_ref(), look.livery) {
        (Style::Sentinel, None, Some(livery)) => livery,
        _ => Livery::default(),
    }
}

/// Branches differing only in insignia can share arm, boot and leg meshes.
pub(super) fn for_part(dye: Livery, part: &str) -> Option<Livery> {
    let selected = match part {
        "arml" | "armr" => Livery {
            metal: dye.metal,
            trim: dye.trim,
            ..default()
        },
        "fore" | "forel" | "forer" | "handl" | "handr" => Livery {
            metal: dye.metal,
            ..default()
        },
        "leg" | "legl" | "legr" => Livery {
            // Only presence selects the cutaway. Reuse the thigh mesh
            // across houses with the same plate and different cloth.
            primary: dye.primary.map(|_| Rgb::hex(0)),
            metal: dye.metal,
            ..default()
        },
        "shin" | "shinl" | "shinr" => Livery {
            metal: dye.metal,
            trim: dye.trim,
            leather: dye.leather,
            ..default()
        },
        "foot" => Livery {
            metal: dye.metal,
            leather: dye.leather,
            ..default()
        },
        "hips" | "template/skirt" => Livery {
            primary: dye.primary,
            secondary: dye.secondary,
            trim: dye.trim,
            ..default()
        },
        _ => dye,
    };
    (selected != Livery::default()).then_some(selected)
}

/// The procedural mesh builder accepts sRGB and linearizes once on upload.
pub(crate) fn rgb(Rgb([r, g, b]): Rgb) -> Vec3 {
    Vec3::new(r as f32, g as f32, b as f32) / 255.
}

pub(crate) fn metal(finish: Metal) -> Vec3 {
    rgb(Rgb::hex(match finish {
        Metal::DarkSteel => 0x515765,
        Metal::PolishedSteel => 0xb9c4d2,
        Metal::Bronze => 0xa87143,
        Metal::Iron => 0x68656a,
        Metal::SilveredSteel => 0xd5dfeb,
        Metal::BlackenedSteel => 0x383640,
        Metal::WeatheredIron => 0x685b53,
        Metal::AgedBronze => 0x826642,
        Metal::FrostedSteel => 0xa2c7d9,
    }))
}

/// Keep paint separate from the metal substrate. Polished metal uses the
/// existing tighter specular lobe, bronze the warm ornamental metal recipe.
pub(super) fn plate(p: &mut Parts, finish: Option<Metal>) -> &mut Builder {
    match finish {
        Some(Metal::PolishedSteel | Metal::SilveredSteel) => &mut p.steel,
        Some(Metal::Bronze) => &mut p.gold,
        _ => &mut p.metal,
    }
}

/// Pick thread from the livery, falling back to a light or dark silhouette
/// when the supplied colors would lose the mark against its field.
pub(crate) fn ink(livery: Livery, field: Vec3) -> Vec3 {
    let tincture = match livery.emblem {
        Some(Emblem::Lion | Emblem::Crown | Emblem::Antlers) => livery.trim.or(livery.secondary),
        _ => livery.secondary.or(livery.trim),
    };
    let brightness = |c: Vec3| c.dot(Vec3::new(0.299, 0.587, 0.114));
    let value = brightness(field);
    if let Some(thread) = tincture.map(rgb) {
        // Filmic highlights compress neighboring pale colors. Deepen only
        // the mark on light fields, leaving borders and metal untouched.
        if value > 0.8 && brightness(thread) > value - 0.35 {
            return thread * 0.65;
        }
        if (brightness(thread) - value).abs() >= 0.26 {
            return thread;
        }
        // Lift red thread on black or deepen blue on silver. Preserve the
        // hue when possible, even if two swatches share a similar value.
        if value < 0.38 && brightness(thread) > 0.15 {
            let brighter = (thread * 1.6).min(Vec3::ONE);
            if brightness(brighter) - value > 0.24 {
                return brighter;
            }
        }
        if value > 0.68 || (value > 0.38 && brightness(thread) < value) {
            return thread * 0.48;
        }
    }
    if value > 0.54 {
        DARK
    } else {
        CREAM
    }
}

/// A sewn mark must clear both cloth and binding. A painted device lies
/// directly on the shell, with only a small allowance for chord error.
pub(super) enum Mount {
    Tabard { front: bool },
    Inlay,
}

/// Fit a badge to a curved surface. Sharing a small height grid across all
/// strokes bounds expensive surface queries even on detailed silhouettes.
pub(super) fn embroidered(
    b: &mut Builder,
    form: &crate::sdf::Sculpt,
    center: Vec2,
    radius: f32,
    mount: Mount,
    color: Vec3,
    mark: Emblem,
) {
    const STEPS: usize = 8;
    let (front, offset) = match mount {
        Mount::Tabard { front } => (front, EMBLEM_SURFACE_OFFSET),
        Mount::Inlay => (true, 0.005),
    };
    let sign = if front { 1. } else { -1. };
    let sample = |u: Vec2| center + u * Vec2::new(sign, 1.) * radius;
    let depth: [[f32; STEPS + 1]; STEPS + 1] = std::array::from_fn(|y| {
        std::array::from_fn(|x| {
            let at = sample(Vec2::new(x as f32, y as f32) * (2. / STEPS as f32) - Vec2::ONE);
            torso_surface(form, at.x, at.y, front).z + sign * offset
        })
    });
    let project = |uv: Vec2| {
        let grid =
            ((uv + Vec2::ONE) * (STEPS as f32 * 0.5)).clamp(Vec2::ZERO, Vec2::splat(STEPS as f32));
        let x = (grid.x as usize).min(STEPS - 1);
        let y = (grid.y as usize).min(STEPS - 1);
        let row = |i: usize| depth[i][x] + (depth[i][x + 1] - depth[i][x]) * (grid.x - x as f32);
        sample(uv).extend(row(y) + (row(y + 1) - row(y)) * (grid.y - y as f32))
    };
    triangles(mark, |tri| {
        subdivide(tri, &mut |face| b.tri(face.map(project), color));
    });
}

// Split long chords consistently on both sides of a shared edge.
fn subdivide(mut tri: [Vec2; 3], emit: &mut impl FnMut([Vec2; 3])) {
    let mut longest = 0;
    let mut length = 0.;
    for i in 0..3 {
        let d = tri[i].distance_squared(tri[(i + 1) % 3]);
        if d > length {
            longest = i;
            length = d;
        }
    }
    if length <= 0.38 * 0.38 {
        emit(tri);
        return;
    }
    tri.rotate_left(longest);
    let [a, b, c] = tri;
    let mid = (a + b) * 0.5;
    subdivide([a, mid, c], emit);
    subdivide([mid, b, c], emit);
}

type Point = [i8; 2];
type Face = [Point; 3];

/// Emit counterclockwise faces on the front of a unit badge.
pub(crate) fn triangles(mark: Emblem, mut emit: impl FnMut([Vec2; 3])) {
    let mut stamp = |faces: &[Face], rotation: Vec2| {
        for face in faces {
            emit(face.map(|[x, y]| rotation.rotate(Vec2::new(x as f32, y as f32) * 0.01)));
        }
    };
    match mark {
        Emblem::Lion => stamp(LION, Vec2::X),
        Emblem::FleurDeLis => stamp(FLEUR_DE_LIS, Vec2::X),
        Emblem::OakLeaf => stamp(OAK_LEAF, Vec2::X),
        Emblem::Crown => {
            stamp(CROWN, Vec2::X);
            stamp(CROWN_BAND, Vec2::X);
        }
        Emblem::Sun => {
            // The open ring keeps the sun distinct from the solid eight-point star.
            let step = Vec2::from_angle(TAU / 24.);
            let mut a = Vec2::Y;
            for i in 0..24 {
                let b = if i == 23 { Vec2::Y } else { step.rotate(a) };
                emit([a * 0.28, a * 0.56, b * 0.56]);
                emit([a * 0.28, b * 0.56, b * 0.28]);
                if i % 2 == 0 {
                    emit([a * 0.56, b * 0.99, b * 0.56]);
                    emit([b * 0.56, b * 0.99, step.rotate(b) * 0.56]);
                }
                a = b;
            }
        }
        Emblem::Star => {
            for axis in [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y] {
                stamp(STAR, axis);
            }
        }
        Emblem::Raven => stamp(RAVEN, Vec2::X),
        Emblem::Anvil => stamp(ANVIL, Vec2::X),
        Emblem::Antlers => stamp(ANTLERS, Vec2::X),
        Emblem::Snowflake => {
            for i in 0..6 {
                stamp(FLAKE, Vec2::from_angle(i as f32 * TAU / 6.));
            }
        }
    }
}

#[rustfmt::skip]
const LION: &[Face] = faces(&cut([
    [-77, 70], [-60, 76], [-55, 86], [-39, 85], [-34, 98], [-23, 88], [-2, 91], [15, 76],
    [4, 76], [18, 52], [2, 57], [11, 32], [-6, 36], [-2, 14], [20, -4], [37, -8], [56, 4],
    [60, 24], [50, 45], [53, 65], [68, 81], [91, 84], [80, 72], [92, 59], [72, 61], [67, 49],
    [78, 25], [74, -1], [56, -17], [39, -22], [38, -40], [68, -67], [63, -93], [29, -93],
    [33, -83], [48, -76], [9, -59], [-5, -36], [-26, -40], [-18, -67], [-54, -94], [-89, -94],
    [-83, -81], [-62, -77], [-43, -61], [-55, -30], [-31, -14], [-45, 4], [-66, -11], [-80, -6],
    [-91, -12], [-93, 12], [-71, 7], [-50, 24], [-79, 29], [-94, 43], [-88, 57], [-73, 44],
    [-43, 40], [-30, 54], [-47, 62], [-72, 55],
]));

#[rustfmt::skip]
const FLEUR_DE_LIS: &[Face] = faces(&cut([
    [0, 100], [22, 72], [28, 50], [12, 2], [30, 28], [50, 46], [69, 49], [85, 41], [94, 21],
    [89, 3], [66, -15], [69, 3], [59, 14], [46, 11], [29, -11], [34, -35], [56, -43], [43, -56],
    [24, -53], [11, -39], [19, -73], [0, -99], [-19, -73], [-11, -39], [-24, -53], [-43, -56],
    [-56, -43], [-34, -35], [-29, -11], [-46, 11], [-59, 14], [-69, 3], [-66, -15], [-89, 3],
    [-94, 21], [-85, 41], [-69, 49], [-50, 46], [-30, 28], [-12, 2], [-28, 50], [-22, 72],
]));

#[rustfmt::skip]
const OAK_LEAF: &[Face] = faces(&cut([
    [0, 99], [19, 91], [25, 74], [17, 47], [40, 67], [56, 65], [65, 46], [50, 25], [24, 9],
    [53, 14], [69, 4], [65, -15], [50, -27], [23, -31], [45, -40], [42, -54], [23, -65],
    [11, -66], [10, -98], [-10, -98], [-11, -66], [-27, -64], [-46, -53], [-45, -37], [-34, -32],
    [-17, -33], [-51, -26], [-66, -12], [-66, 7], [-52, 17], [-21, 8], [-52, 34], [-58, 53],
    [-45, 67], [-30, 65], [-14, 46], [-24, 74], [-17, 91],
]));

#[rustfmt::skip]
const CROWN: &[Face] = faces(&cut([
    [-98, 54], [-54, 9], [-53, 70], [-22, 29], [0, 85], [22, 29], [53, 70], [54, 9], [98, 54],
    [74, -39], [-74, -39],
]));

#[rustfmt::skip]
const RAVEN: &[Face] = faces(&cut([
    [-98, 35], [-84, 54], [-57, 58], [-37, 78], [-11, 78], [9, 63], [16, 45], [43, 23],
    [61, -21], [94, -50], [69, -47], [94, -70], [58, -61], [15, -26], [-5, -41], [-2, -66],
    [19, -80], [-23, -80], [-16, -67], [-22, -45], [-35, -45], [-42, -67], [-30, -80],
    [-71, -80], [-56, -67], [-51, -40], [-67, -24], [-71, -7], [-59, 13], [-51, 36],
]));

#[rustfmt::skip]
const ANVIL: &[Face] = faces(&cut([
    [-98, 55], [97, 55], [97, 22], [71, 22], [65, 3], [35, -8], [35, -34], [62, -46], [67, -64],
    [-44, -64], [-40, -47], [-19, -32], [-19, -7], [-56, 1], [-80, 24],
]));

#[rustfmt::skip]
const ANTLERS: &[Face] = faces(&cut([
    [0, -79], [22, -53], [22, -26], [10, 0], [22, 28], [32, -4], [45, 8], [53, 45], [45, 83],
    [65, 64], [70, 32], [89, 64], [91, 29], [65, -8], [44, -27], [43, -44], [76, -29], [100, 4],
    [92, -35], [66, -53], [26, -71], [0, -98], [-26, -71], [-66, -53], [-92, -35], [-100, 4],
    [-76, -29], [-43, -44], [-44, -27], [-65, -8], [-91, 29], [-89, 64], [-70, 32], [-65, 64],
    [-45, 83], [-53, 45], [-45, 8], [-32, -4], [-22, 28], [-10, 0], [-22, -26], [-22, -53],
]));

#[rustfmt::skip]
const CROWN_BAND: &[Face] = faces(&cut([
    [-75, -51], [75, -51], [75, -70], [-75, -70],
]));

#[rustfmt::skip]
const FLAKE: &[Face] = faces(&cut([
    [0, 0], [-11, 20], [-11, 36], [-36, 55], [-29, 69], [-11, 55], [-11, 94], [0, 100],
    [11, 94], [11, 55], [29, 69], [36, 55], [11, 36], [11, 20],
]));

#[rustfmt::skip]
const STAR: &[Face] = faces(&cut([
    [0, 0], [0, 100], [19, 32], [54, 54], [32, 19], [100, 0],
]));

const fn cross(a: Point, b: Point, c: Point) -> i32 {
    (b[0] as i32 - a[0] as i32) * (c[1] as i32 - a[1] as i32)
        - (b[1] as i32 - a[1] as i32) * (c[0] as i32 - a[0] as i32)
}

/// Clip the shortest available ear first. Short diagonals need fewer
/// subdivisions when projected onto curved armour.
const fn cut<const N: usize>(mut path: [Point; N]) -> [Face; N] {
    let mut result = [[[0; 2]; 3]; N];
    let mut n = N;
    while n > 2 {
        let mut best = n;
        let mut shortest = i32::MAX;
        let mut i = 0;
        while i < n {
            let a = path[(i + n - 1) % n];
            let b = path[i];
            let c = path[(i + 1) % n];
            let dx = a[0] as i32 - c[0] as i32;
            let dy = a[1] as i32 - c[1] as i32;
            let length = dx * dx + dy * dy;
            if length < shortest && cross(a, b, c) < 0 {
                let mut j = (i + 2) % n;
                let end = (i + n - 1) % n;
                while j != end {
                    let p = path[j];
                    if cross(a, b, p) <= 0 && cross(b, c, p) <= 0 && cross(c, a, p) <= 0 {
                        break;
                    }
                    j = (j + 1) % n;
                }
                if j == end {
                    best = i;
                    shortest = length;
                    result[N - n] = [a, c, b];
                }
            }
            i += 1;
        }
        assert!(best < n, "invalid heraldic contour");
        n -= 1;
        while best < n {
            path[best] = path[best + 1];
            best += 1;
        }
    }
    result
}

// Stable const generics require the scratch array to retain the input length.
const fn faces<const N: usize>(storage: &[Face; N]) -> &[Face] {
    storage.split_at(N - 2).0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guard() -> Look {
        Look::with_choice(CreatureModel::Sentinel, 42, Some(Variant::default()))
    }

    #[test]
    fn partial_uniform_keeps_native_materials_and_skin_and_restores_the_same_recipe() {
        let plain = guard();
        let body = HumanoidBody::resolve(&plain);
        let styled = plain.clone().liveried(Some(Livery {
            primary: Livery::ROYAL.primary,
            ..default()
        }));
        let original = Figure::resolve(body, &plain);
        let dyed = Figure::resolve(body, &styled);
        assert_eq!(dyed.heraldry.field, rgb(Livery::ROYAL.primary.unwrap()));
        assert_ne!(original.heraldry.field, dyed.heraldry.field);
        assert_eq!(original.heraldry.edge, dyed.heraldry.edge);
        assert_eq!(original.heraldry.mark, dyed.heraldry.mark);
        assert_eq!(original.heraldry.emblem, dyed.heraldry.emblem);
        assert_eq!(original.outfit, dyed.outfit);
        assert_eq!(original.hand_color, dyed.hand_color);
        assert_eq!(original.sleeve, dyed.sleeve);
        assert_eq!(original.boot, dyed.boot);
        assert_eq!(plain.skin, styled.skin);
        let restored = styled.liveried(None);
        assert_eq!(model_key(&plain), model_key(&restored));
        assert_eq!(
            uniform(
                &guard()
                    .liveried(Some(Livery::CRIMSON))
                    .dressed(Wardrobe::Knight)
            ),
            Livery::default()
        );
    }

    #[test]
    fn gripping_does_not_invalidate_unrelated_part_sources() {
        let plain = Look::of(CreatureModel::Ghost, 42);
        let armed = plain.clone().with_grip_occupancy([true, true]);
        let key = |look: &Look, part| ModelKeys::new(look).for_part(part).to_owned();
        assert_ne!(model_key(&plain), model_key(&armed));
        for part in ["torso", "head", "arml", "forel", "legl"] {
            assert_eq!(key(&plain, part), key(&armed, part));
        }
        assert_ne!(key(&plain, "handl"), key(&armed, "handl"));
        assert_ne!(key(&plain, "handr"), key(&armed, "handr"));
    }

    #[test]
    fn each_grip_is_independent_of_the_other_and_unrelated_equipment() {
        let key = |look: &Look, part| ModelKeys::new(look).for_part(part).to_owned();
        for model in [CreatureModel::Ghost, CreatureModel::SolidGhost] {
            let bare = Look::of(model, 42);
            let right = bare.clone().with_grip_occupancy([true, false]);
            let left = bare.clone().with_grip_occupancy([false, true]);
            let both = bare.clone().with_grip_occupancy([true, true]);
            assert_ne!(key(&bare, "handr"), key(&right, "handr"));
            assert_ne!(key(&bare, "handl"), key(&left, "handl"));
            assert_eq!(key(&bare, "handr"), key(&left, "handr"));
            assert_eq!(key(&bare, "handl"), key(&right, "handl"));
            assert_eq!(key(&both, "handr"), key(&right, "handr"));
            assert_eq!(key(&both, "handl"), key(&left, "handl"));
        }
        let person = Look::with_choice(
            CreatureModel::Human,
            42,
            Some(Variant {
                woman: true,
                ..default()
            }),
        );
        let mut gloves = Equipment::default();
        gloves.select("riding-gloves").unwrap();
        let gloved = person
            .clone()
            .equipped(gloves)
            .with_grip_occupancy([false, true]);
        gloves.select("combat-boots").unwrap();
        gloves.select("hawaiian-shirt").unwrap();
        let dressed = person
            .clone()
            .equipped(gloves)
            .with_grip_occupancy([false, true]);
        assert_eq!(key(&gloved, "handl"), key(&dressed, "handl"));
        assert_eq!(key(&gloved, "handr"), key(&dressed, "handr"));
        let released = gloved.clone().with_grip_occupancy([false, false]);
        assert_eq!(key(&released, "handr"), key(&gloved, "handr"));
        assert_ne!(key(&released, "handl"), key(&gloved, "handl"));
    }

    #[test]
    fn ghost_palm_meshes_are_shared_only_when_their_own_grip_matches() {
        use super::super::test_support::joint_meshes;
        use crate::creatures::rogue_tests::spawn_one;
        let look = Look::of(CreatureModel::SolidGhost, 42);
        let (mut world, bare, mut library, mut meshes) = spawn_one(&look);
        let mut draw = |occupied| {
            let parent = world.spawn(Transform::default()).id();
            let mut queue = bevy::ecs::world::CommandQueue::default();
            let rig = spawn(
                &mut Commands::new(&mut queue, &world),
                &mut library,
                &mut meshes,
                parent,
                &look.clone().with_grip_occupancy(occupied),
            );
            queue.apply(&mut world);
            rig
        };
        let right = draw([true, false]);
        let left = draw([false, true]);
        let both = draw([true, true]);
        let surfaces =
            |rig: &Rig, joint| joint_meshes(&world, rig, &meshes, rig.joint(joint).unwrap());
        let shared = |a: &Rig, b: &Rig, joint| {
            let a = surfaces(a, joint);
            let b = surfaces(b, joint);
            assert!(!a.is_empty() && !b.is_empty());
            a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| std::ptr::eq(a.mesh, b.mesh))
        };
        for (a, b, j) in [
            (&bare, &left, J::HandR),
            (&bare, &right, J::HandL),
            (&both, &right, J::HandR),
            (&both, &left, J::HandL),
            (&bare, &both, J::Torso),
            (&bare, &both, J::Head),
        ] {
            assert!(shared(a, b, j), "{j:?} should reuse the same mesh");
        }
        for (rig, j) in [(&left, J::HandL), (&right, J::HandR)] {
            let a = surfaces(&bare, j);
            let b = surfaces(rig, j);
            assert!(!shared(&bare, rig, j));
            assert!(
                a.len() != b.len()
                    || a.iter()
                        .zip(&b)
                        .any(|(a, b)| a.mesh.create_packed_vertex_buffer_data()
                            != b.mesh.create_packed_vertex_buffer_data()),
                "closing {j:?} must change the visible palm"
            );
        }
    }

    #[test]
    fn mark_and_captured_shield_only_invalidate_participating_parts() {
        let key = |look: &Look, part| ModelKeys::new(look).for_part(part).to_owned();
        let helm = |look: &Look| head::Recipe::resolve(look).key(look);
        let first = guard().liveried(Some(Livery::CRIMSON));
        let branch = guard().liveried(Some(Livery {
            emblem: Some(Emblem::Crown),
            ..Livery::CRIMSON
        }));
        assert_ne!(key(&first, "torso"), key(&branch, "torso"));
        for part in ["arml", "handr", "leg", "shinr", "foot", "template/skirt"] {
            assert_eq!(key(&first, part), key(&branch, part));
        }
        assert_eq!(helm(&first), helm(&branch));
        assert_ne!(helm(&first), helm(&guard().liveried(Some(Livery::ROYAL))));
        let issued = |finish| {
            first.clone().equipped(Equipment {
                shield: Some(finish),
                ..default()
            })
        };
        let captured = issued(Livery::ROYAL);
        assert_eq!(key(&first, "torso"), key(&captured, "torso"));
        assert_eq!(key(&first, "handr"), key(&captured, "handr"));
        assert_ne!(key(&first, "handl"), key(&captured, "handl"));
        assert_eq!(
            key(&issued(Livery::CRIMSON), "handl"),
            key(&captured, "handl")
        );
    }

    #[test]
    fn every_fitted_hat_takes_its_own_finish_and_keeps_its_shape() {
        for kind in equipment_headwear::HeadwearKind::ALL {
            let build = |finish| {
                let mut parts = Parts::default();
                equipment_headwear::emit_dyed(&mut parts, kind, finish);
                parts
            };
            let plain = build(None);
            let dyed = build(Some(Livery::ROYAL));
            let mut changed = false;
            for (a, b) in plain.all_builders().into_iter().zip(dyed.all_builders()) {
                assert!(a.surface_triangles().eq(b.surface_triangles()), "{kind:?}");
                changed |= !a.same_pigments(b);
            }
            assert!(changed, "{kind:?} has no dyed surface");
        }
    }

    #[test]
    fn court_seal_replaces_the_lion_only_when_a_mark_is_supplied() {
        let plain = guard();
        let body = HumanoidBody::resolve(&plain);
        let figure = Figure::resolve(body, &plain);
        let plate = figure.native_plate.as_ref().unwrap();
        let build = |emblem| {
            let mut p = Parts::default();
            wedding_groom::torso(
                &mut p,
                body,
                plate,
                Vec3::ONE,
                Vec3::X,
                Livery {
                    emblem,
                    ..Livery::CRIMSON
                },
            );
            p
        };
        let original = build(None);
        let crown = build(Some(Emblem::Crown));
        let lion = build(Some(Emblem::Lion));
        assert!(
            original.metal.surface_triangles().count() > crown.metal.surface_triangles().count()
        );
        assert!(!crown
            .matte
            .surface_triangles()
            .eq(lion.matte.surface_triangles()));
    }

    #[test]
    fn embroidered_marks_face_out_and_retain_grayscale_contrast() {
        let plain = guard();
        let figure = Figure::resolve(HumanoidBody::resolve(&plain), &plain);
        let plate = figure.native_plate.as_ref().unwrap();
        for (name, dye) in Livery::PRESETS {
            let field = rgb(dye.primary.unwrap());
            let thread = ink(dye, field);
            let contrast = (field - thread).dot(Vec3::new(0.299, 0.587, 0.114)).abs();
            assert!(contrast > 0.22, "{name} contrast {contrast}");
            if dye == Livery::ARGENT {
                assert!(contrast > 0.4 && thread.z > thread.x);
            }
            for front in [true, false] {
                let mut layer = Builder::default();
                embroidered(
                    &mut layer,
                    plate,
                    Vec2::new(0., 0.277),
                    0.115,
                    Mount::Tabard { front },
                    thread,
                    dye.emblem.unwrap(),
                );
                let mut count = 0;
                for [a, b, c] in layer.surface_triangles() {
                    count += 1;
                    assert_eq!((b - a).cross(c - a).z > 0., front);
                    assert!(a.is_finite() && b.is_finite() && c.is_finite());
                }
                assert!((1..=160).contains(&count), "{name}: {count}");
            }
        }
    }

    #[test]
    fn ten_badges_remain_distinct_at_twelve_pixels_without_color() {
        let mut masks = Vec::<[bool; 144]>::new();
        for mark in Emblem::ALL {
            let mut mask = [false; 144];
            let mut count = 0;
            triangles(mark, |[a, b, c]| {
                count += 1;
                assert!((b - a).perp_dot(c - a) > 0.);
                for v in [a, b, c] {
                    assert!(v.abs().max_element() <= 1.0001);
                }
                for (i, filled) in mask.iter_mut().enumerate() {
                    let p = (Vec2::new((i % 12) as f32, (i / 12) as f32) - Vec2::splat(5.5)) / 6.;
                    *filled |= (b - a).perp_dot(p - a) >= 0.
                        && (c - b).perp_dot(p - b) >= 0.
                        && (a - c).perp_dot(p - c) >= 0.;
                }
            });
            assert!(count <= 80);
            assert!(mask.iter().filter(|&&v| v).count() >= 20);
            for other in &masks {
                assert!(mask.iter().zip(other).filter(|(a, b)| a != b).count() >= 10);
            }
            masks.push(mask);
        }
    }
}
