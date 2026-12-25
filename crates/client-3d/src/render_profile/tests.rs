use super::*;
use bevy::ecs::system::RunSystemOnce;

#[test]
fn normal_tablet_presentation_prefers_the_latest_ready_frame() {
    use bevy::window::PresentMode;
    assert_eq!(present_mode(true, false), PresentMode::Mailbox);
    assert_eq!(present_mode(false, false), PresentMode::Fifo);
    for android in [false, true] {
        assert_eq!(present_mode(android, true), PresentMode::AutoNoVsync);
    }
}

#[test]
fn npc_lod_scale_is_independent_of_surface_scale() {
    let profile = RenderProfile::parse(true, "low,scale=0.4,lod_scale=0.75").unwrap();
    assert_eq!(profile.scale, 0.4);
    assert_eq!(profile.lod_scale, 0.75);
    assert_ne!(
        profile,
        RenderProfile::parse(true, "low,scale=0.4").unwrap()
    );
    for invalid in ["lod_scale=0", "lod_scale=NaN", "lod_scale=1.1"] {
        assert!(RenderProfile::parse(true, invalid).is_err());
    }
}

#[test]
fn full_keeps_every_effect_and_uses_baked_noise() {
    assert_eq!(
        RenderProfile::full(),
        RenderProfile {
            lod: true,
            lod_scale: 1.0,
            player_lod: None,
            rigid_batches: None,
            pace_hips: true,
            scale: 1.0,
            adaptive_scale: false,
            rock_noise: RockNoise::Baked,
            rock_lighting: RockLighting::Full,
            ambient_occlusion: true,
            bloom: true,
            hdr: true,
            fitted_tonemap: false,
            refreshes: Pace::Free,
            queue: 3,
            antialiasing: true,
            quick_finish: false,
            merged_passes: false,
            compact_color: false,
            shadows: true,
            depth_prepass: true,
            paint_rock: false,
            local_glows: false,
            grounding: false,
            cascades: 3,
            scheduling: if cfg!(target_os = "windows") {
                Scheduling::Serial
            } else {
                Scheduling::Parallel
            },
            parallel_models: true,
            cloaks: CloakPolicy::Auto,
            pin_threads: false,
        }
    );
    assert_eq!(RenderProfile::full().rock_switches(), Vec2::X);
}

#[test]
fn the_desktop_default_keeps_full_effects_and_automatic_cloak_fitting() {
    assert_eq!(RenderProfile::for_platform(false), RenderProfile::full());
}

#[test]
fn android_defaults_to_the_low_profile() {
    let low = RenderProfile::for_platform(true);
    assert!(low.pace_hips);
    assert!(low.local_glows && low.grounding);
    assert!(
        !RenderProfile::parse(true, "low,grounding=off")
            .unwrap()
            .grounding
    );
    assert_eq!(low.lod_scale, 0.5);
    assert_eq!(RenderProfile::parse(true, "low").unwrap(), low);
    assert_eq!(RenderProfile::parse(false, "low").unwrap().lod_scale, 0.9);
    assert_eq!(
        RenderProfile::parse(true, "low,lod_scale=1")
            .unwrap()
            .lod_scale,
        1.0
    );
    assert_eq!(low.cloaks, CloakPolicy::Auto);
    assert_eq!(
        RenderProfile::parse(true, "low,cloaks=priority")
            .unwrap()
            .cloaks,
        CloakPolicy::Priority
    );
    assert_eq!(
        RenderProfile::parse(true, "cloaks=2").unwrap().cloaks,
        CloakPolicy::Interval(2)
    );
    assert_eq!(
        RenderProfile::parse(true, "cloaks=auto").unwrap().cloaks,
        CloakPolicy::Auto
    );
    assert_eq!(
        RenderProfile::parse(false, "cloaks=0").unwrap().cloaks,
        CloakPolicy::Interval(0)
    );
    assert_eq!(
        low,
        RenderProfile {
            parallel_models: true,
            lod_scale: 0.5,
            player_lod: Some(0.5),
            refreshes: Pace::Auto,
            ..RenderProfile::low()
        }
    );
    assert!(low.scale < 1.0 && low.adaptive_scale);
    assert!(!low.ambient_occlusion && !low.bloom && !low.shadows);
    assert_eq!(low.cascades, 3);
    assert_eq!(low.rock_switches(), Vec2::ONE);
}

#[test]
fn eight_core_tablet_can_generate_two_models_and_still_fit_hair() {
    for name in ["", "low"] {
        let profile = RenderProfile::parse(true, name).unwrap();
        assert!(profile.parallel_models);
        let pools = profile.task_pools(true).task_pool_options;
        assert_eq!(pools.compute.max_threads, 1);
        assert_eq!((8.0 * pools.async_compute.percent).round(), 3.0);
        assert!((4.0 * pools.async_compute.percent).round() < 3.0);
    }
    let single = RenderProfile::parse(true, "low,parallel_models=off").unwrap();
    assert!(!single.parallel_models);
    for pools in [
        single.task_pools(true),
        RenderProfile::full().task_pools(false),
    ] {
        assert_eq!(
            pools.task_pool_options.async_compute.percent,
            bevy::app::TaskPoolOptions::default().async_compute.percent
        );
    }
}

#[test]
fn only_serial_android_limits_the_frame_compute_pool() {
    let defaults = bevy::app::TaskPoolOptions::default();
    let low = RenderProfile::low();
    let tablet = low.task_pools(true).task_pool_options;
    assert_eq!(tablet.compute.max_threads, 1);
    assert_eq!(
        tablet.async_compute.max_threads,
        defaults.async_compute.max_threads
    );
    assert_eq!(tablet.io.max_threads, defaults.io.max_threads);
    let parallel = RenderProfile::parse(true, "low,scheduling=parallel").unwrap();
    for pools in [low.task_pools(false), parallel.task_pools(true)] {
        assert_eq!(
            pools.task_pool_options.compute.max_threads,
            defaults.compute.max_threads
        );
    }
}

/// A painted face holds only what the matte recipe reads from baked noise.
#[test]
fn rock_is_painted_only_where_the_paint_matches_the_live_recipe() {
    for (choice, painted) in [
        ("low", true),
        ("low,paint=off", false),
        ("low,noise=hashed", false),
        ("low,lighting=full", false),
        ("full", false),
        ("full,paint=on", false),
        ("full,paint=on,lighting=diffuse", true),
    ] {
        let profile = RenderProfile::parse(false, choice).unwrap();
        assert_eq!(profile.paints_rock(), painted, "{choice}");
    }
}

#[test]
fn an_empty_choice_is_the_platform_default() {
    assert_eq!(RenderProfile::parse(false, ""), Ok(RenderProfile::full()));
    assert_eq!(
        RenderProfile::parse(true, " "),
        Ok(RenderProfile::for_platform(true))
    );
}

#[test]
fn a_name_replaces_the_profile_and_settings_change_one_thing_each() {
    assert_eq!(
        RenderProfile::parse(true, "full"),
        Ok(RenderProfile::full())
    );
    assert_eq!(RenderProfile::parse(false, "low"), Ok(RenderProfile::low()));
    assert_eq!(
        RenderProfile::parse(
            false,
            "low, scale=0.67, adaptive=off, noise=hashed, lighting=full, occlusion=on, \
             bloom=1, antialiasing=false, shadows=true, cascades=2, \
             scheduling=parallel, parallel_models=on, cloaks=3, pin=0, lod=off, pace_hips=off, \
             prepass=on, paint=off, hdr=on, tonemap=tony, refreshes=off, queue=3, player_lod=0.75, \
             quick_finish=off, merged_passes=off, compact_color=off"
        ),
        Ok(RenderProfile {
            lod: false,
            lod_scale: 0.9,
            player_lod: Some(0.75),
            rigid_batches: None,
            pace_hips: false,
            scale: 0.67,
            adaptive_scale: false,
            rock_noise: RockNoise::Hashed,
            rock_lighting: RockLighting::Full,
            ambient_occlusion: true,
            bloom: true,
            hdr: true,
            fitted_tonemap: false,
            refreshes: Pace::Free,
            queue: 3,
            antialiasing: false,
            quick_finish: false,
            merged_passes: false,
            compact_color: false,
            shadows: true,
            depth_prepass: true,
            paint_rock: false,
            local_glows: true,
            grounding: true,
            cascades: 2,
            scheduling: Scheduling::Parallel,
            parallel_models: true,
            cloaks: CloakPolicy::Interval(3),
            pin_threads: false,
        })
    );
    // A later name discards earlier settings.
    assert_eq!(
        RenderProfile::parse(false, "bloom=off,cascades=2,full"),
        Ok(RenderProfile::full())
    );
}

#[test]
fn unknown_or_malformed_choices_are_rejected() {
    for text in [
        "ultra",
        "standard",
        "sharpness=1",
        "scale=2",
        "scale=0.1",
        "scale=half",
        "bloom=maybe",
        "hdr=maybe",
        "tonemap=filmic",
        "refreshes=3",
        "queue=0",
        "player_lod=0.1",
        "noise=fractal",
        "lighting=flat",
        "cascades=1",
        "cascades=4",
        "cascades=two",
        "local_glows=some",
        "scheduling=fast",
        "parallel_models=fast",
        "cloaks=-1",
        "lod=small",
    ] {
        assert!(RenderProfile::parse(false, text).is_err(), "{text}");
    }
}

#[test]
fn rock_switches_follow_noise_and_lighting_separately() {
    let full = RenderProfile::parse(false, "full,noise=hashed").unwrap();
    assert_eq!(full.rock_switches(), Vec2::ZERO);
    assert_eq!(
        RenderProfile {
            rock_noise: RockNoise::Baked,
            ..full
        }
        .rock_switches(),
        Vec2::new(1.0, 0.0)
    );
    assert_eq!(
        RenderProfile {
            rock_lighting: RockLighting::Diffuse,
            ..full
        }
        .rock_switches(),
        Vec2::new(0.0, 1.0)
    );
}

fn camera_world(profile: RenderProfile) -> (World, Entity) {
    let mut world = World::new();
    world.insert_resource(profile);
    let camera = world
        .spawn((
            Camera3d::default(),
            crate::graphics::camera_antialiasing(),
            Bloom::NATURAL,
            Hdr,
        ))
        .id();
    world.run_system_once(cameras).unwrap();
    (world, camera)
}

#[test]
fn cameras_lose_only_the_effects_their_profile_leaves_out() {
    let (world, camera) = camera_world(RenderProfile::low());
    assert!(world.get::<ScreenSpaceAmbientOcclusion>(camera).is_none());
    assert!(world.get::<DepthPrepass>(camera).is_none());
    assert!(world.get::<NormalPrepass>(camera).is_none());
    assert!(world.get::<Bloom>(camera).is_none());
    assert!(
        world.get::<super::post::QuickFinish>(camera).is_some(),
        "low keeps antialiasing"
    );
    assert!(world.get::<Fxaa>(camera).is_none(), "but only once");

    let (world, camera) = camera_world(RenderProfile {
        antialiasing: false,
        ..RenderProfile::full()
    });
    assert!(world.get::<ScreenSpaceAmbientOcclusion>(camera).is_some());
    assert!(world.get::<Bloom>(camera).is_some());
    assert!(world.get::<Fxaa>(camera).is_none());
}

#[test]
fn a_camera_is_adjusted_once_so_later_choices_by_the_scene_stand() {
    let (mut world, camera) = camera_world(RenderProfile::low());
    world.entity_mut(camera).insert(Bloom::NATURAL);
    world.run_system_once(cameras).unwrap();
    assert!(world.get::<Bloom>(camera).is_some());
}

#[test]
fn live_key_cascades_preserve_shadow_reach_and_torch_policy() {
    use bevy::light::CascadeShadowConfig;

    for (choice, bounds) in [
        ("full", vec![12., 24., 48.]),
        ("full,cascades=2", vec![12., 48.]),
        ("full,cascades=2,cascades=3", vec![12., 24., 48.]),
    ] {
        let mut world = World::new();
        world.insert_resource(RenderProfile::parse(false, choice).unwrap());
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Assets<StandardMaterial>>();
        world.init_resource::<Assets<CaveMaterial>>();
        world.init_resource::<crate::Diagnostics>();
        world.init_resource::<Assets<Image>>();
        world.run_system_once(crate::setup).unwrap();
        let mut suns = world.query::<(&DirectionalLight, &CascadeShadowConfig)>();
        let mut keys = suns.iter(&world).filter(|(sun, _)| sun.shadow_maps_enabled);
        assert_eq!(keys.next().unwrap().1.bounds, bounds, "{choice}");
        assert!(keys.next().is_none());
        let mut torch = world.query_filtered::<&PointLight, With<crate::Torch>>();
        assert!(torch.single(&world).unwrap().shadow_maps_enabled);
    }
    let low = RenderProfile::parse(false, "low,cascades=2").unwrap();
    assert!(!low.shadows);
    assert_eq!(low.cascades, 2);
}

#[test]
fn disabled_shadow_maps_keep_only_small_binding_placeholders() {
    use bevy::light::{DirectionalLightShadowMap, PointLightShadowMap};
    for choice in ["low", "full,shadows=off", "low,shadows=on", "full"] {
        let profile = RenderProfile::parse(false, choice).unwrap();
        let mut app = App::new();
        app.insert_resource(PointLightShadowMap { size: 512 })
            .insert_resource(DirectionalLightShadowMap { size: 1024 })
            .add_plugins(plugin(profile));
        let sizes = (
            app.world().resource::<PointLightShadowMap>().size,
            app.world().resource::<DirectionalLightShadowMap>().size,
        );
        assert_eq!(
            sizes,
            if profile.shadows { (512, 1024) } else { (4, 4) },
            "{choice}"
        );
    }
}

#[test]
fn shadow_policy_covers_new_lights_and_later_scene_changes() {
    let mut app = App::new();
    app.add_systems(Last, lights);
    let point = app
        .world_mut()
        .spawn(PointLight {
            shadow_maps_enabled: true,
            contact_shadows_enabled: true,
            ..default()
        })
        .id();
    let sun = app
        .world_mut()
        .spawn(DirectionalLight {
            shadow_maps_enabled: true,
            ..default()
        })
        .id();
    app.update();
    let light = app.world().get::<PointLight>(point).unwrap();
    assert!(!light.shadow_maps_enabled && !light.contact_shadows_enabled);
    assert!(
        !app.world()
            .get::<DirectionalLight>(sun)
            .unwrap()
            .shadow_maps_enabled
    );

    let spot = app
        .world_mut()
        .spawn(SpotLight {
            shadow_maps_enabled: true,
            ..default()
        })
        .id();
    app.world_mut()
        .get_mut::<DirectionalLight>(sun)
        .unwrap()
        .contact_shadows_enabled = true;
    app.world_mut()
        .get_mut::<PointLight>(point)
        .unwrap()
        .shadow_maps_enabled = true;
    app.update();
    assert!(
        !app.world()
            .get::<SpotLight>(spot)
            .unwrap()
            .shadow_maps_enabled
    );
    assert!(
        !app.world()
            .get::<DirectionalLight>(sun)
            .unwrap()
            .contact_shadows_enabled
    );
    assert!(
        !app.world()
            .get::<PointLight>(point)
            .unwrap()
            .shadow_maps_enabled
    );
}

fn material() -> CaveMaterial {
    CaveMaterial {
        base: StandardMaterial::default(),
        extension: crate::cave::CaveExtension {
            params: crate::cave::CaveParams::default(),
            ..Default::default()
        },
    }
}

fn rock_world(profile: RenderProfile) -> (World, Handle<CaveMaterial>) {
    let mut world = World::new();
    world.insert_resource(profile);
    world.init_resource::<Baked>();
    world.init_resource::<Assets<Image>>();
    let mut materials = Assets::<CaveMaterial>::default();
    let handle = materials.add(material());
    world.insert_resource(materials);
    world.run_system_once(rock).unwrap();
    (world, handle)
}

#[test]
fn tablet_bakes_one_shared_stone_gap_map_without_charging_full_quality() {
    use bevy::render::render_resource::{TextureDimension, TextureFormat};
    for (profile, count) in [(RenderProfile::low(), 1), (RenderProfile::full(), 0)] {
        let (mut world, _) = rock_world(profile);
        let _later = world.resource_mut::<Assets<CaveMaterial>>().add(material());
        world.run_system_once(rock).unwrap();
        let images = world.resource::<Assets<Image>>();
        let maps: Vec<_> = images
            .iter()
            .filter(|(_, image)| {
                image.texture_descriptor.dimension == TextureDimension::D2
                    && image.texture_descriptor.format == TextureFormat::Rgba8Unorm
            })
            .collect();
        assert_eq!(maps.len(), count);
    }
}

#[test]
fn baked_rock_shares_noise_and_bedrock_maps_across_materials() {
    let (mut world, handle) = rock_world(RenderProfile::low());
    let materials = world.resource::<Assets<CaveMaterial>>();
    let extension = &materials.get(&handle).unwrap().extension;
    assert_eq!(extension.params.light.y, 1.0);
    assert_eq!(extension.params.light.z, 1.0);
    let lattice = extension.lattice.clone().expect("lattice texture");
    let sums = extension.sums.clone().expect("sums texture");
    let gaps = extension.stone_gaps.clone().expect("bedrock map");
    assert_eq!(world.resource::<Assets<Image>>().len(), 3);

    // Model surfaces use the same volume as rock, including on desktop.
    assert_eq!(world.resource::<Baked>().cached_sums(), Some(&sums));

    // A material added later shares the same textures.
    let later = world.resource_mut::<Assets<CaveMaterial>>().add(material());
    world.run_system_once(rock).unwrap();
    let materials = world.resource::<Assets<CaveMaterial>>();
    let extension = &materials.get(&later).unwrap().extension;
    assert_eq!(extension.lattice.as_ref(), Some(&lattice));
    assert_eq!(extension.sums.as_ref(), Some(&sums));
    assert_eq!(extension.stone_gaps.as_ref(), Some(&gaps));
    assert_eq!(world.resource::<Assets<Image>>().len(), 3);
}

#[test]
fn hashed_diffuse_rock_gets_its_switch_and_no_textures() {
    let (world, handle) = rock_world(RenderProfile {
        rock_noise: RockNoise::Hashed,
        rock_lighting: RockLighting::Diffuse,
        ..RenderProfile::full()
    });
    let materials = world.resource::<Assets<CaveMaterial>>();
    let extension = &materials.get(&handle).unwrap().extension;
    assert_eq!(extension.params.light.y, 0.0);
    assert_eq!(extension.params.light.z, 1.0);
    assert!(extension.lattice.is_none() && extension.sums.is_none());
    assert!(world.resource::<Assets<Image>>().is_empty());
}

#[test]
fn the_room_light_is_left_alone() {
    let (world, handle) = rock_world(RenderProfile::low());
    let materials = world.resource::<Assets<CaveMaterial>>();
    let light = materials.get(&handle).unwrap().extension.params.light;
    assert_eq!(light.x, crate::cave::CaveParams::default().light.x);
}

#[test]
#[allow(clippy::approx_constant)]
fn the_lattice_holds_the_shader_hash_at_each_cell() {
    let data = baked::lattice();
    assert_eq!(data.len(), baked::LATTICE.pow(3));
    for [x, y, z] in [[0, 0, 0], [1, 0, 0], [5, 17, 31], [31, 31, 31]] {
        let expected = (baked::hash(Vec3::new(x as f32, y as f32, z as f32)) * 255.0).round();
        let texel = data[(z * baked::LATTICE + y) * baked::LATTICE + x];
        assert_eq!(f32::from(texel), expected, "{x},{y},{z}");
    }
    // An independent evaluation of the shader's formula at one point.
    let q = [
        (3.0_f32 * 0.318_309_9 + 0.71).fract() * 17.0,
        (4.0_f32 * 0.318_309_9 + 0.113).fract() * 17.0,
        (5.0_f32 * 0.318_309_9 + 0.419).fract() * 17.0,
    ];
    let by_hand = (q[0] * q[1] * q[2] * (q[0] + q[1] + q[2])).fract();
    assert!((baked::hash(Vec3::new(3.0, 4.0, 5.0)) - by_hand).abs() < 1e-5);
}

// Independent scalar reference. Sample all eight corners of every octave
// at every texel, with no plane caching or special case for the final octave.
fn direct_sums() -> Vec<u8> {
    const N: usize = baked::SUMS;
    let at = |x: usize, y: usize, z: usize| (z * N + y) * N + x;
    let mut field = vec![0.0_f32; N.pow(3)];
    for (octave, amplitude) in [0.5, 0.25, 0.125, 0.0625].into_iter().enumerate() {
        let cells: usize = 16 << octave;
        let step = cells as f32 / N as f32;
        for z in 0..N {
            for y in 0..N {
                for x in 0..N {
                    let p = Vec3::new(x as f32, y as f32, z as f32) * step;
                    let f = p - p.floor();
                    let t = f * f * (Vec3::splat(3.0) - 2.0 * f);
                    let sample = |dx: usize, dy: usize, dz: usize| {
                        baked::hash(Vec3::new(
                            ((p.x as usize + dx) % cells) as f32 + 37.0 * octave as f32,
                            ((p.y as usize + dy) % cells) as f32 + 11.0 * octave as f32,
                            ((p.z as usize + dz) % cells) as f32 + 5.0 * octave as f32,
                        ))
                    };
                    let near = (sample(0, 0, 0) * (1.0 - t.x) + sample(1, 0, 0) * t.x)
                        * (1.0 - t.y)
                        + (sample(0, 1, 0) * (1.0 - t.x) + sample(1, 1, 0) * t.x) * t.y;
                    let far = (sample(0, 0, 1) * (1.0 - t.x) + sample(1, 0, 1) * t.x) * (1.0 - t.y)
                        + (sample(0, 1, 1) * (1.0 - t.x) + sample(1, 1, 1) * t.x) * t.y;
                    field[at(x, y, z)] += amplitude * (near * (1.0 - t.z) + far * t.z);
                }
            }
        }
    }
    let mut bytes = Vec::with_capacity(field.len() * 4);
    let slope = |ahead: usize, behind: usize| {
        let normalized = (field[ahead] - field[behind]) * 4.0 / baked::SLOPE_RANGE;
        ((normalized.clamp(-1.0, 1.0) * 0.5 + 0.5) * 255.0).round() as u8
    };
    let next = |i: usize| (i + 1) % N;
    let prev = |i: usize| (i + N - 1) % N;
    for z in 0..N {
        for y in 0..N {
            for x in 0..N {
                bytes.extend([
                    (field[at(x, y, z)] * 255.0).round() as u8,
                    slope(at(next(x), y, z), at(prev(x), y, z)),
                    slope(at(x, next(y), z), at(x, prev(y), z)),
                    slope(at(x, y, next(z)), at(x, y, prev(z))),
                ]);
            }
        }
    }
    bytes
}

#[test]
fn baked_sums_exactly_match_the_direct_four_octave_reference() {
    use std::time::Instant;
    let start = Instant::now();
    let expected = direct_sums();
    let direct = start.elapsed();
    let start = Instant::now();
    let bytes = baked::sums();
    let cached = start.elapsed();
    eprintln!(
        "3d_noise_bake direct_ms={:.3} cached_ms={:.3} bytes={}",
        direct.as_secs_f64() * 1000.0,
        cached.as_secs_f64() * 1000.0,
        bytes.len()
    );
    assert_eq!(bytes.len(), expected.len());
    if let Some(i) = bytes.iter().zip(&expected).position(|(a, b)| a != b) {
        panic!("byte {i}: expected {}, got {}", expected[i], bytes[i]);
    }
}

#[test]
fn baked_sums_span_the_noise_range_and_carry_their_own_slope() {
    let data = baked::sums();
    let edge = baked::SUMS;
    assert_eq!(data.len(), edge.pow(3) * 4);
    let texel = |x: usize, y: usize, z: usize| {
        let at = ((z * edge + y) * edge + x) * 4;
        [data[at], data[at + 1], data[at + 2], data[at + 3]]
    };
    let values: Vec<u8> = data.iter().step_by(4).copied().collect();
    let (low, high) = (values.iter().min().unwrap(), values.iter().max().unwrap());
    // Four octaves sum to at most 0.9375, and noise this varied uses most of it.
    assert!(*high <= 240, "{high}");
    assert!(*low < 60 && *high > 180, "{low}..{high}");

    // The slope channels are the central difference of the sum, including
    // across the edge where the cube repeats.
    for [x, y, z] in [
        [0, 0, 0],
        [edge - 1, 5, 9],
        [40, edge - 1, 0],
        [7, 8, edge - 1],
    ] {
        let wrap = |v: usize, d: isize| (v as isize + d).rem_euclid(edge as isize) as usize;
        let here = texel(x, y, z);
        let expected = |ahead: u8, behind: u8| {
            let slope = (f32::from(ahead) - f32::from(behind)) / 255.0 * 4.0 / baked::SLOPE_RANGE;
            slope.clamp(-1.0, 1.0) * 0.5 + 0.5
        };
        let pairs = [
            (texel(wrap(x, 1), y, z)[0], texel(wrap(x, -1), y, z)[0]),
            (texel(x, wrap(y, 1), z)[0], texel(x, wrap(y, -1), z)[0]),
            (texel(x, y, wrap(z, 1))[0], texel(x, y, wrap(z, -1))[0]),
        ];
        for (axis, (ahead, behind)) in pairs.into_iter().enumerate() {
            let stored = f32::from(here[1 + axis]) / 255.0;
            // Each stored sum is rounded to a byte before this comparison.
            assert!(
                (stored - expected(ahead, behind)).abs() < 0.02,
                "axis {axis} at {x},{y},{z}: {stored} against {}",
                expected(ahead, behind)
            );
        }
    }
}

#[test]
fn tablet_floor_packs_three_seamless_grain_scales_in_the_joint_map() {
    let image = baked::stone_gaps();
    let pixels = image.data.unwrap();
    assert_eq!(pixels.len(), 512 * 512 * 4);
    // Independent cyclic interpolation reference including the wrap on each axis.
    for (channel, cells) in [(1, 128), (2, 84), (3, 60)] {
        let axis = |i: usize| {
            let t = (i as f32 + 0.5) * cells as f32 / 512.;
            let f = t.fract();
            (t as usize, (t as usize + 1) % cells, f * f * (3. - 2. * f))
        };
        let knot = |x: usize, y: usize| baked::hash(Vec3::new(x as f32, y as f32, cells as f32));
        for row in (0..512).step_by(19).chain([511]) {
            let (y, next_y, v) = axis(row);
            for col in (0..512).step_by(17).chain([511]) {
                let (x, next_x, u) = axis(col);
                let line = |j| (1. - u) * knot(x, j) + u * knot(next_x, j);
                let expected = (1. - v) * line(y) + v * line(next_y);
                let actual = f32::from(pixels[4 * (row * 512 + col) + channel]) / 255.;
                assert!(
                    (actual - expected).abs() <= 0.002,
                    "{row},{col} channel {channel}"
                );
            }
        }
    }
}

#[test]
fn baked_stone_gaps_track_jittered_sites_across_tile_edges() {
    // Reference the entire repeating tile, independent of the baker's
    // nearest-pair scan. Include the first and last texels on each axis.
    let map = baked::stone_gaps();
    let pixels = map.data.unwrap();
    assert_eq!(pixels.len(), 512 * 512 * 4);
    let mut sites = Vec::new();
    for y in 0..8 {
        for x in 0..8 {
            let cell = Vec2::new(x as f32, y as f32);
            let jitter = Vec2::new(baked::hash(cell.extend(2.0)), baked::hash(cell.extend(5.0)));
            sites.push(cell + Vec2::splat(0.14) + 0.72 * jitter);
        }
    }
    let mut edges = 0;
    for row in (0..512).step_by(17).chain([511]) {
        for col in (0..512).step_by(13).chain([511]) {
            let p = (Vec2::new(col as f32, row as f32) + Vec2::splat(0.5)) / 64.0;
            let mut distances = sites
                .iter()
                .map(|&site| {
                    let delta = (site - p).abs();
                    delta.min(Vec2::splat(8.0) - delta).length()
                })
                .collect::<Vec<_>>();
            distances.sort_unstable_by(f32::total_cmp);
            let gap = (distances[1] - distances[0]).min(0.125);
            let decoded = f32::from(pixels[4 * (row * 512 + col)]) / (255.0 * 8.0);
            assert!(
                (gap - decoded).abs() < 0.00026,
                "{row},{col}: {gap} vs {decoded}"
            );
            edges += usize::from(gap < 0.07);
        }
    }
    assert!(edges > 50);
}

#[test]
fn baked_images_repeat_and_filter() {
    use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler};
    for (image, edge) in [
        (baked::lattice_image(), baked::LATTICE),
        (baked::sums_image(), baked::SUMS),
    ] {
        let size = image.texture_descriptor.size;
        assert_eq!(
            (size.width, size.height, size.depth_or_array_layers),
            (edge as u32, edge as u32, edge as u32)
        );
        let ImageSampler::Descriptor(sampler) = &image.sampler else {
            panic!("explicit sampler");
        };
        assert!(matches!(sampler.address_mode_u, ImageAddressMode::Repeat));
        assert!(matches!(sampler.address_mode_v, ImageAddressMode::Repeat));
        assert!(matches!(sampler.address_mode_w, ImageAddressMode::Repeat));
        assert!(matches!(sampler.mag_filter, ImageFilterMode::Linear));
    }
}

#[test]
fn the_governor_steps_down_when_frames_miss_and_no_further_than_a_fifth() {
    let profile = RenderProfile::low();
    let mut governor = ScaleGovernor::default();
    assert_eq!(governor.scale(&profile), 0.5);
    assert!(!governor.observe(33.4, 2.0), "on pace");
    assert!(governor.observe(40.0, 2.0));
    assert!((governor.scale(&profile) - 0.45).abs() < 1e-6);
    assert!(governor.observe(40.0, 2.0));
    assert!((governor.scale(&profile) - 0.40).abs() < 1e-6);
    assert!(!governor.observe(60.0, 2.0), "already at the floor");
    assert!((governor.scale(&profile) - 0.40).abs() < 1e-6);
}

/// Drawing at six frames a second once looked like loading for ever, and the
/// picture that most needed to shrink stayed at its largest.
#[test]
fn the_governor_acts_when_every_window_is_that_slow() {
    let mut governor = ScaleGovernor::default();
    let profile = RenderProfile::low();
    assert!(!governor.observe(170.0, 2.0));
    assert!(governor.observe(170.0, 2.0));
    assert!(governor.observe(170.0, 2.0));
    assert!((governor.scale(&profile) - 0.4).abs() < 1e-6);
}

#[test]
fn the_governor_ignores_stalls() {
    let mut governor = ScaleGovernor::default();
    assert!(!governor.observe(450.0, 2.0));
    assert!(!governor.observe(30.0, 2.0));
    assert!(!governor.observe(450.0, 2.0), "each stall stands alone");
    assert_eq!(governor.scale(&RenderProfile::low()), 0.5);
}

#[test]
fn the_governor_retries_the_chosen_scale_and_waits_longer_after_each_failure() {
    let profile = RenderProfile::low();
    let mut governor = ScaleGovernor::default();
    assert!(governor.observe(40.0, 2.0));
    // Fourteen steady seconds are not enough; the fifteenth is.
    for _ in 0..7 {
        assert!(!governor.observe(33.0, 2.0));
    }
    assert!(governor.observe(33.0, 2.0));
    assert_eq!(governor.scale(&profile), 0.5);
    // The trial fails, so the next one needs thirty steady seconds.
    assert!(governor.observe(40.0, 2.0));
    for _ in 0..14 {
        assert!(!governor.observe(33.0, 2.0));
    }
    assert!(governor.observe(33.0, 2.0));
    // A trial that holds for six seconds restores the usual patience.
    for _ in 0..3 {
        assert!(!governor.observe(33.0, 2.0));
    }
    assert!(governor.observe(40.0, 2.0));
    for _ in 0..7 {
        assert!(!governor.observe(33.0, 2.0));
    }
    assert!(governor.observe(33.0, 2.0));
}

/// With two, a laptop hunt skipped 130 to 163 of 2,400 refreshes; with three,
/// one or two. A tablet keeps the shorter wait between a tap and its picture.
#[test]
fn a_late_desktop_frame_has_another_waiting() {
    assert_eq!(RenderProfile::full().queue, 3);
    assert_eq!(RenderProfile::low().queue, 2);
    let settled = RenderProfile::parse(false, "full,queue=2").unwrap();
    assert_eq!(settled.queue, 2);
}

#[test]
fn a_late_frame_returns_to_the_even_grid() {
    // Held for two refreshes, with the third frame one refresh late.
    let (mut started, mut shown) = (0, Vec::new());
    for ready in [2, 4, 7, 8, 10] {
        let due = started + 2;
        let now = due.max(ready);
        shown.push(now);
        started = crate::next_start(now, due, 2);
    }
    assert_eq!(shown, [2, 4, 7, 8, 10]);
    // After a long stop it does not rush through what it missed.
    assert_eq!(crate::next_start(90, 12, 2), 90);
}
