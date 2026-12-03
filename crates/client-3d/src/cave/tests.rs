use super::*;
use bevy::render::mesh::VertexAttributeValues;

fn cave(key: u64, seen: bool, lit: bool, above_lit: bool) -> CaveWorld {
    let mut world = CaveWorld::default();
    world.update(
        [IVec3::ZERO, IVec3::new(1, 1, 0)]
            .into_iter()
            .map(|at| (at, Solid { key, seen, lit }))
            .collect(),
        HashMap::from([(IVec3::Y, Appearance::terrain(seen, above_lit))]),
        HashSet::new(),
    );
    world
}

#[test]
fn current_unlit_and_memory_have_distinct_mesh_coverage_and_neither_glows() {
    let key = (0..1000)
        .find(|key| {
            !cave(*key, true, true, true)
                .build(IVec3::ZERO)
                .lights
                .is_empty()
        })
        .expect("positive crystal control");
    let lit = cave(key, true, true, true).build(IVec3::ZERO);
    assert!(lit.crystals.iter().any(Option::is_some));
    for (seen, lit, above_lit, coverage) in [(true, false, false, 0.5), (false, true, false, 0.0)] {
        let built = cave(key, seen, lit, above_lit).build(IVec3::ZERO);
        assert!(built.lights.is_empty());
        assert!(built.crystals.iter().all(Option::is_none));
        let rock = built.rock.unwrap();
        let Some(VertexAttributeValues::Float32x4(colors)) = rock.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("vertex mask")
        };
        assert!(!colors.is_empty());
        assert!(colors.iter().all(|color| color[3] == coverage));
    }
    assert!(cave(key, true, false, true)
        .build(IVec3::ZERO)
        .lights
        .is_empty());
    assert!(
        cave(key, true, true, false)
            .build(IVec3::ZERO)
            .lights
            .is_empty(),
        "a lit floor must not grow a light into a dark open cell"
    );
}

#[test]
fn changing_only_illumination_rebuilds_the_affected_chunks() {
    let mut world = cave(12, true, true, true);
    let solids = world
        .solids
        .iter()
        .map(|(at, solid)| {
            (
                *at,
                Solid {
                    lit: false,
                    ..*solid
                },
            )
        })
        .collect();
    let dirty = world.update(solids, world.open.clone(), HashSet::new());
    assert!(dirty.contains(&IVec3::ZERO));
}

#[test]
fn losing_sight_of_an_unlit_open_cell_rebuilds_adjacent_support_at_chunk_edge() {
    let mut world = CaveWorld::default();
    let floor = IVec3::new(0, CHUNK - 1, 0);
    let air = floor + IVec3::Y;
    let solids = HashMap::from([(
        floor,
        Solid {
            seen: true,
            lit: false,
            key: 75,
        },
    )]);
    world.update(
        solids.clone(),
        HashMap::from([(air, Appearance::Unlit)]),
        HashSet::new(),
    );
    let dirty = world.update(
        solids,
        HashMap::from([(air, Appearance::Remembered)]),
        HashSet::new(),
    );
    assert!(dirty.contains(&chunk_of(floor)));
    assert!(dirty.contains(&chunk_of(air)));
    let mesh = world.build(chunk_of(floor)).rock.unwrap();
    let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
    else {
        panic!("expected a coverage attribute");
    };
    let Some(VertexAttributeValues::Float32x3(normals)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
    else {
        panic!("expected geometric normals");
    };
    let top = colors
        .iter()
        .zip(normals)
        .filter(|(_, n)| n[1] > 0.9)
        .collect::<Vec<_>>();
    assert!(!top.is_empty());
    assert!(top.iter().all(|(rgba, _)| rgba[3] == 0.0));
}

#[test]
fn three_rock_presets_and_relief_cut_styles_produce_distinct_geometry() {
    use tor_protocol::{AtmosphereView, DecorationCoverage, DecorationRuleView, FaceSelector};

    let limestone_atmo = AtmosphereView {
        form: Some("shell.sculpted".into()),
        surface: Some("stone.limestone".into()),
        finish: Some("finish.damp".into()),
        gravity: Some([0, 0, -1]),
        decorations: vec![DecorationRuleView {
            id: "wall_folds".into(),
            pattern: "relief.ribs".into(),
            on: FaceSelector::Lateral,
            coverage: DecorationCoverage::Sparse,
            tone: None,
        }],
        ..Default::default()
    };
    let volcanic_atmo = AtmosphereView {
        form: Some("shell.sculpted".into()),
        surface: Some("stone.basalt".into()),
        finish: Some("finish.matte".into()),
        gravity: Some([0, 0, -1]),
        decorations: vec![DecorationRuleView {
            id: "floor_folds".into(),
            pattern: "relief.ribs".into(),
            on: FaceSelector::Support,
            coverage: DecorationCoverage::Sparse,
            tone: None,
        }],
        ..Default::default()
    };
    let sideways_atmo = AtmosphereView {
        gravity: Some([1, 0, 0]),
        ..Default::default()
    };
    let zero_g_atmo = AtmosphereView {
        gravity: Some([0, 0, 0]),
        ..Default::default()
    };

    let sculpted_style = CaveStyle::default();
    let limestone_style = CaveStyle::from_atmosphere(Some(&limestone_atmo));
    let volcanic_style = CaveStyle::from_atmosphere(Some(&volcanic_atmo));
    assert!(sculpted_style.formations);
    assert!(!limestone_style.formations);
    assert!(!volcanic_style.formations);
    assert_ne!(
        CaveSurface::Sculpted.cave_params().wall_a,
        CaveSurface::Limestone.cave_params().wall_a
    );
    assert_ne!(
        CaveSurface::Limestone.cave_params().wall_a,
        CaveSurface::Basalt.cave_params().wall_a
    );
    assert_eq!(
        CaveStyle::from_atmosphere(Some(&sideways_atmo)).support_dir,
        IVec3::NEG_X
    );
    assert_eq!(
        CaveStyle::from_atmosphere(Some(&zero_g_atmo)).support_dir,
        IVec3::ZERO
    );

    let mut base = cave(7, true, true, true);
    let base_mesh = base.build(IVec3::ZERO).rock.unwrap();

    let mut ribbed = cave(7, true, true, true);
    ribbed.update_styles(
        HashMap::from([(IVec3::ZERO, limestone_style)]),
        HashMap::from([(
            IVec3::ZERO,
            FaceStyle {
                relief_faces: 1 << 5,
                incised_faces: 0,
                cut_faces: 0,
            },
        )]),
    );
    let ribbed_built = ribbed.build(IVec3::ZERO);
    // Only IVec3::ZERO was styled Limestone; the remaining cave cells stay Sculpted.
    assert!(ribbed_built.rock.is_some());
    let ribbed_mesh = ribbed_built
        .styled_rock
        .into_iter()
        .find(|(s, _)| *s == CaveSurface::Limestone)
        .unwrap()
        .1;

    let mut cut = cave(7, true, true, true);
    cut.update_styles(
        HashMap::from([(IVec3::ZERO, limestone_style)]),
        HashMap::from([(
            IVec3::ZERO,
            FaceStyle {
                relief_faces: 0,
                incised_faces: 0,
                cut_faces: 1 << 5,
            },
        )]),
    );
    let cut_mesh = cut
        .build(IVec3::ZERO)
        .styled_rock
        .into_iter()
        .find(|(s, _)| *s == CaveSurface::Limestone)
        .unwrap()
        .1;

    // Chapel biomes: coursed stone Nave and planked wood Vestry side-by-side
    // in the same chunk must emit separate material meshes without bleeding.
    let nave_style = CaveStyle::from_atmosphere(Some(&AtmosphereView {
        form: Some("shell.coursed".into()),
        surface: Some("stone".into()),
        finish: Some("finish.worn".into()),
        ..Default::default()
    }));
    let vestry_style = CaveStyle::from_atmosphere(Some(&AtmosphereView {
        form: Some("shell.planked".into()),
        surface: Some("wood".into()),
        finish: Some("finish.worn".into()),
        ..Default::default()
    }));
    let grey_style = CaveStyle::from_atmosphere(Some(&AtmosphereView {
        form: Some("shell.coursed".into()),
        surface: Some("stone".into()),
        tone: Some("grey".into()),
        effect: Some("effect.haze".into()),
        ..Default::default()
    }));
    assert_eq!(nave_style.form, CaveForm::Coursed);
    assert_eq!(nave_style.surface, CaveSurface::Stone);
    assert_eq!(vestry_style.form, CaveForm::Planked);
    assert_eq!(vestry_style.surface, CaveSurface::Wood);
    assert_eq!(grey_style.surface, CaveSurface::GreyMist);

    let mut doorway = CaveWorld::default();
    doorway.update(
        HashMap::from([
            (
                IVec3::new(0, 0, 0),
                Solid {
                    seen: true,
                    lit: true,
                    key: 1,
                },
            ),
            (
                IVec3::new(2, 0, 0),
                Solid {
                    seen: true,
                    lit: true,
                    key: 2,
                },
            ),
        ]),
        HashMap::from([
            (IVec3::new(0, 1, 0), Appearance::Lit),
            (IVec3::new(2, 1, 0), Appearance::Lit),
        ]),
        HashSet::new(),
    );
    doorway.update_styles(
        HashMap::from([
            (IVec3::new(0, 0, 0), nave_style),
            (IVec3::new(2, 0, 0), vestry_style),
        ]),
        HashMap::new(),
    );
    let doorway_built = doorway.build(IVec3::ZERO);
    let surfaces: Vec<CaveSurface> = doorway_built.styled_rock.iter().map(|(s, _)| *s).collect();
    assert_eq!(surfaces, vec![CaveSurface::Stone, CaveSurface::Wood]);

    let positions = |mesh: &Mesh| -> Vec<[f32; 3]> {
        match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
            Some(VertexAttributeValues::Float32x3(v)) => v.clone(),
            _ => panic!("expected positions"),
        }
    };
    assert_ne!(positions(&base_mesh), positions(&ribbed_mesh));
    assert_ne!(positions(&base_mesh), positions(&cut_mesh));
    assert_ne!(positions(&ribbed_mesh), positions(&cut_mesh));
}

#[test]
fn adjacent_cells_with_different_forms_share_exact_edge_vertices() {
    let mut world = CaveWorld::default();
    let sculpted_cell = IVec3::new(0, 0, 0);
    let coursed_cell = IVec3::new(1, 0, 0);
    world.update(
        HashMap::from([
            (
                sculpted_cell,
                Solid {
                    seen: true,
                    lit: true,
                    key: 1,
                },
            ),
            (
                coursed_cell,
                Solid {
                    seen: true,
                    lit: true,
                    key: 2,
                },
            ),
        ]),
        HashMap::from([
            (IVec3::new(0, 1, 0), Appearance::Lit),
            (IVec3::new(1, 1, 0), Appearance::Lit),
        ]),
        HashSet::new(),
    );
    world.update_styles(
        HashMap::from([
            (
                sculpted_cell,
                CaveStyle {
                    form: CaveForm::Sculpted,
                    surface: CaveSurface::Sculpted,
                    ..Default::default()
                },
            ),
            (
                coursed_cell,
                CaveStyle {
                    form: CaveForm::Coursed,
                    surface: CaveSurface::Stone,
                    ..Default::default()
                },
            ),
        ]),
        HashMap::new(),
    );
    let built = world.build(IVec3::ZERO);
    let extract_seam = |mesh: &Mesh| -> Vec<[i32; 3]> {
        let Some(VertexAttributeValues::Float32x3(pts)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("expected positions");
        };
        let mut seam: Vec<[i32; 3]> = pts
            .iter()
            .filter(|p| (p[0] - 0.5).abs() < 1e-4 && (p[1] - 0.5).abs() < 1e-4)
            .map(|p| {
                [
                    (p[0] * 1000.0).round() as i32,
                    (p[1] * 1000.0).round() as i32,
                    (p[2] * 1000.0).round() as i32,
                ]
            })
            .collect();
        seam.sort();
        seam.dedup();
        seam
    };
    let sculpted_mesh = built
        .styled_rock
        .iter()
        .find(|(s, _)| *s == CaveSurface::Sculpted)
        .map(|(_, m)| m)
        .expect("sculpted mesh");
    let coursed_mesh = built
        .styled_rock
        .iter()
        .find(|(s, _)| *s == CaveSurface::Stone)
        .map(|(_, m)| m)
        .expect("coursed mesh");
    let sculpted_seam = extract_seam(sculpted_mesh);
    let coursed_seam = extract_seam(coursed_mesh);
    assert!(!sculpted_seam.is_empty());
    assert_eq!(
        sculpted_seam, coursed_seam,
        "shared edge vertices between Sculpted and Coursed panels must match identically"
    );
}
