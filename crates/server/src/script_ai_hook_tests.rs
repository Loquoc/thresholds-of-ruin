//! Packages may declare the AI hooks. `heard` listens only at an anchor.
use super::*;

/// Check a copy of the activation fixture whose one script is bound by
/// `hooks`.
fn check_hooks(hooks: Value) -> Result<(), Failure> {
    let scenario = fixture();
    let original = scenario.package.as_ref().unwrap();
    let mut source = serde_json::to_value(&original.manifest).unwrap();
    source["scripting"] = json!({ "scripts": ["scripts/ai.luau"], "hooks": hooks });
    let manifest: Manifest = serde_json::from_value(source).unwrap();
    let scripts = std::collections::BTreeMap::from([(
        "scripts/ai.luau".to_owned(),
        "return { note = function(ctx, facts) end }".to_owned(),
    )]);
    Package::from_parts_scripted(manifest, vec![], &original.rules_source, scripts)?.check()
}

#[test]
fn packages_bind_the_ai_hooks_and_hear_only_at_anchors() {
    check_hooks(json!([
        {"on": "alerted", "actors": "creature", "handler": "ai.note"},
        {"on": "engaged", "actors": "creature", "anchor": "dungeon/1/start", "handler": "ai.note"},
        {"on": "fled", "actors": "any", "handler": "ai.note"},
        {"on": "lost_target", "actors": "creature", "handler": "ai.note"},
        {"on": "heard", "anchor": "dungeon/1/start", "handler": "ai.note"},
    ]))
    .unwrap();
    for hook in [
        json!({"on": "heard", "handler": "ai.note"}),
        json!({"on": "heard", "actor": "selected", "handler": "ai.note"}),
        json!({"on": "heard", "region": 1, "handler": "ai.note"}),
    ] {
        let failure = check_hooks(json!([hook.clone()])).unwrap_err();
        assert!(
            failure.message.contains("hooks cannot use this filter"),
            "{hook}: {}",
            failure.message
        );
    }
}

#[test]
fn scripts_can_switch_to_the_packages_named_ai_profiles() {
    let scenario = fixture();
    let original = scenario.package.as_ref().unwrap();
    let mut source = serde_json::to_value(&original.manifest).unwrap();
    source["ai_profiles"] = json!({ "coward": { "flee_percent": 90, "idle": "wait" } });
    let manifest: Manifest = serde_json::from_value(source).unwrap();
    let package = Package::from_parts_scripted(
        manifest,
        vec![],
        &original.rules_source,
        original.scripts.clone(),
    )
    .unwrap();
    let content = package.content().unwrap();
    assert_eq!(
        content.ai_profile("coward"),
        Some(&tor_simulation::ai::AiProfileOverride {
            flee_percent: Some(90),
            idle: Some(tor_simulation::behavior::IdleBehavior::Wait),
            ..Default::default()
        })
    );
    assert_eq!(content.ai_profile("hero"), None);
}
