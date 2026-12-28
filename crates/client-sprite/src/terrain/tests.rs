//! Exercise the disclosed projection and painted sprites together.
use super::*;
use crate::tests::view;
use tor_protocol::{
    AtmosphereMixView, AtmosphereView, DecorationCoverage, DecorationRuleView, FaceOverrideView,
    FaceSelector, Position,
};

fn floor() -> CellView {
    CellView {
        key: "stair landing".into(),
        position: Position { x: 1, y: 0, z: -1 },
        wall: true,
        visible_faces: 1 << 5,
        lit: true,
        face_overrides: vec![],
        material: String::new(),
        style: None,
        object_presentation: None,
        asset: None,
        place_hint: false,
        door: None,
        trap: None,
        stairs_up: false,
        stairs_down: false,
    }
}

fn surface(name: &str) -> AtmosphereView {
    AtmosphereView {
        surface: Some(name.into()),
        ..Default::default()
    }
}

fn mixed(a: &str, b: &str, weight: u8, style: &str) -> AtmosphereView {
    AtmosphereView {
        mix: Some(AtmosphereMixView {
            secondary_surface: b.into(),
            secondary_form: None,
            weight,
            style: Some(style.into()),
        }),
        ..surface(a)
    }
}

fn differing(a: &Tile, b: &Tile) -> usize {
    a.0.iter().zip(&b.0).filter(|(x, y)| x != y).count()
}

#[test]
fn ground_is_opaque_and_attached_to_disclosed_identity_across_moves() {
    let mut scene = view();
    scene.atmosphere = Some(surface("stone.ashlar"));
    let mut cell = floor();
    let image = ground(&scene, &cell, false, 0, 0);
    assert!(image.0.iter().all(|&px| (1..=0xffffff).contains(&px)));
    cell.position.x -= 1;
    assert_eq!(image, ground(&scene, &cell, false, 0, 0));
    cell.key = "another slab".into();
    assert!(differing(&image, &ground(&scene, &cell, false, 0, 0)) >= 20);
    scene.atmosphere = Some(surface("stone.ashlar.old"));
    let old = ground(&scene, &cell, false, 0, 0);
    scene.atmosphere = Some(surface("stone.ashlar"));
    assert_eq!(old, ground(&scene, &cell, false, 0, 0));
}

#[test]
fn mixed_materials_are_local_order_independent_and_weighted() {
    let mut scene = view();
    let cell = floor();
    let mut paint = |style| {
        scene.atmosphere = Some(style);
        ground(&scene, &cell, false, 0, 0)
    };
    let (a, b) = ("stone.basalt", "ice.glacial");
    let basalt = paint(surface(a));
    let ice = paint(surface(b));
    let mut patterns = Vec::new();
    for style in ["veined", "encrusted", "ruined", "layered"] {
        let mut prev = 0;
        for w in [1, 20, 50, 80, 99] {
            let sprite = paint(mixed(a, b, w, style));
            assert_eq!(sprite, paint(mixed(b, a, 100 - w, style)));
            let exposed = differing(&sprite, &basalt);
            assert!(exposed > prev && differing(&sprite, &ice) > 0);
            prev = exposed;
            if w == 50 {
                assert!((350..=720).contains(&exposed));
                assert!(!patterns.contains(&sprite));
                patterns.push(sprite);
            }
        }
    }
    assert_eq!(paint(mixed(a, a, 15, "auto")), basalt);
    assert_eq!(
        paint(mixed(a, b, 35, "auto")),
        paint(mixed(a, b, 35, "encrusted"))
    );
}

#[test]
fn a_visible_face_uses_its_style_and_never_borrows_another_rooms_weather() {
    let mut scene = view();
    let mut cell = floor();
    let base = ground(&scene, &cell, false, 0, 0);
    scene.atmosphere = Some(surface("stone.obsidian"));
    scene.cell_styles = vec![surface("stone.geode"), surface("wood")];
    assert_eq!(base, ground(&scene, &cell, false, 0, 0));
    cell.style = Some(1);
    let wood = ground(&scene, &cell, false, 0, 0);
    cell.face_overrides = vec![FaceOverrideView {
        face: 5,
        style: Some(0),
        ..Default::default()
    }];
    let geode = ground(&scene, &cell, false, 0, 0);
    assert!(differing(&geode, &wood) > 700);
    cell.face_overrides.clear();
    cell.style = Some(0);
    assert_eq!(geode, ground(&scene, &cell, false, 0, 0));
    cell.lit = false;
    assert_eq!(ground(&scene, &cell, false, 0, 0), remembered(false, 0));
}

#[test]
fn visible_wall_faces_keep_independent_style_and_authored_details() {
    let mut scene = view();
    scene.cell_styles = vec![surface("stone"), surface("ice")];
    let mut cell = floor();
    cell.visible_faces = 1 << 3;
    cell.style = Some(0);
    let south = ground(&scene, &cell, true, 0, 0);
    cell.visible_faces |= 1;
    cell.face_overrides = vec![FaceOverrideView {
        face: 0,
        style: Some(1),
        ..Default::default()
    }];
    let split = ground(&scene, &cell, true, 0, 0);
    assert!((10..950).contains(&differing(&south, &split)));
    cell.face_overrides.push(FaceOverrideView {
        face: 3,
        marks: vec!["relief.spiral".into()],
        ..Default::default()
    });
    assert_ne!(split, ground(&scene, &cell, true, 0, 0));
    cell.lit = false;
    assert_eq!(ground(&scene, &cell, true, 0, 0), remembered(true, 0));
}

#[test]
fn face_marks_match_shared_placement_and_allow_suppression() {
    let mut scene = view();
    scene.atmosphere = Some(AtmosphereView {
        gravity: Some([0, 0, -1]),
        decorations: vec![DecorationRuleView {
            id: "druse".into(),
            pattern: "formation.amethyst".into(),
            coverage: DecorationCoverage::Moderate,
            on: FaceSelector::Support,
            tone: None,
        }],
        ..surface("stone")
    });
    let mut seen = [false; 2];
    for n in 0..12 {
        let mut cell = floor();
        cell.key = format!("vein-{n}");
        let face = tor_client_common::atmosphere::resolve_face(&cell, 5, scene.atmosphere.as_ref());
        let decorated = !face.marks.is_empty();
        seen[usize::from(decorated)] = true;
        let original = ground(&scene, &cell, false, 0, 0);
        cell.face_overrides.push(FaceOverrideView {
            face: 5,
            suppress_procedural: true,
            ..Default::default()
        });
        let bare = ground(&scene, &cell, false, 0, 0);
        assert_eq!(original != bare, decorated);
        cell.face_overrides[0].marks = vec!["formation.amethyst".into()];
        assert_ne!(bare, ground(&scene, &cell, false, 0, 0));
    }
    assert_eq!(seen, [true, true]);
}

#[test]
fn cardinal_neighbors_shape_wall_joins_and_floor_occlusion() {
    let scene = view();
    for wall in [false, true] {
        let cell = floor();
        let images: Vec<_> = (0..16).map(|n| ground(&scene, &cell, wall, n, 0)).collect();
        for (i, tile) in images.iter().enumerate() {
            assert!(!images[..i].contains(tile));
        }
    }
}

#[test]
fn water_glints_loop_without_repainting_the_entire_floor() {
    let mut scene = view();
    scene.atmosphere = Some(surface("stone.waterworn"));
    let cell = floor();
    let at = |f| ground(&scene, &cell, false, 0, f);
    assert_eq!(at(0), at(4));
    assert!((1..128).contains(&differing(&at(0), &at(1))));
}

#[test]
fn a_floor_grate_leaves_the_brickwork_visible_around_it() {
    let mut v = view();
    v.atmosphere = Some(surface("stone.sewer_brick"));
    let mut cell = floor();
    let bare = ground(&v, &cell, false, 0, 0);
    cell.face_overrides = vec![FaceOverrideView {
        face: 5,
        marks: vec!["relief.grate".into()],
        ..Default::default()
    }];
    let marked = ground(&v, &cell, false, 0, 0);
    assert!((40..240).contains(&differing(&bare, &marked)));
    assert_eq!(&marked.0[..9 * 32], &bare.0[..9 * 32]);
    assert_eq!(&marked.0[23 * 32..], &bare.0[23 * 32..]);
}

#[test]
fn travel_sprites_keep_the_floor_visible_and_distinguish_state_and_direction() {
    let closed = door(false);
    let open = door(true);
    assert_ne!(closed.0[16 * 32 + 16], 0);
    assert_eq!(open.0[16 * 32 + 16], 0);
    assert!(differing(&closed, &open) > 200);
    assert!(differing(&stairs(false), &stairs(true)) > 200);
    for tile in [open, closed, stairs(true), stairs(false)] {
        assert!(tile.0.contains(&0));
        assert!(tile.0.iter().filter(|&&p| p != 0).count() > 100);
    }
}

#[test]
fn authored_mark_suppression_still_matters_on_matching_materials() {
    let mut scene = view();
    for (name, pattern) in [
        ("stone.fungal", "cover.growth"),
        ("stone.limestone", "relief.flowstone"),
        ("stone.basalt", "relief.columns"),
        ("stone.sandstone", "relief.strata_ledge"),
        ("earth.rootbound", "relief.roots"),
        ("metal", "relief.rivets"),
    ] {
        let area = AtmosphereView {
            gravity: Some([0, 0, -1]),
            decorations: vec![DecorationRuleView {
                id: "ridges".into(),
                pattern: pattern.into(),
                coverage: DecorationCoverage::Dense,
                on: FaceSelector::Lateral,
                tone: None,
            }],
            ..surface(name)
        };
        let mut cell = floor();
        cell.visible_faces = 1 << 3;
        assert!(
            !tor_client_common::atmosphere::resolve_face(&cell, 3, Some(&area))
                .marks
                .is_empty()
        );
        scene.atmosphere = Some(area);
        let marked = ground(&scene, &cell, true, 10, 0);
        cell.face_overrides = vec![FaceOverrideView {
            face: 3,
            suppress_procedural: true,
            ..Default::default()
        }];
        let suppressed = ground(&scene, &cell, true, 10, 0);
        assert!(differing(&marked, &suppressed) > 2, "{name}: {pattern}");
    }
}

#[test]
fn contiguous_mixes_keep_integer_percentages_and_vary_the_contact_per_cell() {
    let mut scene = view();
    let mut cell = floor();
    let mut shapes = std::collections::BTreeSet::new();
    let mut paint = |cell: &CellView, style| {
        scene.atmosphere = Some(style);
        ground(&scene, cell, false, 0, 0)
    };
    let (a, b) = ("stone.basalt", "ice.glacial");
    let basalt = paint(&cell, surface(a));
    for percent in 1..=99 {
        let texture = paint(&cell, mixed(a, b, percent, "auto"));
        assert_eq!(
            differing(&texture, &basalt),
            (1024 * usize::from(percent) + 50) / 100
        );
    }
    for x in 0..64 {
        cell.key = format!("bank-{x}");
        let base = paint(&cell, surface(a));
        let mix = paint(&cell, mixed(a, b, 50, "layered"));
        shapes.insert(
            base.0
                .iter()
                .zip(&mix.0)
                .map(|(a, b)| a != b)
                .collect::<Vec<_>>(),
        );
    }
    assert!(shapes.len() >= 12, "Only {} distinct banks", shapes.len());
}

#[test]
fn every_gallery_pair_has_distinct_opaque_masonry_and_paving() {
    let samples = gallery();
    assert_eq!(samples.len(), 2 * (stone::SAMPLES.len() + 6));
    for (i, pair) in samples.as_chunks::<2>().0.iter().enumerate() {
        assert_eq!(pair[0].0, pair[1].0);
        assert!(differing(&pair[0].1, &pair[1].1) > 500, "{}", pair[0].0);
        for (_, tile) in pair {
            assert!(!tile.0.contains(&0));
            assert!(!samples[..2 * i].iter().any(|(_, other)| other == tile));
        }
    }
}

#[test]
fn dotted_surface_form_finish_and_effect_use_known_ancestors() {
    let mut scene = view();
    let cell = floor();
    let mut sample = |tail: &str| {
        scene.atmosphere = Some(AtmosphereView {
            surface: Some(format!("stone.limestone{tail}")),
            form: Some(format!("shell.coursed{tail}")),
            finish: Some(format!("finish.frosted{tail}")),
            effect: Some(format!("effect.haze{tail}")),
            tone: Some(format!("slate{tail}")),
            ..Default::default()
        });
        ground(&scene, &cell, false, 0, 0)
    };
    let known = sample("");
    let descendant = sample(".ruined");
    assert_eq!(differing(&known, &descendant), 0);
}

#[test]
fn floor_incisions_leave_the_slab_visible() {
    let mut scene = view();
    scene.atmosphere = Some(surface("stone.ashlar"));
    let mut cell = floor();
    let plain = ground(&scene, &cell, false, 0, 0);
    cell.face_overrides = vec![FaceOverrideView {
        face: 5,
        marks: vec!["relief.incised".into()],
        ..Default::default()
    }];
    let engraved = ground(&scene, &cell, false, 0, 0);
    assert!((24..260).contains(&differing(&plain, &engraved)));
}

#[test]
fn a_pillar_displays_each_exposed_side_nearest_its_edge() {
    let mut scene = view();
    scene.cell_styles = ["wood", "metal", "stone.fungal", "ice"]
        .map(surface)
        .to_vec();
    let mut cell = floor();
    cell.visible_faces = 0b1111;
    cell.face_overrides = (0..4)
        .map(|face| FaceOverrideView {
            face,
            style: Some(face),
            ..Default::default()
        })
        .collect();
    let pillar = ground(&scene, &cell, true, 0, 0);
    for (f, x, y) in [(0, 3, 12), (1, 28, 12), (2, 13, 4), (3, 18, 28)] {
        let mut single = floor();
        single.visible_faces = 1 << f;
        single.style = Some(f);
        let reference = ground(&scene, &single, true, 0, 0);
        let i = y * 32 + x;
        assert_eq!(pillar.0[i], reference.0[i], "face {f}");
    }
}

#[test]
fn a_second_visible_face_receives_its_own_procedural_marks() {
    let mut scene = view();
    let mut cell = floor();
    cell.visible_faces = (1 << 3) | 1;
    let bare = ground(&scene, &cell, true, 0, 0);
    scene.atmosphere = Some(AtmosphereView {
        decorations: vec![DecorationRuleView {
            id: "stone".into(),
            pattern: "relief.grate".into(),
            coverage: DecorationCoverage::Dense,
            on: FaceSelector::NegX,
            tone: None,
        }],
        ..surface("stone")
    });
    let faces = tor_client_common::atmosphere::visible_faces(&cell, scene.atmosphere.as_ref());
    assert_eq!(faces.map(|f| f.marks.len()).collect::<Vec<_>>(), [1, 0]);
    let marked = ground(&scene, &cell, true, 0, 0);
    assert!(differing(&bare, &marked) > 20);
    cell.visible_faces = 1 << 3;
    assert_eq!(bare, ground(&scene, &cell, true, 0, 0));
}

#[test]
fn dark_memory_does_not_invent_decorations_or_live_materials() {
    for wall in [true, false] {
        let silhouette = remembered(wall, 0);
        let palette = silhouette
            .0
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>();
        assert!(!palette.contains(&0));
        assert!(palette.len() <= 6);
    }
    assert_ne!(remembered(false, 0), remembered(true, 0));
}

#[test]
fn disclosed_material_and_form_pairs_reach_each_illustrated_family() {
    let mut scene = view();
    let mut cell = floor();
    cell.visible_faces |= 1 << 3;
    let mut pictures = std::collections::BTreeSet::new();
    for (name, form) in [
        ("stone", "shell.coursed"),
        ("stone", "shell.cut"),
        ("stone", "shell.sculpted"),
        ("stone.limestone", "shell.coursed"),
        ("stone.limestone", "shell.sculpted"),
        ("stone.ashlar", "shell.coursed"),
        ("stone.ruin_slate", "shell.coursed"),
        ("stone.megalith", "shell.coursed"),
        ("stone.granite", "shell.coursed"),
        ("stone.basalt", "shell.sculpted"),
        ("stone.sandstone", "shell.sculpted"),
        ("stone.sewer_brick", "shell.coursed"),
        ("stone.fungal", "shell.sculpted"),
        ("stone.waterworn", "shell.sculpted"),
        ("stone.geode", "shell.sculpted"),
        ("stone.talus", "shell.sculpted"),
        ("stone.sinter", "shell.sculpted"),
        ("stone.obsidian", "shell.cut"),
        ("earth.rootbound", "shell.coursed"),
        ("earth.clay", "shell.packed"),
        ("wood.timber", "shell.planked"),
        ("metal.iron", "shell.coursed"),
        ("plaster", "shell.coursed"),
        ("ice.glacial", "shell.sculpted"),
    ] {
        scene.atmosphere = Some(AtmosphereView {
            form: Some(form.into()),
            ..surface(name)
        });
        let wall = ground(&scene, &cell, true, 10, 0);
        let floor = ground(&scene, &cell, false, 0, 0);
        assert!(pictures.insert((wall.0, floor.0)), "{name}, {form}");
    }
    scene.atmosphere = Some(AtmosphereView {
        effect: Some("effect.haze".into()),
        ..surface("stone")
    });
    assert!(pictures.insert((
        ground(&scene, &cell, true, 10, 0).0,
        ground(&scene, &cell, false, 0, 0).0
    )));
    assert_eq!(pictures.len(), stone::SAMPLES.len());
}

#[test]
fn every_material_pair_accepts_complementary_auto_mixes() {
    for (i, &(name, a)) in stone::SAMPLES.iter().enumerate() {
        for &(other, b) in &stone::SAMPLES[..i] {
            for wall in [false, true] {
                let site = Site {
                    seed: 0x4711,
                    wall,
                    neighbors: 10,
                    frame: 1,
                };
                let first = contact::combine(site, a, b, 33, None);
                let second = contact::combine(site, b, a, 67, Some("auto"));
                assert_eq!(differing(&first, &second), 0, "{name} and {other}");
                assert!(!first.0.contains(&0));
            }
        }
    }
}
