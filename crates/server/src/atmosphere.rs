//! Scenario-authored biomes, built-in atmospheric presets, validation, and
//! projection to `tor_protocol::AtmosphereView`.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tor_protocol::{
    valid_dotted_token, valid_token, AtmosphereMixView, AtmosphereView, DecorationCoverage,
    DecorationRuleView, FaceSelector, TokenMatch, VocabularyAxis, ATMOSPHERE_MIX_STYLES,
    MAX_ATMOSPHERE_DECORATIONS,
};

/// Authored pairwise biome mix declaration (`mix = { biome = "...", weight = 70, style = "ruined" }`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BiomeMixDecl {
    /// Optional secondary biome name (authored or built-in) supplying default
    /// `surface` and `form`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub biome: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<String>,
    /// Percentage of the secondary biome (`1..=99`).
    pub weight: u8,
    /// Optional interaction hint: `"auto"`, `"ruined"`, `"encrusted"`, `"veined"`, or `"layered"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
}

/// Authored `[biomes."..."]` recipe in `scenario.toml` or a catalog module.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BiomeDecl {
    /// Optional parent biome (authored or built-in) to inherit fields and
    /// decoration rules from before applying local overrides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub air: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exposure: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decorations: Vec<DecorationRuleDecl>,
    /// Decoration rule IDs inherited via `extends` to drop.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove_decorations: Vec<String>,
    /// Optional pairwise secondary biome mix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mix: Option<BiomeMixDecl>,
}

/// Authored `[[biomes."...".decorations]]` rule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecorationRuleDecl {
    pub id: String,
    pub pattern: String,
    pub on: FaceSelector,
    pub coverage: DecorationCoverage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
}

/// Field overrides applied at world or zone scope (`atmosphere.*`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AtmosphereOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub air: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exposure: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mix: Option<BiomeMixDecl>,
}

/// Local override of a named decoration rule in a zone (`decoration_overrides.<id>`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecorationRuleOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<FaceSelector>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<DecorationCoverage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
}

/// Maximum inheritance depth for `BiomeDecl::extends`.
const MAX_BIOME_EXTENDS_DEPTH: usize = 8;

fn decoration(
    id: &str,
    pattern: &str,
    on: FaceSelector,
    coverage: DecorationCoverage,
    tone: Option<&str>,
) -> DecorationRuleDecl {
    DecorationRuleDecl {
        id: id.into(),
        pattern: pattern.into(),
        on,
        coverage,
        tone: tone.map(str::to_owned),
    }
}

/// Built-in reusable biome presets.
pub fn builtin_biome(name: &str) -> Option<BiomeDecl> {
    use DecorationCoverage::{Moderate, Sparse};
    use FaceSelector::{Lateral, Overhead, Support};

    match name {
        "cave.sculpted" => Some(BiomeDecl {
            form: Some("shell.sculpted".into()),
            surface: Some("stone".into()),
            finish: Some("finish.matte".into()),
            sound: Some("ambient.quiet".into()),
            exposure: Some("exposure.enclosed".into()),
            decorations: vec![
                DecorationRuleDecl {
                    id: "crystals".into(),
                    pattern: "formation.crystal".into(),
                    on: FaceSelector::Support,
                    coverage: DecorationCoverage::Sparse,
                    tone: None,
                },
                DecorationRuleDecl {
                    id: "spires".into(),
                    pattern: "formation.spire".into(),
                    on: FaceSelector::Support,
                    coverage: DecorationCoverage::Sparse,
                    tone: None,
                },
                DecorationRuleDecl {
                    id: "rubble".into(),
                    pattern: "formation.rubble".into(),
                    on: FaceSelector::Support,
                    coverage: DecorationCoverage::Sparse,
                    tone: None,
                },
            ],
            ..Default::default()
        }),
        "cave.limestone" => Some(BiomeDecl {
            form: Some("shell.sculpted".into()),
            surface: Some("stone.limestone".into()),
            finish: Some("finish.damp".into()),
            tone: Some("pale".into()),
            sound: Some("ambient.drip.occasional".into()),
            air: Some("cool".into()),
            exposure: Some("exposure.enclosed".into()),
            decorations: vec![
                decoration(
                    "wall_folds",
                    "relief.flowstone",
                    Lateral,
                    Moderate,
                    Some("pale"),
                ),
                decoration("mineral_bands", "mark.band", Lateral, Sparse, Some("pale")),
                decoration("drip_cones", "formation.stalagmite", Support, Sparse, None),
                decoration(
                    "ceiling_teeth",
                    "formation.stalactite",
                    Overhead,
                    Sparse,
                    None,
                ),
            ],
            ..Default::default()
        }),
        "tube.volcanic" => Some(BiomeDecl {
            form: Some("shell.sculpted".into()),
            surface: Some("stone.basalt".into()),
            finish: Some("finish.matte".into()),
            tone: Some("charcoal".into()),
            sound: Some("ambient.quiet".into()),
            air: Some("still".into()),
            exposure: Some("exposure.enclosed".into()),
            decorations: vec![
                decoration("basalt_columns", "relief.columns", Lateral, Moderate, None),
                decoration(
                    "frozen_drips",
                    "formation.lava_drip",
                    Overhead,
                    Sparse,
                    None,
                ),
                decoration(
                    "floor_folds",
                    "relief.ropy",
                    Support,
                    Moderate,
                    Some("charcoal"),
                ),
                decoration("rust_stains", "mark.stain", Lateral, Sparse, Some("rust")),
                decoration("ash_dust", "cover.ash", Support, Sparse, None),
            ],
            ..Default::default()
        }),
        "dungeon.ancient_blocks" => Some(BiomeDecl {
            form: Some("shell.coursed".into()),
            surface: Some("stone.ashlar".into()),
            finish: Some("finish.worn".into()),
            sound: Some("ambient.echo".into()),
            air: Some("still".into()),
            exposure: Some("exposure.enclosed".into()),
            decorations: vec![
                decoration("spiral_blocks", "relief.spiral", Lateral, Sparse, None),
                decoration("blind_panels", "relief.panel", Lateral, Sparse, None),
                decoration("slab_borders", "relief.incised", Support, Moderate, None),
                decoration("coffers", "relief.coffer", Overhead, Sparse, None),
            ],
            ..Default::default()
        }),
        "dungeon.threshold_ruin" => Some(BiomeDecl {
            form: Some("shell.coursed".into()),
            surface: Some("stone.ruin_slate".into()),
            finish: Some("finish.worn".into()),
            tone: Some("slate".into()),
            sound: Some("ambient.echo".into()),
            air: Some("cool".into()),
            exposure: Some("exposure.enclosed".into()),
            decorations: vec![
                decoration(
                    "star_medallions",
                    "relief.star_lozenge",
                    Lateral,
                    Moderate,
                    None,
                ),
                decoration("sentinel_niches", "relief.niche", Lateral, Sparse, None),
                decoration("threshold_slabs", "relief.incised", Support, Moderate, None),
                decoration("vault_coffers", "relief.coffer", Overhead, Sparse, None),
                decoration(
                    "amethyst_clusters",
                    "formation.amethyst",
                    Support,
                    Sparse,
                    Some("violet"),
                ),
            ],
            ..Default::default()
        }),
        "cave.glacier" => Some(BiomeDecl {
            form: Some("shell.sculpted".into()),
            surface: Some("ice.glacial".into()),
            finish: Some("finish.frosted".into()),
            tone: Some("frost".into()),
            sound: Some("ambient.wind".into()),
            air: Some("cool".into()),
            exposure: Some("exposure.enclosed".into()),
            decorations: vec![
                decoration("ice_curtains", "relief.flowstone", Lateral, Moderate, None),
                decoration("rime_crust", "cover.frost", Support, Moderate, None),
                decoration(
                    "ceiling_icicles",
                    "formation.icicle",
                    Overhead,
                    Sparse,
                    None,
                ),
                decoration(
                    "ice_spires",
                    "formation.ice_spire",
                    Support,
                    Sparse,
                    Some("frost"),
                ),
            ],
            ..Default::default()
        }),
        "cave.sandstone" => Some(BiomeDecl {
            form: Some("shell.sculpted".into()),
            surface: Some("stone.sandstone".into()),
            finish: Some("finish.matte".into()),
            tone: Some("ochre".into()),
            sound: Some("ambient.wind".into()),
            air: Some("still".into()),
            exposure: Some("exposure.enclosed".into()),
            decorations: vec![
                decoration(
                    "eroded_ledges",
                    "relief.strata_ledge",
                    Lateral,
                    Moderate,
                    None,
                ),
                decoration("ochre_bands", "mark.band", Lateral, Moderate, Some("ochre")),
                decoration("sand_drifts", "cover.sand_drift", Support, Moderate, None),
                decoration("wind_flutes", "relief.ribs", Lateral, Sparse, None),
            ],
            ..Default::default()
        }),
        "crypt.granite" => Some(BiomeDecl {
            form: Some("shell.coursed".into()),
            surface: Some("stone.granite".into()),
            finish: Some("finish.damp".into()),
            tone: Some("moss".into()),
            sound: Some("ambient.drip.occasional".into()),
            scent: Some("scent.earth".into()),
            air: Some("cool".into()),
            exposure: Some("exposure.enclosed".into()),
            decorations: vec![
                decoration("creeping_roots", "relief.roots", Lateral, Moderate, None),
                decoration("moss_mats", "cover.growth", Support, Moderate, Some("moss")),
                decoration("wall_moss", "cover.growth", Lateral, Sparse, Some("moss")),
                decoration("crypt_panels", "relief.panel", Lateral, Sparse, None),
                decoration("vault_coffers", "relief.coffer", Overhead, Sparse, None),
            ],
            ..Default::default()
        }),
        "forge.ironworks" => Some(BiomeDecl {
            form: Some("shell.coursed".into()),
            surface: Some("metal.iron".into()),
            finish: Some("finish.worn".into()),
            tone: Some("iron".into()),
            sound: Some("ambient.echo".into()),
            air: Some("close".into()),
            exposure: Some("exposure.enclosed".into()),
            decorations: vec![
                decoration("rivet_plates", "relief.rivets", Lateral, Moderate, None),
                decoration("rust_streaks", "mark.stain", Lateral, Sparse, Some("rust")),
                decoration("floor_grates", "relief.grate", Support, Moderate, None),
                decoration("beam_coffers", "relief.coffer", Overhead, Sparse, None),
            ],
            ..Default::default()
        }),
        "dungeon.stone" => Some(BiomeDecl {
            form: Some("shell.coursed".into()),
            surface: Some("stone".into()),
            finish: Some("finish.worn".into()),
            sound: Some("ambient.quiet".into()),
            air: Some("still".into()),
            exposure: Some("exposure.enclosed".into()),
            decorations: vec![
                decoration("weathered_panels", "relief.panel", Lateral, Sparse, None),
                decoration("damp_streaks", "mark.stain", Lateral, Sparse, Some("ochre")),
                decoration("fallen_stones", "formation.rubble", Support, Sparse, None),
            ],
            ..Default::default()
        }),
        "hall.archway" => Some(BiomeDecl {
            form: Some("shell.coursed".into()),
            surface: Some("stone".into()),
            finish: Some("finish.worn".into()),
            sound: Some("ambient.wind".into()),
            exposure: Some("exposure.sheltered".into()),
            decorations: vec![
                decoration("arch_niches", "relief.niche", Lateral, Sparse, None),
                decoration("vault_coffers", "relief.coffer", Overhead, Moderate, None),
                decoration("runner_slabs", "relief.incised", Support, Sparse, None),
            ],
            ..Default::default()
        }),
        "hall.stone" => Some(BiomeDecl {
            form: Some("shell.coursed".into()),
            surface: Some("stone".into()),
            finish: Some("finish.worn".into()),
            sound: Some("ambient.echo".into()),
            air: Some("cool".into()),
            exposure: Some("exposure.enclosed".into()),
            decorations: vec![
                DecorationRuleDecl {
                    id: "floor_border".into(),
                    pattern: "relief.incised".into(),
                    on: FaceSelector::Support,
                    coverage: DecorationCoverage::Moderate,
                    tone: None,
                },
                decoration("wall_panels", "relief.panel", Lateral, Sparse, None),
            ],
            ..Default::default()
        }),
        "room.timber" => Some(BiomeDecl {
            form: Some("shell.planked".into()),
            surface: Some("wood".into()),
            finish: Some("finish.worn".into()),
            sound: Some("ambient.quiet".into()),
            scent: Some("scent.wax".into()),
            air: Some("still".into()),
            exposure: Some("exposure.enclosed".into()),
            decorations: vec![
                decoration("wainscot_framing", "relief.beams", Lateral, Moderate, None),
                decoration("ceiling_coffers", "relief.coffer", Overhead, Moderate, None),
                decoration("floor_shavings", "cover.scatter", Support, Sparse, None),
            ],
            ..Default::default()
        }),
        "hall.misty" => Some(BiomeDecl {
            form: Some("shell.coursed".into()),
            surface: Some("stone".into()),
            finish: Some("finish.matte".into()),
            tone: Some("grey".into()),
            sound: Some("ambient.quiet".into()),
            air: Some("still".into()),
            exposure: Some("exposure.enclosed".into()),
            effect: Some("effect.haze".into()),
            decorations: vec![
                decoration("faded_panels", "relief.panel", Lateral, Sparse, None),
                decoration("pale_dust", "cover.ash", Support, Sparse, None),
                decoration("worn_slabs", "relief.incised", Support, Sparse, None),
            ],
            ..Default::default()
        }),
        "mine.timber" => Some(BiomeDecl {
            form: Some("shell.cut".into()),
            surface: Some("stone".into()),
            finish: Some("finish.worn".into()),
            tone: Some("warm".into()),
            sound: Some("ambient.quiet".into()),
            scent: Some("scent.wood".into()),
            air: Some("still".into()),
            exposure: Some("exposure.enclosed".into()),
            decorations: vec![
                decoration(
                    "timber_shoring",
                    "relief.beams",
                    Lateral,
                    DecorationCoverage::Dense,
                    None,
                ),
                decoration("overhead_beams", "relief.beams", Overhead, Moderate, None),
                decoration("pick_marks", "mark.tool", Lateral, Moderate, None),
                decoration("mine_rubble", "formation.rubble", Support, Sparse, None),
                decoration("mine_grit", "cover.scatter", Support, Sparse, None),
            ],
            ..Default::default()
        }),
        "catacomb.stone" => Some(BiomeDecl {
            form: Some("shell.coursed".into()),
            surface: Some("stone.limestone".into()),
            finish: Some("finish.worn".into()),
            tone: Some("pale".into()),
            sound: Some("ambient.echo".into()),
            scent: Some("scent.stale".into()),
            air: Some("cool".into()),
            exposure: Some("exposure.enclosed".into()),
            decorations: vec![
                decoration("ossuary_niches", "relief.niche", Lateral, Moderate, None),
                decoration("carved_panels", "relief.panel", Lateral, Sparse, None),
                decoration("age_stains", "mark.stain", Lateral, Sparse, Some("ochre")),
            ],
            ..Default::default()
        }),
        "warren.rough" => Some(BiomeDecl {
            form: Some("shell.packed".into()),
            surface: Some("earth.clay".into()),
            finish: Some("finish.matte".into()),
            tone: Some("ochre".into()),
            sound: Some("ambient.quiet".into()),
            scent: Some("scent.earth".into()),
            air: Some("close".into()),
            exposure: Some("exposure.enclosed".into()),
            decorations: vec![
                decoration("dug_marks", "mark.tool", Lateral, Moderate, None),
                decoration("floor_grit", "cover.scatter", Support, Moderate, None),
                decoration("loose_rubble", "formation.rubble", Support, Sparse, None),
            ],
            ..Default::default()
        }),
        // -----------------------------------------------------------------
        // Rational 5-family canonical biome lineages (`cavern.*`, `civic.*`,
        // `workings.*`, `burial.*`, `ruin.*`) using `extends` inheritance.
        // Legacy names above remain supported as compatible aliases.
        // -----------------------------------------------------------------

        // Family 1: `cavern.*` — Natural subterranean geology
        "cavern.sculpted" => Some(BiomeDecl {
            extends: Some("cave.sculpted".into()),
            ..Default::default()
        }),
        "cavern.limestone" => Some(BiomeDecl {
            extends: Some("cave.limestone".into()),
            ..Default::default()
        }),
        "cavern.limestone.fungal" => Some(BiomeDecl {
            extends: Some("cavern.limestone".into()),
            surface: Some("stone.fungal".into()),
            finish: Some("finish.damp".into()),
            tone: Some("green".into()),
            sound: Some("ambient.drip.occasional".into()),
            scent: Some("scent.earth".into()),
            air: Some("close".into()),
            effect: Some("effect.haze".into()),
            decorations: vec![
                decoration(
                    "mycelium_growth",
                    "cover.growth",
                    Lateral,
                    Moderate,
                    Some("green"),
                ),
                decoration(
                    "spore_floor",
                    "cover.growth",
                    Support,
                    Moderate,
                    Some("green"),
                ),
            ],
            ..Default::default()
        }),
        "cavern.watercourse" => Some(BiomeDecl {
            extends: Some("cavern.limestone".into()),
            surface: Some("stone.waterworn".into()),
            finish: Some("finish.damp".into()),
            tone: Some("slate".into()),
            sound: Some("ambient.water".into()),
            air: Some("cool".into()),
            decorations: vec![
                decoration("flood_notches", "mark.band", Lateral, Moderate, None),
                decoration("shingle", "cover.scatter", Support, Sparse, None),
            ],
            ..Default::default()
        }),
        "civic.root_choked" => Some(BiomeDecl {
            extends: Some("civic.stone".into()),
            surface: Some("earth.rootbound".into()),
            finish: Some("finish.worn".into()),
            tone: Some("moss".into()),
            sound: Some("ambient.leaves".into()),
            air: Some("breezy".into()),
            decorations: vec![
                decoration("descending_roots", "relief.roots", Overhead, Moderate, None),
                decoration("root_fans", "relief.roots", Lateral, Moderate, None),
                decoration("leaf_litter", "cover.scatter", Support, Sparse, None),
            ],
            ..Default::default()
        }),
        "cavern.geode" => Some(BiomeDecl {
            extends: Some("cavern.sculpted".into()),
            surface: Some("stone.geode".into()),
            finish: Some("finish.matte".into()),
            tone: Some("violet".into()),
            sound: Some("ambient.echo".into()),
            air: Some("still".into()),
            decorations: vec![
                decoration("druse", "formation.crystal", Lateral, Moderate, None),
                decoration(
                    "amethyst_points",
                    "formation.amethyst",
                    Support,
                    Sparse,
                    None,
                ),
            ],
            ..Default::default()
        }),
        "workings.collapse" => Some(BiomeDecl {
            extends: Some("cavern.warren".into()),
            surface: Some("stone.talus".into()),
            finish: Some("finish.matte".into()),
            tone: Some("ochre".into()),
            sound: Some("ambient.quiet".into()),
            air: Some("close".into()),
            decorations: vec![
                decoration("scree_fan", "formation.rubble", Support, Moderate, None),
                decoration("shear_planes", "relief.strata_ledge", Lateral, Sparse, None),
            ],
            ..Default::default()
        }),
        "cavern.geothermal" => Some(BiomeDecl {
            extends: Some("cavern.basalt".into()),
            surface: Some("stone.sinter".into()),
            finish: Some("finish.damp".into()),
            tone: Some("warm".into()),
            sound: Some("ambient.water".into()),
            air: Some("close".into()),
            decorations: vec![
                decoration("sulfur_rims", "mark.band", Support, Moderate, None),
                decoration("vent_chimneys", "formation.spire", Support, Sparse, None),
            ],
            ..Default::default()
        }),
        "cavern.sandstone" => Some(BiomeDecl {
            extends: Some("cave.sandstone".into()),
            ..Default::default()
        }),
        "cavern.basalt" => Some(BiomeDecl {
            extends: Some("tube.volcanic".into()),
            ..Default::default()
        }),
        "cavern.glacier" => Some(BiomeDecl {
            extends: Some("cave.glacier".into()),
            ..Default::default()
        }),
        "cavern.warren" => Some(BiomeDecl {
            extends: Some("warren.rough".into()),
            ..Default::default()
        }),

        // Family 2: `civic.*` — Built human/urban undercity & architectural spaces
        "civic.stone" => Some(BiomeDecl {
            extends: Some("dungeon.stone".into()),
            ..Default::default()
        }),
        "civic.hall" => Some(BiomeDecl {
            extends: Some("hall.stone".into()),
            ..Default::default()
        }),
        "civic.hall.archway" => Some(BiomeDecl {
            extends: Some("hall.archway".into()),
            ..Default::default()
        }),
        "civic.hall.misty" => Some(BiomeDecl {
            extends: Some("hall.misty".into()),
            ..Default::default()
        }),
        "civic.timber" => Some(BiomeDecl {
            extends: Some("room.timber".into()),
            ..Default::default()
        }),
        "civic.cellar" => Some(BiomeDecl {
            extends: Some("civic.timber".into()),
            finish: Some("finish.damp".into()),
            tone: Some("ochre".into()),
            sound: Some("ambient.drip.occasional".into()),
            scent: Some("scent.earth".into()),
            air: Some("close".into()),
            decorations: vec![
                decoration("cellar_beams", "relief.beams", Lateral, Moderate, None),
                decoration(
                    "cellar_stains",
                    "mark.stain",
                    Lateral,
                    Sparse,
                    Some("ochre"),
                ),
            ],
            ..Default::default()
        }),
        "civic.sewer" => Some(BiomeDecl {
            extends: Some("civic.stone".into()),
            form: Some("shell.coursed".into()),
            surface: Some("stone.sewer_brick".into()),
            finish: Some("finish.damp".into()),
            tone: Some("green".into()),
            sound: Some("ambient.water".into()),
            scent: Some("scent.stale".into()),
            air: Some("close".into()),
            exposure: Some("exposure.enclosed".into()),
            decorations: vec![
                decoration("sewer_grates", "relief.grate", Support, Sparse, None),
                decoration(
                    "algae_stains",
                    "mark.stain",
                    Lateral,
                    Moderate,
                    Some("green"),
                ),
                decoration(
                    "sewer_moss",
                    "cover.growth",
                    Lateral,
                    Moderate,
                    Some("green"),
                ),
            ],
            ..Default::default()
        }),

        // Family 3: `workings.*` — Industrial & excavated subterranean infrastructure
        "workings.mine" => Some(BiomeDecl {
            extends: Some("mine.timber".into()),
            ..Default::default()
        }),
        "workings.forge" => Some(BiomeDecl {
            extends: Some("forge.ironworks".into()),
            ..Default::default()
        }),

        // Family 4: `burial.*` — Funerary architecture
        "burial.catacomb" => Some(BiomeDecl {
            extends: Some("catacomb.stone".into()),
            ..Default::default()
        }),
        "burial.crypt" => Some(BiomeDecl {
            extends: Some("crypt.granite".into()),
            ..Default::default()
        }),

        // Family 5: `ruin.*` — Cyclopean & mythic deep ruins
        "ruin.ancient" => Some(BiomeDecl {
            extends: Some("dungeon.ancient_blocks".into()),
            ..Default::default()
        }),
        "ruin.megalith" => Some(BiomeDecl {
            form: Some("shell.coursed".into()),
            surface: Some("stone.megalith".into()),
            finish: Some("finish.worn".into()),
            tone: Some("grey".into()),
            sound: Some("ambient.echo".into()),
            air: Some("cool".into()),
            exposure: Some("exposure.enclosed".into()),
            decorations: vec![
                decoration("lichen", "cover.growth", Lateral, Sparse, Some("moss")),
                decoration("socket_cuts", "relief.incised", Support, Sparse, None),
            ],
            ..Default::default()
        }),
        "ruin.sunken_vault" => Some(BiomeDecl {
            extends: Some("ruin.ancient".into()),
            finish: Some("finish.damp".into()),
            tone: Some("slate".into()),
            sound: Some("ambient.water".into()),
            scent: Some("scent.stale".into()),
            air: Some("cool".into()),
            effect: Some("effect.haze".into()),
            decorations: vec![
                decoration("tide_stains", "mark.band", Lateral, Moderate, Some("green")),
                decoration(
                    "sunken_moss",
                    "cover.growth",
                    Support,
                    Sparse,
                    Some("green"),
                ),
            ],
            ..Default::default()
        }),
        "ruin.obsidian_sanctum" => Some(BiomeDecl {
            extends: Some("ruin.ancient".into()),
            form: Some("shell.cut".into()),
            surface: Some("stone.obsidian".into()),
            finish: Some("finish.worn".into()),
            tone: Some("charcoal".into()),
            sound: Some("ambient.echo".into()),
            scent: Some("scent.stale".into()),
            air: Some("cool".into()),
            decorations: vec![
                decoration("obsidian_panels", "relief.panel", Lateral, Moderate, None),
                decoration("sanctum_incised", "relief.incised", Support, Sparse, None),
            ],
            ..Default::default()
        }),
        "ruin.threshold" => Some(BiomeDecl {
            extends: Some("dungeon.threshold_ruin".into()),
            ..Default::default()
        }),
        _ => None,
    }
}

/// Look up an authored biome first, falling back to the built-in catalog,
/// recursively resolving any `extends` inheritance chain.
pub fn lookup_biome(authored: &BTreeMap<String, BiomeDecl>, name: &str) -> Option<BiomeDecl> {
    resolve_biome_decl(authored, name).ok().flatten()
}

/// Resolve a biome by name, expanding any `extends` inheritance chain with
/// cycle detection and decoration merging.
pub fn resolve_biome_decl(
    authored: &BTreeMap<String, BiomeDecl>,
    name: &str,
) -> Result<Option<BiomeDecl>, String> {
    let mut visited = BTreeSet::new();
    resolve_biome_recursive(authored, name, &mut visited, 0)
}

fn resolve_biome_recursive(
    authored: &BTreeMap<String, BiomeDecl>,
    name: &str,
    visited: &mut BTreeSet<String>,
    depth: usize,
) -> Result<Option<BiomeDecl>, String> {
    if depth > MAX_BIOME_EXTENDS_DEPTH {
        return Err(format!(
            "biome '{name}' exceeds maximum extends depth of {MAX_BIOME_EXTENDS_DEPTH}"
        ));
    }
    if !visited.insert(name.to_owned()) {
        return Err(format!("cyclic biome extends involving '{name}'"));
    }
    let Some(decl) = authored.get(name).cloned().or_else(|| builtin_biome(name)) else {
        visited.remove(name);
        return Ok(None);
    };
    let resolved = if let Some(parent_name) = &decl.extends {
        let mut base = resolve_biome_recursive(authored, parent_name, visited, depth + 1)?
            .ok_or_else(|| format!("biome '{name}' extends unknown biome '{parent_name}'"))?;
        if decl.form.is_some() {
            base.form = decl.form;
        }
        if decl.surface.is_some() {
            base.surface = decl.surface;
        }
        if decl.finish.is_some() {
            base.finish = decl.finish;
        }
        if decl.tone.is_some() {
            base.tone = decl.tone;
        }
        if decl.sound.is_some() {
            base.sound = decl.sound;
        }
        if decl.scent.is_some() {
            base.scent = decl.scent;
        }
        if decl.air.is_some() {
            base.air = decl.air;
        }
        if decl.exposure.is_some() {
            base.exposure = decl.exposure;
        }
        if decl.effect.is_some() {
            base.effect = decl.effect;
        }
        for rm in &decl.remove_decorations {
            let Some(pos) = base.decorations.iter().position(|r| r.id == *rm) else {
                visited.remove(name);
                return Err(format!(
                    "biome '{name}' remove_decorations references unknown rule id '{rm}'"
                ));
            };
            base.decorations.remove(pos);
        }
        for rule in decl.decorations {
            if let Some(existing) = base.decorations.iter_mut().find(|r| r.id == rule.id) {
                *existing = rule;
            } else {
                base.decorations.push(rule);
            }
        }
        if base.decorations.len() > MAX_ATMOSPHERE_DECORATIONS {
            visited.remove(name);
            return Err(format!(
                "biome '{name}' exceeds maximum of {MAX_ATMOSPHERE_DECORATIONS} decoration rules after extends"
            ));
        }
        base.extends = None;
        base.remove_decorations.clear();
        base
    } else {
        decl
    };
    visited.remove(name);
    Ok(Some(resolved))
}

pub fn validate_axis_token(
    field_name: &str,
    value: Option<&str>,
    axis: VocabularyAxis,
) -> Result<(), String> {
    let Some(v) = value else {
        return Ok(());
    };
    if !valid_dotted_token(v) {
        return Err(format!("invalid {field_name} token '{v}'"));
    }
    match axis.classify(v) {
        TokenMatch::Exact | TokenMatch::ChildOf(_) => Ok(()),
        TokenMatch::Unknown => Err(format!(
            "unknown {field_name} token '{v}': expected a canonical token or dotted child"
        )),
    }
}

pub fn validate_biome_decl(name: &str, decl: &BiomeDecl) -> Result<(), String> {
    if !valid_dotted_token(name) {
        return Err(format!("invalid biome name '{name}'"));
    }
    if let Some(parent) = &decl.extends {
        if !valid_dotted_token(parent) {
            return Err(format!(
                "biome '{name}' has invalid extends name '{parent}'"
            ));
        }
    }
    validate_axis_token("form", decl.form.as_deref(), VocabularyAxis::Form)?;
    validate_axis_token("surface", decl.surface.as_deref(), VocabularyAxis::Surface)?;
    validate_axis_token("finish", decl.finish.as_deref(), VocabularyAxis::Finish)?;
    validate_axis_token("tone", decl.tone.as_deref(), VocabularyAxis::Tone)?;
    validate_axis_token("sound", decl.sound.as_deref(), VocabularyAxis::Sound)?;
    validate_axis_token("scent", decl.scent.as_deref(), VocabularyAxis::Scent)?;
    validate_axis_token("air", decl.air.as_deref(), VocabularyAxis::Air)?;
    validate_axis_token(
        "exposure",
        decl.exposure.as_deref(),
        VocabularyAxis::Exposure,
    )?;
    validate_axis_token("effect", decl.effect.as_deref(), VocabularyAxis::Effect)?;
    if decl.decorations.len() > MAX_ATMOSPHERE_DECORATIONS {
        return Err(format!(
            "biome '{name}' exceeds maximum of {MAX_ATMOSPHERE_DECORATIONS} decoration rules"
        ));
    }
    let mut seen_ids = BTreeSet::new();
    for rule in &decl.decorations {
        if !valid_token(&rule.id) {
            return Err(format!(
                "biome '{name}' has invalid decoration rule id '{}'",
                rule.id
            ));
        }
        if !seen_ids.insert(rule.id.as_str()) {
            return Err(format!(
                "biome '{name}' has duplicate decoration rule id '{}'",
                rule.id
            ));
        }
        validate_axis_token("pattern", Some(&rule.pattern), VocabularyAxis::Pattern)?;
        validate_axis_token("tone", rule.tone.as_deref(), VocabularyAxis::Tone)?;
    }
    for rm in &decl.remove_decorations {
        if !valid_token(rm) {
            return Err(format!(
                "biome '{name}' has invalid remove_decorations id '{rm}'"
            ));
        }
    }
    Ok(())
}

pub fn validate_biome_mix_decl(scope: &str, mix: &BiomeMixDecl) -> Result<(), String> {
    if !(1..=99).contains(&mix.weight) {
        return Err(format!(
            "{scope}.mix.weight must be between 1 and 99 (got {})",
            mix.weight
        ));
    }
    if mix.biome.is_none() && mix.surface.is_none() {
        return Err(format!(
            "{scope}.mix must specify either 'biome' or 'surface'"
        ));
    }
    if let Some(biome) = &mix.biome {
        if !valid_dotted_token(biome) {
            return Err(format!("{scope}.mix has invalid biome name '{biome}'"));
        }
    }
    validate_axis_token(
        &format!("{scope}.mix.surface"),
        mix.surface.as_deref(),
        VocabularyAxis::Surface,
    )?;
    validate_axis_token(
        &format!("{scope}.mix.form"),
        mix.form.as_deref(),
        VocabularyAxis::Form,
    )?;
    if let Some(style) = &mix.style {
        if !ATMOSPHERE_MIX_STYLES.contains(&style.as_str()) {
            return Err(format!("{scope}.mix has unknown style '{style}'"));
        }
    }
    Ok(())
}

fn resolve_mix_decl(
    biomes: &BTreeMap<String, BiomeDecl>,
    mix: &BiomeMixDecl,
) -> Result<AtmosphereMixView, String> {
    validate_biome_mix_decl("atmosphere", mix)?;
    let (mut surface, mut form) = if let Some(name) = &mix.biome {
        let decl = resolve_biome_decl(biomes, name)?
            .ok_or_else(|| format!("unknown mix biome '{name}'"))?;
        (decl.surface, decl.form)
    } else {
        (None, None)
    };
    if let Some(s) = &mix.surface {
        surface = Some(s.clone());
    }
    if let Some(f) = &mix.form {
        form = Some(f.clone());
    }
    let secondary_surface =
        surface.ok_or_else(|| "mix biome does not declare a surface".to_string())?;
    Ok(AtmosphereMixView {
        secondary_surface,
        secondary_form: form,
        weight: mix.weight,
        style: mix.style.clone(),
    })
}

pub fn validate_atmosphere_override(scope: &str, ov: &AtmosphereOverride) -> Result<(), String> {
    let prefix = |field: &str| format!("{scope}.atmosphere.{field}");
    validate_axis_token(&prefix("form"), ov.form.as_deref(), VocabularyAxis::Form)?;
    validate_axis_token(
        &prefix("surface"),
        ov.surface.as_deref(),
        VocabularyAxis::Surface,
    )?;
    validate_axis_token(
        &prefix("finish"),
        ov.finish.as_deref(),
        VocabularyAxis::Finish,
    )?;
    validate_axis_token(&prefix("tone"), ov.tone.as_deref(), VocabularyAxis::Tone)?;
    validate_axis_token(&prefix("sound"), ov.sound.as_deref(), VocabularyAxis::Sound)?;
    validate_axis_token(&prefix("scent"), ov.scent.as_deref(), VocabularyAxis::Scent)?;
    validate_axis_token(&prefix("air"), ov.air.as_deref(), VocabularyAxis::Air)?;
    validate_axis_token(
        &prefix("exposure"),
        ov.exposure.as_deref(),
        VocabularyAxis::Exposure,
    )?;
    validate_axis_token(
        &prefix("effect"),
        ov.effect.as_deref(),
        VocabularyAxis::Effect,
    )?;
    if let Some(mix) = &ov.mix {
        validate_biome_mix_decl(&format!("{scope}.atmosphere"), mix)?;
    }
    Ok(())
}

fn apply_override(
    biomes: &BTreeMap<String, BiomeDecl>,
    view: &mut AtmosphereView,
    ov: &AtmosphereOverride,
) -> Result<(), String> {
    if let Some(v) = &ov.form {
        view.form = Some(v.clone());
    }
    if let Some(v) = &ov.surface {
        view.surface = Some(v.clone());
    }
    if let Some(v) = &ov.finish {
        view.finish = Some(v.clone());
    }
    if let Some(v) = &ov.tone {
        view.tone = Some(v.clone());
    }
    if let Some(v) = &ov.sound {
        view.sound = Some(v.clone());
    }
    if let Some(v) = &ov.scent {
        view.scent = Some(v.clone());
    }
    if let Some(v) = &ov.air {
        view.air = Some(v.clone());
    }
    if let Some(v) = &ov.exposure {
        view.exposure = Some(v.clone());
    }
    if let Some(v) = &ov.effect {
        view.effect = Some(v.clone());
    }
    if let Some(mix) = &ov.mix {
        view.mix = Some(resolve_mix_decl(biomes, mix)?);
    }
    Ok(())
}

/// Resolve the effective [`AtmosphereView`] for a zone (or world default) using
/// single precedence: most local biome selection wins, then field overrides
/// apply world -> zone, then `decoration_overrides` adjust named rules.
pub fn resolve_atmosphere(
    biomes: &BTreeMap<String, BiomeDecl>,
    world_biome: Option<&str>,
    world_override: Option<&AtmosphereOverride>,
    zone_biome: Option<&str>,
    zone_override: Option<&AtmosphereOverride>,
    decoration_overrides: &BTreeMap<String, DecorationRuleOverride>,
    observer_gravity: Option<[i8; 3]>,
) -> Result<Option<AtmosphereView>, String> {
    resolve_atmosphere_with_area(
        biomes,
        world_biome,
        world_override,
        zone_biome,
        zone_override,
        decoration_overrides,
        None,
        None,
        None,
        observer_gravity,
    )
}

/// One ordered sub-region area layer applied on top of `world -> zone`.
#[derive(Clone, Copy, Debug)]
pub struct AreaLayer<'a> {
    pub biome: Option<&'a str>,
    pub atmosphere: Option<&'a AtmosphereOverride>,
    pub decoration_overrides: &'a BTreeMap<String, DecorationRuleOverride>,
}

fn apply_biome_decl(view: &mut AtmosphereView, decl: BiomeDecl) {
    view.form = decl.form;
    view.surface = decl.surface;
    view.finish = decl.finish;
    view.tone = decl.tone;
    view.sound = decl.sound;
    view.scent = decl.scent;
    view.air = decl.air;
    view.exposure = decl.exposure;
    view.effect = decl.effect;
    view.decorations = decl
        .decorations
        .into_iter()
        .map(|r| DecorationRuleView {
            id: r.id,
            pattern: r.pattern,
            on: r.on,
            coverage: r.coverage,
            tone: r.tone,
        })
        .collect();
}

fn apply_decoration_overrides(
    view: &mut AtmosphereView,
    overrides: &BTreeMap<String, DecorationRuleOverride>,
) -> Result<(), String> {
    for (rule_id, ov) in overrides {
        let Some(pos) = view.decorations.iter().position(|r| r.id == *rule_id) else {
            return Err(format!(
                "decoration_override references unknown rule id '{rule_id}'"
            ));
        };
        if ov.enabled == Some(false) {
            view.decorations.remove(pos);
            continue;
        }
        let rule = &mut view.decorations[pos];
        if let Some(p) = &ov.pattern {
            validate_axis_token("pattern", Some(p), VocabularyAxis::Pattern)?;
            rule.pattern = p.clone();
        }
        if let Some(on) = ov.on {
            rule.on = on;
        }
        if let Some(cov) = ov.coverage {
            rule.coverage = cov;
        }
        if let Some(tone) = &ov.tone {
            validate_axis_token("tone", Some(tone), VocabularyAxis::Tone)?;
            rule.tone = Some(tone.clone());
        }
    }
    Ok(())
}

/// Resolve the effective [`AtmosphereView`] with ordered sub-region area
/// layers using `world -> zone -> area[0] -> area[1] -> ...` precedence.
#[allow(clippy::too_many_arguments)]
pub fn resolve_atmosphere_layers(
    biomes: &BTreeMap<String, BiomeDecl>,
    world_biome: Option<&str>,
    world_override: Option<&AtmosphereOverride>,
    zone_biome: Option<&str>,
    zone_override: Option<&AtmosphereOverride>,
    zone_decoration_overrides: &BTreeMap<String, DecorationRuleOverride>,
    areas: &[AreaLayer<'_>],
    observer_gravity: Option<[i8; 3]>,
) -> Result<Option<AtmosphereView>, String> {
    let any_area = areas
        .iter()
        .any(|a| a.biome.is_some() || a.atmosphere.is_some() || !a.decoration_overrides.is_empty());
    if world_biome.is_none()
        && zone_biome.is_none()
        && world_override.is_none()
        && zone_override.is_none()
        && zone_decoration_overrides.is_empty()
        && !any_area
    {
        return Ok(None);
    }

    let mut view = AtmosphereView::default();
    if let Some(name) = zone_biome.or(world_biome) {
        let decl =
            resolve_biome_decl(biomes, name)?.ok_or_else(|| format!("unknown biome '{name}'"))?;
        let decl_mix = decl.mix.clone();
        apply_biome_decl(&mut view, decl);
        if let Some(mix) = &decl_mix {
            view.mix = Some(resolve_mix_decl(biomes, mix)?);
        }
    }
    if let Some(ov) = world_override {
        apply_override(biomes, &mut view, ov)?;
    }
    if let Some(ov) = zone_override {
        apply_override(biomes, &mut view, ov)?;
    }
    let area_replaces_biome = areas.iter().any(|a| a.biome.is_some());
    if !area_replaces_biome {
        apply_decoration_overrides(&mut view, zone_decoration_overrides)?;
    }

    for area in areas {
        if let Some(name) = area.biome {
            let decl = resolve_biome_decl(biomes, name)?
                .ok_or_else(|| format!("unknown biome '{name}'"))?;
            let decl_mix = decl.mix.clone();
            apply_biome_decl(&mut view, decl);
            view.mix = match &decl_mix {
                Some(mix) => Some(resolve_mix_decl(biomes, mix)?),
                None => None,
            };
        }
        if let Some(ov) = area.atmosphere {
            apply_override(biomes, &mut view, ov)?;
        }
        if !area.decoration_overrides.is_empty() {
            apply_decoration_overrides(&mut view, area.decoration_overrides)?;
        }
    }

    view.gravity = observer_gravity;
    if view.is_empty() {
        return Ok(None);
    }
    view.validate().map_err(str::to_owned)?;
    Ok(Some(view))
}

/// Resolve the effective [`AtmosphereView`] with optional sub-region area
/// overrides using single precedence: `world -> zone -> area`.
#[allow(clippy::too_many_arguments)]
pub fn resolve_atmosphere_with_area(
    biomes: &BTreeMap<String, BiomeDecl>,
    world_biome: Option<&str>,
    world_override: Option<&AtmosphereOverride>,
    zone_biome: Option<&str>,
    zone_override: Option<&AtmosphereOverride>,
    zone_decoration_overrides: &BTreeMap<String, DecorationRuleOverride>,
    area_biome: Option<&str>,
    area_override: Option<&AtmosphereOverride>,
    area_decoration_overrides: Option<&BTreeMap<String, DecorationRuleOverride>>,
    observer_gravity: Option<[i8; 3]>,
) -> Result<Option<AtmosphereView>, String> {
    let empty = BTreeMap::new();
    let layer = [AreaLayer {
        biome: area_biome,
        atmosphere: area_override,
        decoration_overrides: area_decoration_overrides.unwrap_or(&empty),
    }];
    let areas = if area_biome.is_some()
        || area_override.is_some()
        || area_decoration_overrides.is_some_and(|m| !m.is_empty())
    {
        &layer[..]
    } else {
        &[]
    };
    resolve_atmosphere_layers(
        biomes,
        world_biome,
        world_override,
        zone_biome,
        zone_override,
        zone_decoration_overrides,
        areas,
        observer_gravity,
    )
}

pub use tor_world::observer_unit_gravity;

/// Convert a resolved [`AtmosphereView`] (ignoring gravity) into an authoritative
/// [`tor_world::RegionStyle`] for storage in `World`.
pub fn atmosphere_to_world_style(view: &AtmosphereView) -> tor_world::RegionStyle {
    let on_str = |sel: FaceSelector| -> &'static str {
        match sel {
            FaceSelector::Support => "support",
            FaceSelector::Overhead => "overhead",
            FaceSelector::Lateral => "lateral",
            FaceSelector::Any => "any",
            FaceSelector::PosX => "+x",
            FaceSelector::NegX => "-x",
            FaceSelector::PosY => "+y",
            FaceSelector::NegY => "-y",
            FaceSelector::PosZ => "+z",
            FaceSelector::NegZ => "-z",
        }
    };
    let cov_str = |cov: DecorationCoverage| -> &'static str {
        match cov {
            DecorationCoverage::Sparse => "sparse",
            DecorationCoverage::Moderate => "moderate",
            DecorationCoverage::Dense => "dense",
        }
    };
    tor_world::RegionStyle {
        form: view.form.clone(),
        surface: view.surface.clone(),
        finish: view.finish.clone(),
        tone: view.tone.clone(),
        sound: view.sound.clone(),
        scent: view.scent.clone(),
        air: view.air.clone(),
        exposure: view.exposure.clone(),
        effect: view.effect.clone(),
        decorations: view
            .decorations
            .iter()
            .map(|r| tor_world::StyleDecoration {
                id: r.id.clone(),
                pattern: r.pattern.clone(),
                on: on_str(r.on).into(),
                coverage: cov_str(r.coverage).into(),
                tone: r.tone.clone(),
            })
            .collect(),
        mix: view.mix.as_ref().map(|m| tor_world::StyleMix {
            secondary_surface: m.secondary_surface.clone(),
            secondary_form: m.secondary_form.clone(),
            weight: m.weight,
            style: m.style.clone(),
        }),
    }
}

/// Project an authoritative [`tor_world::RegionStyle`] with `observer_gravity`
/// into a wire [`AtmosphereView`].
pub fn world_style_to_atmosphere(
    style: &tor_world::RegionStyle,
    observer_gravity: Option<[i8; 3]>,
) -> AtmosphereView {
    let parse_on = |s: &str| -> FaceSelector {
        match s {
            "support" => FaceSelector::Support,
            "overhead" => FaceSelector::Overhead,
            "lateral" => FaceSelector::Lateral,
            "any" => FaceSelector::Any,
            "+x" => FaceSelector::PosX,
            "-x" => FaceSelector::NegX,
            "+y" => FaceSelector::PosY,
            "-y" => FaceSelector::NegY,
            "+z" => FaceSelector::PosZ,
            "-z" => FaceSelector::NegZ,
            _ => FaceSelector::Any,
        }
    };
    let parse_cov = |s: &str| -> DecorationCoverage {
        match s {
            "sparse" => DecorationCoverage::Sparse,
            "dense" => DecorationCoverage::Dense,
            _ => DecorationCoverage::Moderate,
        }
    };
    AtmosphereView {
        form: style.form.clone(),
        surface: style.surface.clone(),
        finish: style.finish.clone(),
        tone: style.tone.clone(),
        sound: style.sound.clone(),
        scent: style.scent.clone(),
        air: style.air.clone(),
        exposure: style.exposure.clone(),
        effect: style.effect.clone(),
        gravity: observer_gravity,
        decorations: style
            .decorations
            .iter()
            .map(|r| DecorationRuleView {
                id: r.id.clone(),
                pattern: r.pattern.clone(),
                on: parse_on(&r.on),
                coverage: parse_cov(&r.coverage),
                tone: r.tone.clone(),
            })
            .collect(),
        mix: style.mix.as_ref().map(|m| AtmosphereMixView {
            secondary_surface: m.secondary_surface.clone(),
            secondary_form: m.secondary_form.clone(),
            weight: m.weight,
            style: m.style.clone(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn illustrated_biomes_attach_their_details_to_the_disclosed_faces() {
        use FaceSelector::{Lateral, Overhead, Support};

        let cases: &[(&str, &[(&str, FaceSelector)])] = &[
            (
                "cave.limestone",
                &[
                    ("relief.flowstone", Lateral),
                    ("mark.band", Lateral),
                    ("formation.stalagmite", Support),
                    ("formation.stalactite", Overhead),
                ],
            ),
            (
                "tube.volcanic",
                &[
                    ("relief.columns", Lateral),
                    ("formation.lava_drip", Overhead),
                    ("relief.ropy", Support),
                    ("mark.stain", Lateral),
                    ("cover.ash", Support),
                ],
            ),
            (
                "dungeon.ancient_blocks",
                &[
                    ("relief.spiral", Lateral),
                    ("relief.panel", Lateral),
                    ("relief.incised", Support),
                    ("relief.coffer", Overhead),
                ],
            ),
            (
                "dungeon.threshold_ruin",
                &[
                    ("relief.star_lozenge", Lateral),
                    ("relief.niche", Lateral),
                    ("relief.incised", Support),
                    ("relief.coffer", Overhead),
                    ("formation.amethyst", Support),
                ],
            ),
            (
                "cave.glacier",
                &[
                    ("relief.flowstone", Lateral),
                    ("cover.frost", Support),
                    ("formation.icicle", Overhead),
                    ("formation.ice_spire", Support),
                ],
            ),
            (
                "cave.sandstone",
                &[
                    ("relief.strata_ledge", Lateral),
                    ("mark.band", Lateral),
                    ("cover.sand_drift", Support),
                    ("relief.ribs", Lateral),
                ],
            ),
            (
                "crypt.granite",
                &[
                    ("relief.roots", Lateral),
                    ("cover.growth", Support),
                    ("cover.growth", Lateral),
                    ("relief.panel", Lateral),
                    ("relief.coffer", Overhead),
                ],
            ),
            (
                "forge.ironworks",
                &[
                    ("relief.rivets", Lateral),
                    ("mark.stain", Lateral),
                    ("relief.grate", Support),
                    ("relief.coffer", Overhead),
                ],
            ),
        ];
        for &(name, expected) in cases {
            let biome = builtin_biome(name).expect("built-in biome");
            validate_biome_decl(name, &biome).unwrap();
            let patterns: BTreeSet<_> = biome
                .decorations
                .iter()
                .map(|rule| (rule.pattern.as_str(), rule.on))
                .collect();
            assert_eq!(patterns, expected.iter().copied().collect(), "{name}");
        }
    }

    #[test]
    fn understone_passage_assigns_the_three_styles_to_their_rooms() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/understone-passage");
        let scenario = crate::scenario_package::load(&root, 42, None, false).unwrap();
        let package = scenario.package.as_deref().unwrap();
        for (region, form, surface) in [
            (1, "shell.sculpted", "stone.limestone"),
            (2, "shell.sculpted", "stone.basalt"),
            (3, "shell.coursed", "stone.ashlar"),
        ] {
            let style = package.region_atmosphere(region, Some([0, 0, -1])).unwrap();
            assert_eq!(style.form.as_deref(), Some(form));
            assert_eq!(style.surface.as_deref(), Some(surface));
        }
    }

    #[test]
    fn builtin_three_rock_presets_are_valid_and_distinct() {
        let empty = BTreeMap::new();
        let sculpted = resolve_atmosphere(
            &empty,
            None,
            None,
            Some("cave.sculpted"),
            None,
            &BTreeMap::new(),
            Some([0, 0, -1]),
        )
        .unwrap()
        .unwrap();
        let limestone = resolve_atmosphere(
            &empty,
            None,
            None,
            Some("cave.limestone"),
            None,
            &BTreeMap::new(),
            Some([0, 0, -1]),
        )
        .unwrap()
        .unwrap();
        let volcanic = resolve_atmosphere(
            &empty,
            None,
            None,
            Some("tube.volcanic"),
            None,
            &BTreeMap::new(),
            Some([0, 0, -1]),
        )
        .unwrap()
        .unwrap();

        assert_eq!(sculpted.form.as_deref(), Some("shell.sculpted"));
        assert_eq!(limestone.surface.as_deref(), Some("stone.limestone"));
        assert_eq!(limestone.finish.as_deref(), Some("finish.damp"));
        assert_eq!(volcanic.surface.as_deref(), Some("stone.basalt"));
        assert_eq!(volcanic.finish.as_deref(), Some("finish.matte"));
        assert_ne!(sculpted, limestone);
        assert_ne!(limestone, volcanic);
    }

    #[test]
    fn zone_overrides_and_rule_disabling_follow_precedence() {
        let empty = BTreeMap::new();
        let mut dec_overrides = BTreeMap::new();
        dec_overrides.insert(
            "wall_folds".into(),
            DecorationRuleOverride {
                enabled: Some(false),
                ..Default::default()
            },
        );
        let zone_ov = AtmosphereOverride {
            sound: Some("ambient.quiet".into()),
            ..Default::default()
        };
        let resolved = resolve_atmosphere(
            &empty,
            Some("tube.volcanic"),
            None,
            Some("cave.limestone"),
            Some(&zone_ov),
            &dec_overrides,
            Some([0, 0, -1]),
        )
        .unwrap()
        .unwrap();

        assert_eq!(resolved.surface.as_deref(), Some("stone.limestone"));
        assert_eq!(resolved.sound.as_deref(), Some("ambient.quiet"));
        assert!(resolved.decorations.iter().all(|r| r.id != "wall_folds"));
        assert!(resolved.decorations.iter().any(|r| r.id == "mineral_bands"));
    }

    #[test]
    fn sub_region_area_overrides_zone_biome_and_fields_in_single_precedence() {
        let empty = BTreeMap::new();
        let zone_ov = AtmosphereOverride {
            air: Some("cool".into()),
            ..Default::default()
        };
        let area_ov = AtmosphereOverride {
            tone: Some("frost".into()),
            ..Default::default()
        };
        let resolved = resolve_atmosphere_with_area(
            &empty,
            Some("cave.limestone"),
            None,
            Some("tube.volcanic"),
            Some(&zone_ov),
            &BTreeMap::new(),
            Some("dungeon.threshold_ruin"),
            Some(&area_ov),
            None,
            Some([0, 0, -1]),
        )
        .unwrap()
        .unwrap();

        assert_eq!(resolved.surface.as_deref(), Some("stone.ruin_slate"));
        assert_eq!(resolved.air.as_deref(), Some("cool"));
        assert_eq!(resolved.tone.as_deref(), Some("frost"));
    }

    #[test]
    fn biome_extends_merges_fields_and_decorations_and_rejects_cycles() {
        let mut authored = BTreeMap::new();
        authored.insert(
            "custom.flooded_catacomb".into(),
            BiomeDecl {
                extends: Some("catacomb.stone".into()),
                finish: Some("finish.damp".into()),
                effect: Some("effect.haze".into()),
                remove_decorations: vec!["age_stains".into()],
                decorations: vec![decoration(
                    "wall_moss",
                    "cover.growth",
                    FaceSelector::Lateral,
                    DecorationCoverage::Moderate,
                    Some("moss"),
                )],
                ..Default::default()
            },
        );
        let resolved = resolve_biome_decl(&authored, "custom.flooded_catacomb")
            .unwrap()
            .unwrap();
        assert_eq!(resolved.surface.as_deref(), Some("stone.limestone"));
        assert_eq!(resolved.finish.as_deref(), Some("finish.damp"));
        assert_eq!(resolved.effect.as_deref(), Some("effect.haze"));
        assert!(resolved.decorations.iter().all(|r| r.id != "age_stains"));
        assert!(resolved
            .decorations
            .iter()
            .any(|r| r.id == "ossuary_niches"));
        assert!(resolved.decorations.iter().any(|r| r.id == "wall_moss"));

        // Cyclic extends must fail.
        let mut cyclic = BTreeMap::new();
        cyclic.insert(
            "a.one".into(),
            BiomeDecl {
                extends: Some("a.two".into()),
                ..Default::default()
            },
        );
        cyclic.insert(
            "a.two".into(),
            BiomeDecl {
                extends: Some("a.one".into()),
                ..Default::default()
            },
        );
        assert!(resolve_biome_decl(&cyclic, "a.one").is_err());
    }

    #[test]
    fn new_and_generalized_builtin_biomes_validate_and_reject_unknown_tones() {
        for name in [
            "hall.archway",
            "hall.stone",
            "room.timber",
            "hall.misty",
            "mine.timber",
            "catacomb.stone",
            "warren.rough",
        ] {
            let decl = builtin_biome(name).unwrap_or_else(|| panic!("missing builtin {name}"));
            validate_biome_decl(name, &decl).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        let bad_tone = BiomeDecl {
            surface: Some("stone".into()),
            tone: Some("purpl".into()),
            ..Default::default()
        };
        assert!(validate_biome_decl("custom.typo", &bad_tone).is_err());
    }

    #[test]
    fn overlapping_ordered_area_layers_compose_in_declaration_order() {
        let empty_biomes = BTreeMap::new();
        let empty = BTreeMap::new();
        let outer_ov = AtmosphereOverride {
            finish: Some("finish.damp".into()),
            ..Default::default()
        };
        let inner_ov = AtmosphereOverride {
            effect: Some("effect.haze".into()),
            ..Default::default()
        };
        let layers = [
            AreaLayer {
                biome: Some("cave.limestone"),
                atmosphere: Some(&outer_ov),
                decoration_overrides: &empty,
            },
            AreaLayer {
                biome: None,
                atmosphere: Some(&inner_ov),
                decoration_overrides: &empty,
            },
        ];
        let resolved = resolve_atmosphere_layers(
            &empty_biomes,
            None,
            None,
            Some("dungeon.stone"),
            None,
            &empty,
            &layers,
            Some([0, 0, -1]),
        )
        .unwrap()
        .unwrap();
        assert_eq!(resolved.surface.as_deref(), Some("stone.limestone"));
        assert_eq!(resolved.finish.as_deref(), Some("finish.damp"));
        assert_eq!(resolved.effect.as_deref(), Some("effect.haze"));
    }

    #[test]
    fn rogue_scenario_dresses_depth_one_and_streamed_group_regions() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/rogue");
        let scenario = crate::scenario_package::load(&root, 42, None, true).unwrap();
        let engine = crate::engine::Engine::memory(scenario).unwrap();
        let obs = engine
            .observation(tor_protocol::ActorId(1))
            .expect("protagonist observation");
        assert!(
            obs.atmosphere
                .as_ref()
                .and_then(|a| a.surface.as_deref())
                .is_some(),
            "expected rogue depth 1 observation.atmosphere to be dressed by biomes.luau: {:?}",
            obs.atmosphere
        );
        assert!(
            !obs.cell_styles.is_empty(),
            "expected rogue depth 1 observation.cell_styles to be non-empty"
        );
    }

    #[test]
    fn rejects_unknown_biome_unknown_rule_override_and_duplicate_rule_ids() {
        let empty = BTreeMap::new();
        assert!(resolve_atmosphere(
            &empty,
            None,
            None,
            Some("cave.nonexistent"),
            None,
            &BTreeMap::new(),
            None,
        )
        .is_err());

        let mut bad_override = BTreeMap::new();
        bad_override.insert(
            "no_such_rule".into(),
            DecorationRuleOverride {
                enabled: Some(false),
                ..Default::default()
            },
        );
        assert!(resolve_atmosphere(
            &empty,
            None,
            None,
            Some("cave.limestone"),
            None,
            &bad_override,
            None,
        )
        .is_err());

        let dup_biome = BiomeDecl {
            surface: Some("stone.limestone".into()),
            decorations: vec![
                DecorationRuleDecl {
                    id: "dup".into(),
                    pattern: "relief.ribs".into(),
                    on: FaceSelector::Lateral,
                    coverage: DecorationCoverage::Sparse,
                    tone: None,
                },
                DecorationRuleDecl {
                    id: "dup".into(),
                    pattern: "mark.band".into(),
                    on: FaceSelector::Lateral,
                    coverage: DecorationCoverage::Sparse,
                    tone: None,
                },
            ],
            ..Default::default()
        };
        assert!(validate_biome_decl("cave.custom", &dup_biome).is_err());

        let bad_surface = BiomeDecl {
            surface: Some("unobtainium.glow".into()),
            ..Default::default()
        };
        assert!(validate_biome_decl("cave.bad", &bad_surface).is_err());
    }

    #[test]
    fn three_cave_checkpoint_and_excavation_projection_enforce_visibility_and_parity() {
        use tor_world::{Extent, FaceOverride, Location, Position, Region, RegionId, World};

        let mut world = World::new(vec![], vec![]).unwrap();
        world
            .add_chamber(Region {
                id: RegionId(1),
                name: "passage".into(),
                bounds: Extent::new(5, 3, 2).unwrap(),
            })
            .unwrap();
        // Solid wall at x=2 backed by solid rock at x=3.
        let front = Location {
            region: RegionId(1),
            position: Position { x: 2, y: 1, z: 0 },
        };
        let back = Location {
            region: RegionId(1),
            position: Position { x: 3, y: 1, z: 0 },
        };
        world.set_wall(front, true).unwrap();
        world.set_wall(back, true).unwrap();

        let eye = Location {
            region: RegionId(1),
            position: Position { x: 0, y: 1, z: 1 },
        };
        let scene_before = world.eye_scene(eye, 0, 8);
        let empty = BTreeMap::new();
        let presets: Vec<AtmosphereView> = ["cave.sculpted", "cave.limestone", "tube.volcanic"]
            .into_iter()
            .map(|name| {
                resolve_atmosphere(
                    &empty,
                    None,
                    None,
                    Some(name),
                    None,
                    &BTreeMap::new(),
                    Some([0, 0, -1]),
                )
                .unwrap()
                .unwrap()
            })
            .collect();
        // Identical geometry across all three presets, distinct atmosphere descriptions.
        let cells: Vec<tor_protocol::CellView> = scene_before
            .iter()
            .map(|c| tor_protocol::CellView {
                object_presentation: None,
                lit: true,
                door: None,
                trap: None,
                material: "stone".into(),
                key: format!(
                    "{},{},{}",
                    c.location.position.x, c.location.position.y, c.location.position.z
                ),
                stairs_up: false,
                stairs_down: false,
                position: tor_protocol::Position {
                    x: c.offset.x,
                    y: c.offset.y,
                    z: c.offset.z,
                },
                wall: c.wall,
                place_hint: false,
                asset: None,
                visible_faces: c.visible_faces,
                face_overrides: Vec::new(),
                style: None,
            })
            .collect();
        let looks: Vec<String> = presets
            .iter()
            .map(|atmo| {
                tor_client_common::atmosphere::describe_area_look(Some(atmo), &cells, |_, _| {
                    Some(atmo)
                })
                .unwrap()
            })
            .collect();
        assert_ne!(looks[0], looks[1]);
        assert_ne!(looks[1], looks[2]);
        assert!(looks[1].contains("pale limestone"));
        assert!(looks[2].contains("charcoal basalt"));

        // Excavate `front` with worked tool marks: `back`'s newly exposed -X face (0)
        // gets `shell.cut` + `mark.tool` + `suppress_procedural`.
        let cut = FaceOverride::excavated();
        world
            .set_wall_with_exposure(front, false, Some(&cut))
            .unwrap();
        let scene_after = world.eye_scene(eye, 0, 8);
        let seen_back = scene_after.iter().find(|c| c.location == back).unwrap();
        assert_ne!(seen_back.visible_faces & (1 << 0), 0);
        assert_eq!(seen_back.visible_faces & (1 << 1), 0);
        // Checkpoint round-trip preserves sparse face overrides.
        let encoded = serde_json::to_vec(&world).unwrap();
        let restored: World = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(restored.face_override(back, 0), Some(&cut));
    }
}
