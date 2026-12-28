use super::*;
use bevy::mesh::VertexAttributeValues;

#[test]
fn cave_wesl_resolves_forward_prepass_and_tablet_modules() {
    use bevy::shader::{Shader, ShaderImport};

    // The WESL loader discovers these dependencies only if the entire source parses.
    let shader = Shader::from_wesl(include_str!("../cave.wesl"), "cave.wesl");
    for dependency in [
        "bevy_pbr::prepass::io",
        "bevy_pbr::render::pbr_prepass_functions",
        "bevy_pbr::render::forward_io",
        "bevy_pbr::render::pbr_functions",
        "bevy_pbr::render::clustered_forward",
        "bevy_pbr::render::shadows",
    ] {
        assert!(
            shader
                .imports
                .contains(&ShaderImport::Custom(dependency.into())),
            "{dependency}"
        );
    }
}

#[test]
fn cave_shadow_preserves_prepass_bindings_and_depth_emulation() {
    let defs = [
        "PREPASS_PIPELINE".into(),
        ShaderDefVal::UInt(
            "MATERIAL_BIND_GROUP".into(),
            bevy::pbr::MATERIAL_BIND_GROUP_INDEX as u32,
        ),
        "UNCLIPPED_DEPTH_ORTHO_EMULATION".into(),
    ];
    let fragment = shadow_fragment(&defs);
    assert_eq!(fragment.shader, SHADER);
    assert!(fragment.targets.is_empty());
    let mut expected = defs.to_vec();
    expected.push("CAVE_SHADOW_PASS".into());
    assert_eq!(fragment.shader_defs, expected);
}

#[test]
fn preview_rock_uses_the_live_palette_without_adding_haze_or_roughness() {
    let palette = |p: CaveParams| [p.wall_a, p.wall_b, p.floor_a, p.floor_b, p.moss, p.accent];
    let preview = CaveParams::default();
    assert_eq!((preview.wall_a.w, preview.floor_a.w), (0.0, 0.0));
    assert_eq!(
        preview.light.w,
        CaveSurface::Sculpted.visual_def().shader_mode
    );
    assert_eq!(
        palette(preview),
        palette(CaveSurface::Sculpted.cave_params())
    );
    for surface in CaveSurface::ALL {
        let def = surface.visual_def();
        let params = surface.cave_params();
        assert_eq!(params.light.w, def.shader_mode);
        assert_eq!(
            palette(params),
            [
                def.wall_a,
                def.wall_b,
                def.floor_a,
                def.floor_b,
                def.moss,
                def.accent
            ]
        );
    }
}

#[test]
fn only_unmixed_sculpted_rock_can_skip_general_biome_shading() {
    for surface in CaveSurface::ALL {
        for second in [None, Some(CaveSurface::Sculpted), Some(CaveSurface::Basalt)] {
            let mut params = surface.cave_params();
            if let Some(other) = second {
                params.mix_meta.x = other.cave_params().light.w;
            }
            let key = CaveShaderKey::from(&CaveExtension {
                params,
                ..Default::default()
            });
            let mut defs = Vec::new();
            key.specialize_forward(&mut defs);
            assert_eq!(
                defs.contains(&ShaderDefVal::from("CAVE_SCULPTED_ONLY")),
                surface == CaveSurface::Sculpted && second.is_none(),
                "{surface:?} with {second:?}"
            );
        }
    }
}

#[test]
fn only_noise_and_lighting_specialize_the_general_cave_shader() {
    let mut extension = CaveExtension {
        params: CaveParams::default(),
        ..Default::default()
    };
    for (noise, lighting, expected) in [
        (0.0, 0.0, vec![]),
        (1.0, 0.0, vec!["CAVE_BAKED_NOISE"]),
        (0.0, 1.0, vec!["CAVE_DIFFUSE"]),
        (1.0, 1.0, vec!["CAVE_BAKED_NOISE", "CAVE_DIFFUSE"]),
    ] {
        extension.params.light = Vec4::new(0.2, noise, lighting, 1.0);
        let key = CaveShaderKey::from(&extension);
        let mut defs = vec!["VERTEX_UVS_B".into()];
        key.specialize_forward(&mut defs);
        let mut wanted: Vec<ShaderDefVal> = vec!["VERTEX_UVS_B".into()];
        wanted.extend(expected.into_iter().map(ShaderDefVal::from));
        assert_eq!(defs, wanted);
        extension.params.light.x = 0.9;
        extension.params.light.w = 15.0;
        extension.params.mix_meta = Vec4::new(8.0, 1.0, 1.0, 16.0);
        assert_eq!(CaveShaderKey::from(&extension), key);
    }
}

/// Blending two recipes holds both samples and their contact live in every
/// pixel, seam or not. A tablet drew a whole mine at 6 frames a second that way.
#[test]
fn diffuse_rock_shades_one_recipe_per_pixel() {
    let source = include_str!("../cave.wesl").replace("\r\n", "\n");
    let entry = &source[source.rfind("fn fragment(").unwrap()..];
    let (one, blend) = entry
        .split_once("    @if(!CAVE_DIFFUSE && !CAVE_SCULPTED_ONLY) {")
        .expect("the blending path is left out of diffuse pipelines");
    assert!(blend.contains("sample_b") && !one.contains("sample_b"));
    let one = &one[one
        .find("@if(CAVE_DIFFUSE && !CAVE_SCULPTED_ONLY) {")
        .unwrap()..];
    assert_eq!(one.matches("pick_recipe(").count(), 1);
    assert!(!one.contains("eval_surface("));
    let body = |head: &str| {
        let start = source.find(head).unwrap_or_else(|| panic!("no {head}"));
        let rest = &source[start..];
        &rest[..rest.find("\n}\n").unwrap()]
    };
    let pick = body("fn pick_recipe(");
    assert_eq!(pick.matches("eval_surface(").count(), 1);
    assert!(!pick.contains("for ("), "no second pass");
    // Painted rock ran its recipe already.
    let painted = body("fn painted_fragment(");
    assert!(painted.contains("rock_paint"));
    for recipe in ["pick_recipe(", "eval_surface(", "dress_tagged("] {
        assert!(!painted.contains(recipe), "{recipe}");
    }
}

fn decode_terrain_normal([x, y]: [i16; 2]) -> Vec3 {
    bevy::mesh::octahedral_decode_signed(
        Vec2::new(f32::from(x), f32::from(y)) / f32::from(i16::MAX),
    )
}

fn terrain_normals(mesh: &Mesh) -> impl Iterator<Item = Vec3> + '_ {
    let Some(VertexAttributeValues::Snorm16x2(normals)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
    else {
        panic!("expected packed terrain normals");
    };
    normals.iter().copied().map(decode_terrain_normal)
}

#[test]
fn packed_terrain_normals_preserve_smoothed_slants_and_upload_stride() {
    use bevy::mesh::{MeshAttributeCompressionFlags, MeshVertexBufferLayouts};

    for mixed in [false, true] {
        let mut rock = if mixed {
            Builder::mixed()
        } else {
            Builder::default()
        };
        // Only the origin is shared. The slope crosses into the negative-Z hemisphere.
        let a = Vec3::new(1.0, 1.0, 0.0);
        let b = Vec3::new(1.2, -0.3, 2.0);
        rock.tri_colored([Vec3::ZERO, Vec3::X, Vec3::Y], [Vec3::ONE; 3]);
        rock.tri_colored_mixed([Vec3::ZERO, a, b], [Vec3::ONE; 3], [[0.2, 0.4]; 3]);
        let slope = a.cross(b).normalize();
        let blend = (Vec3::Z + slope).normalize();
        let weight = 0.62;
        let expected = [
            Vec3::Z.lerp(blend, weight).normalize(),
            Vec3::Z,
            Vec3::Z,
            slope.lerp(blend, weight).normalize(),
            slope,
            slope,
        ];
        let mesh = rock.finish_smoothed(weight).unwrap();
        let layout = mesh.get_mesh_vertex_buffer_layout(&mut MeshVertexBufferLayouts::default());
        assert!(layout
            .0
            .get_attribute_compression()
            .contains(MeshAttributeCompressionFlags::COMPRESS_NORMAL));

        // Read Bevy's actual interleaved upload. The normal follows the 12-byte position.
        let bytes = mesh.create_packed_vertex_buffer_data();
        assert_eq!(bytes.len(), expected.len() * 48);
        for (vertex, normal) in bytes.as_chunks::<48>().0.iter().zip(expected) {
            let packed = [
                i16::from_ne_bytes([vertex[12], vertex[13]]),
                i16::from_ne_bytes([vertex[14], vertex[15]]),
            ];
            let decoded = decode_terrain_normal(packed);
            assert!(
                decoded.distance(normal) < 1e-4,
                "mixed={mixed} {decoded:?} vs {normal:?}"
            );
        }
    }
}

#[test]
fn cave_triangle_lists_preserve_corner_data_without_identity_indices() {
    for mixed in [false, true] {
        let mut rock = if mixed {
            Builder::mixed()
        } else {
            Builder::default()
        };
        // The shared edge has distinct normals, cutaway owners and light coverage.
        rock.owner = [1.0, 2.0];
        rock.tri_colored_mixed(
            [Vec3::ZERO, Vec3::X, Vec3::Y],
            [Vec3::X, Vec3::Y, Vec3::Z],
            [[0.0, 0.2], [0.5, 0.3], [1.0, 0.4]],
        );
        rock.owner = [3.0, 4.0];
        rock.coverage = Appearance::Remembered;
        rock.tri_colored(
            [Vec3::X, Vec3::ZERO, Vec3::Z],
            [Vec3::ONE, Vec3::Z, Vec3::Y],
        );
        let expected_normals = rock.normals.clone();
        let corners = [
            (
                Mesh::ATTRIBUTE_POSITION,
                VertexAttributeValues::Float32x3(rock.positions.clone()),
            ),
            (
                Mesh::ATTRIBUTE_COLOR,
                VertexAttributeValues::Float32x4(rock.colors.clone()),
            ),
            (
                Mesh::ATTRIBUTE_UV_0,
                VertexAttributeValues::Float32x2(rock.owners.clone()),
            ),
            (
                Mesh::ATTRIBUTE_UV_1,
                VertexAttributeValues::Float32x2(if mixed {
                    rock.mix_uvs.clone()
                } else {
                    vec![[0.0, 0.5]; 6]
                }),
            ),
        ];
        let mesh = rock.finish().unwrap();
        assert!(terrain_normals(&mesh).eq(expected_normals.into_iter().map(Vec3::from_array)));
        assert_eq!(
            mesh.primitive_topology(),
            bevy::mesh::PrimitiveTopology::TriangleList
        );
        assert_eq!(mesh.count_vertices(), 6);
        for (attribute, expected) in corners {
            assert_eq!(
                mesh.attribute(attribute).unwrap().get_bytes(),
                expected.get_bytes(),
                "mixed={mixed} attribute={}",
                attribute.name
            );
        }
        assert!(mesh.get_index_buffer_bytes().is_none());
    }
}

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
fn cave_build_does_not_run_unrelated_pool_jobs_on_the_calling_thread() {
    use std::{sync::Barrier, thread, time::Duration};
    let pool = bevy::tasks::TaskPoolBuilder::new().num_threads(2).build();
    // Arrange for unrelated work to be at the head of the global queue
    // when the scene starts a batch. No elapsed-time threshold is asserted.
    let started = std::sync::Arc::new(Barrier::new(3));
    for _ in 0..2 {
        let started = started.clone();
        pool.spawn(async move {
            started.wait();
            thread::sleep(Duration::from_millis(75));
        })
        .detach();
    }
    started.wait();
    let unrelated = pool.spawn(async { thread::current().id() });
    let mut published = Vec::new();
    CaveWorld::default().build_on(&pool, &[IVec3::X, IVec3::ZERO], |chunk, _| {
        published.push(chunk)
    });
    assert_eq!(published, [IVec3::X, IVec3::ZERO]);
    assert_ne!(bevy::tasks::block_on(unrelated), thread::current().id());
}

#[test]
fn batched_chunks_match_serial_geometry_on_cold_and_warm_seams() {
    let mut cave = CaveWorld::default();
    let solid = Solid {
        key: 7,
        seen: true,
        lit: true,
    };
    let cells = [-1, 0, CHUNK - 1, CHUNK].map(|x| (IVec3::X * x, solid));
    cave.update(cells.into(), HashMap::new(), HashSet::new());
    let chunks = [IVec3::X, IVec3::ZERO, IVec3::NEG_X, IVec3::Y];
    let positions = |built: ChunkMeshes| {
        built.rock.map(|mesh| {
            let Some(VertexAttributeValues::Float32x3(points)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("missing positions")
            };
            points.clone()
        })
    };
    let expected = chunks.map(|chunk| (chunk, positions(cave.build(chunk))));
    assert!(expected[..3].iter().all(|(_, rock)| rock.is_some()));
    assert!(expected[3].1.is_none());
    let edges = std::mem::take(&mut cave.edges.0);
    assert!(!edges.is_empty());
    let samples = std::mem::take(&mut cave.displacement);
    assert!(!samples.is_empty());
    for _ in 0..2 {
        let mut actual = Vec::new();
        cave.build_chunks(&chunks, |chunk, built| {
            actual.push((chunk, positions(built)))
        });
        assert_eq!(actual, expected);
        assert_eq!(cave.displacement, samples);
        assert_eq!(cave.edges.0, edges);
    }
}

#[test]
fn cached_edges_follow_incident_topology_styles_and_floor_pins() {
    let mut world = CaveWorld::default();
    let cell = IVec3::NEG_X;
    let adjacent = IVec3::ZERO;
    let solid = Solid {
        key: 7,
        seen: true,
        lit: true,
    };
    let mut solids = HashMap::from([(cell, solid)]);
    let open = HashMap::from([(cell + IVec3::Y, Appearance::Lit)]);
    let chunk = chunk_of(cell);
    let positions = |world: &mut CaveWorld| {
        let mesh = world.build(chunk).rock.unwrap();
        let Some(VertexAttributeValues::Float32x3(points)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("missing positions")
        };
        points.clone()
    };
    let compare = |world: &mut CaveWorld| {
        let warm = positions(world);
        world.edges.0.clear();
        assert_eq!(
            warm,
            positions(world),
            "warm geometry differs from a fresh build"
        );
        warm
    };
    world.update(solids.clone(), open.clone(), HashSet::new());
    let isolated = positions(&mut world);
    let smooth = world.edges.0.clone();
    world.update(
        solids.clone(),
        HashMap::from([(cell + IVec3::Y, Appearance::Unlit)]),
        HashSet::new(),
    );
    assert_eq!(
        world.edges.0, smooth,
        "light changes reuse the same edge samples"
    );
    solids.insert(adjacent, solid);
    world.update(solids.clone(), open.clone(), HashSet::new());
    let joined = compare(&mut world);
    assert_ne!(isolated, joined);
    world.update_styles(
        HashMap::from([(
            adjacent,
            CaveStyle {
                form: CaveForm::Coursed,
                ..default()
            },
        )]),
        HashMap::new(),
    );
    assert_ne!(compare(&mut world), joined);
    world.update_styles(HashMap::new(), HashMap::new());
    assert_eq!(compare(&mut world), joined);
    world.update(
        solids.clone(),
        open.clone(),
        HashSet::from([adjacent + IVec3::Y]),
    );
    assert_ne!(compare(&mut world), joined);
    solids.remove(&adjacent);
    world.update(solids, open, HashSet::new());
    assert_eq!(compare(&mut world), isolated);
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
    for mesh in lit.crystals.iter().flatten() {
        assert!(mesh.contains_attribute(Mesh::ATTRIBUTE_NORMAL));
        assert!(mesh.contains_attribute(Mesh::ATTRIBUTE_COLOR));
        assert!(!mesh.contains_attribute(Mesh::ATTRIBUTE_UV_0));
        assert!(!mesh.contains_attribute(Mesh::ATTRIBUTE_UV_1));
        assert_eq!(mesh.get_vertex_buffer_size(), mesh.count_vertices() * 40);
    }
    let rock = lit.rock.as_ref().unwrap();
    assert!(rock.contains_attribute(Mesh::ATTRIBUTE_UV_0));
    assert!(rock.contains_attribute(Mesh::ATTRIBUTE_UV_1));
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
fn indexed_floor_pins_match_lattice_distances_at_tile_and_level_boundaries() {
    let mut world = CaveWorld::default();
    let mut blockers = HashSet::from([
        IVec3::new(-9, 0, 1),
        IVec3::new(9, 0, 0),
        IVec3::new(1, -8, 8),
        IVec3::new(-7, 8, -1),
    ]);
    for _ in 0..2 {
        world.update(HashMap::new(), HashMap::new(), blockers.clone());
        for level in [-8, -1, 0, 1, 8] {
            for x in -66..=66 {
                for z in (-18..=66).step_by(2) {
                    let lattice = IVec3::new(x, level * 2 * N - N, z);
                    let p = lattice.as_vec3() / (2 * N) as f32;
                    let distance = blockers
                        .iter()
                        .filter(|cell| cell.y == level)
                        .map(|cell| p.xz().distance_squared(cell.as_vec3().xz()))
                        .fold(f32::INFINITY, f32::min);
                    let expected = ((distance.sqrt() - 0.85) / 0.80).clamp(0.0, 1.0);
                    assert_eq!(world.floor_pins.scale(lattice), expected, "{lattice:?}");
                    if expected < 1.0 {
                        let base = IVec3::new(p.x.round() as i32, level, p.z.round() as i32);
                        for at in [base, base - IVec3::Y] {
                            assert!(world.floor_pins.near(chunk_of(at)));
                        }
                    }
                }
            }
        }
        blockers.clear();
    }
}

#[test]
fn face_lighting_matches_direct_neighbor_queries_for_every_corner_mask() {
    let mut world = CaveWorld::default();
    let cell = IVec3::ZERO;
    let d = IVec3::Y;
    let (u, v) = (IVec3::X, IVec3::NEG_Z);
    let solid = Solid {
        seen: true,
        lit: true,
        key: 7,
    };
    let surface = CaveSurface::Sculpted;
    for (offset, other) in [
        (-u, CaveSurface::Wood),
        (u, CaveSurface::Stone),
        (-v, CaveSurface::Ice),
        (v, CaveSurface::Sculpted),
    ] {
        world.solids.insert(offset, solid);
        world.cell_styles.insert(
            offset,
            CaveStyle {
                surface: other,
                ..default()
            },
        );
    }
    for mask in 0..256 {
        for (bit, offset) in [-u, u, -v, v, -u - v, -u + v, u - v, u + v]
            .into_iter()
            .enumerate()
        {
            if mask & (1 << bit) != 0 {
                world.solids.insert(d + offset, solid);
            } else {
                world.solids.remove(&(d + offset));
            }
        }
        for buried in [true, false] {
            let lighting = neighborhood::FaceLighting::new(&world, cell, d, u, v, surface, buried);
            for i in 0..=N {
                for j in 0..=N {
                    let a = (2 * i - N) as f32 / N as f32;
                    let b = (2 * j - N) as f32 / N as f32;
                    let du = if a > 0.0 { u } else { -u };
                    let dv = if b > 0.0 { v } else { -v };
                    let occ = |delta| f32::from(u8::from(world.solid(d + delta)));
                    let shade = (1.0
                        - 0.42
                            * (occ(du) * a.powi(2)
                                + occ(dv) * b.powi(2)
                                + occ(du + dv) * a.powi(2) * b.powi(2) * 0.6))
                        .max(0.35);
                    let mut tint = Vec3::ZERO;
                    let mut total = 0.0;
                    for (coord, delta) in [(a, du), (b, dv)] {
                        let other = world.cell_styles[&delta].surface;
                        if buried || world.solid(d + delta) || other == surface {
                            continue;
                        }
                        let t = ((coord.abs() - 0.20) / 0.80).clamp(0.0, 1.0);
                        let w = t * t * (3.0 - 2.0 * t);
                        let ratio = (other.boundary_albedo()
                            / surface.boundary_albedo().max(Vec3::splat(0.08)))
                        .clamp(Vec3::splat(0.68), Vec3::splat(1.38));
                        tint += Vec3::ONE.lerp(ratio, 0.46 * w) * w;
                        total += w;
                    }
                    assert_eq!(
                        lighting.sample(a, b),
                        (shade, if total > 0.0 { tint / total } else { Vec3::ONE })
                    );
                }
            }
        }
    }
}

#[test]
fn moving_a_blocker_refreshes_the_other_side_of_the_chunk_seam() {
    let solid = Solid {
        key: 88,
        seen: true,
        lit: true,
    };
    for axis in [IVec3::X, IVec3::Z] {
        for boundary in [-CHUNK, 0, CHUNK] {
            let mut cave = CaveWorld::default();
            let left = axis * (boundary - 1) - IVec3::Y;
            let right = left + axis;
            let blocker = right + axis + IVec3::Y;
            let solids = HashMap::from([(left, solid), (right, solid)]);
            let open = HashMap::from([
                (left + IVec3::Y, Appearance::Lit),
                (right + IVec3::Y, Appearance::Lit),
            ]);
            cave.update(solids.clone(), open.clone(), HashSet::new());
            let grid = |world: &mut CaveWorld, cell| {
                let mut grid = FaceGrid::default();
                world.face_with_blocked(
                    &mut Builder::default(),
                    SurfaceFace {
                        cell,
                        direction: IVec3::Y,
                    },
                    Vec3::ONE,
                    CaveStyle::default(),
                    &mut ChunkScratch {
                        blocked: true,
                        ..default()
                    },
                    Some(&mut grid),
                );
                grid
            };
            let initial = grid(&mut cave, left);
            for blocked in [true, false] {
                let dirty = cave.update(
                    solids.clone(),
                    open.clone(),
                    if blocked {
                        HashSet::from([blocker])
                    } else {
                        HashSet::new()
                    },
                );
                let a = grid(&mut cave, left);
                let b = grid(&mut cave, right);
                assert_eq!(
                    initial != a,
                    blocked,
                    "the blocker must actually change the far face"
                );
                for i in 0..=N as usize {
                    if axis == IVec3::X {
                        assert_eq!(a[N as usize][i], b[0][i]);
                    } else {
                        assert_eq!(a[i][0], b[i][N as usize]);
                    }
                }
                assert!(
                    dirty.contains(&chunk_of(left)),
                    "stale floor at {left:?} after changing {blocker:?}"
                );
                assert!(dirty.contains(&chunk_of(right)));
            }
        }
    }
}

#[test]
fn clearance_across_chunks_tracks_disclosure_but_not_distant_light_changes() {
    let floor = IVec3::new(4, CHUNK - 1, 4);
    let upper = floor + 2 * IVec3::Y;
    let solid = Solid {
        key: 7,
        seen: true,
        lit: true,
    };
    let base = HashMap::from([(floor, solid)]);
    let mut world = CaveWorld::default();
    world.update(base.clone(), HashMap::new(), HashSet::new());
    let open = HashMap::from([(upper, Appearance::Lit)]);
    let dirty = world.update(base.clone(), open.clone(), HashSet::new());
    assert!(
        dirty.contains(&chunk_of(floor)),
        "tall root clearance changed"
    );
    let dirty = world.update(
        base.clone(),
        HashMap::from([(upper, Appearance::Unlit)]),
        HashSet::new(),
    );
    assert!(!dirty.contains(&chunk_of(floor)));
    let mut wall = base.clone();
    wall.insert(upper + IVec3::X, solid);
    let dirty = world.update(wall, open.clone(), HashSet::new());
    assert!(dirty.contains(&chunk_of(floor)));
    let dirty = world.update(base, open, HashSet::new());
    assert!(dirty.contains(&chunk_of(floor)));
}

#[test]
fn open_or_item_changes_keep_the_solid_index() {
    let mut world = cave(75, true, true, true);
    let (&chunk, cells) = world.chunk_solids.iter_mut().next().unwrap();
    cells.reserve(100);
    let capacity = cells.capacity();
    let mut open = world.open.clone();
    open.insert(IVec3::Y, Appearance::Unlit);
    for blocked in [HashSet::new(), HashSet::from([IVec3::Y])] {
        world.update(world.solids.clone(), open.clone(), blocked);
        assert_eq!(world.chunk_solids[&chunk].capacity(), capacity);
    }
}

#[test]
fn light_changes_only_rebuild_chunks_that_read_the_changed_coverage() {
    let mut world = CaveWorld::default();
    let air = IVec3::ZERO;
    let floor = air - IVec3::Y;
    let wall = air - IVec3::X;
    let solid = Solid {
        seen: true,
        lit: true,
        key: 12,
    };
    let mut solids = HashMap::from([(floor, solid), (wall, solid), (floor - IVec3::X, solid)]);
    let open = HashMap::from([(air, Appearance::Lit)]);
    world.update(solids.clone(), open.clone(), HashSet::new());
    solids.get_mut(&floor).unwrap().lit = false;
    assert_eq!(
        world.update(solids.clone(), open, HashSet::new()),
        HashSet::from([chunk_of(floor)])
    );
    let unlit = HashMap::from([(air, Appearance::Unlit)]);
    assert_eq!(
        world.update(solids, unlit, HashSet::new()),
        HashSet::from([chunk_of(air), chunk_of(floor), chunk_of(wall)])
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
    let top = colors
        .iter()
        .zip(terrain_normals(&mesh))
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
        (CaveSurface::Watercourse, CaveForm::Sculpted),
        (CaveSurface::Rootwork, CaveForm::Sculpted),
        (CaveSurface::Geode, CaveForm::Sculpted),
        (CaveSurface::Talus, CaveForm::Sculpted),
        (CaveSurface::Sinter, CaveForm::Sculpted),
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
    let mut observed_top = 0usize;
    let mut inferred_sides = 0usize;
    for (uv, n) in uvs.iter().zip(terrain_normals(mesh)) {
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
    for (base, deposit, hero, token) in [
        (
            CaveSurface::Sewer,
            CaveSurface::Watercourse,
            HeroPair::SewerOutfall,
            "stone.waterworn",
        ),
        (
            CaveSurface::Stone,
            CaveSurface::Rootwork,
            HeroPair::RootedStone,
            "earth.rootbound",
        ),
        (
            CaveSurface::MineRock,
            CaveSurface::Geode,
            HeroPair::MineGeode,
            "stone.geode",
        ),
        (
            CaveSurface::MineRock,
            CaveSurface::Talus,
            HeroPair::MineFall,
            "stone.talus",
        ),
        (
            CaveSurface::Ice,
            CaveSurface::Sinter,
            HeroPair::ThawVent,
            "stone.sinter",
        ),
    ] {
        let view = tor_protocol::AtmosphereView {
            surface: Some(token.into()),
            ..Default::default()
        };
        assert_eq!(CaveStyle::from_atmosphere(Some(&view)).surface, deposit);
        let (forward, _, forward_deposit) = HeroPair::detect(base, deposit).unwrap();
        let (reverse, _, reverse_deposit) = HeroPair::detect(deposit, base).unwrap();
        assert_eq!((forward, reverse), (hero, hero));
        assert!(forward_deposit && !reverse_deposit);
    }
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
    use bevy::mesh::VertexAttributeValues;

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
    // does not compile a second copy of cave.wesl.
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

#[test]
fn every_surface_has_repeatable_uncommon_and_rare_relief() {
    use landmarks::Frequency::{Rare, Uncommon};
    let tally = (0..8192).fold([0, 0], |mut tally, seed| {
        match landmarks::frequency(seed) {
            Some(Uncommon) => tally[0] += 1,
            Some(Rare) => tally[1] += 1,
            None => {}
        }
        tally
    });
    assert!(
        (950..1450).contains(&tally[0]) && (190..390).contains(&tally[1]),
        "{tally:?}"
    );
    for surface in CaveSurface::ALL {
        let draw = |tier| {
            let mut b = Builder::default();
            landmarks::draw(
                &mut b,
                CaveStyle {
                    surface,
                    ..Default::default()
                },
                tier,
                Vec3::ZERO,
                Vec3::Z,
                0.72,
                15,
                Vec3::ONE,
            );
            assert!(b.positions.len() >= 24, "{surface:?}");
            assert!(b
                .positions
                .iter()
                .all(|v| v.iter().all(|p| p.is_finite() && p.abs() < 0.86)));
            let depth = b
                .positions
                .iter()
                .map(|p| p[2])
                .fold(f32::INFINITY, f32::min);
            assert!(depth < -0.07, "flat relief for {surface:?}");
            b.positions
        };
        let rare = draw(Rare);
        assert_ne!(draw(Uncommon), rare, "{surface:?}");
        assert_eq!(draw(Rare), rare, "{surface:?}");
    }
}

#[test]
fn blended_wall_relief_uses_both_materials_in_all_contact_recipes() {
    let mut heroes = std::collections::BTreeSet::new();
    let mut automatic = std::collections::BTreeSet::new();
    for a in CaveSurface::ALL {
        for b in CaveSurface::ALL {
            let Some((key, _)) = MixKey::canonical(
                a,
                CaveForm::Sculpted,
                b,
                CaveForm::Sculpted,
                0.5,
                MixStyle::Auto,
            ) else {
                continue;
            };
            if key.hero == HeroPair::None {
                automatic.insert(key.resolved_style);
            } else {
                heroes.insert(key.hero);
            }
            let build = |substrate| {
                let mut mesh = Builder::default();
                landmarks::contact(
                    &mut mesh,
                    key,
                    substrate,
                    Vec3::ZERO,
                    Vec3::Z,
                    31,
                    Vec3::ONE,
                );
                assert!(!mesh.positions.is_empty());
                mesh.positions
            };
            assert_ne!(build(true), build(false), "{key:?}");
        }
    }
    assert_eq!(
        heroes,
        std::collections::BTreeSet::from([
            HeroPair::StoneEarth,
            HeroPair::BasaltIce,
            HeroPair::WoodEarth,
            HeroPair::AncientSand,
            HeroPair::LimestoneBasalt,
            HeroPair::MetalIce,
            HeroPair::SewerEarth,
            HeroPair::SewerStone,
            HeroPair::FungalStone,
            HeroPair::ObsidianIce,
            HeroPair::SewerOutfall,
            HeroPair::RootedStone,
            HeroPair::MineGeode,
            HeroPair::MineFall,
            HeroPair::ThawVent,
            HeroPair::MegalithIce,
            HeroPair::MegalithEarth,
            HeroPair::MegalithRoots,
        ])
    );
    assert_eq!(automatic.len(), 4);
}

#[test]
fn rare_landmarks_use_vertical_clearance_and_retain_biome_variants() {
    let build = |surface, form, finish, tall, key| {
        let cell = IVec3::ZERO;
        let solid = Solid {
            seen: true,
            lit: true,
            key,
        };
        let style = CaveStyle {
            surface,
            form,
            finish,
            formations: true,
            ..Default::default()
        };
        let mut solids = HashMap::from([(cell, solid), (IVec3::Y + IVec3::Z, solid)]);
        if tall {
            solids.insert(2 * IVec3::Y + IVec3::Z, solid);
        }
        let mut cave = CaveWorld::default();
        cave.update(
            solids,
            HashMap::from([(IVec3::Y, Appearance::Lit)]),
            HashSet::new(),
        );
        let mut builder = Builder::default();
        cave.decorate_biome_wall_features(&mut builder, cell, solid, style);
        builder.positions
    };
    let uncommon = 0;
    let rare = 28;
    assert_eq!(
        landmarks::frequency(uncommon),
        Some(landmarks::Frequency::Uncommon)
    );
    assert_eq!(landmarks::frequency(rare), Some(landmarks::Frequency::Rare));
    for key in [uncommon, rare] {
        let crypt = build(
            CaveSurface::Granite,
            CaveForm::Coursed,
            CaveFinish::Worn,
            true,
            key,
        );
        let granite = build(
            CaveSurface::Granite,
            CaveForm::Sculpted,
            CaveFinish::Worn,
            true,
            key,
        );
        let flooded = build(
            CaveSurface::Ancient,
            CaveForm::Coursed,
            CaveFinish::Damp,
            true,
            key,
        );
        let ancient = build(
            CaveSurface::Ancient,
            CaveForm::Coursed,
            CaveFinish::Worn,
            true,
            key,
        );
        assert_ne!(crypt, granite);
        assert_ne!(flooded, ancient);
    }
    let top = |tall| {
        build(
            CaveSurface::Rootwork,
            CaveForm::Coursed,
            CaveFinish::Worn,
            tall,
            rare,
        )
        .iter()
        .map(|vertex| vertex[1])
        .fold(f32::NEG_INFINITY, f32::max)
    };
    assert!(top(true) > top(false) + 0.30);
}

#[test]
fn mixed_landmarks_follow_weight_and_keep_the_same_surface_when_reversed() {
    let stone = CaveStyle {
        surface: CaveSurface::Stone,
        form: CaveForm::Coursed,
        ..Default::default()
    };
    let roots = CaveStyle {
        surface: CaveSurface::Rootwork,
        form: CaveForm::Packed,
        ..Default::default()
    };
    for weight in [0.0, 0.125, 0.5, 0.875, 1.0] {
        let forward = stone.with_mix(BiomeMix::new(roots.surface, roots.form, weight));
        let reverse = roots.with_mix(BiomeMix::new(stone.surface, stone.form, 1.0 - weight));
        let mut count = 0;
        for seed in 0..1024 {
            let a = forward.landmark_style(seed);
            let b = reverse.landmark_style(seed);
            assert_eq!((a.surface, a.form), (b.surface, b.form));
            count += usize::from(a.surface == roots.surface);
        }
        assert!((count as f32 / 1024.0 - weight).abs() < 0.045);
    }
}

#[test]
fn collapse_banks_have_large_heads_and_low_scatter_on_walkable_floors() {
    let height = |limit| {
        let mut b = Builder::default();
        biome_deposit(
            &mut b,
            CaveSurface::Talus,
            Vec3::ZERO,
            Vec3::Z,
            limit,
            41,
            Vec3::ONE,
        );
        b.positions.iter().map(|p| p[1]).fold(0.0, f32::max)
    };
    assert!(height(0.72) > 0.32);
    assert!(height(0.09) < 0.09);
}

#[test]
fn weak_rogue_contacts_emit_the_intruding_surface_in_both_orders() {
    use CaveSurface::*;
    for (host, vein, form, other_form) in [
        (Earth, Rootwork, CaveForm::Packed, CaveForm::Coursed),
        (Sandstone, Limestone, CaveForm::Sculpted, CaveForm::Sculpted),
    ] {
        for weight in [0.14, 0.28] {
            let (key, _) =
                MixKey::canonical(host, form, vein, other_form, weight, MixStyle::Auto).unwrap();
            let (rev, _) =
                MixKey::canonical(vein, other_form, host, form, 1.0 - weight, MixStyle::Auto)
                    .unwrap();
            let intrusion = landmarks::Intrusion::at(key).unwrap();
            assert_eq!(key.hero, HeroPair::None);
            assert_eq!(intrusion.material(), vein);
            assert_eq!(landmarks::Intrusion::at(rev), Some(intrusion));
            let mut wall = Builder::default();
            intrusion.wall(&mut wall, Vec3::ZERO, Vec3::Z, 13, Vec3::ONE);
            assert!(wall.positions.iter().any(|p| p[2] > 0.07));
            assert!(wall.positions.iter().any(|p| p[2] <= 0.0));
            let mut floor = Builder::default();
            intrusion.floor(&mut floor, Vec3::ZERO, 13, Vec3::ONE, |p| p);
            let top = floor.positions.iter().map(|p| p[1]).fold(0.0, f32::max);
            assert!((0.012..0.09).contains(&top), "{top}");
            assert!(floor.positions.iter().any(|p| p[0].hypot(p[2]) > 0.14));
        }
    }
}

/// Exercise the production wall/floor decoration path in isolation.
fn legacy_contact_geometry(
    host: CaveSurface,
    deposit: CaveSurface,
    weight: f32,
    face: IVec3,
    narrow: bool,
    seeds: std::ops::Range<u64>,
) -> [Builder; CaveSurface::COUNT] {
    let mut world = CaveWorld::default();
    let mut solid = Solid {
        seen: true,
        lit: true,
        key: 0,
    };
    let mut solids = HashMap::from([(IVec3::ZERO, solid)]);
    if narrow {
        solids.insert(face * 2, solid);
    }
    world.update(
        solids,
        HashMap::from([(face, Appearance::Lit)]),
        HashSet::new(),
    );
    let style = CaveStyle {
        surface: host,
        form: CaveForm::Sculpted,
        ..Default::default()
    }
    .with_mix(BiomeMix::new(deposit, CaveForm::Sculpted, weight));
    world.update_styles(HashMap::from([(IVec3::ZERO, style)]), HashMap::new());
    let mut meshes = std::array::from_fn(|_| Builder::default());
    for seed in seeds {
        solid.key = seed;
        world.decorate_biome_mix_features(
            &mut meshes,
            IVec3::ZERO,
            solid,
            Appearance::Lit,
            None,
            &[],
        );
    }
    meshes
}

#[test]
fn buried_ashlar_has_a_low_sand_drift_meeting_the_exposed_masonry_in_both_orders() {
    use CaveSurface::{Ancient, Sandstone};
    for (a, b, weight) in [(Ancient, Sandstone, 0.28), (Sandstone, Ancient, 0.72)] {
        let meshes = legacy_contact_geometry(a, b, weight, IVec3::Y, false, 1..33);
        let sand = &meshes[Sandstone.index()];
        assert!(
            !sand.positions.is_empty(),
            "the sand should bank against the plinth"
        );
        assert!(sand.normals.iter().any(|n| n[1] > 0.85));
        assert!(sand.normals.iter().any(|n| n[1] > 0.1 && n[1] < 0.8));
        assert!(!meshes[Ancient.index()].positions.is_empty());
        assert!(sand
            .positions
            .iter()
            .all(|p| p[0].abs() < 0.5 && p[2].abs() < 0.5));
    }
    let pure = legacy_contact_geometry(Ancient, Sandstone, 0.0, IVec3::Y, false, 1..33);
    assert!(pure.iter().all(|mesh| mesh.positions.is_empty()));
}

#[test]
fn fungal_brackets_project_into_open_wall_space_and_leave_narrow_passages_clear() {
    use CaveSurface::{Fungal, Limestone};
    for (host, vein, weight) in [(Limestone, Fungal, 0.28), (Fungal, Limestone, 0.72)] {
        let open = legacy_contact_geometry(host, vein, weight, IVec3::Z, false, 1..33);
        let caps = &open[Fungal.index()];
        assert!(caps.positions.iter().any(|p| p[2] > 0.61));
        assert!(caps.normals.iter().any(|n| n[1] < -0.5));
        assert!(caps.normals.iter().any(|n| n[1] > 0.65));
        let tight = legacy_contact_geometry(host, vein, weight, IVec3::Z, true, 1..33);
        assert!(tight[Fungal.index()].positions.is_empty());
    }
}

#[test]
fn fungal_floor_colonies_lift_their_rims_clear_of_the_stems() {
    use CaveSurface::{Fungal, Limestone};
    for (host, secondary, weight) in [(Fungal, Limestone, 0.28), (Limestone, Fungal, 0.72)] {
        let meshes = legacy_contact_geometry(host, secondary, weight, IVec3::Y, false, 1..65);
        let colony = &meshes[Fungal.index()];
        let lowest = colony
            .positions
            .iter()
            .map(|p| p[1])
            .fold(f32::INFINITY, f32::min);
        let highest = colony
            .positions
            .iter()
            .map(|p| p[1])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            highest - lowest > 0.22,
            "floor fungus lacks a raised silhouette: {}",
            highest - lowest
        );
        assert!(
            colony
                .normals
                .iter()
                .zip(&colony.positions)
                .any(|(n, p)| p[1] > lowest + 0.16 && n[1] < -0.25),
            "the elevated lip needs a visible underside"
        );
    }
}

#[test]
fn windblown_courses_and_fungal_rosettes_leave_open_ground_between_groups() {
    use CaveSurface::{Ancient, Fungal, Limestone, Sandstone};
    for (host, deposit) in [(Ancient, Sandstone), (Limestone, Fungal)] {
        let sites = (1..=128)
            .filter(|&seed| {
                let meshes =
                    legacy_contact_geometry(host, deposit, 0.5, IVec3::Y, false, seed..seed + 1);
                !meshes[deposit.index()].positions.is_empty()
            })
            .count();
        assert!(
            (8..=46).contains(&sites),
            "{host:?} and {deposit:?} decorated {sites}/128 sites"
        );
    }
}

#[test]
fn megalith_exposed_faces_have_deep_stones_and_shallow_flags() {
    let cell = IVec3::ZERO;
    let solid = Solid {
        key: 71,
        seen: true,
        lit: true,
    };
    let mut cave = CaveWorld::default();
    cave.update(
        HashMap::from([(cell, solid)]),
        HashMap::from([(IVec3::Z, Appearance::Lit), (IVec3::Y, Appearance::Lit)]),
        HashSet::new(),
    );
    let style = CaveStyle {
        surface: CaveSurface::Megalith,
        form: CaveForm::Coursed,
        support_dir: IVec3::Y,
        ..Default::default()
    };
    for (direction, axis, minimum, maximum) in
        [(IVec3::Z, 2, 0.14, 0.36), (IVec3::Y, 1, 0.035, 0.10)]
    {
        let mut mesh = Builder::default();
        cave.face(&mut mesh, cell, direction, Vec3::ONE, style);
        let outer = mesh
            .positions
            .iter()
            .map(|p| p[axis] - 0.5)
            .fold(0.0f32, f32::max);
        assert!(
            (minimum..maximum).contains(&outer),
            "stone projection {outer} on {direction:?}"
        );
        assert!(
            mesh.normals.iter().any(|n| (0.12..0.90).contains(&n[axis])),
            "real sloping fracture face"
        );
        assert!(
            mesh.positions.iter().any(|p| p[axis] < 0.52),
            "joint bed remains below the stone"
        );
    }
    cave.update(
        HashMap::from([(cell, solid), (IVec3::Z, solid)]),
        HashMap::new(),
        HashSet::new(),
    );
    let mut inferred = Builder::default();
    cave.face(&mut inferred, cell, IVec3::Y, Vec3::ONE, style);
    assert!(
        inferred.positions.iter().all(|p| p[1] < 0.53),
        "an undisclosed wall top must not sprout floor slabs"
    );
    let mut buried = Builder::default();
    cave.face(&mut buried, cell, IVec3::Z, Vec3::ONE, style);
    assert!(
        buried.positions.iter().all(|p| p[2] < 0.60),
        "no masonry across a buried cut"
    );
}

#[test]
fn megalith_stones_meet_at_the_same_depth_and_blend_across_cells() {
    let left = IVec3::new(7, 0, 0);
    let right = left + IVec3::X;
    let solid = Solid {
        key: 317,
        seen: true,
        lit: true,
    };
    let mut cave = CaveWorld::default();
    cave.update(
        HashMap::from([(left, solid), (right, solid)]),
        HashMap::from([
            (left + IVec3::Z, Appearance::Lit),
            (right + IVec3::Z, Appearance::Lit),
        ]),
        HashSet::new(),
    );
    let style = |w| {
        CaveStyle {
            surface: CaveSurface::Megalith,
            form: CaveForm::Coursed,
            support_dir: IVec3::Y,
            ..Default::default()
        }
        .with_mix(BiomeMix::new(CaveSurface::Ancient, CaveForm::Coursed, w))
    };
    cave.update_styles(
        HashMap::from([(left, style(0.16)), (right, style(0.40))]),
        HashMap::new(),
    );
    let mut profiles = Vec::new();
    for (cell, style) in [(left, style(0.16)), (right, style(0.40))] {
        let mut mesh = Builder::mixed();
        cave.face(&mut mesh, cell, IVec3::Z, Vec3::ONE, style);
        let profile: std::collections::BTreeSet<_> = mesh
            .positions
            .iter()
            .zip(&mesh.mix_uvs)
            .filter(|(p, _)| (p[0] - 7.5).abs() < 0.0001 && p[2] > 0.53)
            .map(|(p, uv)| {
                (
                    (p[1] * 1000.0).round() as i32,
                    (p[2] * 1000.0).round() as i32,
                    (uv[0] * 1000.0).round() as i32,
                )
            })
            .collect();
        assert!(profile.len() >= 2);
        profiles.push(profile);
    }
    assert_eq!(profiles[0], profiles[1]);
}

#[test]
fn mixed_glacial_wall_and_buried_face_share_cutaway_edge_displacement() {
    let mut cave = CaveWorld::default();
    let cell = IVec3::ZERO;
    let adjacent = IVec3::X;
    let style = CaveStyle {
        surface: CaveSurface::Ice,
        form: CaveForm::Sculpted,
        mix: Some(BiomeMix::new(
            CaveSurface::Megalith,
            CaveForm::Coursed,
            0.64,
        )),
        ..default()
    };
    for at in [cell, adjacent] {
        cave.solids.insert(
            at,
            Solid {
                key: 3,
                seen: true,
                lit: true,
            },
        );
        cave.cell_styles.insert(at, style);
    }
    let lattice = IVec3::new(N, 0, N);
    for (weight, expected) in [(0.16, 0.84), (0.40, 0.60), (0.64, 0.36)] {
        let mut ice = style;
        ice.mix.as_mut().unwrap().weight = weight;
        let stone = CaveStyle {
            surface: CaveSurface::Megalith,
            form: CaveForm::Coursed,
            mix: Some(BiomeMix::new(
                CaveSurface::Ice,
                CaveForm::Sculpted,
                expected,
            )),
            ..default()
        };
        cave.cell_styles.insert(cell, ice);
        cave.cell_styles.insert(adjacent, stone);
        let exposed = cave.edge_displacement(cell, lattice, ice);
        let buried = cave.edge_displacement(adjacent, lattice, stone);
        assert_eq!(exposed, buried, "the wall cut opens between its two faces");
        assert!(
            (exposed - expected).abs() < 0.00001,
            "stone weight {weight} left {exposed} of the glacial relief"
        );
    }
}

#[test]
fn megalith_cutaway_caps_fill_the_stone_to_the_cell_boundary() {
    let mut cave = CaveWorld::default();
    let cells: Vec<_> = (1..=6).map(|x| IVec3::new(x, 0, 1)).collect();
    let style = CaveStyle {
        surface: CaveSurface::Megalith,
        form: CaveForm::Coursed,
        support_dir: IVec3::Y,
        ..default()
    };
    cave.update(
        cells
            .iter()
            .map(|c| {
                (
                    *c,
                    Solid {
                        key: 3,
                        seen: true,
                        lit: true,
                    },
                )
            })
            .collect(),
        cells
            .iter()
            .map(|c| (*c + IVec3::Z, Appearance::Lit))
            .collect(),
        HashSet::new(),
    );
    cave.update_styles(cells.iter().map(|c| (*c, style)).collect(), HashMap::new());
    cave.cut_level = Some(0);
    let chunk = cave.build(IVec3::ZERO);
    let mesh = &chunk
        .styled_rock
        .iter()
        .find(|(s, _)| *s == CaveSurface::Megalith)
        .unwrap()
        .1;
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("missing positions")
    };
    let caps: Vec<_> = points
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|t| t.iter().all(|p| (p[1] + 0.15).abs() < 0.00001))
        .map(|t| t.map(|p| Vec2::new(p[0], p[2])))
        .collect();
    let mut checked = 0;
    for &cell in &cells[..5] {
        let mut wall = Builder::default();
        cave.face(&mut wall, cell, IVec3::Z, Vec3::ONE, style);
        let mut edges = Vec::new();
        cutaway::slice_edges(&wall.positions, -0.15, &mut edges);
        let boundary = cell.x as f32 + 0.5;
        let outer = edges
            .iter()
            .flatten()
            .filter(|p| (p.x - boundary).abs() < 0.0001)
            .map(|p| p.z)
            .fold(1.5f32, f32::max);
        if outer < 1.58 {
            continue;
        }
        let probe = Vec2::new(boundary - 0.001, 1.5 + (outer - 1.5) * 0.65);
        let inside = caps.iter().any(|&[a, b, c]| {
            if (b - a).perp_dot(c - a).abs() < 0.000001 {
                return false;
            }
            let signs = [
                (b - a).perp_dot(probe - a),
                (c - b).perp_dot(probe - b),
                (a - c).perp_dot(probe - c),
            ];
            signs.iter().all(|s| *s >= -0.000001) || signs.iter().all(|s| *s <= 0.000001)
        });
        assert!(inside, "missing cross-section at {probe:?}");
        checked += 1;
    }
    assert!(checked >= 2);
}

#[test]
fn rough_floors_and_roots_have_real_relief_at_play_scale() {
    let mut cave = CaveWorld::default();
    let solid = Solid {
        key: 21,
        seen: true,
        lit: true,
    };
    let mut ridges = [0, 0];
    let mut varied_floor = false;
    for x in -4..5 {
        let cell = IVec3::new(x, 0, 0);
        let style = CaveStyle {
            surface: CaveSurface::Rootwork,
            form: CaveForm::Coursed,
            support_dir: IVec3::Y,
            ..Default::default()
        };
        cave.update(
            HashMap::from([(cell, solid)]),
            HashMap::from([
                (cell + IVec3::Z, Appearance::Lit),
                (cell + IVec3::Y, Appearance::Lit),
            ]),
            HashSet::new(),
        );
        cave.cell_styles.insert(cell, style);
        for (side, dir) in [IVec3::Y, IVec3::Z].into_iter().enumerate() {
            let mut mesh = Builder::default();
            cave.face(&mut mesh, cell, dir, Vec3::ONE, style);
            let axis = dir.as_vec3();
            let high = mesh
                .positions
                .iter()
                .map(|p| (Vec3::from_array(*p) - cell.as_vec3()).dot(axis) - 0.5)
                .fold(0.0f32, f32::max);
            if high > 0.105
                && mesh
                    .normals
                    .iter()
                    .any(|n| Vec3::from_array(*n).dot(axis) < -0.15)
            {
                ridges[side] += 1;
            }
        }
        let y = cave.floor_y_offset(x as f32 + 1.0 / 6.0, 1.0 / 6.0, cell);
        varied_floor |= y.abs() > 0.045;
    }
    assert!(
        varied_floor,
        "the ground itself should rise and dip beneath the roots"
    );
    assert!(
        ridges.iter().all(|n| *n > 0),
        "need raised, undercut roots on floor and wall: {ridges:?}"
    );
}

#[test]
fn lifted_flags_have_canted_tops_on_the_actor_support_surface() {
    let mut cave = CaveWorld::default();
    let solid = Solid {
        key: 7,
        seen: true,
        lit: true,
    };
    let style = CaveStyle {
        surface: CaveSurface::Stone,
        form: CaveForm::Coursed,
        support_dir: IVec3::Y,
        ..Default::default()
    };
    let mut supported = 0;
    for x in -6..6 {
        let cell = IVec3::new(x, 0, 0);
        cave.update(
            HashMap::from([(cell, solid)]),
            HashMap::from([(cell + IVec3::Y, Appearance::Lit)]),
            HashSet::new(),
        );
        cave.cell_styles.insert(cell, style);
        let mut mesh = Builder::default();
        cave.face(&mut mesh, cell, IVec3::Y, Vec3::ONE, style);
        for p in mesh.positions {
            let p = Vec3::from_array(p);
            if ground_relief::flag_height(style, cell, p) > 0.045 {
                let h = cave.floor_y_offset(p.x, p.z, cell);
                if (p.y - 0.5 - h).abs() < 0.015 {
                    supported += 1;
                }
            }
        }
    }
    assert!(
        supported > 12,
        "raised slab faces must support actors at their visible height"
    );
}

#[test]
fn paving_breaks_at_the_buried_end_of_a_root() {
    let grid = std::array::from_fn(|i| {
        std::array::from_fn(|j| Vec3::new(i as f32 / N as f32, 0.0, j as f32 / N as f32))
    });
    let mut sockets = 0;
    for x in -20..20 {
        let mut mesh = Builder::default();
        ground_relief::roots(
            &mut mesh,
            &grid,
            0..0,
            SurfaceFace {
                cell: IVec3::new(x, 0, 0),
                direction: IVec3::Y,
            },
            0.5,
            CaveSurface::Stone,
            Vec3::ONE,
        );
        if mesh.positions.is_empty() {
            continue;
        }
        let bark = mesh
            .owners
            .iter()
            .position(|owner| owner[1] == 0.25)
            .unwrap();
        let trunk = Vec3::from_array(mesh.positions[bark]);
        let mut heights = Vec::new();
        for (&p, owner) in mesh.positions.iter().zip(&mesh.owners) {
            if owner[1] == 0.0 {
                let pos = Vec3::from_array(p);
                assert!(Vec2::new(pos.x - trunk.x, pos.z - trunk.z).length() < 0.39);
                heights.push(pos.y);
            }
        }
        assert!(
            heights.iter().any(|h| *h < 0.0) && heights.iter().any(|h| *h > 0.025),
            "fractured paving must meet the bed and rise beside the emerging root"
        );
        sockets += 1;
    }
    assert!(sockets >= 5);
}

#[test]
fn sewer_gutter_stays_recessed_across_tile_edges_and_rises_into_stone() {
    let mut cave = CaveWorld::default();
    let cells = [IVec3::ZERO, IVec3::X, IVec3::X * 2];
    let solid = Solid {
        key: 1,
        seen: true,
        lit: true,
    };
    cave.update(
        cells.map(|c| (c, solid)).into(),
        cells.map(|c| (c + IVec3::Y, Appearance::Lit)).into(),
        HashSet::new(),
    );
    let sewer = CaveStyle {
        surface: CaveSurface::Sewer,
        form: CaveForm::Coursed,
        support_dir: IVec3::Y,
        ..Default::default()
    };
    let stone = CaveStyle {
        surface: CaveSurface::Stone,
        ..sewer
    };
    for c in cells {
        cave.cell_styles
            .insert(c, if c.x < 2 { sewer } else { stone });
    }
    for c in [cells[0], cells[1]] {
        let edge = Vec3::new(0.5, 0.5, 1.0 / 6.0);
        let mut mesh = Builder::default();
        cave.face(&mut mesh, c, IVec3::Y, Vec3::ONE, sewer);
        let low = cave.floor_y_offset(edge.x, edge.z, c);
        assert!(low < -0.16, "runoff must pass below the tile joint: {low}");
        assert!(mesh
            .positions
            .iter()
            .map(|p| Vec3::from_array(*p))
            .any(|v| (v.x - edge.x).abs() < 0.0001
                && (v.z - edge.z).abs() < 0.0001
                && (v.y - edge.y - low).abs() < 0.0001));
        assert_eq!(cave.floor_y_offset(c.x as f32, 0.5, c), 0.0);
    }
    assert_eq!(cave.floor_y_offset(1.5, 0.0, cells[1]), 0.0);
    assert_eq!(cave.floor_y_offset(1.5, 0.0, cells[2]), 0.0);
}

#[test]
fn changing_a_drain_to_a_cut_floor_refreshes_both_banks() {
    let mut cave = CaveWorld::default();
    let right = IVec3::new(CHUNK, 0, 0);
    let left = right - IVec3::X;
    let solid = Solid {
        key: 17,
        seen: true,
        lit: true,
    };
    cave.update(
        [(left, solid), (right, solid)].into(),
        [
            (left + IVec3::Y, Appearance::Lit),
            (right + IVec3::Y, Appearance::Lit),
        ]
        .into(),
        HashSet::new(),
    );
    let style = CaveStyle {
        surface: CaveSurface::Sewer,
        form: CaveForm::Coursed,
        support_dir: IVec3::Y,
        ..Default::default()
    };
    let styles = HashMap::from([(left, style), (right, style)]);
    cave.update_styles(styles.clone(), HashMap::new());
    let at = right.x as f32 - 0.5;
    assert!(cave.floor_y_offset(at, 0.0, left) < -0.16);
    let cut = FaceStyle {
        cut_faces: 1 << 5,
        ..Default::default()
    };
    let dirty = cave.update_styles(styles.clone(), [(right, cut)].into());
    assert!(dirty.contains(&chunk_of(left)) && dirty.contains(&chunk_of(right)));
    assert_eq!(cave.floor_y_offset(at, 0.0, left), 0.0);
    assert_eq!(cave.floor_y_offset(at, 0.0, right), 0.0);
    let dirty = cave.update_styles(styles, HashMap::new());
    assert!(dirty.contains(&chunk_of(left)) && dirty.contains(&chunk_of(right)));
    assert!(cave.floor_y_offset(at, 0.0, left) < -0.16);
}

#[test]
fn dilute_clay_roots_arch_out_of_both_surfaces() {
    let share = 0.14;
    for normal in [IVec3::Y, IVec3::Z] {
        let axis = normal.as_vec3();
        let u = if normal == IVec3::Y { Vec3::X } else { Vec3::Y };
        let v = axis.cross(u);
        let grid = std::array::from_fn(|i| {
            std::array::from_fn(|j| u * i as f32 / N as f32 + v * j as f32 / N as f32)
        });
        let mut arches = 0;
        for x in -32..32 {
            let mut mesh = Builder::default();
            ground_relief::roots(
                &mut mesh,
                &grid,
                0..0,
                SurfaceFace {
                    cell: IVec3::new(x, 0, 4),
                    direction: normal,
                },
                share,
                CaveSurface::Earth,
                Vec3::ONE,
            );
            let heights: Vec<_> = mesh
                .positions
                .iter()
                .map(|p| Vec3::from_array(*p).dot(axis))
                .collect();
            if heights.iter().any(|h| *h > 0.115) && heights.iter().any(|h| *h < -0.025) {
                arches += 1;
            }
        }
        assert!(
            (8..32).contains(&arches),
            "expected separated raised clay roots on {normal:?}, got {arches}"
        );
    }
}

#[test]
fn megalith_root_spines_follow_the_raised_stone_on_floors_and_walls() {
    // A broad slab in front of the cave shell. Translating its face must
    // translate the bark, including the buried tips, by the same distance.
    for dir in [IVec3::Y, IVec3::Z, IVec3::NEG_X] {
        let n = dir.as_vec3();
        let u = if dir == IVec3::Y { Vec3::X } else { Vec3::Y };
        let v = n.cross(u);
        let grid = std::array::from_fn(|i| {
            std::array::from_fn(|j| u * i as f32 / N as f32 + v * j as f32 / N as f32)
        });
        let mut measured = 0;
        for key in 0..20 {
            let bark = |lift| {
                let mut out = Builder::default();
                let a = n * lift;
                out.tri_out([a, a + u, a + u + v], a - n, Vec3::ONE);
                out.tri_out([a, a + u + v, a + v], a - n, Vec3::ONE);
                ground_relief::roots(
                    &mut out,
                    &grid,
                    0..6,
                    SurfaceFace {
                        cell: IVec3::new(key, 0, 3),
                        direction: dir,
                    },
                    0.64,
                    CaveSurface::Megalith,
                    Vec3::ONE,
                );
                out.positions.split_off(6)
            };
            let bare = bark(0.0);
            if bare.is_empty() {
                continue;
            }
            let raised = bark(0.17);
            assert_eq!(bare.len(), raised.len());
            // Bark flutes rotate with world position. Compare the outer crest
            // and buried tips, allowing the small variation in faceted skin.
            let extent = |mesh: &[[f32; 3]]| {
                mesh.iter()
                    .map(|p| Vec3::from_array(*p).dot(n))
                    .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), h| {
                        (lo.min(h), hi.max(h))
                    })
            };
            let (lo, hi) = extent(&bare);
            let (raised_lo, raised_hi) = extent(&raised);
            for shift in [raised_lo - lo, raised_hi - hi] {
                assert!((shift - 0.17).abs() < 0.008, "bark rise {shift} on {dir:?}");
            }
            measured += 1;
        }
        assert!(measured >= 2);
    }
}

#[test]
fn stone_root_knees_have_visible_clearance_over_floor_and_wall() {
    for normal in [IVec3::Y, IVec3::Z] {
        let axis = normal.as_vec3();
        let u = if normal == IVec3::Y { Vec3::X } else { Vec3::Y };
        let v = axis.cross(u);
        let grid = std::array::from_fn(|i| {
            std::array::from_fn(|j| u * i as f32 / N as f32 + v * j as f32 / N as f32)
        });
        let mut knees = 0;
        for x in -32..32 {
            let mut mesh = Builder::default();
            ground_relief::roots(
                &mut mesh,
                &grid,
                0..0,
                SurfaceFace {
                    cell: IVec3::new(x, 0, 4),
                    direction: normal,
                },
                0.64,
                CaveSurface::Stone,
                Vec3::ONE,
            );
            let lifted_underside = mesh.positions.iter().zip(&mesh.normals).any(|(p, n)| {
                Vec3::from_array(*p).dot(axis) > 0.095 && Vec3::from_array(*n).dot(axis) < -0.65
            });
            knees += usize::from(lifted_underside);
        }
        assert!(
            (5..26).contains(&knees),
            "raised stone root knees on {normal:?}: {knees}"
        );
    }
}

#[test]
fn calcite_rims_have_a_raised_lip_and_buried_wings() {
    for seed in [2, 8, 19, 31] {
        let mut mesh = Builder::default();
        landmarks::Intrusion::Calcite.floor(&mut mesh, Vec3::ZERO, seed, Vec3::ONE, |p| p);
        let pts: Vec<_> = mesh
            .positions
            .iter()
            .copied()
            .map(Vec3::from_array)
            .collect();
        let crest = pts.iter().max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
        assert!(crest.y > 0.06);
        let buried: Vec<_> = pts.iter().filter(|p| p.y < 0.0).collect();
        assert!(buried
            .iter()
            .any(|p| buried.iter().any(|q| p.distance(**q) > 0.45)));
        assert!(mesh.normals.iter().any(|n| n[1].abs() < 0.45));
    }
}

#[test]
fn mineral_rim_keeps_its_outer_toe_buried_on_inclined_rock() {
    let support = |p: Vec3| 0.36 * p.x - 0.22 * p.z + 0.45 * p.x * p.z;
    let mut flat = Builder::default();
    let mut sloped = Builder::default();
    let center = Vec3::new(0.10, 0.0, -0.05);
    landmarks::Intrusion::Calcite.floor(&mut flat, center, 93, Vec3::ONE, |p| p);
    landmarks::Intrusion::Calcite.floor(&mut sloped, center, 93, Vec3::ONE, |p| {
        p + Vec3::Y * support(p)
    });
    assert_eq!(flat.positions.len(), sloped.positions.len());
    for b in &sloped.positions {
        let p = Vec3::from_array(*b);
        let local = p - Vec3::Y * support(p);
        assert!(
            flat.positions
                .iter()
                .any(|a| local.abs_diff_eq(Vec3::from_array(*a), 0.0001)),
            "calcite relief must track the bed across the whole deposit"
        );
    }
}

#[test]
fn generated_calcite_footprint_intersects_its_sculpted_floor_triangles() {
    let cell = IVec3::new(2, 0, 5);
    let style = CaveStyle {
        surface: CaveSurface::Limestone,
        form: CaveForm::Sculpted,
        support_dir: IVec3::Y,
        ..Default::default()
    }
    .with_mix(BiomeMix::new(
        CaveSurface::Sandstone,
        CaveForm::Sculpted,
        0.4,
    ));
    let mut world = CaveWorld::default();
    let solid = Solid {
        key: 1,
        seen: true,
        lit: true,
    };
    world.update(
        [(cell, solid)].into(),
        [(cell + IVec3::Y, Appearance::Lit)].into(),
        HashSet::new(),
    );
    world.update_styles([(cell, style)].into(), HashMap::new());
    let mut grid = FaceGrid::default();
    let mut floor = Builder::default();
    world.face_with_blocked(
        &mut floor,
        SurfaceFace {
            cell,
            direction: IVec3::Y,
        },
        Vec3::ONE,
        style,
        &mut ChunkScratch::default(),
        Some(&mut grid),
    );
    let height = |p: Vec3| {
        floor
            .positions
            .as_chunks::<3>()
            .0
            .iter()
            .find_map(|tri| {
                let [a, b, c] = tri.map(Vec3::from_array);
                let xz = |v: Vec3| Vec2::new(v.x, v.z);
                let (ab, ac, ap) = (xz(b - a), xz(c - a), xz(p - a));
                let det = ab.perp_dot(ac);
                if det.abs() < 1e-6 {
                    return None;
                }
                let u = ap.perp_dot(ac) / det;
                let v = ab.perp_dot(ap) / det;
                (u >= -0.0001 && v >= -0.0001 && u + v <= 1.0001)
                    .then_some(a.y + u * (b.y - a.y) + v * (c.y - a.y))
            })
            .expect("rim left its disclosed floor")
    };
    let mut count = 0;
    for key in 0..12 {
        let mut builders = std::array::from_fn(|_| Builder::default());
        world.decorate_biome_mix_features(
            &mut builders,
            cell,
            Solid { key, ..solid },
            Appearance::Lit,
            Some(&grid),
            &[],
        );
        let points = &builders[CaveSurface::Limestone.index()].positions;
        if points.is_empty() {
            continue;
        }
        let offsets: Vec<_> = points
            .iter()
            .map(|a| {
                let p = Vec3::from_array(*a);
                p.y - height(p)
            })
            .collect();
        assert!(offsets.iter().all(|h| (-0.019..0.135).contains(h)));
        assert!(offsets.iter().any(|h| *h < -0.011) && offsets.iter().any(|h| *h > 0.055));
        count += 1;
    }
    assert!(count >= 2);
}

#[test]
fn calcite_deposits_include_straight_beds_and_curved_pool_edges() {
    let (mut shallow, mut curved) = (0, 0);
    for seed in 0..64 {
        let angle = rand(seed, 1188) * std::f32::consts::TAU;
        let across = Vec3::Y.cross(Vec3::new(angle.cos(), 0.0, angle.sin()));
        let mut mesh = Builder::default();
        landmarks::Intrusion::Calcite.floor(&mut mesh, Vec3::ZERO, seed, Vec3::ONE, |p| p);
        let deviation = mesh
            .positions
            .iter()
            .map(|p| Vec3::from_array(*p))
            .filter(|p| p.y > 0.04)
            .map(|p| p.dot(across).abs())
            .fold(0.0, f32::max);
        shallow += usize::from(deviation < 0.07);
        curved += usize::from(deviation > 0.14);
    }
    assert!(
        shallow >= 8 && curved >= 8,
        "calcite footprints: {shallow} shallow and {curved} curved"
    );
}

#[test]
fn basalt_dikes_stand_above_their_limestone_bed_in_both_mix_orders() {
    use CaveSurface::{Basalt, Limestone};
    let cave = CaveWorld::default();
    let limestone = CaveStyle {
        surface: Limestone,
        form: CaveForm::Sculpted,
        support_dir: IVec3::Y,
        ..Default::default()
    };
    let basalt = CaveStyle {
        surface: Basalt,
        ..limestone
    };
    let forward = limestone.with_mix(BiomeMix::new(Basalt, CaveForm::Sculpted, 0.4));
    let reverse = basalt.with_mix(BiomeMix::new(Limestone, CaveForm::Sculpted, 0.6));
    let (mut high, mut bed) = (0, 0);
    for x in -8..8 {
        for z in -4..4 {
            let cell = IVec3::new(x, 0, z);
            let p = cell.as_vec3() + Vec3::new(1.0 / 6.0, 0.5, -1.0 / 6.0);
            let base = cave.floor_relief(limestone, cell, p) * 0.6
                + cave.floor_relief(basalt, cell, p) * 0.4;
            let offset = cave.floor_relief(forward, cell, p) - base;
            assert!((cave.floor_relief(reverse, cell, p) - base - offset).abs() < 0.0001);
            high += usize::from(offset > 0.105);
            bed += usize::from(offset.abs() < 0.005);
            assert_eq!(cave.floor_relief(forward, cell, p + Vec3::X / 3.0), 0.0);
        }
    }
    assert!(
        high >= 8 && bed >= 55,
        "raised dike sites {high}, undisturbed limestone sites {bed}"
    );
}

#[test]
fn sinter_pool_lip_crosses_a_tile_joint_above_the_recessed_water() {
    let left = IVec3::new(-1, 0, 4);
    let right = left + IVec3::X;
    let basin = IVec3::new(0, 0, -2);
    let cells = [left, right, basin];
    let solid = Solid {
        key: 9,
        seen: true,
        lit: true,
    };
    let mut cave = CaveWorld::default();
    cave.update(
        cells.map(|c| (c, solid)).into(),
        cells.map(|c| (c + IVec3::Y, Appearance::Lit)).into(),
        HashSet::new(),
    );
    let sinter = CaveStyle {
        surface: CaveSurface::Sinter,
        form: CaveForm::Coursed,
        support_dir: IVec3::Y,
        ..Default::default()
    };
    let mixed = sinter.with_mix(BiomeMix::new(CaveSurface::Ice, CaveForm::Coursed, 0.4));
    for c in cells {
        cave.cell_styles
            .insert(c, if c == right { mixed } else { sinter });
    }
    let edge = Vec3::new(-0.5, 0.5, 4.0 - 1.0 / 6.0);
    let shelf = cave.floor_y_offset(edge.x, edge.z, left);
    assert!(
        shelf > 0.085,
        "mineral shelf flattened at the shared edge: {shelf}"
    );
    for cell in [left, right] {
        assert!((cave.floor_y_offset(edge.x, edge.z, cell) - shelf).abs() < 0.0001);
        let style = cave.cell_styles[&cell];
        let mut mesh = Builder::default();
        cave.face(&mut mesh, cell, IVec3::Y, Vec3::ONE, style);
        assert!(
            mesh.positions
                .iter()
                .map(|p| Vec3::from_array(*p))
                .any(|v| (v - (edge + Vec3::Y * shelf)).length() < 0.002),
            "missing raised shared vertex"
        );
    }
    let wet = cave.floor_y_offset(-1.0 / 6.0, -2.0 + 1.0 / 6.0, basin);
    assert!(
        wet < -0.055,
        "water should sit below its mineral banks: {wet}"
    );
    cave.cell_styles.insert(
        right,
        CaveStyle {
            surface: CaveSurface::Ice,
            ..sinter
        },
    );
    assert!(cave.floor_y_offset(edge.x, edge.z, left).abs() < 0.0001);
}

#[test]
fn dry_sinter_shelves_have_concave_cups_with_broken_raised_lips() {
    let shelf = ground_relief::sinter_shelf;
    // Actual terrain knots on one dry shelf, ordered from its bowl to its lip.
    let bowl = shelf(5.0 / 6.0, 0.5);
    let lip = shelf(7.0 / 6.0, 0.5);
    let apron = shelf(5.0 / 6.0, 1.0 / 6.0);
    assert!(
        lip - bowl > 0.135 && lip > apron + 0.035,
        "bowl {bowl}, lip {lip}, dry apron {apron}"
    );
    // The short spillway leaves a lower opening on the opposite side.
    assert!(shelf(0.5, 5.0 / 6.0) < lip - 0.03);
}

#[test]
fn clay_runoff_cuts_through_a_shared_edge_and_fades_into_rootwork() {
    let left = IVec3::NEG_X;
    let right = IVec3::ZERO;
    let cells = [left, right];
    let solid = Solid {
        key: 9,
        seen: true,
        lit: true,
    };
    let mut cave = CaveWorld::default();
    cave.update(
        cells.map(|c| (c, solid)).into(),
        cells.map(|c| (c + IVec3::Y, Appearance::Lit)).into(),
        HashSet::new(),
    );
    let clay = CaveStyle {
        surface: CaveSurface::Earth,
        form: CaveForm::Coursed,
        support_dir: IVec3::Y,
        ..Default::default()
    };
    for c in cells {
        cave.cell_styles.insert(c, clay);
    }
    let sample = |world: &CaveWorld, cell| world.floor_y_offset(-0.5, 1.0 / 6.0, cell);
    let bed = sample(&cave, left);
    assert!(bed < -0.075, "missing eroded clay bed: {bed}");
    cave.cell_styles.insert(
        right,
        clay.with_mix(BiomeMix::new(CaveSurface::Rootwork, CaveForm::Coursed, 0.5)),
    );
    let mixed = sample(&cave, right);
    assert!((mixed - sample(&cave, left)).abs() < 0.0001);
    assert!((mixed - bed * 0.5).abs() < 0.012);
}

#[test]
fn geode_socket_has_a_recessed_center_and_a_stone_lip() {
    let cell = IVec3::ZERO;
    let cave = CaveWorld::default();
    let crystal = CaveStyle {
        surface: CaveSurface::Geode,
        support_dir: IVec3::Y,
        ..Default::default()
    };
    let relief = |style, p| cave.floor_relief(style, cell, p);
    let center = Vec3::new(1.0 / 6.0, 0.5, 1.0 / 6.0);
    let lip = Vec3::new(-1.0 / 6.0, 0.5, -1.0 / 6.0);
    let host = CaveStyle {
        surface: CaveSurface::MineRock,
        ..crystal
    };
    assert!(
        relief(crystal, center) < -0.12,
        "geode hollow height {}",
        relief(crystal, center)
    );
    assert!(relief(crystal, lip) - relief(crystal, center) > 0.15);
    let contact = host.with_mix(BiomeMix::new(CaveSurface::Geode, CaveForm::Sculpted, 0.5));
    assert!(
        (relief(contact, center) - 0.5 * (relief(crystal, center) + relief(host, center))).abs()
            < 0.002
    );
}

#[test]
fn deposits_cross_incised_paving_and_stop_at_a_grate() {
    for (host, form, inclusion, shell, sign) in [
        (
            CaveSurface::Metal,
            CaveForm::Coursed,
            CaveSurface::Basalt,
            "shell.coursed",
            1.0,
        ),
        (
            CaveSurface::Ancient,
            CaveForm::Coursed,
            CaveSurface::Sandstone,
            "shell.coursed",
            1.0,
        ),
        (
            CaveSurface::Obsidian,
            CaveForm::Cut,
            CaveSurface::Limestone,
            "shell.cut",
            -1.0,
        ),
    ] {
        let left = if inclusion == CaveSurface::Basalt {
            IVec3::NEG_X
        } else {
            IVec3::ZERO
        };
        let right = left + IVec3::Z;
        let cells = [left, right];
        let solid = Solid {
            key: 11,
            seen: true,
            lit: true,
        };
        let mut cave = CaveWorld::default();
        cave.update(
            cells.map(|c| (c, solid)).into(),
            cells.map(|c| (c + IVec3::Y, Appearance::Lit)).into(),
            HashSet::new(),
        );
        let style = CaveStyle {
            surface: host,
            form,
            support_dir: IVec3::Y,
            ..Default::default()
        }
        .with_mix(BiomeMix::new(inclusion, CaveForm::Sculpted, 0.40));
        for c in cells {
            cave.cell_styles.insert(c, style);
            let fs = cave.face_styles.entry(c).or_default();
            fs.set_resolved_parts(5, Some(shell), &["relief.incised"]);
        }
        let edge = left.as_vec3() + Vec3::new(1.0 / 6.0, 0.5, 0.5);
        let offset = cave.floor_y_offset(edge.x, edge.z, left);
        assert!(
            offset * sign > 0.045,
            "{host:?} relief dies away at a paving joint: {offset}"
        );
        assert!((cave.floor_y_offset(edge.x, edge.z, right) - offset).abs() < 0.0001);
        // Cut stone and organic limestone also displace the base grid laterally.
        // Measure the vertical change at the same rendered vertex before/after
        // a grate pins the shared edge, preserving that underlying displacement.
        let relief = cave.floor_relief(style, left, edge);
        // Use the displaced joint, not the nearest point to the flat grid.
        // A subdivided engraving inside one tile may be closer to the latter.
        let base = edge + displacement(edge) * form.displacement();
        let joint = |cave: &mut CaveWorld, cell| {
            let mut mesh = Builder::default();
            cave.face(&mut mesh, cell, IVec3::Y, Vec3::ONE, style);
            mesh.positions
                .iter()
                .map(|p| Vec3::from_array(*p))
                .min_by(|a, b| {
                    let planar_distance = |p: Vec3| (p.x - base.x).powi(2) + (p.z - base.z).powi(2);
                    planar_distance(*a).total_cmp(&planar_distance(*b))
                })
                .unwrap()
        };
        let moved = cells.map(|c| joint(&mut cave, c));
        let target = base.with_y(edge.y + offset);
        assert!(
            moved.iter().all(|p| p.distance(target) < 0.003),
            "{host:?} joint misses support {target:?}: {moved:?}"
        );
        assert!(
            (moved[0] - moved[1]).length() < 0.003,
            "{host:?}: {moved:?}"
        );
        cave.face_styles.get_mut(&right).unwrap().marks[5].add("relief.grate");
        for (cell, before) in cells.into_iter().zip(moved) {
            let pinned = joint(&mut cave, cell);
            assert!(
                (before - pinned - Vec3::Y * relief).length() < 0.003,
                "{host:?} mesh does not follow the shared relief: {before:?}, {pinned:?}, {relief}"
            );
        }
        assert!(cave.floor_relief(style, left, edge).abs() < 0.0001);
    }
}
#[test]
fn cut_mine_grit_follows_the_deposit_across_cell_boundaries() {
    for surface in [CaveSurface::Geode, CaveSurface::Talus] {
        let left = IVec3::ZERO;
        let right = IVec3::Z;
        let cells = [left, right];
        let solid = Solid {
            key: 11,
            seen: true,
            lit: true,
        };
        let mut cave = CaveWorld::default();
        cave.update(
            cells.map(|c| (c, solid)).into(),
            cells.map(|c| (c + IVec3::Y, Appearance::Lit)).into(),
            HashSet::new(),
        );
        let style = CaveStyle {
            surface: CaveSurface::MineRock,
            form: CaveForm::Coursed,
            support_dir: IVec3::Y,
            ..Default::default()
        }
        .with_mix(BiomeMix::new(surface, CaveForm::Sculpted, 0.70));
        for c in cells {
            cave.cell_styles.insert(c, style);
            let fs = cave.face_styles.entry(c).or_default();
            fs.set_resolved_parts(5, Some("shell.cut"), &["cover.scatter", "formation.rubble"]);
        }
        let edge = Vec3::new(1.0 / 6.0, 0.5, 0.5);
        let offset = cave.floor_y_offset(edge.x, edge.z, left);
        assert!(
            offset.abs() > 0.001,
            "{surface:?} relief stops at a grid boundary"
        );
        assert!((cave.floor_y_offset(edge.x, edge.z, right) - offset).abs() < 0.0001);
        for c in cells {
            let mut mesh = Builder::default();
            cave.face(&mut mesh, c, IVec3::Y, Vec3::ONE, style);
            assert!(mesh
                .positions
                .iter()
                .map(|p| Vec3::from_array(*p))
                .any(|p| (p - edge - Vec3::Y * offset).length() < 0.003));
        }
        cave.face_styles.get_mut(&right).unwrap().marks[5].add("relief.grate");
        assert!(cave.floor_relief(style, left, edge).abs() < 0.0001);
    }
}

#[test]
fn quartz_pockets_recede_into_disclosed_mine_walls_in_both_orientations() {
    for direction in [IVec3::X, IVec3::Z] {
        let mut cave = CaveWorld::default();
        let cell = IVec3::ZERO;
        let solid = Solid {
            key: 11,
            seen: true,
            lit: true,
        };
        cave.update(
            [(cell, solid)].into(),
            [(direction, Appearance::Lit)].into(),
            HashSet::new(),
        );
        let style = CaveStyle {
            surface: CaveSurface::MineRock,
            form: CaveForm::Coursed,
            ..Default::default()
        };
        let sample = |cave: &mut CaveWorld, style| {
            let mut mesh = Builder::default();
            cave.face(&mut mesh, cell, direction, Vec3::ONE, style);
            mesh.positions
                .iter()
                .map(|p| Vec3::from_array(*p).dot(direction.as_vec3()))
                .fold(1.0, f32::min)
        };
        let bare = sample(&mut cave, style);
        let mixed = style.with_mix(BiomeMix::new(CaveSurface::Geode, CaveForm::Coursed, 0.64));
        assert!(
            sample(&mut cave, mixed) < bare - 0.065,
            "quartz pocket lacks depth on {direction:?}"
        );
    }
}

#[test]
fn misty_nave_courses_have_receding_and_projecting_faces() {
    let mut cave = CaveWorld::default();
    let cells: Vec<_> = (-3..=3).map(|x| IVec3::new(x, 0, 0)).collect();
    let solid = Solid {
        key: 13,
        seen: true,
        lit: true,
    };
    cave.update(
        cells.iter().map(|&c| (c, solid)).collect(),
        cells
            .iter()
            .map(|&c| (c + IVec3::Z, Appearance::Lit))
            .collect(),
        HashSet::new(),
    );
    let style = CaveStyle {
        surface: CaveSurface::GreyMist,
        form: CaveForm::Coursed,
        ..Default::default()
    };
    for &cell in &cells {
        cave.cell_styles.insert(cell, style);
    }
    let mut joints: HashMap<(i32, i32), Vec<f32>> = HashMap::new();
    let mut peaks = 0;
    let mut hollows = 0;
    for c in cells {
        let mut mesh = Builder::default();
        cave.face(&mut mesh, c, IVec3::Z, Vec3::ONE, style);
        for p in mesh.positions {
            if (p[0].abs() % 1.0 - 0.5).abs() < 0.0001 && p[0].abs() < 2.9 && p[1].abs() < 0.4 {
                let key = ((p[0] * 2.0).round() as i32, (p[1] * 6.0).round() as i32);
                joints.entry(key).or_default().push(p[2]);
            }
            if (p[0] - c.x as f32).abs() < 0.4 && p[1].abs() < 0.4 {
                peaks += usize::from(p[2] > 0.565);
                hollows += usize::from(p[2] < 0.435);
            }
        }
    }
    assert!(
        joints.values().flatten().any(|&z| (z - 0.5).abs() > 0.05),
        "all internal wall joints are pinned flat"
    );
    for zs in joints.values() {
        assert!(
            zs.iter().all(|z| (z - zs[0]).abs() < 0.0001),
            "disconnected wall joint"
        );
    }
    assert!(
        peaks > 0 && hollows > 0,
        "flat nave masonry: {peaks} projecting vertices, {hollows} recessed"
    );
}

#[test]
fn collapsed_mine_banks_coarse_slate_at_a_disclosed_footwall() {
    let mut cave = CaveWorld::default();
    let floor = IVec3::ZERO;
    let solid = Solid {
        key: 3,
        seen: true,
        lit: true,
    };
    let above = IVec3::Y;
    let wall = above + IVec3::Z;
    let style = CaveStyle {
        surface: CaveSurface::MineRock,
        form: CaveForm::Cut,
        support_dir: IVec3::Y,
        ..Default::default()
    }
    .with_mix(BiomeMix::new(CaveSurface::Talus, CaveForm::Packed, 0.28));
    for with_wall in [false, true] {
        let mut solids = HashMap::from([(floor, solid)]);
        if with_wall {
            solids.insert(wall, solid);
        }
        cave.update(solids, [(above, Appearance::Lit)].into(), HashSet::new());
        cave.cell_styles.insert(floor, style);
        let mut meshes = std::array::from_fn(|_| Builder::default());
        for key in 0..32 {
            cave.decorate_biome_mix_features(
                &mut meshes,
                floor,
                Solid { key, ..solid },
                Appearance::Lit,
                None,
                &[],
            );
        }
        let slate = &meshes[CaveSurface::Talus.index()];
        let bank = slate.positions.iter().any(|p| p[1] > 0.65 && p[2] > 0.23);
        assert_eq!(
            bank, with_wall,
            "raised slate bank must follow the exposed footwall"
        );
    }
}

#[test]
fn megalith_contacts_keep_the_monument_as_substrate_in_either_order() {
    use CaveSurface::*;
    for (deposit, code) in [(Ice, 16.0), (Earth, 17.0), (Rootwork, 18.0)] {
        let (pair, w) = MixKey::canonical(
            Megalith,
            CaveForm::Coursed,
            deposit,
            CaveForm::Packed,
            0.28,
            MixStyle::Auto,
        )
        .unwrap();
        let reverse = MixKey::canonical(
            deposit,
            CaveForm::Packed,
            Megalith,
            CaveForm::Coursed,
            0.72,
            MixStyle::Auto,
        )
        .unwrap();
        assert_eq!(pair, reverse.0);
        assert!((w - reverse.1).abs() < 1e-5);
        assert_eq!(pair.hero.shader_code(), code);
        assert_eq!(pair.overburden_is_secondary, pair.secondary == deposit);
    }
}
