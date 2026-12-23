//! Species presentation metadata and source-free retained construction.
use crate::scenario_package::{resolve_source, Package};
use serde_json::{json, Value};
use tor_simulation::content_ids::SpeciesId;
fn package() -> Package {
    let root =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/rogue-exploration");
    let source = resolve_source(&root).unwrap();
    let rules = std::fs::read_to_string(root.join(&source.manifest.ruleset)).unwrap();
    let package = Package::from_parts_at(&root, source.manifest, vec![], &rules).unwrap();
    package.check().unwrap();
    package
}
#[test]
fn normal_and_source_free_content_retain_every_explicit_species_detection_tuple() {
    let package = package();
    let normal = super::super::compiler::PreparedDefinitions::new_with_source(
        &package.manifest,
        1,
        package.rules().unwrap(),
        || None,
    )
    .unwrap();
    let bytes = crate::storage::schema::scenario::encode_content_package(&package).unwrap();
    let retained = crate::storage::schema::scenario::decode_content_package(&bytes).unwrap();
    assert!(retained.directory.is_none());
    let content = retained.content().unwrap();
    assert_eq!(package.manifest.creatures.species.len(), 27);
    for (id, species) in &package.manifest.creatures.species {
        let expected = species
            .detection_appearance
            .as_ref()
            .expect("production source explicit");
        let id = SpeciesId::new(id).unwrap();
        let normal = normal
            .creature_catalog()
            .content()
            .detection_appearance(&id)
            .unwrap();
        let restored = content.detection_appearance(&id).unwrap();
        assert_eq!(
            (normal.name.as_ref(), normal.asset.as_deref()),
            (expected.name.as_str(), expected.asset.as_deref())
        );
        assert_eq!(normal, restored);
    }
    assert_eq!(normal.creature_catalog().content(), &content);
}
#[test]
fn personal_name_changes_do_not_replace_species_detection_authority() {
    let original = package();
    let mut manifest = original.manifest.clone();
    manifest.characters[0].creature.as_mut().unwrap().name = "PRIVATE current owner".into();
    manifest
        .archetypes
        .get_mut("rogue.emu")
        .unwrap()
        .creature
        .as_mut()
        .unwrap()
        .name = "PRIVATE individual emu".into();
    let edited = Package::from_parts_scripted(
        manifest,
        vec![],
        &original.rules_source,
        original.scripts.clone(),
    )
    .unwrap();
    edited.check().unwrap();
    let content = edited.content().unwrap();
    for (id, name, asset) in [
        ("rogue.human", "human", "creature.humanoid.human.common"),
        ("rogue.emu", "emu", "creature.rogue.emu"),
    ] {
        let label = content
            .detection_appearance(&SpeciesId::new(id).unwrap())
            .unwrap();
        assert_eq!(
            (label.name.as_ref(), label.asset.as_deref()),
            (name, Some(asset))
        );
    }
}
#[test]
fn saved_species_metadata_is_required_nullable_and_nested_tuple_is_closed() {
    let package = package();
    let bytes = crate::storage::schema::scenario::encode_content_package(&package).unwrap();
    crate::storage::schema::scenario::decode_content_package(&bytes).unwrap();
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        value["package"]["manifest"]["creatures"]["species"]["rogue.human"]["detection_appearance"],
        json!({"name":"human","asset":"creature.humanoid.human.common"})
    );
    for mutation in 0..5 {
        let mut invalid = value.clone();
        let species = &mut invalid["package"]["manifest"]["creatures"]["species"]["rogue.human"];
        match mutation {
            0 => {
                species
                    .as_object_mut()
                    .unwrap()
                    .remove("detection_appearance");
            }
            1 => {
                species["detection_appearance"]
                    .as_object_mut()
                    .unwrap()
                    .remove("name");
            }
            2 => {
                species["detection_appearance"]
                    .as_object_mut()
                    .unwrap()
                    .remove("asset");
            }
            3 => {
                species["detection_appearance"]["private_identity"] = json!("no");
            }
            _ => {
                species["detection_appearance"] = json!(["human", "creature.humanoid.human.common"])
            }
        }
        assert!(
            crate::storage::schema::scenario::decode_content_package(
                &serde_json::to_vec(&invalid).unwrap()
            )
            .is_err(),
            "mutation {mutation}"
        );
    }
    // Author omission remains lawful; the saved mirror must still write null.
    let mut manifest = package.manifest.clone();
    manifest
        .creatures
        .species
        .get_mut("rogue.human")
        .unwrap()
        .detection_appearance = None;
    let unnamed = Package::from_parts_scripted(
        manifest,
        vec![],
        &package.rules_source,
        package.scripts.clone(),
    )
    .unwrap();
    unnamed.check().unwrap();
    let bytes = crate::storage::schema::scenario::encode_content_package(&unnamed).unwrap();
    let saved: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        saved["package"]["manifest"]["creatures"]["species"]["rogue.human"]["detection_appearance"],
        Value::Null
    );
    let retained = crate::storage::schema::scenario::decode_content_package(&bytes).unwrap();
    assert!(retained
        .content()
        .unwrap()
        .detection_appearance(&SpeciesId::new("rogue.human").unwrap())
        .is_none());
}

#[test]
fn authored_gender_choices_survive_retained_source_without_turning_absence_into_neither() {
    let original = package();
    let mut value = serde_json::to_value(&original.manifest).unwrap();
    let species = value["creatures"]["species"].as_object_mut().unwrap();
    // Model a retained catalog written before this field existed for this species.
    species
        .get_mut("rogue.emu")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("gender_choices");
    let manifest = serde_json::from_value(value).expect("species accepts explicit gender choices");
    let edited = Package::from_parts_scripted(
        manifest,
        vec![],
        &original.rules_source,
        original.scripts.clone(),
    )
    .unwrap();
    let retained = crate::storage::schema::scenario::encode_content_package(&edited).unwrap();
    let reopened = crate::storage::schema::scenario::decode_content_package(&retained).unwrap();
    assert!(reopened.directory.is_none());
    assert_eq!(
        crate::storage::schema::scenario::encode_content_package(&reopened).unwrap(),
        retained
    );
    let output = serde_json::to_value(&reopened.manifest).unwrap();
    let species = &output["creatures"]["species"];
    assert_eq!(species["rogue.nymph"]["gender_choices"], json!(["female"]));
    assert_eq!(
        species["rogue.human"]["gender_choices"],
        json!(["male", "female"])
    );
    assert_eq!(
        species["rogue.venus_flytrap"]["gender_choices"],
        json!(["neither"])
    );
    assert!(species["rogue.emu"].get("gender_choices").is_none());
    use tor_simulation::creatures::Gender;
    let content = reopened.content().unwrap();
    let definitions = &content.catalog().species;
    for id in ["rogue.nymph", "rogue.medusa"] {
        let choices = definitions[&SpeciesId::new(id).unwrap()]
            .gender_choices
            .as_ref()
            .unwrap();
        for seed in [0, 42, u64::MAX] {
            assert_eq!(choices.select(seed), Gender::Female);
        }
    }
    let plant = &definitions[&SpeciesId::new("rogue.venus_flytrap").unwrap()];
    assert_eq!(
        plant.gender_choices.as_ref().unwrap().select(42),
        Gender::Neither
    );
    assert!(definitions[&SpeciesId::new("rogue.emu").unwrap()]
        .gender_choices
        .is_none());
}

#[test]
fn non_rogue_authored_species_choices_are_not_inferred_from_body_or_name() {
    use tor_simulation::creatures::Gender;
    let root =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/haunted-chapel");
    let chapel = crate::scenario_package::load(&root, 7, None, false)
        .unwrap()
        .package
        .unwrap();
    let content = chapel.content().unwrap();
    let species = &content.catalog().species;
    let ghost = &species[&SpeciesId::new("ghost").unwrap()];
    let choices = ghost.gender_choices.as_ref().unwrap();
    assert_eq!(choices.as_slice(), &[Gender::Male, Gender::Female]);
    let selected: std::collections::BTreeSet<_> = (0..8).map(|seed| choices.select(seed)).collect();
    assert_eq!(selected, [Gender::Male, Gender::Female].into());
    assert_eq!(
        species[&SpeciesId::new("human").unwrap()]
            .gender_choices
            .as_ref()
            .unwrap()
            .as_slice(),
        &[Gender::Male, Gender::Female]
    );
}
