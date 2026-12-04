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
                incised_faces: 0,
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
                incised_faces: 0,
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
