//! Bounded author-source composition. Modules are data, never executable imports.
use super::*;

const MAX_MODULES: usize = 64;
const MAX_SOURCE_BYTES: u64 = 32 * 1024 * 1024;

/// Resolved authoring input, with raw integrity identities separate from semantics.
#[derive(Clone, Debug, Serialize)]
pub struct ResolvedSource {
    pub manifest: Manifest,
    pub manifest_text: String,
    pub source_hashes: BTreeMap<String, String>,
    /// Qualified declaration path to the source that owns it.
    pub provenance: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogModule {
    namespace: String,
    #[serde(default)]
    creatures: crate::creature_authoring::Catalog,
    #[serde(default)]
    archetypes: BTreeMap<String, Archetype>,
    #[serde(default)]
    ai_profiles: BTreeMap<String, AiProfile>,
    #[serde(default)]
    appearance_pools: BTreeMap<String, AppearancePool>,
    #[serde(default)]
    generation_recipes: BTreeMap<String, crate::generation_recipe::Recipe>,
    #[serde(default)]
    generation_groups: BTreeMap<String, crate::generation_recipe::GenerationGroup>,
    #[serde(default)]
    stair_pairs: BTreeMap<String, StairPair>,
    #[serde(default)]
    procedural_worlds: BTreeMap<String, crate::procedural_world::WorldFamily>,
    #[serde(default)]
    biomes: BTreeMap<String, crate::atmosphere::BiomeDecl>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ActorDefinition {
    creature: Option<crate::creature_authoring::BuildSpec>,
    anatomy: Option<AnatomySpec>,
    body: Option<BodySpec>,
    turn_ticks: Option<u64>,
    asset: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemDefinition {
    name: Option<String>,
    #[serde(default)]
    class: ItemClass,
    equipment: Option<EquipmentSpec>,
    projectile: Option<ProjectileSpec>,
    equipment_generation: Option<EquipmentGeneration>,
    consumable: Option<ConsumableSpec>,
    readable: Option<ReadableSpec>,
    ground_scare: Option<tor_simulation::control_scrolls::ScareSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    drop_ward_ticks: Option<std::num::NonZeroU32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    drop_ward_bars_melee: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    suspends_baseline_hunger: bool,
    device: Option<DeviceSpec>,
    held_light: Option<HeldLightSpec>,
    edible: Option<EdibleSpec>,
    supply: Option<String>,
    #[serde(default)]
    magical: bool,
    currency: Option<CurrencyKind>,
    identity: Option<tor_simulation::ItemIdentity>,
    appearance_pool: Option<String>,
    #[serde(default)]
    forms: Vec<ItemForm>,
    #[serde(default)]
    stackable: bool,
    #[serde(default)]
    properties: BTreeMap<String, String>,
    asset: Option<String>,
}

/// Expand only direct references to definitions in this source unit. Resolve
/// against the original table so order cannot accidentally enable chaining.
fn expand_item_recipes(
    table: &mut toml::Table,
    file: &str,
    remaining: &mut u64,
) -> Result<(), Failure> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct RecipeSource {
        definition: String,
        equipment_generation: Option<EquipmentGeneration>,
        initial_charges: Option<ChargeRange>,
    }
    if let Some(items) = table.get("items").and_then(toml::Value::as_table) {
        for (key, item) in items {
            require(
                item.get("equipment_generation").is_none(),
                format!("{file}: items.{key}: move equipment_generation to item_recipes"),
            )?;
            if let Some(device) = item.get("device") {
                require(device.get("initial_charges").is_none() && device.get("capacity").is_some(),
                    format!("{file}: items.{key}.device: specify capacity and put initial_charges in item_recipes"))?;
            }
        }
    }
    let Some(raw) = table.remove("item_recipes") else {
        return Ok(());
    };
    let recipes: BTreeMap<String, RecipeSource> = raw
        .try_into()
        .map_err(|e| fail(format!("{file}: item_recipes: {e}")))?;
    let items = table
        .get_mut("items")
        .and_then(toml::Value::as_table_mut)
        .ok_or_else(|| {
            fail(format!(
                "{file}: item_recipes requires local item definitions"
            ))
        })?;
    let mut expanded = BTreeMap::new();
    let mut definition_sizes = BTreeMap::new();
    for (key, recipe) in recipes {
        let context = format!("{file}: item_recipes.{key}");
        require(
            key == recipe.definition || !items.contains_key(&key),
            format!("{context}: recipe conflicts with another definition"),
        )?;
        let source = items.get(&recipe.definition).ok_or_else(|| {
            fail(format!(
                "{context}: unknown item definition {}",
                recipe.definition
            ))
        })?;
        // Measure the unmodified local definition once. Charge every copy,
        // including aliases, before allocating its independent TOML tree.
        use std::collections::btree_map::Entry;
        let size = match definition_sizes.entry(recipe.definition) {
            Entry::Occupied(entry) => *entry.get(),
            Entry::Vacant(entry) => {
                let bytes = toml::to_string(source)
                    .map_err(|e| fail(e.to_string()))?
                    .len() as u64;
                *entry.insert(bytes)
            }
        };
        *remaining = remaining
            .checked_sub(size)
            .ok_or_else(|| fail(format!("{context}: expanded recipes too large")))?;
        let mut value = source.clone();
        let item = value
            .as_table_mut()
            .ok_or_else(|| fail(format!("{context}: expected item table")))?;
        if let Some(policy) = recipe.equipment_generation {
            item.insert(
                "equipment_generation".into(),
                toml::Value::try_from(policy).map_err(|e| fail(e.to_string()))?,
            );
        }
        match (item.get_mut("device"), recipe.initial_charges) {
            (Some(device), Some(range)) => {
                let device = device
                    .as_table_mut()
                    .ok_or_else(|| fail(format!("{context}: expected device table")))?;
                let capacity = device
                    .get("capacity")
                    .and_then(toml::Value::as_integer)
                    .ok_or_else(|| fail(format!("{context}: expected device capacity")))?;
                require(
                    range.minimum <= range.maximum && i64::from(range.maximum) <= capacity,
                    format!("{context}: invalid initial_charges for capacity {capacity}"),
                )?;
                device.insert(
                    "initial_charges".into(),
                    toml::Value::try_from(range).map_err(|e| fail(e.to_string()))?,
                );
            }
            (None, None) => {}
            _ => {
                return Err(fail(format!(
                    "{context}: initial charges required only for devices"
                )))
            }
        }
        expanded.insert(key, value);
    }
    items.extend(expanded);
    Ok(())
}

fn normalize_catalog_views(
    value: &mut toml::Value,
    file: &str,
    recipe_budget: &mut u64,
) -> Result<(bool, BTreeMap<String, &'static str>), Failure> {
    let table = value
        .as_table_mut()
        .ok_or_else(|| fail(format!("{file}: expected document table")))?;
    expand_item_recipes(table, file, recipe_budget)?;
    let mut origins = BTreeMap::new();
    let mut changed = false;
    for field in ["actors", "items"] {
        let Some(entries) = table.remove(field) else {
            continue;
        };
        changed = true;
        let entries = entries
            .as_table()
            .ok_or_else(|| fail(format!("{file}: {field}: expected catalog table")))?;
        for (id, entry) in entries {
            let archetype = if field == "actors" {
                let actor: ActorDefinition = entry
                    .clone()
                    .try_into()
                    .map_err(|e| fail(format!("{file}: actors.{id}: {e}")))?;
                Archetype {
                    creature: actor.creature,
                    anatomy: actor.anatomy,
                    body: actor.body,
                    turn_ticks: actor.turn_ticks,
                    asset: actor.asset,
                    ..Default::default()
                }
            } else {
                let item: ItemDefinition = entry
                    .clone()
                    .try_into()
                    .map_err(|e| fail(format!("{file}: items.{id}: {e}")))?;
                Archetype {
                    name: item.name,
                    class: item.class,
                    equipment: item.equipment,
                    projectile: item.projectile,
                    equipment_generation: item.equipment_generation,
                    consumable: item.consumable,
                    readable: item.readable,
                    ground_scare: item.ground_scare,
                    drop_ward_ticks: item.drop_ward_ticks,
                    drop_ward_bars_melee: item.drop_ward_bars_melee,
                    suspends_baseline_hunger: item.suspends_baseline_hunger,
                    device: item.device,
                    held_light: item.held_light,
                    edible: item.edible,
                    supply: item.supply,
                    magical: item.magical,
                    currency: item.currency,
                    identity: item.identity,
                    appearance_pool: item.appearance_pool,
                    forms: item.forms,
                    stackable: item.stackable,
                    properties: item.properties,
                    asset: item.asset,
                    ..Default::default()
                }
            };
            let catalog = table
                .entry("archetypes")
                .or_insert_with(|| toml::Value::Table(Default::default()))
                .as_table_mut()
                .ok_or_else(|| fail(format!("{file}: archetypes must be a table")))?;
            require(
                !catalog.contains_key(id),
                format!("{file}: duplicate lowered archetype ID {id}"),
            )?;
            catalog.insert(
                id.clone(),
                toml::Value::try_from(archetype).map_err(|e| fail(e.to_string()))?,
            );
            origins.insert(id.clone(), field);
        }
    }
    Ok((changed, origins))
}

fn namespace(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.split('.').all(|part| {
            !part.is_empty()
                && part.bytes().all(|b| {
                    b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-')
                })
        })
}

fn merge<T>(
    target: &mut BTreeMap<String, T>,
    values: BTreeMap<String, T>,
    field: &str,
    scope: &str,
    file: &str,
    provenance: &mut BTreeMap<String, String>,
) -> Result<(), Failure> {
    for (id, value) in values {
        require(
            namespace(&id) && id.starts_with(&format!("{scope}.")),
            format!("{file}: {field}.{id}: declaration must belong to namespace {scope}"),
        )?;
        require(
            !target.contains_key(&id),
            format!("{file}: duplicate declaration {field}.{id}"),
        )?;
        provenance.insert(format!("{field}.{id}"), file.into());
        target.insert(id, value);
    }
    Ok(())
}

fn module_path(root: &Path, file: &str) -> Result<(), Failure> {
    require(
        valid_rules_path(file)
            && file.len() <= 256
            && Path::new(file)
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/")
                == file,
        format!("{file}: module must name a package-local TOML file"),
    )?;
    let mut path = root.to_path_buf();
    for part in Path::new(file).components() {
        path.push(part);
        let metadata =
            std::fs::symlink_metadata(&path).map_err(|e| fail(format!("{file}: {e}")))?;
        require(
            !metadata.file_type().is_symlink(),
            format!("{file}: module symlinks are not allowed"),
        )?;
    }
    require(
        path.is_file(),
        format!("{file}: module must be a regular file"),
    )
}

/// Lower the honest named algorithm preset, keeping runtime recipes internal.
fn normalize_recipes(value: &mut toml::Value, file: &str) -> Result<bool, Failure> {
    let Some(recipes) = value
        .get_mut("generation_recipes")
        .and_then(toml::Value::as_table_mut)
    else {
        return Ok(false);
    };
    let mut changed = false;
    for (id, recipe) in recipes {
        let Some(kind) = recipe.get("kind") else {
            continue;
        };
        require(
            kind.as_str() == Some("grid_rooms"),
            format!("{file}: generation_recipes.{id}: unknown generator preset"),
        )?;
        let mut preset = recipe.clone();
        preset
            .as_table_mut()
            .ok_or_else(|| fail("Expected generator preset table"))?
            .remove("kind");
        let preset: crate::generation_recipe::GridRoomsPreset = preset
            .try_into()
            .map_err(|e| fail(format!("{file}: generation_recipes.{id}: {e}")))?;
        let lowered = preset
            .to_recipe()
            .map_err(|e| in_declaration(e, format!("{file}: generation_recipes.{id}")))?;
        *recipe = toml::Value::try_from(lowered).map_err(|e| fail(e.to_string()))?;
        changed = true;
    }
    Ok(changed)
}

pub(super) fn declaration_file<'a>(
    provenance: &'a BTreeMap<String, String>,
    field: &str,
    id: &str,
) -> &'a str {
    provenance
        .get(&format!("{field}.{id}"))
        .map(String::as_str)
        .unwrap_or("scenario.toml")
}

pub(super) fn archetype_origin<'a>(
    provenance: &'a BTreeMap<String, String>,
    name: &'a str,
) -> Origin<'a> {
    let catalog = if provenance.contains_key(&format!("actors.{name}")) {
        "actors"
    } else if provenance.contains_key(&format!("items.{name}")) {
        "items"
    } else {
        "archetypes"
    };
    Origin::Archetype {
        file: declaration_file(provenance, "archetypes", name),
        name,
        catalog,
    }
}

pub(super) fn catalog_context(
    provenance: &BTreeMap<String, String>,
    kind: crate::creature_authoring::CatalogKind,
    id: &str,
    failure: Failure,
) -> Failure {
    let (field, label) = match kind {
        crate::creature_authoring::CatalogKind::Species => ("creatures.species", "species"),
        crate::creature_authoring::CatalogKind::Template => ("creatures.templates", "template"),
        crate::creature_authoring::CatalogKind::BodyPackage => {
            ("creatures.body_packages", "body package")
        }
    };
    in_declaration(
        failure,
        format!(
            "{}: {label} {id:?}",
            declaration_file(provenance, field, id)
        ),
    )
}

/// Resolve only the declared source closure. No directory scans or network lookup.
pub fn resolve_source(root: &Path) -> Result<ResolvedSource, Failure> {
    let authored = read(root, "scenario.toml")?;
    let mut value: toml::Value = parse(&authored, "scenario.toml")?;
    let module_value = value
        .as_table_mut()
        .ok_or_else(|| fail("scenario.toml: expected table"))?
        .remove("modules");
    let has_modules = module_value.is_some();
    let normalized_recipes = normalize_recipes(&mut value, "scenario.toml")?;
    // Expansion is independent of the raw source limit, but shares its
    // package scope. Splitting content across modules must not reset it.
    let mut recipe_budget = MAX_SOURCE_BYTES;
    let (normalized_catalogs, root_catalogs) =
        normalize_catalog_views(&mut value, "scenario.toml", &mut recipe_budget)?;
    let modules: Vec<String> = match module_value {
        Some(value) => value
            .try_into()
            .map_err(|e| fail(format!("scenario.toml: modules: {e}")))?,
        None => Vec::new(),
    };
    require(
        modules.len() <= MAX_MODULES,
        "scenario.toml: at most 64 catalog modules are allowed",
    )?;
    let root_text = if !has_modules && !normalized_recipes && !normalized_catalogs {
        authored.clone()
    } else {
        toml::to_string(&value).map_err(|e| fail(e.to_string()))?
    };
    // Even an explicitly empty modules list must be removed from the pinned DTO.
    let mut manifest: Manifest = parse(&root_text, "scenario.toml")?;
    check_manifest_header(&manifest)?;
    // Place generator blocks as package assembly does: above every region
    // file and plane region. Assembly keeps blocks already placed here.
    let highest = std::fs::read_dir(root.join("regions"))
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            entry
                .ok()?
                .path()
                .file_stem()?
                .to_str()?
                .parse::<u64>()
                .ok()
        })
        .chain(manifest.planes.values().flat_map(|plane| {
            plane
                .regions
                .iter()
                .copied()
                .chain(plane.derive.iter().map(|derive| derive.id))
        }))
        .max()
        .unwrap_or(0);
    crate::procedural_world::assign_family_blocks(
        &mut manifest.procedural_worlds,
        highest.saturating_add(1),
        &super::planes::family_shadow_counts(&manifest.planes),
    )?;
    let mut provenance: BTreeMap<String, String> = root_catalogs
        .into_iter()
        .map(|(id, field)| (format!("{field}.{id}"), "scenario.toml".into()))
        .collect();
    for (field, ids) in [
        (
            "creatures.species",
            manifest.creatures.species.keys().collect::<Vec<_>>(),
        ),
        (
            "creatures.templates",
            manifest.creatures.templates.keys().collect(),
        ),
        (
            "creatures.body_packages",
            manifest.creatures.body_packages.keys().collect(),
        ),
        ("archetypes", manifest.archetypes.keys().collect()),
        (
            "generation_groups",
            manifest.generation_groups.keys().collect(),
        ),
        ("stair_pairs", manifest.stair_pairs.keys().collect()),
        (
            "procedural_worlds",
            manifest.procedural_worlds.keys().collect(),
        ),
        ("ai_profiles", manifest.ai_profiles.keys().collect()),
        (
            "appearance_pools",
            manifest.appearance_pools.keys().collect(),
        ),
        (
            "generation_recipes",
            manifest.generation_recipes.keys().collect(),
        ),
    ] {
        for id in ids {
            provenance.insert(format!("{field}.{id}"), "scenario.toml".into());
        }
    }
    let mut source_hashes = BTreeMap::from([("scenario.toml".into(), source_digest(&authored))]);
    let mut total = authored.len() as u64;
    for file in &modules {
        require(
            !source_hashes.contains_key(file),
            format!("{file}: duplicate module include"),
        )?;
        module_path(root, file)?;
        let text = read_limited(
            root,
            file,
            MAX_BYTES.min(MAX_SOURCE_BYTES.saturating_sub(total)),
        )?;
        total += text.len() as u64;
        require(
            total <= MAX_SOURCE_BYTES,
            "Catalog source closure exceeds 32 MiB",
        )?;
        let mut value: toml::Value = parse(&text, file)?;
        let lowered = normalize_recipes(&mut value, file)?;
        let (normalized_catalogs, module_catalogs) =
            normalize_catalog_views(&mut value, file, &mut recipe_budget)?;
        let module: CatalogModule = if lowered || normalized_catalogs {
            value.try_into().map_err(|e| fail(format!("{file}: {e}")))?
        } else {
            parse(&text, file)?
        };
        require(
            namespace(&module.namespace),
            format!("{file}: invalid module namespace"),
        )?;
        let scope = &module.namespace;
        merge(
            &mut manifest.creatures.species,
            module.creatures.species,
            "creatures.species",
            scope,
            file,
            &mut provenance,
        )?;
        merge(
            &mut manifest.creatures.templates,
            module.creatures.templates,
            "creatures.templates",
            scope,
            file,
            &mut provenance,
        )?;
        merge(
            &mut manifest.creatures.body_packages,
            module.creatures.body_packages,
            "creatures.body_packages",
            scope,
            file,
            &mut provenance,
        )?;
        merge(
            &mut manifest.archetypes,
            module.archetypes,
            "archetypes",
            scope,
            file,
            &mut provenance,
        )?;
        merge(
            &mut manifest.ai_profiles,
            module.ai_profiles,
            "ai_profiles",
            scope,
            file,
            &mut provenance,
        )?;
        merge(
            &mut manifest.appearance_pools,
            module.appearance_pools,
            "appearance_pools",
            scope,
            file,
            &mut provenance,
        )?;
        merge(
            &mut manifest.generation_recipes,
            module.generation_recipes,
            "generation_recipes",
            scope,
            file,
            &mut provenance,
        )?;
        merge(
            &mut manifest.generation_groups,
            module.generation_groups,
            "generation_groups",
            scope,
            file,
            &mut provenance,
        )?;
        merge(
            &mut manifest.stair_pairs,
            module.stair_pairs,
            "stair_pairs",
            scope,
            file,
            &mut provenance,
        )?;
        merge(
            &mut manifest.procedural_worlds,
            module.procedural_worlds,
            "procedural_worlds",
            scope,
            file,
            &mut provenance,
        )?;
        merge(
            &mut manifest.biomes,
            module.biomes,
            "biomes",
            scope,
            file,
            &mut provenance,
        )?;
        for (id, field) in module_catalogs {
            provenance.insert(format!("{field}.{id}"), file.clone());
        }
        source_hashes.insert(file.clone(), source_digest(&text));
    }
    let manifest_text = if modules.is_empty() {
        root_text
    } else {
        toml::to_string(&manifest).map_err(|e| fail(e.to_string()))?
    };
    Ok(ResolvedSource {
        manifest,
        manifest_text,
        source_hashes,
        provenance,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source_package(includes: &str) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let source = include_str!("../../../scenarios/two-room/scenario.toml");
        std::fs::write(
            root.path().join("scenario.toml"),
            format!("modules = {includes}\n{source}"),
        )
        .unwrap();
        root
    }

    #[test]
    fn room_omissions_are_opt_in_strict_authoring_and_lower_to_recipe_four() {
        let baseline = r#"
[generation_recipes.caves]
kind = "grid_rooms"
version = 1
room_width = [4, 6]
room_height = [3, 5]
extra_connections = [0, 1]
"#;
        let mut absent: toml::Value = toml::from_str(baseline).unwrap();
        normalize_recipes(&mut absent, "world.toml").unwrap();
        let old = serde_json::to_value(&absent["generation_recipes"]["caves"]).unwrap();
        assert_eq!(old["version"], 1);
        assert_eq!(old["stages"].as_array().unwrap().len(), 6);
        for count in ["[0, 0]", "[0, 3]", "[63, 63]"] {
            let source = format!("{baseline}room_omissions = {{ count = {count} }}\n");
            let mut value: toml::Value = toml::from_str(&source).unwrap();
            normalize_recipes(&mut value, "world.toml").unwrap();
            let current = serde_json::to_value(&value["generation_recipes"]["caves"]).unwrap();
            assert_eq!(current["version"], 4);
            let stages = current["stages"].as_array().unwrap();
            assert_eq!(stages.len(), 7);
            assert_eq!(&stages[..6], old["stages"].as_array().unwrap());
            assert_eq!(
                stages[6],
                serde_json::json!({
                    "id":"room_omissions", "version":1,
                    "operation":{"kind":"room_omissions", "config":{
                        "count":serde_json::from_str::<serde_json::Value>(count).unwrap()
                    }}
                })
            );
        }
        for policy in [
            "{}",
            "{ count = [2, 1] }",
            "{ count = [0, 64] }",
            "{ count = [-1, 3] }",
            "{ count = [true, 3] }",
            "{ count = [0] }",
            "{ count = [0, 3, 4] }",
            "{ count = [0, 3], chance = 1 }",
            "[[0, 3]]",
        ] {
            let mut value: toml::Value =
                toml::from_str(&format!("{baseline}room_omissions = {policy}\n")).unwrap();
            let error = normalize_recipes(&mut value, "world.toml").unwrap_err();
            assert!(
                error
                    .message
                    .contains("world.toml: generation_recipes.caves"),
                "{}",
                error.message
            );
        }
        let duplicate =
            format!("{baseline}room_omissions = {{ count = [0, 3], count = [0, 3] }}\n");
        assert!(toml::from_str::<toml::Value>(&duplicate).is_err());
    }

    #[test]
    fn maze_rooms_are_strict_opt_in_with_lighting_and_recipe_five_ownership() {
        let geometry = r#"
[generation_recipes.caves]
kind = "grid_rooms"
version = 1
room_width = [4, 6]
room_height = [3, 5]
extra_connections = [0, 1]
"#;
        let lighting = "lighting = { darkness_roll = 10, darkness_start = 1 }\n";
        let mut absent: toml::Value = toml::from_str(&format!("{geometry}{lighting}")).unwrap();
        normalize_recipes(&mut absent, "world.toml").unwrap();
        let old = serde_json::to_value(&absent["generation_recipes"]["caves"]).unwrap();
        assert_eq!(old["version"], 2);
        for omissions in [false, true] {
            for one_in in [1, 10_000] {
                let omission = if omissions {
                    "room_omissions = { count = [0, 3] }\n"
                } else {
                    ""
                };
                let source =
                    format!("{geometry}{lighting}{omission}maze_rooms = {{ one_in = {one_in} }}\n");
                let mut value: toml::Value = toml::from_str(&source).unwrap();
                normalize_recipes(&mut value, "world.toml").unwrap();
                let current = serde_json::to_value(&value["generation_recipes"]["caves"]).unwrap();
                assert_eq!(current["version"], 5);
                let stages = current["stages"].as_array().unwrap();
                assert_eq!(&stages[..6], &old["stages"].as_array().unwrap()[..6]);
                let maze = 6 + usize::from(omissions);
                assert_eq!(stages.len(), maze + 2);
                assert_eq!(
                    stages[maze],
                    serde_json::json!({
                        "id":"maze_rooms", "version":1,
                        "operation":{"kind":"maze_rooms", "config":{"one_in":one_in}}
                    })
                );
                assert_eq!(stages[maze + 1], old["stages"][6]);
            }
        }
        for policy in [
            "{}",
            "{ one_in = 0 }",
            "{ one_in = 10001 }",
            "{ one_in = -1 }",
            "{ one_in = true }",
            "{ one_in = 1.5 }",
            "{ one_in = [1] }",
            "{ one_in = 1, chance = 1 }",
            "[1]",
        ] {
            let mut value: toml::Value =
                toml::from_str(&format!("{geometry}{lighting}maze_rooms = {policy}\n")).unwrap();
            let error = normalize_recipes(&mut value, "world.toml").unwrap_err();
            assert!(
                error
                    .message
                    .contains("world.toml: generation_recipes.caves"),
                "{}",
                error.message
            );
        }
        let mut unlit: toml::Value =
            toml::from_str(&format!("{geometry}maze_rooms = {{ one_in = 1 }}\n")).unwrap();
        assert!(normalize_recipes(&mut unlit, "world.toml").is_err());
        assert!(toml::from_str::<toml::Value>(&format!(
            "{geometry}{lighting}maze_rooms = {{ one_in = 1, one_in = 1 }}\n"
        ))
        .is_err());
    }

    #[test]
    fn module_count_and_source_byte_limits_fail_before_outputs() {
        let names: Vec<_> = (0..64).map(|i| format!("module-{i}.toml")).collect();
        let root = source_package(&serde_json::to_string(&names).unwrap());
        for (i, name) in names.iter().enumerate() {
            std::fs::write(root.path().join(name), format!("namespace = \"part{i}\"\n")).unwrap();
        }
        assert_eq!(resolve_source(root.path()).unwrap().source_hashes.len(), 65);
        let mut over = names;
        over.push("never-read.toml".into());
        let too_many = source_package(&serde_json::to_string(&over).unwrap());
        assert!(resolve_source(too_many.path())
            .unwrap_err()
            .message
            .contains("at most 64"));
        let oversized = source_package("[\"large.toml\"]");
        std::fs::write(
            oversized.path().join("large.toml"),
            vec![b' '; MAX_BYTES as usize + 1],
        )
        .unwrap();
        assert!(resolve_source(oversized.path()).is_err());
        let files = ["a.toml", "b.toml", "c.toml", "d.toml"];
        let closure = source_package(&serde_json::to_string(&files).unwrap());
        for (i, file) in files.iter().enumerate() {
            let mut text = format!("namespace = \"large{i}\"\n#");
            text.extend(std::iter::repeat_n('x', MAX_BYTES as usize - text.len()));
            std::fs::write(closure.path().join(file), text).unwrap();
        }
        let error = resolve_source(closure.path()).unwrap_err();
        assert!(error.message.contains("d.toml"), "{}", error.message);
        for directory in [
            root.path(),
            too_many.path(),
            oversized.path(),
            closure.path(),
        ] {
            assert!(!directory.join("index.json").exists());
            assert!(!directory.join("validation.json").exists());
            assert!(!directory.join(".compiled").exists());
        }
    }

    fn checked_module(module: &str) -> (tempfile::TempDir, Package) {
        let root = source_package("[\"catalog.toml\"]");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/two-room");
        std::fs::copy(fixture.join("rules.toml"), root.path().join("rules.toml")).unwrap();
        std::fs::create_dir(root.path().join("regions")).unwrap();
        for file in std::fs::read_dir(fixture.join("regions")).unwrap() {
            let file = file.unwrap();
            std::fs::copy(
                file.path(),
                root.path().join("regions").join(file.file_name()),
            )
            .unwrap();
        }
        std::fs::write(root.path().join("catalog.toml"), module).unwrap();
        let package = read_package(root.path()).unwrap();
        (root, package)
    }

    #[test]
    fn module_stair_endpoint_spans_require_matching_original_source() {
        for (upper, lower, field, reference) in [
            ("1/missing", "2/landing", "upper", "1/missing"),
            ("1/start", "2/missing", "lower", "2/missing"),
        ] {
            let authored = format!(
                "namespace = \"demo\"\n[stair_pairs.\"demo.entry\"]\nupper = \"{upper}\"\nlower = \"{lower}\"\n"
            );
            let (root, package) = checked_module(&authored);
            let line = if field == "upper" { 3 } else { 4 };
            let message = package.index(0).unwrap_err().message;
            let prefix = format!("catalog.toml:{line}:9: stair pair \"demo.entry\": ");
            assert!(message.starts_with(&prefix), "{message}");
            assert!(message.contains(reference), "{message}");
            let semantic = message.strip_prefix(&prefix).unwrap();
            let fallback = format!("catalog.toml: stair pair \"demo.entry\": {semantic}");
            let path = root.path().join("catalog.toml");
            std::fs::write(&path, format!("# changed after resolution\n{authored}")).unwrap();
            assert_eq!(package.index(0).unwrap_err().message, fallback);
            std::fs::remove_file(&path).unwrap();
            assert_eq!(package.index(0).unwrap_err().message, fallback);
        }
    }

    #[test]
    fn module_semantic_origins_use_verified_source_and_never_guess_changed_spans() {
        for catalog in ["archetypes", "items"] {
            let (root, package) = checked_module(&format!(
                "namespace = \"demo\"\n[{catalog}.\"demo.bad\"]\nname = \"bad\"\nappearance_pool = \"missing\"\nidentity = \"item.misc.fixture.bad\"\n"
            ));
            let failure = package.appearance_mapping(0).unwrap_err();
            assert!(
                failure.message.starts_with("catalog.toml:4:"),
                "{}",
                failure.message
            );
            assert!(failure.message.contains("archetype \"demo.bad\""));
            std::fs::write(root.path().join("catalog.toml"), "# changed source\n").unwrap();
            let failure = package.appearance_mapping(0).unwrap_err();
            assert!(
                failure.message.starts_with("catalog.toml: archetype"),
                "{}",
                failure.message
            );
        }
    }

    #[test]
    fn module_catalog_rule_failures_identify_species_and_templates() {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/mob-arena");
        let source = resolve_source(&fixture).unwrap();
        let mut species = source
            .manifest
            .creatures
            .species
            .values()
            .next()
            .unwrap()
            .clone();
        species.kind = "missing_type".into();
        let catalog = crate::creature_authoring::Catalog {
            species: BTreeMap::from([("demo.bad".into(), species)]),
            ..Default::default()
        };
        let module = toml::to_string(&BTreeMap::from([
            ("namespace", toml::Value::String("demo".into())),
            ("creatures", toml::Value::try_from(catalog).unwrap()),
        ]))
        .unwrap();
        let (_root, package) = checked_module(&module);
        assert!(package
            .content()
            .unwrap_err()
            .message
            .starts_with("catalog.toml: species \"demo.bad\":"));
        let (_root, package) = checked_module(
            "namespace = \"demo\"\n[creatures.templates.\"demo.bad\"]\npriority = 0\nkind = \"missing_type\"\n",
        );
        assert!(package
            .content()
            .unwrap_err()
            .message
            .starts_with("catalog.toml: template \"demo.bad\":"));
    }

    #[test]
    fn topology_modules_resolve_compact_typed_maps_and_retain_ownership() {
        let module = r#"namespace = "demo"
[generation_recipes."demo.rooms"]
kind = "grid_rooms"
version = 1
room_width = [4, 6]
room_height = [3, 5]
extra_connections = [0, 1]
[procedural_worlds."demo.caves"]
kind = "grid_chain"
version = 1
size = [12, 10, 2]
grid = [1, 1]
recipe = "demo.rooms"
domain = { kind = "open", max_depth = 1000000 }
[generation_groups."demo.authored_group"]
depth = 1
recipe = "demo.rooms"
grid = [1, 1]
members = [50]
[stair_pairs."demo.entry"]
upper = "1/down"
lower = "100/up"
"#;
        let root = source_package("[\"world.toml\"]");
        std::fs::write(root.path().join("world.toml"), module).unwrap();
        let resolved = resolve_source(root.path()).unwrap();
        assert_eq!(resolved.manifest.procedural_worlds.len(), 1);
        assert_eq!(resolved.manifest.generation_groups.len(), 1);
        assert_eq!(resolved.manifest.stair_pairs.len(), 1);
        assert_eq!(
            resolved.provenance["procedural_worlds.demo.caves"],
            "world.toml"
        );
        assert!(resolved.manifest_text.len() < 4096);
        std::fs::write(
            root.path().join("world.toml"),
            module.replace("recipe = \"demo.rooms\"", "recipe = \"demo.missing\""),
        )
        .unwrap();
        let invalid = resolve_source(root.path()).unwrap();
        assert_eq!(
            invalid.manifest.procedural_worlds["demo.caves"].recipe,
            "demo.missing"
        );
        // Resolution retains references; the ordinary package proof rejects unknown targets.
    }

    #[test]
    fn topology_module_unknown_recipe_names_its_definition_source() {
        let (_root, package) = checked_module(
            r#"namespace = "demo"
[procedural_worlds."demo.caves"]
kind = "grid_chain"
version = 1
size = [12, 10, 2]
grid = [1, 1]
recipe = "demo.missing"
domain = { kind = "finite", count = 3 }
"#,
        );
        let message = package.check().unwrap_err().message;
        assert!(message.contains("catalog.toml"), "{message}");
        assert!(message.contains("demo.caves"), "{message}");
        assert!(message.contains("recipe"), "{message}");
    }

    #[test]
    fn typed_catalog_views_lower_without_accepting_irrelevant_fields_or_duplicates() {
        let root = source_package("[]");
        let file = root.path().join("scenario.toml");
        let original = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, format!("{original}\n[actors.guard]\nturn_ticks = 100\n[items.coin]\nname = \"Coin\"\nstackable = true\n")).unwrap();
        let resolved = resolve_source(root.path()).unwrap();
        assert_eq!(resolved.manifest.archetypes["guard"].turn_ticks, Some(100));
        assert!(resolved.manifest.archetypes["coin"].stackable);
        assert!(resolved.provenance.contains_key("actors.guard"));
        assert!(resolved.provenance.contains_key("items.coin"));
        for declaration in [
            "[actors.bad]\nstackable=true",
            "[actors.bad]\nreadable={identify=\"potion\",discovery=\"on_use\"}",
            "[actors.bad]\ndevice={ability=\"ray\",initial_charges={minimum=3,maximum=7},discovery=\"on_use\"}",
            "[actors.bad]\nname=\"Unsupported actor name\"",
            "[items.bad]\nturn_ticks=100",
            "[items.token]\nname=\"Duplicate\"",
            "[actors.shared]\nturn_ticks=100\n[items.shared]\nname=\"b\"",
        ] {
            std::fs::write(&file, format!("{original}\n{declaration}\n")).unwrap();
            assert!(resolve_source(root.path()).is_err(), "{declaration}");
        }
    }

    #[test]
    fn typed_item_catalog_preserves_magic_capabilities_and_source_provenance() {
        let root = source_package("[\"magic.toml\"]");
        std::fs::write(
            root.path().join("magic.toml"),
            r#"
            namespace = "magic"
            [items."magic.scroll"]
            name = "readable tablet"
            class = "tool"
            readable = { identify = ["wand"], discovery = "on_use" }
            [items."magic.device"]
            name = "charged stone"
            class = "gem"
            device = { ability = "magic.ray", capacity = 7, discovery = "on_use" }
            [item_recipes."magic.device"]
            definition = "magic.device"
            initial_charges = { minimum = 3, maximum = 7 }
        "#,
        )
        .unwrap();
        let resolved = resolve_source(root.path()).unwrap();
        let readable = resolved.manifest.archetypes["magic.scroll"]
            .readable
            .as_ref()
            .unwrap();
        assert_eq!(readable.identify, Some(vec![ItemClass::Wand]));
        assert_eq!(readable.discovery, ItemDiscovery::OnUse);
        let device = resolved.manifest.archetypes["magic.device"]
            .device
            .as_ref()
            .unwrap();
        assert_eq!(device.ability, "magic.ray");
        assert_eq!(
            device.initial_charges,
            ChargeRange {
                minimum: 3,
                maximum: 7
            }
        );
        assert_eq!(resolved.provenance["items.magic.scroll"], "magic.toml");
        assert_eq!(resolved.provenance["items.magic.device"], "magic.toml");
        // Normalization preserves capability even though neither item uses the
        // conventional Scroll or Wand physical class.
        let restored: Manifest = parse(&resolved.manifest_text, "resolved").unwrap();
        assert_eq!(
            restored.archetypes["magic.scroll"].readable.as_ref(),
            Some(readable)
        );
        assert_eq!(
            restored.archetypes["magic.device"].device.as_ref(),
            Some(device)
        );
    }

    #[test]
    fn empty_includes_are_not_persisted_in_resolved_source() {
        let root = source_package("[]");
        let resolved = resolve_source(root.path()).unwrap();
        assert!(!resolved.manifest_text.contains("modules"));
        let _: Manifest = parse(&resolved.manifest_text, "resolved").unwrap();
        assert_eq!(resolved.source_hashes.len(), 1);
    }

    #[test]
    fn resolution_order_is_semantic_free_but_raw_comments_change_integrity() {
        let root = source_package("[\"a.toml\", \"b.toml\"]");
        for (file, id) in [("a.toml", "a"), ("b.toml", "b")] {
            std::fs::write(
                root.path().join(file),
                format!("namespace = \"demo\"\n[archetypes.\"demo.{id}\"]\nname = \"Token\"\n"),
            )
            .unwrap();
        }
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/two-room");
        std::fs::copy(fixture.join("rules.toml"), root.path().join("rules.toml")).unwrap();
        std::fs::create_dir(root.path().join("regions")).unwrap();
        for file in std::fs::read_dir(fixture.join("regions")).unwrap() {
            let file = file.unwrap();
            std::fs::copy(
                file.path(),
                root.path().join("regions").join(file.file_name()),
            )
            .unwrap();
        }
        let first = resolve_source(root.path()).unwrap();
        let first_package = read_package(root.path()).unwrap();
        let manifest = root.path().join("scenario.toml");
        let source = std::fs::read_to_string(&manifest).unwrap();
        std::fs::write(
            &manifest,
            source.replace("[\"a.toml\", \"b.toml\"]", "[\"b.toml\", \"a.toml\"]"),
        )
        .unwrap();
        let reordered = resolve_source(root.path()).unwrap();
        assert_eq!(first.manifest_text, reordered.manifest_text);
        assert_ne!(first.source_hashes, reordered.source_hashes);
        let reordered_package = read_package(root.path()).unwrap();
        assert_eq!(
            first_package.certificate.model_hash,
            reordered_package.certificate.model_hash
        );
        assert_ne!(
            first_package.certificate.content_hash,
            reordered_package.certificate.content_hash
        );
        let file = root.path().join("a.toml");
        std::fs::write(
            &file,
            format!("{}\n# comment\n", std::fs::read_to_string(&file).unwrap()),
        )
        .unwrap();
        let commented = resolve_source(root.path()).unwrap();
        assert_eq!(reordered.manifest_text, commented.manifest_text);
        assert_ne!(reordered.source_hashes, commented.source_hashes);
        let commented_package = read_package(root.path()).unwrap();
        assert_eq!(
            first_package.certificate.model_hash,
            commented_package.certificate.model_hash
        );
        assert_ne!(
            reordered_package.certificate.content_hash,
            commented_package.certificate.content_hash
        );
        assert_eq!(
            first_package.build(42, false).unwrap(),
            commented_package.build(42, false).unwrap()
        );
    }

    #[test]
    fn source_rejects_escape_duplicate_unknown_and_nested_includes() {
        for includes in [
            "[\"../outside.toml\"]",
            "[\"scenario.toml\"]",
            "[\"a.toml\", \"a.toml\"]",
        ] {
            let root = source_package(includes);
            std::fs::write(root.path().join("a.toml"), "namespace = \"demo\"\n").unwrap();
            assert!(resolve_source(root.path()).is_err(), "{includes}");
        }
        for extra in ["modules = []", "script = \"run.py\""] {
            let root = source_package("[\"a.toml\"]");
            std::fs::write(
                root.path().join("a.toml"),
                format!("namespace = \"demo\"\n{extra}\n"),
            )
            .unwrap();
            assert!(resolve_source(root.path())
                .unwrap_err()
                .message
                .contains("a.toml"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn module_symlinks_are_rejected_even_inside_package() {
        let root = source_package("[\"alias.toml\"]");
        std::fs::write(root.path().join("real.toml"), "namespace = \"demo\"\n").unwrap();
        std::os::unix::fs::symlink("real.toml", root.path().join("alias.toml")).unwrap();
        assert!(resolve_source(root.path())
            .unwrap_err()
            .message
            .contains("symlink"));
    }

    #[test]
    fn module_namespace_and_duplicate_contract() {
        let mut target = BTreeMap::new();
        let mut origins = BTreeMap::new();
        merge(
            &mut target,
            BTreeMap::from([("demo.actor".into(), 1)]),
            "archetypes",
            "demo",
            "a.toml",
            &mut origins,
        )
        .unwrap();
        assert_eq!(origins["archetypes.demo.actor"], "a.toml");
        assert!(merge(
            &mut target,
            BTreeMap::from([("demo.actor".into(), 2)]),
            "archetypes",
            "demo",
            "b.toml",
            &mut origins
        )
        .is_err());
        assert!(merge(
            &mut target,
            BTreeMap::from([("foreign.actor".into(), 2)]),
            "archetypes",
            "demo",
            "b.toml",
            &mut origins
        )
        .is_err());
        assert!(!namespace("demo..actor"));
    }
}

#[cfg(test)]
mod projectile_catalog_tests {
    use super::*;

    fn normalize_one_catalog(
        value: &mut toml::Value,
        file: &str,
    ) -> Result<(bool, BTreeMap<String, &'static str>), Failure> {
        let mut budget = MAX_SOURCE_BYTES;
        normalize_catalog_views(value, file, &mut budget)
    }

    #[test]
    fn typed_definitions_reject_creation_instructions() {
        for field in [
            "equipment_generation = { kind = 'authored' }",
            "device = { ability = 'magic.ray', initial_charges = { minimum = 3, maximum = 7 } }",
            "device = { ability = 'magic.ray', capacity = 7 }",
        ] {
            let mut value: toml::Value = toml::from_str(&format!(
                "[items.item]\nname = 'item'\nclass = 'gem'\n{field}"
            ))
            .unwrap();
            assert!(
                normalize_one_catalog(&mut value, "items.toml").is_err(),
                "{field}"
            );
        }
    }

    #[test]
    fn device_recipe_keeps_definition_capacity() {
        let mut value: toml::Value = toml::from_str(
            r#"
[items.wand]
identity = "item.device.wand"
name = "wand"
class = "gem"
device = { ability = "magic.ray", capacity = 7 }
[item_recipes.wand]
definition = "wand"
initial_charges = { minimum = 3, maximum = 7 }
[item_recipes.used]
definition = "wand"
initial_charges = { minimum = 1, maximum = 2 }
"#,
        )
        .unwrap();
        normalize_one_catalog(&mut value, "items.toml").unwrap();
        let device: DeviceSpec = value["archetypes"]["used"]["device"]
            .clone()
            .try_into()
            .unwrap();
        assert_eq!(device.capacity, 7);
        assert_eq!(device.initial_charges.maximum, 2);
    }

    #[test]
    fn recipe_expansion_charges_each_alias_across_catalogs() {
        let source: toml::Value = toml::from_str(
            r#"
[items.arrow]
identity = "item.weapon.arrow"
name = "arrow"
class = "weapon"
stackable = true
[item_recipes.first]
definition = "arrow"
[item_recipes.second]
definition = "arrow"
"#,
        )
        .unwrap();
        let size = toml::to_string(&source["items"]["arrow"]).unwrap().len() as u64;
        let mut budget = 3 * size;
        normalize_catalog_views(&mut source.clone(), "first.toml", &mut budget).unwrap();
        assert_eq!(budget, size);
        assert!(normalize_catalog_views(&mut source.clone(), "second.toml", &mut budget).is_err());
        assert_eq!(budget, 0);
    }

    #[test]
    fn recipes_share_a_definition_without_inheriting_another_roll() {
        let source = r#"
[items.arrow]
identity = "item.weapon.arrow"
name = "arrow"
class = "weapon"
stackable = true
[item_recipes.arrow]
definition = "arrow"
equipment_generation = { kind = "authored", hit_enchantment = 1, damage_enchantment = 0 }
[item_recipes.loot]
definition = "arrow"
"#;
        let mut value: toml::Value = toml::from_str(source).unwrap();
        normalize_one_catalog(&mut value, "items.toml").unwrap();
        assert_eq!(
            value["archetypes"]["arrow"]["equipment_generation"]["hit_enchantment"].as_integer(),
            Some(1)
        );
        assert!(value["archetypes"]["loot"]
            .get("equipment_generation")
            .is_none());
        assert_eq!(
            value["archetypes"]["loot"]["identity"].as_str(),
            Some("item.weapon.arrow")
        );
        for invalid in [
            "[item_recipes.extra]\ndefinition = 'loot'",
            "[item_recipes.other]\ndefinition = 'missing'",
            "[item_recipes.other]\ndefinition = 'arrow'\ninitial_charges = { minimum = 1, maximum = 1 }",
            "[items.loot]\nname = 'collision'",
            "[item_recipes.extra]\ndefinition = 'arrow'\nname = 'override'",
        ] {
            let mut value: toml::Value = toml::from_str(&format!("{source}\n{invalid}")).unwrap();
            assert!(normalize_one_catalog(&mut value, "items.toml").is_err(), "{invalid}");
        }
    }

    #[test]
    fn item_catalog_lowering_preserves_projectile_without_equipment() {
        let mut value: toml::Value = toml::from_str(
            r#"
            [items.arrow]
            class = "weapon"
            stackable = true
            [items.arrow.projectile]
            family = "fixture.arrow"
            recovery = "consumed_on_hit"
            [items.arrow.projectile.damage.primary]
            category = "keen"
            [[items.arrow.projectile.damage.components]]
            category = "keen"
            amount = { type = "fixed", value = 2 }
        "#,
        )
        .unwrap();
        let (changed, origins) = normalize_one_catalog(&mut value, "fixture.toml").unwrap();
        assert!(changed);
        assert_eq!(origins["arrow"], "items");
        let archetype: Archetype = value["archetypes"]["arrow"].clone().try_into().unwrap();
        assert!(archetype.stackable);
        assert!(archetype.equipment.is_none());
        assert_eq!(archetype.projectile.unwrap().family, "fixture.arrow");
    }
}
