//! A disclosed form selects a construction recipe. Style selects reusable
//! anatomy, tailoring and gait. Neither determines gameplay species or gear.
use super::*;
use CreatureModel::*;

pub(super) const COIL: f32 = 0.443;
pub(super) const SMALL_FOLK: f32 = 0.76;
pub(super) const LEGS: [(J, J); 8] = [
    (J::Crawl0, J::Knee0),
    (J::Crawl1, J::Knee1),
    (J::Crawl2, J::Knee2),
    (J::Crawl3, J::Knee3),
    (J::Crawl4, J::Knee4),
    (J::Crawl5, J::Knee5),
    (J::Crawl6, J::Knee6),
    (J::Crawl7, J::Knee7),
];
/// The same chain dimensions drive mesh construction and stance targets.
pub(super) struct Leg {
    pub root: Vec3,
    pub bend: Vec3,
    pub foot: Vec3,
    pub side: f32,
}
pub(super) fn legs(model: CreatureModel) -> impl Iterator<Item = (usize, J, J, Leg)> {
    let pairs = if matches!(model, Spider | Drider) {
        4
    } else {
        3
    };
    LEGS[..2 * pairs]
        .iter()
        .enumerate()
        .map(move |(i, &(hip, knee))| {
            let side = if i % 2 == 0 { 1. } else { -1. };
            let f = 1. - 2. * (i / 2) as f32 / (pairs - 1) as f32;
            (
                i,
                hip,
                knee,
                Leg {
                    root: Vec3::new(0.18 * side, 0., f * 0.195 - 0.02),
                    bend: Vec3::new(side * (0.49 - 0.13 * f.abs()), 0.22, 0.29 * f),
                    foot: Vec3::new(side * 0.181, -0.624, 0.208 * f),
                    side,
                },
            )
        })
}

pub(super) fn airborne(m: CreatureModel) -> bool {
    matches!(m, Fly | Firefly)
}
pub(super) struct Design {
    pub plan: Plan,
    pub style: Style,
    pub scale: f32,
    pub stride: f32,
    pub hunch: f32,
    pub skin: Vec3,
    pub cloth: Vec3,
    pub trim: Vec3,
    pub eyes: Option<Accent>,
}
fn rgb(n: u32) -> Vec3 {
    Vec3::new((n >> 16) as f32, ((n >> 8) & 255) as f32, (n & 255) as f32) / 255.
}
pub(super) fn design(m: CreatureModel) -> Option<Design> {
    let (plan, style, scale, stride, hunch, skin, cloth, trim, eyes) = match m {
        Beetle => (
            Plan::Arthropod,
            Style::Common,
            0.94,
            1.45,
            0.,
            0x603b2b,
            0x352024,
            0xc88544,
            None,
        ),
        Spider => (
            Plan::Arthropod,
            Style::Common,
            1.05,
            1.6,
            0.,
            0x47242a,
            0x23141b,
            0xc16836,
            None,
        ),
        Fly => (
            Plan::Arthropod,
            Style::Common,
            0.71,
            1.4,
            0.,
            0x284553,
            0x18162a,
            0xe1a35d,
            None,
        ),
        Firefly => (
            Plan::Arthropod,
            Style::Common,
            0.65,
            1.5,
            0.,
            0x552925,
            0x291823,
            0xffb53c,
            None,
        ),
        MagicEye => (
            Plan::Floater,
            Style::Wisp,
            1.,
            1.,
            0.,
            0x742749,
            0xe48b52,
            0xffca5e,
            None,
        ),
        Tentacle => (
            Plan::Rooted,
            Style::Flytrap,
            1.1,
            1.,
            0.,
            0x557733,
            0xc7bb6c,
            0xd4a744,
            None,
        ),
        Hellhound => (
            Plan::Quadruped,
            Style::Griffin,
            1.15,
            1.,
            0.,
            0x7b3021,
            0x421c24,
            0xff9139,
            Some(Accent::Ember),
        ),
        DragonWhelp => (
            Plan::Quadruped,
            Style::Dragon,
            0.77,
            1.35,
            0.,
            0xe25d27,
            0xffc975,
            0xb83721,
            Some(Accent::Amber),
        ),
        BileDemon => (
            Plan::Biped,
            Style::Troll,
            1.29,
            0.72,
            0.22,
            0xcc502c,
            0x682f20,
            0xe5a442,
            Some(Accent::Amber),
        ),
        DarkAngel => (
            Plan::Biped,
            Style::Sentinel,
            1.12,
            0.88,
            0.,
            0x806781,
            0x801525,
            0xb7935d,
            Some(Accent::Ember),
        ),
        DarkElf => (
            Plan::Biped,
            Style::Scout,
            1.,
            1.05,
            0.,
            0xb9aaa3,
            0x49352b,
            0xa2784d,
            None,
        ),
        Drider => (
            Plan::Biped,
            Style::Common,
            1.03,
            1.15,
            0.,
            0xbe7545,
            0x4f2730,
            0xe4a250,
            None,
        ),
        Fairy => (
            Plan::Biped,
            Style::Common,
            SMALL_FOLK,
            1.25,
            0.,
            0xefbb80,
            0x607f34,
            0xffcd65,
            None,
        ),
        Giant => (
            Plan::Biped,
            Style::Common,
            1.,
            0.57,
            0.035,
            0xd88958,
            0x723622,
            0xe1ac6e,
            None,
        ),
        Goblin => (
            Plan::Biped,
            Style::Common,
            SMALL_FOLK,
            1.25,
            0.13,
            0x8eaf30,
            0x633b28,
            0xd8aa56,
            None,
        ),
        HornedReaper => (
            Plan::Biped,
            Style::Sentinel,
            1.24,
            0.81,
            0.05,
            0xc93726,
            0x941e17,
            0xe89a4b,
            Some(Accent::Amber),
        ),
        Imp => (
            Plan::Biped,
            Style::Common,
            0.72,
            1.45,
            0.18,
            0xb7663b,
            0x6b4327,
            0xe5b471,
            None,
        ),
        MagicColossus => (
            Plan::Biped,
            Style::Guardian,
            1.41,
            0.72,
            0.,
            0xbda683,
            0x8e7959,
            0xeac466,
            Some(Accent::Violet),
        ),
        Salamander => (
            Plan::Biped,
            Style::Common,
            1.,
            1.12,
            0.19,
            0x994834,
            0x72392e,
            0xe0aa6a,
            None,
        ),
        Skeleton => (
            Plan::Biped,
            Style::Common,
            1.,
            1.08,
            0.04,
            0xe6cd9d,
            0x49342b,
            0xb0905a,
            None,
        ),
        _ => return None,
    };
    Some(Design {
        plan,
        style,
        scale,
        stride,
        hunch,
        skin: rgb(skin),
        cloth: rgb(cloth),
        trim: rgb(trim),
        eyes,
    })
}
pub(super) fn traits(l: &mut Look) {
    match l.model {
        Skeleton | MagicEye | MagicColossus | Tentacle | BileDemon => {
            l.v.woman = false;
            l.v.beard = false;
        }
        Giant => {
            l.v.build = 2;
            l.v.beard = !l.v.woman;
        }
        DarkElf | Imp | Goblin | Salamander | Fairy | Drider | DarkAngel | HornedReaper
        | Unicorn | DragonWhelp | Hellhound | Fly | Firefly | Beetle | Spider => l.v.beard = false,
        _ => {}
    }
}
pub(super) fn finish(l: &mut Look) {
    if l.model == Unicorn {
        l.skin = rgb(0xffefce) * (0.97 + 0.03 * l.v.shade_f());
        l.cloth = rgb(0xf3ca92);
        l.trim = GILT;
        l.eyes = None;
        l.aura = Some(Accent::Gold);
    }
    if let Some(recipe) = design(l.model) {
        l.skin = recipe.skin * (1. + 0.08 * l.v.shade_f());
        l.cloth = recipe.cloth * (0.94 + 0.04 * l.v.pattern as f32);
        l.trim = recipe.trim;
    }
    if l.model == Giant {
        l.scale = 3. / (1.85 * BODY_SCALE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dungeon_assigned_bodies_match_the_paired_studies() {
        for model in [
            Beetle,
            Spider,
            Fly,
            Firefly,
            Unicorn,
            DragonWhelp,
            Hellhound,
            DarkAngel,
            DarkElf,
            Drider,
            Fairy,
            Giant,
            Goblin,
            HornedReaper,
            Imp,
            Salamander,
        ] {
            let male = Look::observed(model, 7, Some(AppearanceGender::Male));
            let female = Look::observed(model, 7, Some(AppearanceGender::Female));
            assert!(!male.v.woman && female.v.woman, "{model:?}");
            assert_ne!(male.key, female.key);
        }
    }
    #[test]
    fn dungeon_scales_and_identity() {
        for seed in 0..12 {
            let demon = Look::of(BileDemon, seed);
            assert!(!demon.v.woman && !demon.v.beard);
            let giant = Look::of(Giant, seed);
            assert!((giant.height() - 3.).abs() < 0.0001);
            for model in [Fairy, Goblin] {
                let l = Look::of(model, seed);
                assert_eq!(l.scale, Look::of(Leprechaun, seed).scale);
                assert!(l.dresses() && l.supports_carriage() && l.supports_livery());
                assert_eq!(
                    l.clone()
                        .dressed(Wardrobe::Ranger)
                        .dressed(Wardrobe::Native)
                        .key,
                    l.key
                );
            }
        }
        assert_ne!(Look::of(Unicorn, 3).skin, Look::of(BlackUnicorn, 3).skin);
    }
    #[test]
    fn dungeon_skeleton_mounts_a_removable_shield_on_the_bone_hand() {
        let bare = Look::of(Skeleton, 9);
        let armed = bare.clone().equipped(Equipment {
            shield: Some(tor_protocol::livery::Livery::ROYAL),
            ..default()
        });
        let (world, rig, _, _) = super::super::rogue_tests::spawn_one(&armed);
        let mount = rig.shield.expect("equipped shield must be visible");
        assert_eq!(
            world.get::<ChildOf>(mount).unwrap().parent(),
            rig.joint(J::HandL).unwrap()
        );
        assert!(super::super::rogue_tests::spawn_one(&bare)
            .1
            .shield
            .is_none());
    }
    #[test]
    fn skeleton_uncovered_anatomy_survives_independent_equipment() {
        use bevy::mesh::VertexAttributeValues;
        let own_points = |world: &World, rig: &Rig, meshes: &Assets<Mesh>, joint: J| {
            let entity = rig.joint(joint).expect("articulated skeleton");
            // The ordinary palm is attached one level below its wrist
            // socket, while the original bone digits are directly attached.
            // No shield or held prop participates in this fixture.
            if matches!(joint, J::HandL | J::HandR) {
                let points = super::super::rogue_tests::points_under(world, meshes, entity);
                assert!(!points.is_empty(), "{joint:?}: actual hand surface");
                return points;
            }
            let mut points = Vec::new();
            for child in world.get::<Children>(entity).unwrap().iter() {
                // A free-sheet cloak may itself be a direct mesh child of
                // the torso. Compare the owning anatomical surface, not
                // the additional independently animated drape.
                if rig.drapes.iter().any(|(drape, _)| *drape == child) {
                    continue;
                }
                let Some(mesh) = world.get::<Mesh3d>(child).and_then(|m| meshes.get(&m.0)) else {
                    continue;
                };
                let Some(VertexAttributeValues::Float32x3(vertices)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("native skeletal vertex positions");
                };
                let transform = world.get::<Transform>(child).unwrap().compute_affine();
                points.extend(
                    vertices
                        .iter()
                        .map(|&v| transform.transform_point3(Vec3::from(v))),
                );
            }
            assert!(!points.is_empty(), "{joint:?}: actual joint mesh");
            points
        };
        let all = [
            J::Hips,
            J::Torso,
            J::ArmL,
            J::ArmR,
            J::ForeL,
            J::ForeR,
            J::HandL,
            J::HandR,
            J::LegL,
            J::LegR,
            J::ShinL,
            J::ShinR,
            J::FootL,
            J::FootR,
        ];
        let mut failures = Vec::new();
        for woman in [false, true] {
            for build in 0..=2 {
                let look = Look::with_choice(
                    Skeleton,
                    42,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let (mut world, rig, mut library, mut meshes) =
                    super::super::rogue_tests::spawn_one(&look);
                let original = all.map(|joint| own_points(&world, &rig, &meshes, joint));
                let mut draw = |look: &Look, world: &mut World, meshes: &mut Assets<Mesh>| {
                    let parent = world.spawn(Transform::default()).id();
                    let mut queue = bevy::ecs::world::CommandQueue::default();
                    let rig = super::super::geometry::spawn(
                        &mut Commands::new(&mut queue, world),
                        &mut library,
                        meshes,
                        parent,
                        look,
                    );
                    queue.apply(world);
                    rig
                };
                for (name, covered) in [
                    ("cloak", &[][..]),
                    (
                        "riding-gloves",
                        &[J::ForeL, J::ForeR, J::HandL, J::HandR][..],
                    ),
                    (
                        "riding-boots",
                        &[J::ShinL, J::ShinR, J::FootL, J::FootR][..],
                    ),
                    ("t-shirt", &[J::Torso, J::ArmL, J::ArmR][..]),
                    (
                        "chain-mail",
                        &[J::Torso, J::Hips, J::ArmL, J::ArmR, J::ForeL, J::ForeR][..],
                    ),
                    (
                        "plate-mail",
                        &[
                            J::Torso,
                            J::Hips,
                            J::ArmL,
                            J::ArmR,
                            J::ForeL,
                            J::ForeR,
                            J::LegL,
                            J::LegR,
                            J::ShinL,
                            J::ShinR,
                        ][..],
                    ),
                ] {
                    let mut equipment = Equipment::default();
                    equipment.select(name).unwrap();
                    let equipped = look.clone().equipped(equipment);
                    let worn_rig = draw(&equipped, &mut world, &mut meshes);
                    assert_eq!(rig.rest, worn_rig.rest, "{name}: skeleton joint anchors");
                    // Non-vacuity: the requested piece must produce geometry
                    // in its own region, not merely leave the bones unchanged.
                    if name == "cloak" {
                        let (drape, _) = worn_rig
                            .drapes
                            .iter()
                            .find(|(_, d)| *d == Drape::Cloak)
                            .expect("equipped cloak has an articulated drape");
                        assert!(
                            !super::super::rogue_tests::points_under(&world, &meshes, *drape)
                                .is_empty()
                        );
                    } else {
                        let owner = match name {
                            "riding-gloves" => J::HandL,
                            "riding-boots" => J::FootL,
                            _ => J::Torso,
                        };
                        assert_ne!(
                            own_points(&world, &rig, &meshes, owner),
                            own_points(&world, &worn_rig, &meshes, owner),
                            "{name}: actual gear occupies its own region",
                        );
                    }
                    for (index, joint) in all.into_iter().enumerate() {
                        if covered.contains(&joint) {
                            continue;
                        }
                        if original[index] != own_points(&world, &worn_rig, &meshes, joint) {
                            failures.push((woman, build, name, joint));
                        }
                    }
                    let restored = draw(&look, &mut world, &mut meshes);
                    assert_eq!(restored.rest, rig.rest);
                    for (index, joint) in all.into_iter().enumerate() {
                        assert_eq!(
                            original[index],
                            own_points(&world, &restored, &meshes, joint),
                            "{name}: native region {joint:?} restored from warm cache"
                        );
                    }
                }
            }
        }
        assert!(
            failures.is_empty(),
            "uncovered skeletal geometry changed: {failures:?}"
        );
    }

    #[test]
    fn dungeon_expression_joints_follow_visible_eye_coverage() {
        for model in [Goblin, BileDemon, Imp, Drider, DarkElf] {
            let native = Look::of(model, 31);
            let assert_visible = |look: &Look, visible: bool| {
                let (_, rig, _, _) = super::super::rogue_tests::spawn_one(look);
                for joint in [J::BrowL, J::BrowR, J::Lids] {
                    assert_eq!(rig.joint(joint).is_some(), visible, "{model:?} {joint:?}");
                }
            };
            assert_visible(&native, true);
            for (name, visible) in [("helm", false), ("visored-helmet", true), ("fedora", true)] {
                let mut gear = Equipment::default();
                gear.select(name).unwrap();
                let wearing = native.clone().equipped(gear);
                assert_visible(&wearing, visible);
                assert_visible(&wearing.equipped(Equipment::default()), true);
            }
        }
    }

    #[test]
    fn dungeon_rigs_have_their_articulated_parts() {
        for (m, parts) in [
            (Beetle, &[J::Knee5][..]),
            (BileDemon, &[J::Head, J::HandR][..]),
            (DarkAngel, &[J::WingL, J::HandL][..]),
            (DarkElf, &[J::Head, J::HandR][..]),
            (DragonWhelp, &[J::Jaw, J::WingR][..]),
            (Drider, &[J::Knee7, J::HandR][..]),
            (Fairy, &[J::WingR, J::HandR][..]),
            (Firefly, &[J::WingL, J::Knee5][..]),
            (Fly, &[J::WingR, J::Knee5][..]),
            (Giant, &[J::Head, J::HandR][..]),
            (Goblin, &[J::Head, J::HandR][..]),
            (Hellhound, &[J::SecondHead, J::SecondJaw][..]),
            (HornedReaper, &[J::Head, J::HandR][..]),
            (Imp, &[J::Head, J::HandR][..]),
            (MagicColossus, &[J::Head, J::HandR][..]),
            (MagicEye, &[J::Core, J::Crawl7][..]),
            (Salamander, &[J::Tail, J::HandL][..]),
            (Skeleton, &[J::Head, J::HandR][..]),
            (Spider, &[J::Knee7][..]),
            (Tentacle, &[J::Tail, J::Neck][..]),
            (Unicorn, &[J::HoofFL][..]),
        ] {
            let look = Look::of(m, 7);
            let (mut world, rig, _, _) = super::super::rogue_tests::spawn_one(&look);
            assert!(
                world
                    .query_filtered::<Entity, With<BodySurface>>()
                    .iter(&world)
                    .count()
                    > 0
            );
            for &part in parts {
                assert!(rig.joint(part).is_some(), "{m:?}");
            }
        }
    }
}

#[cfg(test)]
#[test]
fn dungeon_gear_and_livery_are_reversible() {
    use tor_protocol::livery::Livery;
    for model in [
        Giant,
        DarkElf,
        DarkAngel,
        Imp,
        HornedReaper,
        BileDemon,
        Drider,
        Fairy,
        Goblin,
        Salamander,
        Skeleton,
    ] {
        let native = Look::of(model, 21);
        let dyed = native.clone().liveried(Some(Livery::ROYAL));
        assert_ne!(native.key, dyed.key);
        let gear = Equipment {
            body: Some(outfit::BodyItem::RingMail),
            ..default()
        };
        let equipped = dyed.clone().equipped(gear);
        assert_eq!(equipped.equipment(), gear);
        assert_eq!(equipped.skin, native.skin);
        assert_ne!(dyed.key, equipped.key);
        let restored = equipped.equipped(default()).liveried(None);
        assert_eq!(restored.key, native.key);
    }
}
