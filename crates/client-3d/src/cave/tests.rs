use super::*;
use bevy::render::mesh::VertexAttributeValues;

#[test]
fn concept_silhouettes_fit_wall_feet_and_travel_lanes() {
    use tor_client_common::atmosphere::ResolvedFace;
    use tor_protocol::{AtmosphereView, DecorationCoverage, DecorationRuleView, FaceSelector};

    let style = CaveStyle::from_atmosphere(Some(&AtmosphereView {
        surface: Some("stone.limestone".into()),
        form: Some("shell.coursed".into()), // Flat reference plane to measure the actual relief.
        gravity: Some([0, 0, -1]),
        decorations: vec![DecorationRuleView {
            id: "caps".into(),
            pattern: "formation.stalagmite".into(),
            on: FaceSelector::Support,
            coverage: DecorationCoverage::Sparse,
            tone: None,
        }],
        ..Default::default()
    }));
    assert!(
        !style.formations,
        "attached calcite enabled legacy crystal dressing"
    );
    let points = |mark: &str, dir: IVec3, footwall: bool, blocked: bool| {
        let mut cave = CaveWorld::default();
        let solid = Solid {
            key: 53,
            seen: true,
            lit: false,
        };
        let mut solids = HashMap::from([(IVec3::ZERO, solid)]);
        if footwall {
            solids.insert(dir + IVec3::X, solid);
        }
        cave.update(
            solids,
            HashMap::from([(dir, Appearance::Unlit)]),
            if blocked {
                HashSet::from([dir])
            } else {
                HashSet::new()
            },
        );
        let face = bevy_dir_to_tor_face(dir).unwrap();
        let mut faces = FaceStyle::default();
        faces.set_resolved(
            face,
            &ResolvedFace {
                marks: vec![mark],
                ..Default::default()
            },
        );
        cave.update_styles(
            HashMap::from([(IVec3::ZERO, style)]),
            HashMap::from([(IVec3::ZERO, faces)]),
        );
        let mut shell = Builder {
            coverage: Appearance::Unlit,
            ..Default::default()
        };
        cave.face(&mut shell, IVec3::ZERO, dir, Vec3::ONE, style);
        assert!(shell.colors.iter().all(|c| c[3] == 0.5));
        shell
            .positions
            .into_iter()
            .map(Vec3::from_array)
            .collect::<Vec<_>>()
    };
    for mark in ["relief.flowstone", "relief.columns"] {
        let mesh = points(mark, IVec3::Z, false, false);
        let (low, high) = mesh
            .iter()
            .map(|p| p.z - 0.5)
            .fold((0.0_f32, 0.0_f32), |(lo, hi), depth| {
                (lo.min(depth), hi.max(depth))
            });
        assert!(
            high - low > 0.14,
            "{mark} is too flat to break the wall silhouette: {low}..{high}"
        );
    }
    let clusters = points("formation.stalagmite", IVec3::Y, true, false);
    assert!(
        clusters.iter().any(|p| p.y > 0.64),
        "missing a readable wall-foot silhouette"
    );
    assert!(
        clusters.iter().filter(|p| p.y > 0.53).all(|p| p.x > 0.17),
        "spike entered the clear lane"
    );
    let open_floor = points("formation.stalagmite", IVec3::Y, false, false);
    assert!(
        open_floor.iter().all(|p| p.y <= 0.521),
        "a tall spike grew in the open floor"
    );
    let stair = points("formation.stalagmite", IVec3::Y, true, true);
    assert!(
        stair.iter().all(|p| p.y <= 0.5),
        "spike protruded into a real stair"
    );
    let ropes = points("relief.ropy", IVec3::Y, false, false);
    assert!(
        ropes.iter().any(|p| p.y > 0.508) && ropes.iter().all(|p| p.y <= 0.521),
        "ropy lava should be shallow walking relief"
    );
}

#[test]
fn mixed_forms_share_edge_vertices_across_chunks() {
    let left = IVec3::new(CHUNK - 1, 0, 0);
    let right = left + IVec3::X;
    let solid = Solid {
        key: 7,
        seen: true,
        lit: true,
    };
    let mut cave = CaveWorld::default();
    cave.update(
        HashMap::from([(left, solid), (right, solid), (left + IVec3::Z, solid)]),
        HashMap::new(),
        HashSet::new(),
    );
    let masonry = CaveStyle {
        form: CaveForm::Coursed,
        surface: CaveSurface::Stone,
        ..Default::default()
    };
    let mut carving = FaceStyle::default();
    carving.set_resolved(
        1,
        &tor_client_common::atmosphere::ResolvedFace {
            marks: vec!["relief.flowstone"],
            ..Default::default()
        },
    );
    let dirty = cave.update_styles(
        HashMap::from([(right, masonry)]),
        HashMap::from([(left + IVec3::Z, carving)]),
    );
    assert!(dirty.contains(&chunk_of(left)) && dirty.contains(&chunk_of(right)));
    let natural = cave.build(chunk_of(left)).rock.unwrap();
    let built = cave.build(chunk_of(right)).styled_rock.pop().unwrap().1;
    let points = |mesh: &Mesh| match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(VertexAttributeValues::Float32x3(points)) => points.clone(),
        _ => panic!("missing rock positions"),
    };
    let natural = points(&natural);
    let built = points(&built);
    // The straight masonry floor meets the cave floor across this chunk edge.
    for j in 0..=N {
        let point = [CHUNK as f32 - 0.5, 0.5, (2 * j - N) as f32 / (2 * N) as f32];
        assert!(built.contains(&point));
        assert!(natural.contains(&point), "open seam at {point:?}");
        // Around the inside of this L the two exposed walls belong to
        // diagonal solids. Both share a vertical rim, fine relief against
        // plain coursed stone.
        let corner = [point[0], point[2], 0.5];
        assert!(built.contains(&corner));
        assert!(
            natural.contains(&corner),
            "open inside corner at {corner:?}"
        );
    }
}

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
                cut_faces: 0,
                ..Default::default()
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
                cut_faces: 1 << 5,
                ..Default::default()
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
    let extract_seam = |mesh: &Mesh| -> Vec<f32> {
        let Some(VertexAttributeValues::Float32x3(pts)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("expected positions");
        };
        let mut seam: Vec<f32> = pts
            .iter()
            .filter(|p| p[0] == 0.5 && p[1] == 0.5)
            .map(|p| p[2])
            .collect();
        seam.sort_by(f32::total_cmp);
        seam.dedup();
        seam
    };
    let sculpted_mesh = built.rock.as_ref().expect("sculpted mesh");
    let coursed_mesh = built
        .styled_rock
        .iter()
        .find(|(s, _)| *s == CaveSurface::Stone)
        .map(|(_, m)| m)
        .expect("coursed mesh");
    let sculpted_seam = extract_seam(sculpted_mesh);
    let coursed_seam = extract_seam(coursed_mesh);
    let expected: Vec<_> = (0..=N)
        .map(|i| (2 * i - N) as f32 / (2 * N) as f32)
        .collect();
    assert_eq!(
        coursed_seam, expected,
        "the full floor edge must be present"
    );
    assert_eq!(
        sculpted_seam, coursed_seam,
        "shared edge vertices between Sculpted and Coursed panels must match identically"
    );
}

#[test]
fn relief_profiles_vary_deterministically_by_cell_seed() {
    use tor_client_common::atmosphere::ResolvedFace;

    let build_face = |mark: &str, dir: IVec3, key: u64| {
        let mut cave = CaveWorld::default();
        let solid = Solid {
            key,
            seen: true,
            lit: true,
        };
        let mut solids = HashMap::from([(IVec3::ZERO, solid)]);
        if dir == IVec3::Y {
            solids.insert(dir + IVec3::X, solid);
        }
        cave.update(
            solids,
            HashMap::from([(dir, Appearance::Lit)]),
            HashSet::new(),
        );
        let style = CaveStyle {
            form: CaveForm::Coursed,
            surface: CaveSurface::Limestone,
            tone: CaveTone::Neutral,
            formations: false,
            support_dir: IVec3::Y,
            ..Default::default()
        };
        let face = bevy_dir_to_tor_face(dir).unwrap();
        let mut faces = FaceStyle::default();
        faces.set_resolved(
            face,
            &ResolvedFace {
                marks: vec![mark],
                ..Default::default()
            },
        );
        cave.update_styles(
            HashMap::from([(IVec3::ZERO, style)]),
            HashMap::from([(IVec3::ZERO, faces)]),
        );
        let mut shell = Builder::default();
        cave.face(&mut shell, IVec3::ZERO, dir, Vec3::ONE, style);
        (shell.positions, shell.colors)
    };

    for (mark, dir) in [
        ("relief.flowstone", IVec3::Z),
        ("relief.columns", IVec3::Z),
        ("relief.spiral", IVec3::Z),
        ("relief.panel", IVec3::Z),
        ("formation.stalagmite", IVec3::Y),
    ] {
        let first = build_face(mark, dir, 17);
        let repeat = build_face(mark, dir, 17);
        assert_eq!(first, repeat, "{mark} must be deterministic for one key");
        let varied = (18..40).any(|k| build_face(mark, dir, k).0 != first.0);
        assert!(varied, "{mark} must vary geometry across cell keys");
    }
}

#[test]
fn incised_floor_borders_use_carved_relief_on_stone_and_ashlar() {
    use tor_client_common::atmosphere::ResolvedFace;

    for surface in [Some("stone"), Some("stone.ashlar")] {
        let mut faces = FaceStyle::default();
        faces.set_resolved(
            5,
            &ResolvedFace {
                surface,
                marks: vec!["relief.incised"],
                ..Default::default()
            },
        );
        assert!(
            !faces.marks[5].is_empty(),
            "relief.incised on {surface:?} should populate subdivided FaceMarks"
        );
    }

    let mine_cut = tor_protocol::AtmosphereView {
        form: Some("shell.cut".into()),
        surface: Some("stone".into()),
        ..Default::default()
    };
    assert_eq!(
        CaveStyle::from_atmosphere(Some(&mine_cut)).surface,
        CaveSurface::MineRock
    );

    for surface in CaveSurface::ALL {
        let r = surface.roughness();
        assert!((0.0..=1.0).contains(&r), "{surface:?} roughness {r}");
    }
}

#[test]
fn threshold_ruin_biome_builds_carved_reliefs_and_authority_bound_amethyst_clusters() {
    use tor_client_common::atmosphere::ResolvedFace;
    use tor_protocol::{AtmosphereView, DecorationCoverage, DecorationRuleView, FaceSelector};

    let atmo = AtmosphereView {
        form: Some("shell.coursed".into()),
        surface: Some("stone.ruin_slate".into()),
        finish: Some("finish.worn".into()),
        tone: Some("slate".into()),
        gravity: Some([0, 0, -1]),
        decorations: vec![
            DecorationRuleView {
                id: "star_medallions".into(),
                pattern: "relief.star_lozenge".into(),
                on: FaceSelector::Lateral,
                coverage: DecorationCoverage::Moderate,
                tone: None,
            },
            DecorationRuleView {
                id: "sentinel_niches".into(),
                pattern: "relief.niche".into(),
                on: FaceSelector::Lateral,
                coverage: DecorationCoverage::Sparse,
                tone: None,
            },
            DecorationRuleView {
                id: "amethyst_clusters".into(),
                pattern: "formation.amethyst".into(),
                on: FaceSelector::Support,
                coverage: DecorationCoverage::Sparse,
                tone: Some("violet".into()),
            },
        ],
        ..Default::default()
    };
    let style = CaveStyle::from_atmosphere(Some(&atmo));
    assert_eq!(style.surface, CaveSurface::Threshold);
    assert_eq!(style.form, CaveForm::Coursed);
    assert!(
        !style.formations,
        "amethyst clusters are face-driven, not legacy cave crystal dressing"
    );

    // Verify carved wall relief depth for both signature motifs.
    for mark in ["relief.star_lozenge", "relief.niche"] {
        let mut cave = CaveWorld::default();
        let solid = Solid {
            key: 31,
            seen: true,
            lit: true,
        };
        cave.update(
            HashMap::from([(IVec3::ZERO, solid)]),
            HashMap::from([(IVec3::Z, Appearance::Lit)]),
            HashSet::new(),
        );
        let mut faces = FaceStyle::default();
        faces.set_resolved(
            bevy_dir_to_tor_face(IVec3::Z).unwrap(),
            &ResolvedFace {
                marks: vec![mark],
                ..Default::default()
            },
        );
        cave.update_styles(
            HashMap::from([(IVec3::ZERO, style)]),
            HashMap::from([(IVec3::ZERO, faces)]),
        );
        let mut shell = Builder::default();
        cave.face(&mut shell, IVec3::ZERO, IVec3::Z, Vec3::ONE, style);
        let (lo, hi) = shell
            .positions
            .iter()
            .map(|p| p[2] - 0.5)
            .fold((0.0_f32, 0.0_f32), |(a, b), d| (a.min(d), b.max(d)));
        assert!(
            hi - lo > 0.07,
            "{mark} relief is too shallow to read: {lo}..{hi}"
        );
    }

    // Verify amethyst clusters grow violet crystals & lights only when lit and unblocked.
    let build_amethyst = |seen: bool, lit: bool, above: Appearance, blocked: bool| {
        let mut cave = CaveWorld::default();
        let solid = Solid { key: 99, seen, lit };
        cave.update(
            HashMap::from([(IVec3::ZERO, solid), (IVec3::new(1, 1, 0), solid)]),
            HashMap::from([(IVec3::Y, above)]),
            if blocked {
                HashSet::from([IVec3::Y])
            } else {
                HashSet::new()
            },
        );
        let mut faces = FaceStyle::default();
        faces.set_resolved(
            bevy_dir_to_tor_face(IVec3::Y).unwrap(),
            &ResolvedFace {
                marks: vec!["formation.amethyst"],
                ..Default::default()
            },
        );
        cave.update_styles(
            HashMap::from([(IVec3::ZERO, style), (IVec3::new(1, 1, 0), style)]),
            HashMap::from([(IVec3::ZERO, faces)]),
        );
        cave.build(IVec3::ZERO)
    };

    let lit_chunk = build_amethyst(true, true, Appearance::Lit, false);
    assert!(lit_chunk.crystals[Glow::Teal as usize].is_none());
    assert!(
        lit_chunk.crystals[Glow::Violet as usize].is_some(),
        "lit amethyst support face beside a wall must grow violet crystals"
    );
    assert_eq!(lit_chunk.lights.len(), 1);

    let unlit_chunk = build_amethyst(true, false, Appearance::Unlit, false);
    assert!(unlit_chunk.lights.is_empty());
    assert!(unlit_chunk.crystals[Glow::Violet as usize].is_none());

    let blocked_chunk = build_amethyst(true, true, Appearance::Lit, true);
    assert!(blocked_chunk.lights.is_empty());
    assert!(blocked_chunk.crystals[Glow::Violet as usize].is_none());
}

#[test]
fn expanded_biomes_map_distinct_surfaces_tone_tints_and_reliefs() {
    use tor_client_common::atmosphere::ResolvedFace;
    use tor_protocol::AtmosphereView;

    for (surface_token, expected) in [
        ("ice.glacial", CaveSurface::Ice),
        ("stone.sandstone", CaveSurface::Sandstone),
        ("stone.granite", CaveSurface::Granite),
        ("metal.iron", CaveSurface::Metal),
    ] {
        let style = CaveStyle::from_atmosphere(Some(&AtmosphereView {
            surface: Some(surface_token.into()),
            form: Some("shell.coursed".into()),
            ..Default::default()
        }));
        assert_eq!(style.surface, expected, "{surface_token}");
        assert_eq!(style.tint(), Vec3::ONE, "neutral default tone");
    }

    // Overriding `atmosphere.tone` tints a zone without changing its surface shader.
    let frosted_stone = CaveStyle::from_atmosphere(Some(&AtmosphereView {
        surface: Some("stone".into()),
        form: Some("shell.coursed".into()),
        tone: Some("frost".into()),
        ..Default::default()
    }));
    assert_eq!(frosted_stone.surface, CaveSurface::Stone);
    assert_ne!(frosted_stone.tint(), Vec3::ONE);

    // Native tone on its own biome stays unshifted so hand-tuned palettes aren't double-tinted.
    let native_ice = CaveStyle::from_atmosphere(Some(&AtmosphereView {
        surface: Some("ice.glacial".into()),
        tone: Some("frost".into()),
        ..Default::default()
    }));
    assert_eq!(native_ice.surface, CaveSurface::Ice);
    assert_eq!(native_ice.tint(), Vec3::ONE);

    // Verify new relief patterns produce readable displacement.
    for (mark, dir) in [
        ("relief.strata_ledge", IVec3::Z),
        ("relief.roots", IVec3::Z),
        ("relief.rivets", IVec3::Z),
        ("relief.grate", IVec3::Y),
        ("cover.growth", IVec3::Y),
    ] {
        let mut cave = CaveWorld::default();
        let solid = Solid {
            key: 41,
            seen: true,
            lit: true,
        };
        cave.update(
            HashMap::from([(IVec3::ZERO, solid)]),
            HashMap::from([(dir, Appearance::Lit)]),
            HashSet::new(),
        );
        let style = CaveStyle {
            form: CaveForm::Coursed,
            surface: CaveSurface::Granite,
            tone: CaveTone::Neutral,
            formations: false,
            support_dir: IVec3::Y,
            ..Default::default()
        };
        let mut faces = FaceStyle::default();
        faces.set_resolved(
            bevy_dir_to_tor_face(dir).unwrap(),
            &ResolvedFace {
                marks: vec![mark],
                ..Default::default()
            },
        );
        cave.update_styles(
            HashMap::from([(IVec3::ZERO, style)]),
            HashMap::from([(IVec3::ZERO, faces)]),
        );
        let mut shell = Builder::default();
        cave.face(&mut shell, IVec3::ZERO, dir, Vec3::ONE, style);
        let axis = if dir == IVec3::Y { 1 } else { 2 };
        let (lo, hi) = shell
            .positions
            .iter()
            .map(|p| p[axis] - 0.5)
            .fold((0.0_f32, 0.0_f32), |(a, b), d| (a.min(d), b.max(d)));
        assert!(
            hi - lo > 0.01,
            "{mark} produced no readable relief: {lo}..{hi}"
        );
    }

    // Verify `formation.ice_spire` grows glacial teal crystal clusters only when lit.
    let mut ice_cave = CaveWorld::default();
    let solid = Solid {
        key: 77,
        seen: true,
        lit: true,
    };
    ice_cave.update(
        HashMap::from([(IVec3::ZERO, solid), (IVec3::new(1, 1, 0), solid)]),
        HashMap::from([(IVec3::Y, Appearance::Lit)]),
        HashSet::new(),
    );
    let mut faces = FaceStyle::default();
    faces.set_resolved(
        bevy_dir_to_tor_face(IVec3::Y).unwrap(),
        &ResolvedFace {
            marks: vec!["formation.ice_spire"],
            ..Default::default()
        },
    );
    let ice_style = CaveStyle {
        form: CaveForm::Sculpted,
        surface: CaveSurface::Ice,
        tone: CaveTone::Neutral,
        formations: false,
        support_dir: IVec3::Y,
        ..Default::default()
    };
    ice_cave.update_styles(
        HashMap::from([(IVec3::ZERO, ice_style), (IVec3::new(1, 1, 0), ice_style)]),
        HashMap::from([(IVec3::ZERO, faces)]),
    );
    let built = ice_cave.build(IVec3::ZERO);
    assert!(built.crystals[Glow::Teal as usize].is_some());
    assert!(built.crystals[Glow::Violet as usize].is_none());
    assert_eq!(built.lights.len(), 1);
}

#[test]
fn two_sided_dividing_wall_emits_distinct_surface_meshes_per_face() {
    let mut cave = CaveWorld::default();
    let solid = Solid {
        key: 123,
        seen: true,
        lit: true,
    };
    cave.update(
        HashMap::from([(IVec3::ZERO, solid)]),
        HashMap::from([(IVec3::NEG_X, Appearance::Lit), (IVec3::X, Appearance::Lit)]),
        HashSet::new(),
    );
    let limestone = CaveStyle {
        form: CaveForm::Sculpted,
        surface: CaveSurface::Limestone,
        tone: CaveTone::Neutral,
        formations: false,
        support_dir: IVec3::Y,
        ..Default::default()
    };
    let basalt = CaveStyle {
        form: CaveForm::Sculpted,
        surface: CaveSurface::Basalt,
        tone: CaveTone::Neutral,
        formations: false,
        support_dir: IVec3::Y,
        ..Default::default()
    };
    let mut fs = FaceStyle::default();
    // East face (+X, TOR face 1) belongs to the adjacent basalt room.
    fs.set_face_style(1, basalt);
    cave.update_styles(
        HashMap::from([(IVec3::ZERO, limestone)]),
        HashMap::from([(IVec3::ZERO, fs)]),
    );
    let built = cave.build(IVec3::ZERO);
    let surfaces: Vec<CaveSurface> = built.styled_rock.iter().map(|(s, _)| *s).collect();
    assert!(surfaces.contains(&CaveSurface::Limestone));
    assert!(surfaces.contains(&CaveSurface::Basalt));
}

#[test]
fn floor_undulation_is_nonzero_in_open_caves_and_pinned_near_doors() {
    let mut cave = CaveWorld::default();
    let solid = Solid {
        key: 55,
        seen: true,
        lit: true,
    };
    cave.update(
        HashMap::from([(IVec3::ZERO, solid), (IVec3::new(3, 0, 0), solid)]),
        HashMap::from([
            (IVec3::Y, Appearance::Lit),
            (IVec3::new(3, 1, 0), Appearance::Lit),
        ]),
        HashSet::from([IVec3::new(3, 1, 0)]),
    );
    assert_eq!(cave.floor_y_offset(3.0, 0.0, IVec3::new(3, 0, 0)), 0.0);
    let any_undulation = (0..10).any(|i| {
        cave.floor_y_offset(i as f32 * 0.37, i as f32 * 0.29, IVec3::ZERO)
            .abs()
            > 0.005
    });
    assert!(
        any_undulation,
        "sculpted cave floors should undulate cosmetically"
    );
}

#[test]
fn undulating_floor_stays_watertight_next_to_blocked_door_cell() {
    let mut cave = CaveWorld::default();
    let solid = Solid {
        key: 88,
        seen: true,
        lit: true,
    };
    let door_floor = IVec3::new(2, 0, 0);
    let neighbor_floor = IVec3::new(1, 0, 0);
    cave.update(
        HashMap::from([(door_floor, solid), (neighbor_floor, solid)]),
        HashMap::from([
            (door_floor + IVec3::Y, Appearance::Lit),
            (neighbor_floor + IVec3::Y, Appearance::Lit),
        ]),
        HashSet::from([door_floor + IVec3::Y]),
    );
    let style = CaveStyle::default();
    let mut a = Builder::default();
    let mut b = Builder::default();
    cave.face(&mut a, door_floor, IVec3::Y, Vec3::ONE, style);
    cave.face(&mut b, neighbor_floor, IVec3::Y, Vec3::ONE, style);
    // Every vertex on the shared x = 1.5 seam must match identically in XYZ.
    let seam = |pts: &[[f32; 3]]| -> Vec<[f32; 3]> {
        let mut v: Vec<_> = pts
            .iter()
            .copied()
            .filter(|p| (p[0] - 1.5).abs() < 0.25)
            .collect();
        v.sort_by(|p, q| {
            p[2].total_cmp(&q[2])
                .then(p[0].total_cmp(&q[0]))
                .then(p[1].total_cmp(&q[1]))
        });
        v.dedup();
        v
    };
    let seam_a = seam(&a.positions);
    let seam_b = seam(&b.positions);
    assert!(!seam_a.is_empty());
    assert_eq!(
        seam_a, seam_b,
        "shared edge between blocked door floor and undulating neighbor must be watertight"
    );
}

#[test]
fn inter_biome_boundary_emits_overlapping_doodads_and_color_feathering() {
    let mut cave = CaveWorld::default();
    let solid = |key| Solid {
        key,
        seen: true,
        lit: true,
    };
    let left = IVec3::new(0, 0, 0);
    let right = IVec3::new(1, 0, 0);
    cave.update(
        HashMap::from([(left, solid(11)), (right, solid(22))]),
        HashMap::from([
            (left + IVec3::Y, Appearance::Lit),
            (right + IVec3::Y, Appearance::Lit),
        ]),
        HashSet::new(),
    );
    cave.update_styles(
        HashMap::from([
            (
                left,
                CaveStyle {
                    form: CaveForm::Sculpted,
                    surface: CaveSurface::Limestone,
                    formations: false,
                    ..Default::default()
                },
            ),
            (
                right,
                CaveStyle {
                    form: CaveForm::Sculpted,
                    surface: CaveSurface::Sandstone,
                    formations: false,
                    ..Default::default()
                },
            ),
        ]),
        HashMap::new(),
    );
    let built = cave.build(IVec3::ZERO);
    let mesh_of = |surf: CaveSurface| -> &Mesh {
        built
            .styled_rock
            .iter()
            .find(|(s, _)| *s == surf)
            .map(|(_, m)| m)
            .expect("expected surface mesh")
    };
    let lime = mesh_of(CaveSurface::Limestone);
    let sand = mesh_of(CaveSurface::Sandstone);

    let max_x = |m: &Mesh| -> f32 {
        let Some(VertexAttributeValues::Float32x3(pts)) = m.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions");
        };
        pts.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max)
    };
    let min_x = |m: &Mesh| -> f32 {
        let Some(VertexAttributeValues::Float32x3(pts)) = m.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions");
        };
        pts.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min)
    };
    // Both biomes overlap across the x = 0.5 seam onto each other's side via straddling doodads.
    assert!(
        max_x(lime) > 0.65,
        "limestone boundary doodads should overlap into sandstone (max_x={})",
        max_x(lime)
    );
    assert!(
        min_x(sand) < 0.35,
        "sandstone boundary doodads should overlap into limestone (min_x={})",
        min_x(sand)
    );

    // Per-vertex RGB feathering should warm limestone vertices near the sandstone edge (R > B).
    let Some(VertexAttributeValues::Float32x4(cols)) = lime.attribute(Mesh::ATTRIBUTE_COLOR) else {
        panic!("colors");
    };
    assert!(
        cols.iter().any(|c| c[0] > c[2] + 0.04),
        "limestone vertices near sandstone should feather warmer toward terracotta"
    );
}

#[test]
fn face_style_override_floor_does_not_emit_spurious_interior_boundary_doodads() {
    let mut cave = CaveWorld::default();
    let solid = |key| Solid {
        key,
        seen: true,
        lit: true,
    };
    let a = IVec3::new(0, 0, 0);
    let b = IVec3::new(1, 0, 0);
    cave.update(
        HashMap::from([(a, solid(11)), (b, solid(22))]),
        HashMap::from([
            (a + IVec3::Y, Appearance::Lit),
            (b + IVec3::Y, Appearance::Lit),
        ]),
        HashSet::new(),
    );
    let limestone = CaveStyle {
        form: CaveForm::Coursed,
        surface: CaveSurface::Limestone,
        formations: false,
        ..Default::default()
    };
    let sandstone = CaveStyle {
        form: CaveForm::Coursed,
        surface: CaveSurface::Sandstone,
        formations: false,
        ..Default::default()
    };
    // Both floor cells have cell_style = Limestone, but their +Y face is overridden to Sandstone
    // (as happens for a sub-region [[areas]] starting at z=0 above z=-1 floor cells).
    let mut fs = FaceStyle::default();
    fs.set_face_style(5, sandstone);
    cave.update_styles(
        HashMap::from([(a, limestone), (b, limestone)]),
        HashMap::from([(a, fs), (b, fs)]),
    );
    let built = cave.build(IVec3::ZERO);
    // Neither cell should emit Limestone boundary doodads onto the Sandstone floor.
    let lime_mesh = built
        .styled_rock
        .iter()
        .find(|(s, _)| *s == CaveSurface::Limestone);
    if let Some((_, m)) = lime_mesh {
        let Some(VertexAttributeValues::Float32x3(pts)) = m.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions");
        };
        assert!(
            pts.iter().all(|p| p[1] <= 0.501),
            "sub-region overridden floor should not emit parent-biome slabs above y=0.5"
        );
    }
}

#[test]
fn marked_face_adjacent_to_biome_seam_preserves_edge_tint_feathering() {
    let mut cave = CaveWorld::default();
    let solid = |key| Solid {
        key,
        seen: true,
        lit: true,
    };
    let a = IVec3::new(0, 0, 0);
    let b = IVec3::new(1, 0, 0);
    cave.update(
        HashMap::from([(a, solid(10)), (b, solid(20))]),
        HashMap::from([
            (a + IVec3::Y, Appearance::Lit),
            (b + IVec3::Y, Appearance::Lit),
        ]),
        HashSet::new(),
    );
    let limestone = CaveStyle {
        form: CaveForm::Coursed,
        surface: CaveSurface::Limestone,
        formations: false,
        ..Default::default()
    };
    let basalt = CaveStyle {
        form: CaveForm::Coursed,
        surface: CaveSurface::Basalt,
        formations: false,
        ..Default::default()
    };
    let mut fs = FaceStyle::default();
    fs.set_resolved_parts(5, None, &["cover.growth"]);

    // Baseline: marked limestone cell surrounded only by limestone (no seam).
    cave.update_styles(
        HashMap::from([(a, limestone), (b, limestone)]),
        HashMap::from([(a, fs)]),
    );
    let mut same_biome = Builder::default();
    cave.face(&mut same_biome, a, IVec3::Y, Vec3::ONE, limestone);

    // Seam: neighbor b switches to dark basalt; shared edge vertices on a must darken.
    cave.update_styles(
        HashMap::from([(a, limestone), (b, basalt)]),
        HashMap::from([(a, fs)]),
    );
    let mut seam_biome = Builder::default();
    cave.face(&mut seam_biome, a, IVec3::Y, Vec3::ONE, limestone);

    let seam_edge_luma = |builder: &Builder| -> f32 {
        let mut sum = 0.0;
        let mut count = 0;
        for (p, c) in builder.positions.iter().zip(builder.colors.iter()) {
            if p[0] > 0.49 {
                sum += c[0] + c[1] + c[2];
                count += 1;
            }
        }
        assert!(count > 0);
        sum / count as f32
    };
    assert!(
        seam_edge_luma(&seam_biome) < seam_edge_luma(&same_biome) * 0.92,
        "marked face at biome seam should feather toward darker neighbor: same={} seam={}",
        seam_edge_luma(&same_biome),
        seam_edge_luma(&seam_biome),
    );
}

#[test]
fn floor_y_offset_honors_top_face_style_override() {
    let mut cave = CaveWorld::default();
    let floor = IVec3::new(0, 0, 0);
    cave.update(
        HashMap::from([(
            floor,
            Solid {
                key: 7,
                seen: true,
                lit: true,
            },
        )]),
        HashMap::from([(floor + IVec3::Y, Appearance::Lit)]),
        HashSet::new(),
    );
    let coursed = CaveStyle {
        form: CaveForm::Coursed,
        surface: CaveSurface::Ancient,
        formations: false,
        ..Default::default()
    };
    let sculpted = CaveStyle {
        form: CaveForm::Sculpted,
        surface: CaveSurface::Limestone,
        formations: false,
        ..Default::default()
    };
    // Cell itself is flat coursed stone, but its +Y floor face is overridden to sculpted rock.
    let mut fs = FaceStyle::default();
    fs.set_face_style(5, sculpted);
    cave.update_styles(
        HashMap::from([(floor, coursed)]),
        HashMap::from([(floor, fs)]),
    );
    // Sample a few points on the cell; sculpted floor has non-zero undulation whereas coursed is 0.
    let max_abs = (-2..=2)
        .map(|i| {
            cave.floor_y_offset(i as f32 * 0.17, i as f32 * 0.13, floor)
                .abs()
        })
        .fold(0.0_f32, f32::max);
    assert!(
        max_abs > 1e-4,
        "floor_y_offset must follow +Y face override displacement, got {max_abs}"
    );
}

#[test]
fn boundary_wall_quoins_are_suppressed_in_one_cell_corridors() {
    let mut cave = CaveWorld::default();
    let solid = |key| Solid {
        key,
        seen: true,
        lit: true,
    };
    // Wall seam along z=0 between x=0 (Limestone) and x=1 (Basalt), facing +Z (z=1).
    // Opposite wall at z=2 makes z=1 a 1-cell-wide corridor.
    let w0 = IVec3::new(0, 0, 0);
    let w1 = IVec3::new(1, 0, 0);
    let opp0 = IVec3::new(0, 0, 2);
    let opp1 = IVec3::new(1, 0, 2);
    let limestone = CaveStyle {
        form: CaveForm::Coursed,
        surface: CaveSurface::Limestone,
        formations: false,
        ..Default::default()
    };
    let basalt = CaveStyle {
        form: CaveForm::Coursed,
        surface: CaveSurface::Basalt,
        formations: false,
        ..Default::default()
    };

    // Wide room (no opposite wall at z=2): quoins protrude into z > 0.5.
    cave.update(
        HashMap::from([(w0, solid(1)), (w1, solid(2))]),
        HashMap::from([
            (IVec3::new(0, 0, 1), Appearance::Lit),
            (IVec3::new(1, 0, 1), Appearance::Lit),
        ]),
        HashSet::new(),
    );
    cave.update_styles(
        HashMap::from([(w0, limestone), (w1, basalt)]),
        HashMap::new(),
    );
    let wide = cave.build(IVec3::ZERO);
    let max_z_in_front = |built: &ChunkMeshes| -> f32 {
        built
            .styled_rock
            .iter()
            .find(|(s, _)| *s == CaveSurface::Limestone)
            .and_then(|(_, m)| {
                let VertexAttributeValues::Float32x3(pts) =
                    m.attribute(Mesh::ATTRIBUTE_POSITION)?
                else {
                    return None;
                };
                pts.iter()
                    .filter(|p| p[2] > 0.5 && p[2] < 1.0)
                    .map(|p| p[2])
                    .reduce(f32::max)
            })
            .unwrap_or(0.5)
    };
    assert!(
        max_z_in_front(&wide) > 0.52,
        "wide room should emit protruding wall quoins at biome seam"
    );

    // 1-cell corridor (opposite wall at z=2): quoins are suppressed.
    cave.update(
        HashMap::from([
            (w0, solid(1)),
            (w1, solid(2)),
            (opp0, solid(3)),
            (opp1, solid(4)),
        ]),
        HashMap::from([
            (IVec3::new(0, 0, 1), Appearance::Lit),
            (IVec3::new(1, 0, 1), Appearance::Lit),
        ]),
        HashSet::new(),
    );
    cave.update_styles(
        HashMap::from([
            (w0, limestone),
            (w1, basalt),
            (opp0, limestone),
            (opp1, basalt),
        ]),
        HashMap::new(),
    );
    let narrow = cave.build(IVec3::ZERO);
    assert!(
        max_z_in_front(&narrow) <= 0.501,
        "1-cell corridor should suppress protruding wall quoins, got {}",
        max_z_in_front(&narrow)
    );
}

#[test]
fn effect_haze_preserves_underlying_typed_surface_and_sets_orthogonal_effect() {
    let hazy_wood = tor_protocol::AtmosphereView {
        form: Some("shell.planked".into()),
        surface: Some("wood.timber".into()),
        finish: Some("finish.damp".into()),
        effect: Some("effect.haze".into()),
        ..Default::default()
    };
    let style = CaveStyle::from_atmosphere(Some(&hazy_wood));
    assert_eq!(style.surface, CaveSurface::Wood);
    assert_eq!(style.finish, CaveFinish::Damp);
    assert_eq!(style.effect, CaveEffect::Haze);
    assert!(style.effect.haze_strength() > 0.3);
    assert!(style.finish.roughness_delta() < 0.0);

    // Generic stone + haze still resolves to GreyMist for mist-filled stone halls.
    let grey_hall = tor_protocol::AtmosphereView {
        form: Some("shell.coursed".into()),
        surface: Some("stone".into()),
        tone: Some("grey".into()),
        effect: Some("effect.haze".into()),
        ..Default::default()
    };
    assert_eq!(
        CaveStyle::from_atmosphere(Some(&grey_hall)).surface,
        CaveSurface::GreyMist
    );
}

#[test]
fn stone_ashlar_subtoken_and_earth_surfaces_map_cleanly() {
    let mossy_ashlar = tor_protocol::AtmosphereView {
        form: Some("shell.coursed".into()),
        surface: Some("stone.ashlar.mossy".into()),
        ..Default::default()
    };
    assert_eq!(
        CaveStyle::from_atmosphere(Some(&mossy_ashlar)).surface,
        CaveSurface::Ancient
    );

    let clay_warren = tor_protocol::AtmosphereView {
        form: Some("shell.packed".into()),
        surface: Some("earth.clay".into()),
        ..Default::default()
    };
    assert_eq!(
        CaveStyle::from_atmosphere(Some(&clay_warren)).surface,
        CaveSurface::Earth
    );

    let catacomb = tor_protocol::AtmosphereView {
        form: Some("shell.coursed".into()),
        surface: Some("stone.limestone".into()),
        ..Default::default()
    };
    assert_eq!(
        CaveStyle::from_atmosphere(Some(&catacomb)).surface,
        CaveSurface::Catacomb
    );

    let mine_cut = tor_protocol::AtmosphereView {
        form: Some("shell.cut".into()),
        surface: Some("stone".into()),
        ..Default::default()
    };
    assert_eq!(
        CaveStyle::from_atmosphere(Some(&mine_cut)).surface,
        CaveSurface::MineRock
    );

    for surface in CaveSurface::ALL {
        let def = surface.visual_def();
        assert_eq!(surface.roughness(), def.roughness);
        assert_eq!(surface.is_organic_rock(), def.organic_rock);
        assert_eq!(surface.boundary_albedo(), def.boundary_albedo);
    }
}

#[test]
fn architectural_bevel_chamfers_coursed_corners_and_pins_blocked_or_mixed_seams() {
    let mut world = CaveWorld::default();
    let solid = Solid {
        seen: true,
        lit: true,
        key: 99,
    };
    let pillar = IVec3::new(2, 1, 2);
    let floor = IVec3::new(2, 0, 2);
    let mut solids = HashMap::from([(pillar, solid), (floor, solid)]);
    let mut open = HashMap::new();
    for dx in -1..=1 {
        for dz in -1..=1 {
            let f = IVec3::new(2 + dx, 0, 2 + dz);
            solids.insert(f, solid);
            if dx != 0 || dz != 0 {
                open.insert(IVec3::new(2 + dx, 1, 2 + dz), Appearance::Lit);
            }
        }
    }
    let coursed = CaveStyle {
        form: CaveForm::Coursed,
        surface: CaveSurface::Stone,
        formations: false,
        ..Default::default()
    };
    world.update(solids.clone(), open.clone(), HashSet::new());
    world.update_styles(
        solids.keys().map(|&c| (c, coursed)).collect(),
        HashMap::new(),
    );

    // Convex vertical corner lattice point of the coursed pillar should be chamfered inward.
    let s = 2 * N;
    let corner_lattice = pillar * s + IVec3::new(N, 0, N);
    let bevel = world.architectural_bevel(corner_lattice);
    assert!(
        bevel.x < -0.02 && bevel.z < -0.02,
        "expected coursed convex corner chamfer inward, got {bevel:?}"
    );
    assert_eq!(bevel.y, 0.0, "chamfer must not shift floor/wall elevation");

    // Blocking an adjacent open cell (door/stair) must pin architectural_bevel to zero.
    world.update(
        solids.clone(),
        open.clone(),
        HashSet::from([IVec3::new(3, 1, 2)]),
    );
    assert_eq!(
        world.architectural_bevel(corner_lattice),
        Vec3::ZERO,
        "architectural_bevel must pin to zero next to blocked cells"
    );

    // Mixing a sculpted neighbor must also pin architectural_bevel to zero.
    world.update(solids.clone(), open, HashSet::new());
    let mut mixed_styles: HashMap<IVec3, CaveStyle> =
        solids.keys().map(|&c| (c, coursed)).collect();
    mixed_styles.insert(
        IVec3::new(3, 0, 2),
        CaveStyle {
            form: CaveForm::Sculpted,
            surface: CaveSurface::Sculpted,
            ..Default::default()
        },
    );
    world.update_styles(mixed_styles, HashMap::new());
    let base_corner = IVec3::new(pillar.x * s + N, floor.y * s + N, pillar.z * s + N);
    assert_eq!(
        world.architectural_bevel(base_corner),
        Vec3::ZERO,
        "architectural_bevel must pin to zero at mixed-form boundaries"
    );
}

#[test]
fn biome_wall_features_emit_geometry_in_open_rooms_and_suppress_in_narrow_corridors() {
    let build_room = |narrow: bool, surface: CaveSurface, form: CaveForm| -> usize {
        let mut world = CaveWorld::default();
        let solid_a = Solid {
            seen: true,
            lit: true,
            key: 7, // Chosen so rand(key, 401) < 0.62 triggers primary feature.
        };
        let mut solids = HashMap::from([
            (IVec3::new(0, 0, 0), solid_a),
            (IVec3::new(1, 0, 0), solid_a),
            (IVec3::new(1, 1, 0), solid_a), // East wall next to open cell (0,1,0)
        ]);
        if narrow {
            solids.insert(IVec3::new(-1, 0, 0), solid_a);
            solids.insert(IVec3::new(-1, 1, 0), solid_a); // Opposite west wall -> 1-cell throat
        }
        let open = HashMap::from([(IVec3::new(0, 1, 0), Appearance::Lit)]);
        let style = CaveStyle {
            form,
            surface,
            formations: false,
            support_dir: IVec3::Y,
            ..Default::default()
        };
        world.update(solids.clone(), open, HashSet::new());
        world.update_styles(solids.keys().map(|&c| (c, style)).collect(), HashMap::new());
        let mut builder = Builder::default();
        // Test multiple keys to guarantee at least one hits primary feature roll < 0.62.
        for k in 1u64..12 {
            let s = Solid {
                seen: true,
                lit: true,
                key: k,
            };
            world.decorate_biome_wall_features(&mut builder, IVec3::new(0, 0, 0), s, style);
        }
        builder.positions.len()
    };

    for (surface, form) in [
        (CaveSurface::Basalt, CaveForm::Sculpted),
        (CaveSurface::Metal, CaveForm::Coursed),
        (CaveSurface::Wood, CaveForm::Planked),
        (CaveSurface::Granite, CaveForm::Coursed),
        (CaveSurface::MineRock, CaveForm::Cut),
    ] {
        let open_verts = build_room(false, surface, form);
        let narrow_verts = build_room(true, surface, form);
        assert!(
            open_verts > narrow_verts,
            "expected {surface:?}/{form:?} to emit primary 3D wall features in open rooms ({open_verts}) > narrow corridors ({narrow_verts})"
        );
    }
}

#[test]
fn upgraded_relief_variants_produce_distinct_deterministic_profiles() {
    use tor_client_common::atmosphere::ResolvedFace;

    let mesh_for = |mark: &str, key: u64| -> Vec<[f32; 3]> {
        let mut world = CaveWorld::default();
        let solid = Solid {
            seen: true,
            lit: true,
            key,
        };
        let style = CaveStyle {
            form: CaveForm::Coursed,
            surface: CaveSurface::Stone,
            formations: false,
            ..Default::default()
        };
        world.update(
            HashMap::from([(IVec3::ZERO, solid)]),
            HashMap::from([(IVec3::Y, Appearance::Lit)]),
            HashSet::new(),
        );
        let face = bevy_dir_to_tor_face(IVec3::Y).unwrap();
        let mut faces = FaceStyle::default();
        faces.set_resolved(
            face,
            &ResolvedFace {
                marks: vec![mark],
                ..Default::default()
            },
        );
        world.update_styles(
            HashMap::from([(IVec3::ZERO, style)]),
            HashMap::from([(IVec3::ZERO, faces)]),
        );
        let mut builder = Builder::default();
        world.face(&mut builder, IVec3::ZERO, IVec3::Y, Vec3::ONE, style);
        builder.positions
    };

    for mark in [
        "relief.incised",
        "cover.growth",
        "relief.ropy",
        "relief.grate",
    ] {
        let first = mesh_for(mark, 101);
        let mut saw_distinct = false;
        for seed in 102u64..125 {
            if mesh_for(mark, seed) != first {
                saw_distinct = true;
                break;
            }
        }
        assert!(
            saw_distinct,
            "{mark} should vary deterministically across cell seeds"
        );
    }
}

#[test]
fn unobserved_inferred_faces_tag_neutrally_and_suppress_reliefs() {
    use tor_client_common::atmosphere::ResolvedFace;

    let mut world = CaveWorld::default();
    let floor = IVec3::new(0, 0, 0);
    let solid = Solid {
        seen: true,
        lit: true,
        key: 42,
    };
    let catacomb = CaveStyle {
        form: CaveForm::Coursed,
        surface: CaveSurface::Catacomb,
        formations: false,
        ..Default::default()
    };
    // Only the top face (+Y) is observed open; all 4 side skirts and bottom are inferred.
    world.update(
        HashMap::from([(floor, solid)]),
        HashMap::from([(floor + IVec3::Y, Appearance::Lit)]),
        HashSet::new(),
    );
    let mut faces = FaceStyle::default();
    // Attach a relief mark to the unobserved +Z side skirt.
    faces.set_resolved(
        bevy_dir_to_tor_face(IVec3::Z).unwrap(),
        &ResolvedFace {
            marks: vec!["relief.niche"],
            ..Default::default()
        },
    );
    world.update_styles(
        HashMap::from([(floor, catacomb)]),
        HashMap::from([(floor, faces)]),
    );

    let built = world.build(chunk_of(floor));
    let (_, mesh) = built
        .styled_rock
        .iter()
        .find(|(s, _)| *s == CaveSurface::Catacomb)
        .expect("catacomb mesh");
    let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
        panic!("expected UV_0 owner attribute");
    };
    let Some(VertexAttributeValues::Float32x3(normals)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
    else {
        panic!("expected normals");
    };
    let mut observed_top = 0usize;
    let mut inferred_sides = 0usize;
    for (uv, n) in uvs.iter().zip(normals.iter()) {
        let tag_y = uv[1] - (uv[1] + 0.015625).floor();
        if n[1] > 0.9 {
            observed_top += 1;
            assert!(
                tag_y.abs() < 0.05,
                "observed top face should keep tag.y == 0.0, got {tag_y}"
            );
        } else if n[2] > 0.9 {
            inferred_sides += 1;
            assert!(
                (tag_y - 0.5).abs() < 0.05,
                "unobserved side skirt should carry inferred tag.y == 0.5, got {tag_y}"
            );
        }
    }
    assert!(observed_top > 0 && inferred_sides > 0);
    // An unobserved side face must not subdivide into a 12x12 relief mesh (plain 3x3 face = 54 verts).
    assert_eq!(
        inferred_sides, 54,
        "unobserved side face should suppress relief subdivision"
    );
}

#[test]
fn biome_mix_canonical_ordering_is_symmetric_and_preserves_overburden() {
    use super::mix::ResolvedMixStyle;
    let (k1, w1) = MixKey::canonical(
        CaveSurface::Stone,
        CaveForm::Coursed,
        CaveSurface::Earth,
        CaveForm::Packed,
        0.70,
        MixStyle::Auto,
    )
    .expect("distinct surfaces produce a canonical MixKey");
    let (k2, w2) = MixKey::canonical(
        CaveSurface::Earth,
        CaveForm::Packed,
        CaveSurface::Stone,
        CaveForm::Coursed,
        0.30,
        MixStyle::Auto,
    )
    .expect("reversed order produces the same canonical MixKey");
    assert_eq!(k1, k2);
    assert!((w1 - w2).abs() < 1e-5, "weights should match: {w1} vs {w2}");
    assert_eq!(k1.hero, HeroPair::StoneEarth);
    assert_eq!(k1.resolved_style, ResolvedMixStyle::Ruined);
    assert!(
        k1.overburden_is_secondary,
        "Earth (> Stone in enum order) must remain the overburden"
    );
    // Identical surfaces collapse to None.
    assert!(MixKey::canonical(
        CaveSurface::Stone,
        CaveForm::Coursed,
        CaveSurface::Stone,
        CaveForm::Coursed,
        0.5,
        MixStyle::Auto
    )
    .is_none());
}

#[test]
fn biome_mix_three_tier_resolution_covers_heroes_hints_and_traits() {
    use super::mix::ResolvedMixStyle;
    // 1. Hero pairs
    let (basalt_ice, _) = MixKey::canonical(
        CaveSurface::Basalt,
        CaveForm::Sculpted,
        CaveSurface::Ice,
        CaveForm::Sculpted,
        0.5,
        MixStyle::Auto,
    )
    .unwrap();
    assert_eq!(basalt_ice.hero, HeroPair::BasaltIce);
    assert_eq!(basalt_ice.resolved_style, ResolvedMixStyle::Encrusted);

    let (wood_earth, _) = MixKey::canonical(
        CaveSurface::Wood,
        CaveForm::Planked,
        CaveSurface::Earth,
        CaveForm::Packed,
        0.6,
        MixStyle::Auto,
    )
    .unwrap();
    assert_eq!(wood_earth.hero, HeroPair::WoodEarth);
    assert_eq!(wood_earth.resolved_style, ResolvedMixStyle::Ruined);

    let (ancient_sand, _) = MixKey::canonical(
        CaveSurface::Ancient,
        CaveForm::Coursed,
        CaveSurface::Sandstone,
        CaveForm::Packed,
        0.55,
        MixStyle::Auto,
    )
    .unwrap();
    assert_eq!(ancient_sand.hero, HeroPair::AncientSand);
    assert_eq!(ancient_sand.resolved_style, ResolvedMixStyle::Ruined);

    let (lime_basalt, _) = MixKey::canonical(
        CaveSurface::Limestone,
        CaveForm::Sculpted,
        CaveSurface::Basalt,
        CaveForm::Sculpted,
        0.5,
        MixStyle::Auto,
    )
    .unwrap();
    assert_eq!(lime_basalt.hero, HeroPair::LimestoneBasalt);
    assert_eq!(lime_basalt.resolved_style, ResolvedMixStyle::Veined);

    let (metal_ice, _) = MixKey::canonical(
        CaveSurface::Metal,
        CaveForm::Coursed,
        CaveSurface::Ice,
        CaveForm::Sculpted,
        0.4,
        MixStyle::Auto,
    )
    .unwrap();
    assert_eq!(metal_ice.hero, HeroPair::MetalIce);
    assert_eq!(metal_ice.resolved_style, ResolvedMixStyle::Encrusted);

    // 2. Explicit hint overrides default hero/trait style while preserving hero identity
    let (hinted, _) = MixKey::canonical(
        CaveSurface::Stone,
        CaveForm::Coursed,
        CaveSurface::Earth,
        CaveForm::Packed,
        0.5,
        MixStyle::Veined,
    )
    .unwrap();
    assert_eq!(hinted.hero, HeroPair::StoneEarth);
    assert_eq!(hinted.resolved_style, ResolvedMixStyle::Veined);

    // 3. Automatic trait-driven rules for non-hero pairs
    let (natural_pair, _) = MixKey::canonical(
        CaveSurface::Limestone,
        CaveForm::Sculpted,
        CaveSurface::Granite,
        CaveForm::Sculpted,
        0.5,
        MixStyle::Auto,
    )
    .unwrap();
    assert_eq!(natural_pair.hero, HeroPair::None);
    assert_eq!(natural_pair.resolved_style, ResolvedMixStyle::Veined);

    let (constructed_pair, _) = MixKey::canonical(
        CaveSurface::Stone,
        CaveForm::Coursed,
        CaveSurface::Metal,
        CaveForm::Coursed,
        0.5,
        MixStyle::Auto,
    )
    .unwrap();
    assert_eq!(constructed_pair.resolved_style, ResolvedMixStyle::Layered);
}

#[test]
fn biome_mix_emits_mixed_bucket_with_interpolated_uv1_and_leaves_unmixed_untouched() {
    use bevy::render::mesh::VertexAttributeValues;

    let mut cave = CaveWorld::default();
    let solid = |key| Solid {
        key,
        seen: true,
        lit: true,
    };
    let c0 = IVec3::new(0, 0, 0);
    let c1 = IVec3::new(1, 0, 0);
    let c2 = IVec3::new(2, 0, 0);
    cave.update(
        HashMap::from([(c0, solid(1)), (c1, solid(2)), (c2, solid(3))]),
        HashMap::from([
            (c0 + IVec3::Y, Appearance::Lit),
            (c1 + IVec3::Y, Appearance::Lit),
            (c2 + IVec3::Y, Appearance::Lit),
        ]),
        HashSet::new(),
    );

    // Unmixed baseline: mixed_rock must be empty and UV_1 absent.
    let pure_stone = CaveStyle {
        form: CaveForm::Coursed,
        surface: CaveSurface::Stone,
        formations: false,
        ..Default::default()
    };
    cave.update_styles(
        HashMap::from([(c0, pure_stone), (c1, pure_stone), (c2, pure_stone)]),
        HashMap::new(),
    );
    let unmixed = cave.build(chunk_of(c0));
    assert!(unmixed.mixed_rock.is_empty());
    let (_, stone_mesh) = unmixed
        .styled_rock
        .iter()
        .find(|(s, _)| *s == CaveSurface::Stone)
        .expect("pure stone mesh");
    // Unmixed meshes share the ATTRIBUTE_UV_1 layout with weight 0.0 so Bevy
    // does not compile a second copy of cave.wgsl.
    let Some(VertexAttributeValues::Float32x2(stone_uv1)) =
        stone_mesh.attribute(Mesh::ATTRIBUTE_UV_1)
    else {
        panic!("unmixed mesh should carry neutral ATTRIBUTE_UV_1 for shared pipeline layout");
    };
    assert!(stone_uv1.iter().all(|uv| uv[0] == 0.0));

    // Now build a 0% -> 50% -> 100% gradient across c0, c1, c2.
    let mid_mix = pure_stone.with_mix(BiomeMix::new(CaveSurface::Earth, CaveForm::Packed, 0.50));
    let pure_earth = CaveStyle {
        form: CaveForm::Packed,
        surface: CaveSurface::Earth,
        formations: false,
        ..Default::default()
    };
    cave.update_styles(
        HashMap::from([(c0, pure_stone), (c1, mid_mix), (c2, pure_earth)]),
        HashMap::new(),
    );
    let built = cave.build(chunk_of(c1));
    assert_eq!(built.mixed_rock.len(), 1);
    let (key, mixed_mesh) = &built.mixed_rock[0];
    assert_eq!(key.hero, HeroPair::StoneEarth);
    let Some(VertexAttributeValues::Float32x2(uv1)) = mixed_mesh.attribute(Mesh::ATTRIBUTE_UV_1)
    else {
        panic!("mixed mesh must carry ATTRIBUTE_UV_1 blend weights");
    };
    let min_w = uv1.iter().map(|u| u[0]).fold(f32::INFINITY, f32::min);
    let max_w = uv1.iter().map(|u| u[0]).fold(f32::NEG_INFINITY, f32::max);
    assert!(
        min_w < 0.35 && max_w > 0.65,
        "corner weight interpolation across 0.0 -> 0.5 -> 1.0 should span below 0.35 and above 0.65, got [{min_w}, {max_w}]"
    );
    // Smooth gradient suppresses hard-seam boundary slabs between c0 and c1.
    assert!(cave.shares_smooth_mix_gradient(c0, c1, IVec3::Y));
    assert!(cave.shares_smooth_mix_gradient(c1, c2, IVec3::Y));
}

#[test]
fn biome_mix_blends_fog_and_minimap_tints_and_picks_dominant_surface() {
    let base = CaveStyle {
        form: CaveForm::Coursed,
        surface: CaveSurface::Stone,
        formations: false,
        ..Default::default()
    };
    let mixed = base.with_mix(BiomeMix::new(CaveSurface::Earth, CaveForm::Packed, 0.70));
    assert_eq!(mixed.dominant_surface(), CaveSurface::Earth);

    let stone_def = CaveSurface::Stone.visual_def();
    let earth_def = CaveSurface::Earth.visual_def();
    let fog = mixed.blended_fog_tint();
    let expected_fog0 = stone_def.fog_tint[0] * 0.30 + earth_def.fog_tint[0] * 0.70;
    assert!((fog[0] - expected_fog0).abs() < 1e-5);

    let mm_floor = mixed.blended_minimap_floor();
    let expected_mm0 = stone_def.minimap_floor[0] * 0.30 + earth_def.minimap_floor[0] * 0.70;
    assert!((mm_floor[0] - expected_mm0).abs() < 1e-5);
}
