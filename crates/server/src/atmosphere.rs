//! Scenario-authored biomes, built-in atmospheric presets, validation, and
//! projection to `tor_protocol::AtmosphereView`.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tor_protocol::{
    valid_dotted_token, valid_token, AtmosphereView, DecorationCoverage, DecorationRuleView,
    FaceSelector, MAX_ATMOSPHERE_DECORATIONS,
};

/// Authored `[biomes."..."]` recipe in `scenario.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BiomeDecl {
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

/// Known root families for each typed vocabulary field.
const SURFACE_ROOTS: &[&str] = &["stone", "earth", "wood", "metal", "plaster", "ice"];
const FORM_ROOTS: &[&str] = &["shell"];
const FINISH_ROOTS: &[&str] = &["finish"];
const SOUND_ROOTS: &[&str] = &["ambient"];
const SCENT_ROOTS: &[&str] = &["scent"];
const AIR_ROOTS: &[&str] = &["cool", "still", "breezy", "close", "air"];
const EXPOSURE_ROOTS: &[&str] = &["exposure"];
const EFFECT_ROOTS: &[&str] = &["effect"];
const PATTERN_ROOTS: &[&str] = &["relief", "mark", "cover", "formation"];

fn has_valid_root(token: &str, roots: &[&str]) -> bool {
    let root = token.split('.').next().unwrap_or("");
    roots.contains(&root)
}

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
            ..Default::default()
        }),
        "chapel.lychgate" => Some(BiomeDecl {
            form: Some("shell.coursed".into()),
            surface: Some("stone".into()),
            finish: Some("finish.worn".into()),
            sound: Some("ambient.wind".into()),
            exposure: Some("exposure.sheltered".into()),
            ..Default::default()
        }),
        "chapel.nave" => Some(BiomeDecl {
            form: Some("shell.coursed".into()),
            surface: Some("stone".into()),
            finish: Some("finish.worn".into()),
            sound: Some("ambient.echo".into()),
            air: Some("cool".into()),
            exposure: Some("exposure.enclosed".into()),
            decorations: vec![DecorationRuleDecl {
                id: "floor_border".into(),
                pattern: "relief.incised".into(),
                on: FaceSelector::Support,
                coverage: DecorationCoverage::Sparse,
                tone: None,
            }],
            ..Default::default()
        }),
        "chapel.vestry" => Some(BiomeDecl {
            form: Some("shell.planked".into()),
            surface: Some("wood".into()),
            finish: Some("finish.worn".into()),
            sound: Some("ambient.quiet".into()),
            scent: Some("scent.wax".into()),
            air: Some("still".into()),
            exposure: Some("exposure.enclosed".into()),
            ..Default::default()
        }),
        "chapel.grey_nave" => Some(BiomeDecl {
            form: Some("shell.coursed".into()),
            surface: Some("stone".into()),
            finish: Some("finish.matte".into()),
            tone: Some("grey".into()),
            sound: Some("ambient.quiet".into()),
            air: Some("still".into()),
            exposure: Some("exposure.enclosed".into()),
            effect: Some("effect.haze".into()),
            ..Default::default()
        }),
        _ => None,
    }
}

/// Look up an authored biome first, falling back to the built-in catalog.
pub fn lookup_biome(authored: &BTreeMap<String, BiomeDecl>, name: &str) -> Option<BiomeDecl> {
    authored.get(name).cloned().or_else(|| builtin_biome(name))
}

fn validate_field(
    field_name: &str,
    value: Option<&str>,
    roots: Option<&[&str]>,
) -> Result<(), String> {
    let Some(v) = value else {
        return Ok(());
    };
    if !valid_dotted_token(v) {
        return Err(format!("invalid {field_name} token '{v}'"));
    }
    if let Some(allowed) = roots {
        if !has_valid_root(v, allowed) {
            return Err(format!(
                "incompatible {field_name} '{v}': expected one of {}",
                allowed.join(", ")
            ));
        }
    }
    Ok(())
}

pub fn validate_biome_decl(name: &str, decl: &BiomeDecl) -> Result<(), String> {
    if !valid_dotted_token(name) {
        return Err(format!("invalid biome name '{name}'"));
    }
    validate_field("form", decl.form.as_deref(), Some(FORM_ROOTS))?;
    validate_field("surface", decl.surface.as_deref(), Some(SURFACE_ROOTS))?;
    validate_field("finish", decl.finish.as_deref(), Some(FINISH_ROOTS))?;
    validate_field("tone", decl.tone.as_deref(), None)?;
    validate_field("sound", decl.sound.as_deref(), Some(SOUND_ROOTS))?;
    validate_field("scent", decl.scent.as_deref(), Some(SCENT_ROOTS))?;
    validate_field("air", decl.air.as_deref(), Some(AIR_ROOTS))?;
    validate_field("exposure", decl.exposure.as_deref(), Some(EXPOSURE_ROOTS))?;
    validate_field("effect", decl.effect.as_deref(), Some(EFFECT_ROOTS))?;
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
        validate_field("pattern", Some(&rule.pattern), Some(PATTERN_ROOTS))?;
        validate_field("tone", rule.tone.as_deref(), None)?;
    }
    Ok(())
}

pub fn validate_atmosphere_override(scope: &str, ov: &AtmosphereOverride) -> Result<(), String> {
    let prefix = |field: &str| format!("{scope}.atmosphere.{field}");
    validate_field(&prefix("form"), ov.form.as_deref(), Some(FORM_ROOTS))?;
    validate_field(
        &prefix("surface"),
        ov.surface.as_deref(),
        Some(SURFACE_ROOTS),
    )?;
    validate_field(&prefix("finish"), ov.finish.as_deref(), Some(FINISH_ROOTS))?;
    validate_field(&prefix("tone"), ov.tone.as_deref(), None)?;
    validate_field(&prefix("sound"), ov.sound.as_deref(), Some(SOUND_ROOTS))?;
    validate_field(&prefix("scent"), ov.scent.as_deref(), Some(SCENT_ROOTS))?;
    validate_field(&prefix("air"), ov.air.as_deref(), Some(AIR_ROOTS))?;
    validate_field(
        &prefix("exposure"),
        ov.exposure.as_deref(),
        Some(EXPOSURE_ROOTS),
    )?;
    validate_field(&prefix("effect"), ov.effect.as_deref(), Some(EFFECT_ROOTS))?;
    Ok(())
}

fn apply_override(view: &mut AtmosphereView, ov: &AtmosphereOverride) {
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
    let selected_biome = area_biome.or(zone_biome).or(world_biome);
    let area_has_dec = area_decoration_overrides.is_some_and(|m| !m.is_empty());
    if selected_biome.is_none()
        && world_override.is_none()
        && zone_override.is_none()
        && area_override.is_none()
        && zone_decoration_overrides.is_empty()
        && !area_has_dec
    {
        return Ok(None);
    }

    let mut view = AtmosphereView::default();
    if let Some(name) = selected_biome {
        let decl = lookup_biome(biomes, name).ok_or_else(|| format!("unknown biome '{name}'"))?;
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

    if let Some(ov) = world_override {
        apply_override(&mut view, ov);
    }
    if let Some(ov) = zone_override {
        apply_override(&mut view, ov);
    }
    if let Some(ov) = area_override {
        apply_override(&mut view, ov);
    }

    // Apply decoration overrides against the selected recipe's rule IDs.
    // When an area selects its own biome, only the area's decoration overrides
    // apply to that new recipe; otherwise zone overrides apply first, then area.
    let apply_dec = |view: &mut AtmosphereView,
                     overrides: &BTreeMap<String, DecorationRuleOverride>|
     -> Result<(), String> {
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
                validate_field("pattern", Some(p), Some(PATTERN_ROOTS))?;
                rule.pattern = p.clone();
            }
            if let Some(on) = ov.on {
                rule.on = on;
            }
            if let Some(cov) = ov.coverage {
                rule.coverage = cov;
            }
            if let Some(tone) = &ov.tone {
                validate_field("tone", Some(tone), None)?;
                rule.tone = Some(tone.clone());
            }
        }
        Ok(())
    };
    if area_biome.is_none() {
        apply_dec(&mut view, zone_decoration_overrides)?;
    }
    if let Some(area_dec) = area_decoration_overrides {
        apply_dec(&mut view, area_dec)?;
    }

    view.gravity = observer_gravity;
    if view.is_empty() {
        return Ok(None);
    }
    view.validate().map_err(str::to_owned)?;
    Ok(Some(view))
}

pub use tor_world::observer_unit_gravity;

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
