use super::*;

fn look() -> Look {
    Look::with_choice(
        CreatureModel::Human,
        22,
        Some(Variant {
            woman: true,
            ..default()
        }),
    )
}

#[test]
fn cuff_variants_name_the_existing_fit_policy() {
    let look = look();
    let mut outfit = Outfit::base(&look);
    outfit.cuffs = Some(CuffWear::Soft(Vec3::X));
    let bare = Plan::resolve(&look, &outfit);
    assert_eq!(bare.surface, Surface::Bare(look.skin));
    // Even a bare visible forearm retains the existing eased-sleeve fit field.
    assert_eq!(bare.cuff, Some(Cuff::EasedSleeve(Vec3::X)));
    outfit.arms = Arms::Sleeves(Vec3::Y);
    assert_eq!(
        Plan::resolve(&look, &outfit).surface,
        Surface::Sleeve(Vec3::Y)
    );
    outfit.arms = Arms::Plate;
    assert_eq!(
        Plan::resolve(&look, &outfit).cuff,
        Some(Cuff::EasedSleeve(Vec3::X))
    );
    outfit.arms = Arms::Bare;
    outfit.cuffs = Some(CuffWear::Metal(Vec3::X));
    assert_eq!(
        Plan::resolve(&look, &outfit).cuff,
        Some(Cuff::FittedMetal {
            color: Vec3::X,
            finish: None
        })
    );
    outfit.arms = Arms::Plate;
    let plate = Plan::resolve(&look, &outfit);
    assert_eq!(plate.surface, Surface::Metal(STEEL));
    assert_eq!(plate.cuff, Some(Cuff::RetainedMetal(Vec3::X)));
    outfit.cuffs = None;
    assert_eq!(Plan::resolve(&look, &outfit).cuff, None);
}

#[test]
fn every_styled_cut_preserves_base_material_scale_and_precedence() {
    let look = look();
    let mut robed = look.clone();
    robed.equipment.select("robe").unwrap();
    let robe = Composition::resolve(&robed)
        .outfit
        .robe
        .expect("equipped robe fixture");
    for (cut, cloth, own_bell) in [
        (SleeveCut::Puff, false, false),
        (SleeveCut::Bell, true, true),
        (SleeveCut::Gauntlet, true, true),
        (SleeveCut::Draped, true, false),
        (SleeveCut::OffShoulder, false, false),
        (SleeveCut::Short, false, false),
    ] {
        let mut outfit = Outfit::base(&look);
        outfit.arms = Arms::Styled(crate::creatures::outfit::Sleeve {
            color: Vec3::Y,
            cut,
            puff: false,
            puff_lining: None,
            sheer: false,
            flare: Some(Vec3::Z),
        });
        outfit.robe = Some(robe);
        outfit.cuffs = Some(CuffWear::Soft(Vec3::X));
        let plan = Plan::resolve(&look, &outfit);
        assert_eq!(
            plan.surface,
            if cloth {
                Surface::Sleeve(Vec3::Y)
            } else {
                Surface::Bare(look.skin)
            },
            "{cut:?}"
        );
        let expected = if own_bell {
            Cuff::AuthoredBell {
                color: Vec3::Z,
                trim: Vec3::Z * 0.8,
                scale: 1.15,
                material: if cut == SleeveCut::Gauntlet {
                    BellMaterial::Sheer
                } else {
                    BellMaterial::Matte
                },
            }
        } else {
            Cuff::AuthoredBell {
                color: look.skin,
                trim: robe.trim,
                scale: 1.0,
                material: BellMaterial::Matte,
            }
        };
        assert_eq!(plan.cuff, Some(expected), "{cut:?}");
        if own_bell {
            let Arms::Styled(mut sleeve) = outfit.arms else {
                unreachable!()
            };
            sleeve.flare = None;
            outfit.arms = Arms::Styled(sleeve);
            assert!(
                matches!(Plan::resolve(&look, &outfit).cuff, Some(Cuff::AuthoredBell { color, trim, .. }) if color == Vec3::Y && trim == Vec3::Y * 0.8)
            );
        }
        outfit.robe = None;
        if !own_bell {
            assert_eq!(
                Plan::resolve(&look, &outfit).cuff,
                Some(Cuff::EasedSleeve(Vec3::X))
            );
        }
    }
    let mut outfit = Outfit::base(&look);
    outfit.arms = Arms::Plate;
    outfit.robe = Some(robe);
    outfit.cuffs = Some(CuffWear::Soft(Vec3::X));
    assert_eq!(
        Plan::resolve(&look, &outfit).cuff,
        Some(Cuff::AuthoredBell {
            color: STEEL,
            trim: robe.trim,
            scale: 1.0,
            material: BellMaterial::Metal
        })
    );
}

#[test]
fn stone_early_return_and_metal_plus_fur_are_preserved() {
    let mut look = look();
    look.equipment.select("robe").unwrap();
    look.equipment.select("padded-gloves").unwrap();
    let mut outfit = Outfit::base(&look);
    outfit.arms = Arms::Plate;
    outfit.cuffs = Some(CuffWear::Metal(Vec3::X));
    outfit.trimmings.bracelets = Some(Vec3::Z);
    look.style = Style::Guardian;
    let stone = Plan::resolve(&look, &outfit);
    assert_eq!(stone.surface, Surface::Stone(look.skin, StoneFinish::Weathered));
    assert!(
        stone.cuff.is_none()
            && stone.bracelet.is_none()
            && stone.fur.is_none()
            && stone.outer_sleeve.is_none()
            && stone.glove.is_none()
    );
    look.style = Style::Yeti;
    let furry_metal = Plan::resolve(&look, &outfit);
    assert_eq!(furry_metal.surface, Surface::Metal(STEEL));
    assert_eq!(furry_metal.cuff, Some(Cuff::RetainedMetal(Vec3::X)));
    assert_eq!(
        furry_metal.bracelet,
        Some(Bracelet {
            color: Vec3::Z,
            support: BraceletSupport::ForearmAndCuff
        })
    );
    assert_eq!(furry_metal.fur, Some(look.cloth));
    outfit.arms = Arms::Bare;
    assert_eq!(
        Plan::resolve(&look, &outfit).surface,
        Surface::NoOrganicBase
    );
}

#[test]
fn equipment_removal_restores_plan_and_uncertain_pieces_are_kept() {
    let original = look().dressed(Wardrobe::RoyalPrincess);
    let original_plan = Plan::resolve(&original, &Composition::resolve(&original).outfit);
    assert!(original_plan.bracelet.is_some());
    for outer in ["robe", "mummy-wrapping", "apron"] {
        let mut equipped = original.clone();
        equipped.equipment.select(outer).unwrap();
        equipped.equipment.select("fencing-gloves").unwrap();
        let plan = Plan::resolve(&equipped, &Composition::resolve(&equipped).outfit);
        assert_eq!(
            plan.bracelet.map(|b| b.color),
            original_plan.bracelet.map(|b| b.color),
            "open/partial outer layer is not proof of hiding"
        );
        assert_eq!(plan.glove, Some(equipment_gloves::GloveAppearance::Fencing));
        assert_eq!(plan.outer_sleeve, equipped.equipment.outerwear());
        equipped.equipment = Equipment::default();
        assert_eq!(
            Plan::resolve(&equipped, &Composition::resolve(&equipped).outfit),
            original_plan
        );
    }
}

fn assert_same_parts(actual: &Parts, expected: &Parts) {
    for (a, b) in actual
        .all_builders()
        .into_iter()
        .zip(expected.all_builders())
    {
        a.assert_same_recipe(b);
    }
}

#[test]
fn production_recipe_matches_frozen_preplan_geometry_and_materials() {
    for (model, wardrobe, items) in [
        (CreatureModel::Human, Wardrobe::Adventurer, vec![]),
        (
            CreatureModel::Human,
            Wardrobe::Ranger,
            vec!["riding-gloves"],
        ),
        (CreatureModel::Orc, Wardrobe::Knight, vec![]),
        (
            CreatureModel::Human,
            Wardrobe::Knight,
            vec!["robe", "padded-gloves"],
        ),
        (CreatureModel::Human, Wardrobe::Pharaoh, vec![]),
        (CreatureModel::Human, Wardrobe::Pirate, vec![]),
        (CreatureModel::Nymph, Wardrobe::RoyalPrincess, vec!["robe"]),
        (
            CreatureModel::Nymph,
            Wardrobe::RoyalPrincess,
            vec!["mummy-wrapping", "fencing-gloves"],
        ),
        (CreatureModel::Yeti, Wardrobe::Native, vec![]),
        (
            CreatureModel::Guardian,
            Wardrobe::Native,
            vec!["robe", "old-gloves"],
        ),
    ] {
        let mut l = Look::with_choice(
            model,
            22,
            Some(Variant {
                woman: true,
                build: 1,
                ..default()
            }),
        )
        .dressed(wardrobe);
        for item in items {
            l.equipment.select(item).unwrap();
        }
        let body = HumanoidBody::resolve(&l);
        let outfit = Composition::resolve(&l).outfit;
        for side in [-1.0, 1.0] {
            let mut actual = Parts::default();
            let mut expected = Parts::default();
            actual.soften();
            expected.soften();
            Plan::resolve(&l, &outfit).emit(&mut actual, body, side);
            preplan_forearm(&mut expected, body, &l, &outfit, side);
            if model == CreatureModel::Nymph
                && wardrobe == Wardrobe::RoyalPrincess
                && l.equipment.outerwear() == Some(OuterwearAppearance::Robe)
            {
                // This one fixture intentionally gains an underlying bracelet.
                // All other geometry/materials remain exactly the frozen recipe.
                assert_eq!(actual.gold.surface_triangles().count(), 384);
                assert_eq!(expected.gold.surface_triangles().count(), 0);
                for (a, b) in actual
                    .all_builders()
                    .into_iter()
                    .zip(expected.all_builders())
                {
                    if std::ptr::eq(a, &actual.gold) {
                        a.assert_same_recipe_after(384, b);
                    } else {
                        a.assert_same_recipe(b);
                    }
                }
            } else {
                assert_same_parts(&actual, &expected);
            }
        }
    }
}

#[test]
fn plan_is_resolved_before_support_geometry_and_emission_does_not_reselect() {
    let biped = include_str!("biped.rs");
    let plan = biped.find("forearm_plan::Plan::resolve(").unwrap();
    assert!(plan < biped.find("BootShape::fitted(").unwrap());
    assert_eq!(biped.matches("forearm_plan::Plan::resolve(").count(), 1);
    let source = include_str!("forearm_plan.rs");
    let emit = &source[source.find("pub fn emit(").unwrap()..];
    assert!(
        !emit.contains("look.equipment")
            && !emit.contains("outfit.")
            && !emit.contains("Composition::resolve")
    );
}

// Frozen pre-plan production lower-arm closure. This differential witness is
// deliberately independent of Plan; selection assertions above own intended
// semantics. Keep it frozen while checking this behavior-preserving migration.
fn preplan_forearm(p: &mut Parts, body: HumanoidBody, l: &Look, outfit: &Outfit, side: f32) {
    let b = body.build;
    let arm_len = body.arm_length;
    let blocky = l.style == Style::Guardian;
    let furry = l.style == Style::Yeti;
    let metal = outfit.arms == Arms::Plate;
    let bare_arms = outfit.arms.bare();
    let sleeve = outfit.sleeve(l.skin);
    let fore_color = outfit.forearm(l.skin);
    let styled = match outfit.arms {
        Arms::Styled(sleeve) => Some(sleeve),
        _ => None,
    };
    if blocky {
        stone(
            &mut p.matte,
            Vec3::Y * -0.15,
            Vec3::new(0.075, 0.15, 0.075),
            l.skin * 0.9,
            9,
        );
        stone(
            &mut p.matte,
            Vec3::Y * -0.34,
            Vec3::new(0.105, 0.085, 0.105),
            l.skin,
            10,
        );
        return;
    }
    if metal {
        // An elbow cop with a fan.
        p.metal.blob(
            Vec3::new(0.0, 0.0, -0.01),
            Vec3::new(0.07, 0.065, 0.07),
            2,
            0.0,
            STEEL * 1.05,
        );
        p.metal.blob(
            Vec3::new(side * 0.055, 0.0, -0.01),
            Vec3::new(0.012, 0.05, 0.045),
            2,
            0.0,
            STEEL,
        );
    }
    let m = if metal { &mut p.metal } else { &mut p.matte };
    if metal {
        m.blob(Vec3::ZERO, Vec3::splat(0.058 * b), 2, 0.0, sleeve);
        metal_forearm(m, b, arm_len, body.profile.muscle, sleeve);
    } else if !furry {
        let fore_bare = bare_arms
            && !styled.is_some_and(|styled| {
                matches!(styled.cut, SleeveCut::Gauntlet | SleeveCut::Draped)
            });
        organic_forearm(m, b, arm_len, body.profile.muscle, fore_bare, fore_color);
    }
    let cuff = outfit.cuffs.map(|wear| match wear {
        CuffWear::Soft(color) | CuffWear::Metal(color) => color,
    });
    if let Some(styled) =
        styled.filter(|styled| matches!(styled.cut, SleeveCut::Bell | SleeveCut::Gauntlet))
    {
        // A bell flares from the elbow; a gauntlet's drape is sheer.
        let flare = styled.flare.unwrap_or(styled.color);
        let builder = if styled.cut == SleeveCut::Gauntlet {
            &mut p.sheer
        } else {
            &mut p.matte
        };
        biped_cuff(
            builder,
            b * 1.15,
            arm_len,
            body.profile.muscle,
            true,
            flare,
            flare * 0.8,
        );
    } else if let Some(robe) = outfit.robe {
        biped_cuff(m, b, arm_len, body.profile.muscle, true, sleeve, robe.trim);
    } else if let Some(cuff) = cuff {
        if metal {
            // Keep the vambrace separate from its elbow cop.
            metal_forearm_cuff(m, b, arm_len, cuff);
        } else {
            biped_cuff(m, b, arm_len, body.profile.muscle, false, cuff, cuff * 0.86);
        }
    }
    if let Some(metal) = outfit.trimmings.bracelets {
        accessory_parts::bracelet(p, metal, b, arm_len);
    }
    if furry {
        fur_parts::Coat::hanging_limb(
            body.hand.length(),
            Vec2::splat(0.085 * b),
            0.095 * arm_len,
            l.cloth,
            43 + side as u64,
        )
        .emit(p);
    }
    if let Some(outerwear) = l.equipment.outerwear() {
        equipment_outerwear::emit_robe_sleeve(p, outerwear, 0.26 * arm_len, b, false);
    }
    if let Some(gloves) = l.equipment.hands {
        equipment_gloves::emit_cuff(p, gloves, body.hand, b, arm_len);
    }
}

#[test]
fn ordinary_cloth_bells_cover_gloves_without_retargeting_other_layers() {
    let mut look = Look::with_choice(
        CreatureModel::Mage,
        7,
        Some(Variant {
            woman: true,
            ..default()
        }),
    );
    look.equipment.select("padded-gloves").unwrap();
    let plan = Plan::resolve(&look, &Composition::resolve(&look).outfit);
    assert!(
        plan.glove_under_cloth_bell(),
        "opaque native bell should cover a forearm-fitted glove cuff"
    );
    for surface in [
        Surface::Metal(Vec3::ONE),
        Surface::NoOrganicBase,
        Surface::Stone(Vec3::ONE, StoneFinish::Weathered),
    ] {
        assert!(!Plan { surface, ..plan }.glove_under_cloth_bell());
    }
    assert!(!Plan {
        fur: Some(Vec3::ONE),
        ..plan
    }
    .glove_under_cloth_bell());
    assert!(!Plan {
        bracelet: Some(Bracelet {
            color: Vec3::ONE,
            support: BraceletSupport::Forearm
        }),
        ..plan
    }
    .glove_under_cloth_bell());
    assert!(!Plan {
        outer_sleeve: Some(OuterwearAppearance::Robe),
        ..plan
    }
    .glove_under_cloth_bell());
    assert!(!Plan {
        glove: None,
        ..plan
    }
    .glove_under_cloth_bell());
    for cuff in [
        None,
        Some(Cuff::EasedSleeve(Vec3::ONE)),
        Some(Cuff::RetainedMetal(Vec3::ONE)),
        Some(Cuff::AuthoredBell {
            color: Vec3::ONE,
            trim: Vec3::ONE,
            scale: 1.0,
            material: BellMaterial::Sheer,
        }),
        Some(Cuff::AuthoredBell {
            color: Vec3::ONE,
            trim: Vec3::ONE,
            scale: 1.0,
            material: BellMaterial::Metal,
        }),
    ] {
        assert!(!Plan { cuff, ..plan }.glove_under_cloth_bell());
    }
}

#[test]
fn cloth_bell_gloves_use_forearm_geometry_and_clear_the_outer_sleeve() {
    for woman in [false, true] {
        for build in 0..3 {
            for appearance in equipment_gloves::GloveAppearance::ALL {
                let mut look = Look::with_choice(
                    CreatureModel::Mage,
                    7,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                look.equipment.select(appearance.name()).unwrap();
                let body = HumanoidBody::resolve(&look);
                let plan = Plan::resolve(&look, &Composition::resolve(&look).outfit);
                assert!(plan.glove_under_cloth_bell());
                let mut actual = Parts::default();
                let mut compact = Parts::default();
                actual.soften();
                compact.soften();
                plan.emit(&mut actual, body, 1.0);
                Plan { cuff: None, ..plan }.emit(&mut compact, body, 1.0);
                for (full, under) in actual
                    .all_builders()
                    .into_iter()
                    .zip(compact.all_builders())
                {
                    full.assert_preserves_recipe_prefix(under);
                }
                let Some(Cuff::AuthoredBell {
                    color, trim, scale, ..
                }) = plan.cuff
                else {
                    panic!("native bell");
                };
                let mut bell = Parts::default();
                bell.soften();
                biped_cuff(
                    &mut bell.matte,
                    body.build * scale,
                    body.arm_length,
                    body.profile.muscle,
                    true,
                    color,
                    trim,
                );
                let mut hits = 0;
                for y in [-0.24, -0.225, -0.21] {
                    for col in 0..24 {
                        let angle = col as f32 * TAU / 24.0;
                        let out = Vec3::new(angle.cos(), 0.0, angle.sin());
                        let origin = Vec3::Y * (y * body.arm_length);
                        let Some(inner) = bell.matte.inner_surface(origin, out) else {
                            continue;
                        };
                        let cuff = [&compact.matte, &compact.metal, &compact.satin]
                            .into_iter()
                            .filter_map(|b| b.outer_surface(origin, out))
                            .map(|p| (p - origin).dot(out))
                            .reduce(f32::max)
                            .expect("glove cuff support");
                        let gap = (inner - origin).dot(out) - cuff;
                        assert!(gap>0.0005*body.build,
                            "{appearance:?} woman{woman} build{build} y{y} angle{angle} cuff/sleeve gap{gap}");
                        hits += 1;
                    }
                }
                assert!(hits >= 48, "enough actual bell overlap witnesses");
            }
        }
    }
}

#[test]
fn imp_forearm_bindings_are_fitted_hollow_bands_and_obey_equipment_coverage() {
    for woman in [false, true] {
        for build in 0..3 {
            let look = Look::preview_adjusted(CreatureModel::Imp, 42, |v| {
                v.woman = woman;
                v.build = build;
            });
            let body = HumanoidBody::resolve(&look);
            let outfit = Composition::resolve(&look).outfit;
            let native = Plan::resolve(&look, &outfit);
            let mut skin = Builder::default();
            organic_forearm(
                &mut skin,
                body.build,
                body.arm_length,
                body.profile.muscle,
                true,
                look.skin,
            );
            let skin_count = skin.surface_triangles().count();
            let mut bare = Parts::default();
            native.emit(&mut bare, body, 1.);
            let bands: Vec<_> = bare.matte.surface_triangles().skip(skin_count).collect();
            assert_eq!(bands.len(), 768, "{woman}/{build}: three hollow bands");
            assert!(
                bare.gold.surface_triangles().count() > 0,
                "seated metal fasteners"
            );
            let mut edges = std::collections::BTreeMap::new();
            for tri in bands {
                let ids = tri.map(|v| v.to_array().map(|x| (x * 1e6).round() as i32));
                for point in tri {
                    let radial = Vec3::new(point.x, 0., point.z);
                    let origin = Vec3::Y * point.y;
                    let direction = radial.normalize();
                    let skin = skin
                        .outer_surface(origin, direction)
                        .expect("real forearm support");
                    let relief = radial.length() - (skin - origin).length();
                    assert!(
                        (0.0001..=0.013).contains(&relief),
                        "{woman}/{build}: binding relief {relief}, point {point:?}"
                    );
                }
                for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                    let (key, sign) = if ids[a] < ids[b] {
                        ((ids[a], ids[b]), 1)
                    } else {
                        ((ids[b], ids[a]), -1)
                    };
                    let e = edges.entry(key).or_insert((0, 0));
                    e.0 += 1;
                    e.1 += sign;
                }
            }
            assert!(edges
                .values()
                .all(|(count, orientation)| *count == 2 && *orientation == 0));
            for item in [
                "hooded-cloak",
                "t-shirt",
                "robe",
                "riding-gloves",
                "plate-mail",
            ] {
                let mut gear = Equipment::default();
                gear.select(item).unwrap();
                let dressed = look.clone().equipped(gear);
                let dressed_plan = Plan::resolve(&dressed, &Composition::resolve(&dressed).outfit);
                let mut parts = Parts::default();
                dressed_plan.emit(&mut parts, body, 1.);
                if item == "hooded-cloak" {
                    assert_eq!(
                        parts.matte.surface_triangles().count(),
                        bare.matte.surface_triangles().count()
                    );
                    assert_eq!(
                        parts.gold.surface_triangles().count(),
                        bare.gold.surface_triangles().count()
                    );
                } else {
                    assert_ne!(
                        dressed_plan.cuff, native.cuff,
                        "{item}: no uncovered native bands"
                    );
                }
                let restored = dressed.equipped(Equipment::default());
                assert_eq!(
                    Plan::resolve(&restored, &Composition::resolve(&restored).outfit),
                    native
                );
            }
        }
    }
}

#[test]
fn forearm_binding_dyes_are_independent_resolved_cache_inputs() {
    use tor_protocol::livery::Livery;
    let look = Look::preview_adjusted(CreatureModel::Imp, 42, |_| {});
    let body = HumanoidBody::resolve(&look);
    let plan = |look: &Look| Plan::resolve(look, &Composition::resolve(look).outfit);
    let base = plan(&look);
    let leather = plan(&look.clone().liveried(Some(Livery {
        leather: Livery::ROYAL.leather,
        ..default()
    })));
    let metal = plan(&look.clone().liveried(Some(Livery {
        metal: Livery::ROYAL.metal,
        ..default()
    })));
    let bindings = |plan: Plan| match plan.cuff {
        Some(Cuff::FittedBindings(ForearmBindings::Leather { leather, metal, .. })) => (leather, metal),
        _ => panic!("native fitted leather binding plan"),
    };
    assert_eq!(bindings(leather).1, bindings(base).1);
    assert_eq!(bindings(metal).0, bindings(base).0);
    assert_ne!(bindings(leather).0, bindings(base).0);
    assert_ne!(bindings(metal).1, bindings(base).1);
    let key = |plan: Plan| match plan.source(body, "forearm") {
        JointSource::Ordinary(key) | JointSource::Frequent(key) => key,
    };
    assert_ne!(key(base), key(leather));
    assert_ne!(key(base), key(metal));
    assert_ne!(key(leather), key(metal));
}

#[test]
fn ranger_bracers_are_owned_by_the_fitted_forearm_plan() {
    for model in [CreatureModel::Goblin, CreatureModel::DarkElf] {
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::preview_adjusted(model, 42, |v| {
                    v.woman = woman;
                    v.build = build;
                });
                let body = HumanoidBody::resolve(&look);
                let plan = Plan::resolve(&look, &Composition::resolve(&look).outfit);
                assert!(
                    matches!(plan.cuff, Some(Cuff::FittedBindings(_))),
                    "{model:?}/{woman}/{build}: native bracer must be part of the forearm fit"
                );
                let mut skin = Parts::default();
                Plan { cuff: None, ..plan }.emit(&mut skin, body, 1.);
                let mut dressed = Parts::default();
                plan.emit(&mut dressed, body, 1.);
                let triangles: Vec<_> = dressed
                    .matte
                    .surface_triangles()
                    .skip(skin.matte.surface_triangles().count())
                    .collect();
                // One closed vambrace and four closed binding strips.
                assert_eq!(triangles.len(), 336 + 4 * 168, "{model:?}/{woman}/{build}");
                assert!(
                    dressed.gold.surface_triangles().count()
                        > skin.gold.surface_triangles().count()
                );
                for (start, count) in [(0, 336), (336, 168), (504, 168), (672, 168), (840, 168)] {
                    let mut edges = std::collections::BTreeMap::new();
                    for tri in &triangles[start..start + count] {
                        let ids = tri.map(|v| v.to_array().map(|x| (x * 1e6).round() as i32));
                        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                            let (key, sign) = if ids[a] < ids[b] {
                                ((ids[a], ids[b]), 1)
                            } else {
                                ((ids[b], ids[a]), -1)
                            };
                            let edge = edges.entry(key).or_insert((0, 0));
                            edge.0 += 1;
                            edge.1 += sign;
                        }
                        for point in tri {
                            let origin = Vec3::Y * point.y;
                            let radial = *point - origin;
                            let direction = radial.normalize();
                            let support = skin
                                .matte
                                .outer_surface(origin, direction)
                                .expect("actual forearm support");
                            let relief = radial.length() - (support - origin).length();
                            assert!(
                                (-0.001..0.05 * body.build).contains(&relief),
                                "{model:?}/{woman}/{build}: bracer relief {relief}"
                            );
                        }
                    }
                    assert!(
                        edges.values().all(|(n, winding)| *n == 2 && *winding == 0),
                        "{model:?}/{woman}/{build}: binding should be closed with coherent winding"
                    );
                }
                for item in [
                    "t-shirt",
                    "riding-gloves",
                    "plate-mail",
                    "robe",
                    "hooded-cloak",
                ] {
                    let mut gear = Equipment::default();
                    gear.select(item).unwrap();
                    let geared = look.clone().equipped(gear);
                    let geared_plan = Plan::resolve(&geared, &Composition::resolve(&geared).outfit);
                    assert_eq!(
                        geared_plan.cuff == plan.cuff,
                        item == "hooded-cloak",
                        "{model:?}/{item}"
                    );
                }
            }
        }
    }
}
