//! Public catalog contracts used by authored areas and procedural Rogue dressing.
use std::collections::BTreeMap;
use tor_protocol::{TokenMatch, VocabularyAxis};
use tor_server::atmosphere::{resolve_biome_decl, validate_biome_decl};

#[test]
fn rogue_geology_resolves_canonical_surfaces_and_face_details() {
    for (name, surface, mark) in [
        ("cavern.watercourse", "stone.waterworn", "flood_notches"),
        ("civic.root_choked", "earth.rootbound", "descending_roots"),
        ("cavern.geode", "stone.geode", "druse"),
        ("workings.collapse", "stone.talus", "scree_fan"),
        ("cavern.geothermal", "stone.sinter", "vent_chimneys"),
        ("ruin.megalith", "stone.megalith", "socket_cuts"),
    ] {
        let biome = resolve_biome_decl(&BTreeMap::new(), name).unwrap().unwrap();
        validate_biome_decl(name, &biome).unwrap();
        assert_eq!(biome.surface.as_deref(), Some(surface));
        assert_eq!(VocabularyAxis::Surface.classify(surface), TokenMatch::Exact);
        assert!(biome.decorations.iter().any(|d| d.id == mark), "{name}");
    }
}
