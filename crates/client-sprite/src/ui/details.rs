//! Short, player-facing descriptions built only from visible item and action facts.
use crate::game::capital;
use tor_client_3d_model::{Carried, View};
use tor_client_common::narration::{effect_appearance_label, effect_visual_label};
use tor_protocol::{
    AbilityTargetKind, CombatTraceStep, DamageAmountView, DamageType, DiagnosticValue,
};

pub(super) fn moments(n: u64) -> String {
    if n == 1 {
        "1 moment".into()
    } else {
        format!("{n} moments")
    }
}

fn reserve(v: &View, i: &Carried) -> Option<String> {
    if let Some(light) = &i.portable_light {
        let state = if light.lit { "Lit" } else { "Unlit" };
        return Some(format!("{state} · {} of fuel", moments(light.remaining)));
    }
    // Look up this particular wand. Two identical wands can differ in both
    // charges and knowledge, and a missing balance never means zero.
    let offer = v.equipment.item(i.id);
    match offer.and_then(|o| o.charges) {
        Some(1) => Some("1 charge".into()),
        Some(n) => Some(format!("{n} charges")),
        None if i.device.is_some() || offer.is_some_and(|o| o.zappable) => {
            Some("Charges unknown".into())
        }
        None => None,
    }
}

pub(super) fn pack_detail(v: &View, i: &Carried) -> String {
    match (reserve(v, i), &i.equipped) {
        (Some(line), Some(worn)) => format!("{line} · {worn}"),
        (Some(line), _) => line,
        (None, Some(worn)) => capital(worn),
        _ => i.description.clone(),
    }
}

pub(super) fn gear_lines(v: &View, i: &Carried) -> Vec<String> {
    let mut out: Vec<_> = reserve(v, i).into_iter().collect();
    for (action, range) in [("Launch", i.launch_range), ("Throw", i.throw_range)] {
        if let Some(r) = range {
            let (near, far) = (r.short_cells, r.long_cells);
            let unit = if near == 1 { "square" } else { "squares" };
            out.push(if near == far {
                format!("{action} up to {far} {unit}")
            } else {
                format!("{action} range {near} {unit} · {far} at long range")
            });
        }
    }
    let Some(o) = v.equipment.item(i.id) else {
        return out;
    };
    if let Some(known) = &o.known_equipment {
        if let Some(a) = &known.attack {
            out.push(format!(
                "{} · {:+} to hit · {:+} damage enchantment",
                a.skill.name, a.bonus, a.damage_enchantment
            ));
            for c in &a.damage.components {
                let kind =
                    c.descriptor
                        .as_ref()
                        .map(|d| d.name.as_str())
                        .unwrap_or(match c.category {
                            DamageType::Energy => "Energy",
                            DamageType::Impact => "Impact",
                            DamageType::Keen => "Keen",
                            DamageType::Spirit => "Spirit",
                            DamageType::Vital => "Vital",
                            DamageType::Psychic => "Psychic",
                        });
                let amount = match c.amount {
                    DamageAmountView::Fixed { value } => value.to_string(),
                    DamageAmountView::Rolled {
                        count,
                        sides,
                        bonus: 0,
                    } => format!("{count}d{sides}"),
                    DamageAmountView::Rolled {
                        count,
                        sides,
                        bonus,
                    } => format!("{count}d{sides}{bonus:+}"),
                };
                out.push(format!("{kind} damage {amount}"));
            }
            out.push(format!(
                "Wind-up {} · Recovery {}",
                moments(a.wind_up.into()),
                moments(a.recovery.into())
            ));
        }
        out.extend(known.modifiers.iter().filter_map(modifier));
    } else if o.slot.is_some() && i.portable_light.is_none() {
        out.push("Combat properties unknown".into());
    }
    if let Some(b) = &o.known_projectile_bonus {
        out.push(format!(
            "Projectile · {:+} to hit · {:+} damage",
            b.hit, b.damage
        ));
    }
    if let Some(cursed) = o.known_cursed {
        out.push(if cursed { "Cursed" } else { "Uncursed" }.into());
    }
    if let Some(protected) = o.known_protected {
        out.push(
            if protected {
                "Protected from rust"
            } else {
                "No rust protection"
            }
            .into(),
        );
    }
    out
}

// The shared diagnostic rows also contain internal names, references and
// selectors. Read only the named fields we can explain in game terms.
fn modifier(step: &CombatTraceStep) -> Option<String> {
    let field = |key: &str| step.fields.iter().find(|f| f.id == key).map(|f| &f.value);
    let text = |key: &str| match field(key)? {
        DiagnosticValue::Text { value } => Some(value.as_str()),
        _ => None,
    };
    let name = |key: &str| match field(key)? {
        DiagnosticValue::Content { value } => Some(value.name.as_str()),
        _ => None,
    };
    let number = |key: &str| match field(key)? {
        DiagnosticValue::Signed { value } => Some(i128::from(*value)),
        DiagnosticValue::Unsigned { value } => Some(i128::from(*value)),
        _ => None,
    };
    let damage = || name("descriptor").or_else(|| name("category"));
    let scope = match text("scope") {
        Some("versus_source") => " against the source",
        Some("while_no_sensed_hostile") => " while no foes are sensed",
        Some("always") | None => "",
        _ => return None,
    };
    let line = match step.id.as_str() {
        "sustain_attribute" => format!("Protects {}", name("attribute")?),
        "protect_armor" => "Protects armor from rust".into(),
        "health_recovery_rate" => format!("Health recovery ×{}", number("multiplier")?),
        "attribute_without_defense" => format!(
            "{} {:+} · {} defense unchanged",
            name("attribute")?,
            number("value")?,
            name("excluded_defense")?
        ),
        "reduction" | "signed_reduction" | "talent_reduction" => {
            format!("{} resistance {:+}", damage()?, number("amount")?)
        }
        "immunity" => format!("Immune to {}", damage()?),
        "flag" => name("flag")?.to_owned(),
        "grant_ability" => format!("Grants {}", name("ability")?),
        "action_duration" => match text("rate")? {
            "haste" => "Faster actions",
            "slow" => "Slower actions",
            "normal" => "Normal action speed",
            _ => return None,
        }
        .into(),
        "add" | "set" => {
            let value = number("value")?;
            let key = text("stat")?;
            let (base, unit) = match key {
                "attribute" | "defense" => (name(key)?.to_owned(), ""),
                "health" => ("Health".into(), ""),
                "health_recovery_period" => ("Time between heals".into(), " moments"),
                "health_recovery_period_percent" => ("Time between heals".into(), "%"),
                "health_recovery_reset_percent" => ("Recovery reset".into(), "%"),
                "resource_max" => (format!("Maximum {}", name("resource")?), ""),
                "ability" | "ability_tag" => {
                    (format!("{} {}", name(key)?, name("ability_stat")?), "")
                }
                "attack_damage_roll_bonus" => ("Attack damage".into(), ""),
                "nutrition_rate_thirtieths" => ("Food use".into(), " of normal"),
                "edge" => ("Edge".into(), ""),
                "check_edge" => ("Edge on checks".into(), ""),
                "incoming_edge" => (
                    format!("Enemy edge against {}", name("defense").unwrap_or("you")),
                    "",
                ),
                _ => return None,
            };
            let amount = if key != "nutrition_rate_thirtieths" {
                value.to_string()
            } else if value % 3 == 0 {
                format!("{}%", value * 100 / 30)
            } else {
                let divisor = [10, 5, 2, 1].into_iter().find(|d| value % d == 0)?;
                format!("{}/{}", value / divisor, 30 / divisor)
            };
            let sign = if step.id == "set" {
                "set to "
            } else if value >= 0 {
                "+"
            } else {
                ""
            };
            format!("{base} {sign}{amount}{unit}")
        }
        "perception" | "locomotion" => {
            let capability = match text("capability")? {
                "see_invisible" => "See invisible creatures".into(),
                "invisible" => "Invisibility".into(),
                "sight" => "Sight".into(),
                "periodic_search" => format!("Search every {} moments", number("interval")?),
                "continual_stealth" => format!("Stealth {:+}", number("edge")?),
                "aggravation" => format!(
                    "Aggravates foes · 1 in {} every {} moments · Stealth -{}",
                    number("chance_denominator")?,
                    number("interval")?,
                    number("stealth_disadvantage")?
                ),
                "stationary" => "Immobility".into(),
                "flying" => "Flight".into(),
                "levitating" => "Levitation".into(),
                "confused" => "Confusion".into(),
                "erratic" => "Erratic movement".into(),
                _ => return None,
            };
            if text("enabled") == Some("false") {
                format!("Suppresses {capability}")
            } else {
                capability
            }
        }
        _ => return None,
    };
    Some(format!("{line}{scope}"))
}

pub(super) fn effects(v: &View) -> Vec<String> {
    v.public_effects
        .iter()
        .map(|effect| {
            let look = &effect.presentation;
            let form = effect_appearance_label(look.form);
            let mut line = capital(&format!("{}{form}", effect_visual_label(look.visual)));
            if let Some(end) = effect.expires_at {
                line.push_str(&format!(" · {} left", moments(end.saturating_sub(v.tick))));
            }
            line
        })
        .collect()
}

pub(super) fn needs(a: &tor_client_3d_model::Ability) -> String {
    let costs = a
        .supply_costs
        .iter()
        .map(|cost| {
            let source = match cost.access {
                tor_protocol::SupplyAccess::CarriedOnly => " from your pack",
                tor_protocol::SupplyAccess::CarriedOrGroundTouch => "",
            };
            format!("{} {}{source}", cost.quantity, cost.name)
        })
        .collect::<Vec<_>>();
    format!("Needs {}", costs.join(", "))
}

pub(super) fn skill(v: &View, index: usize) -> (String, String) {
    use tor_protocol::{AbilityAllyRange, AbilityReach};
    let a = &v.abilities[index];
    let mut detail = Vec::new();
    if a.cooldown_remaining > 0 {
        detail.push(format!("Ready in {}", moments(a.cooldown_remaining)));
    }
    if let Some(cost) = &a.cost {
        let pool = &cost.resource.name;
        detail.push(match (cost.start, cost.resolution) {
            (n, 0) => format!("{n} {pool}"),
            (0, n) => format!("{n} {pool} on completion"),
            (n, m) => format!("{n} {pool} now + {m} on completion"),
        });
    }
    let tiles = |n: u16| {
        if n == 1 {
            "1 tile".into()
        } else {
            format!("{n} tiles")
        }
    };
    let reach = match a.reach {
        AbilityReach::SelfOnly if a.target == AbilityTargetKind::SelfStep => "Choose a step".into(),
        AbilityReach::SelfOnly if tor_client_3d_model::is_search_ability(a) => {
            "Search nearby".into()
        }
        AbilityReach::SelfOnly => "Use on yourself".into(),
        AbilityReach::SelfOrAlly {
            range: AbilityAllyRange::Touch,
        } => "You or an adjacent ally".into(),
        AbilityReach::SelfOrAlly {
            range: AbilityAllyRange::Sight { range },
        } => format!("You or an ally within {}", tiles(range)),
        AbilityReach::UntilObstruction => "Aim until blocked".into(),
        AbilityReach::Melee => "Melee reach".into(),
        AbilityReach::Sight { range } => {
            let verb = if a.target == AbilityTargetKind::DirectionalRay {
                "Aim"
            } else {
                "Target"
            };
            format!("{verb} within {}", tiles(range))
        }
        // Only the selected projectile has a reliable short and long range.
        AbilityReach::Projectile => "Choose a projectile, then aim".into(),
    };
    detail.push(reach);
    if !a.supply_costs.is_empty() {
        detail.push(needs(a));
    }
    (capital(&a.name), detail.join(" · "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::view;
    use tor_client_3d_model::{Ability, ItemModel};
    use tor_client_common::{test_support, ClientState, Palette};
    use tor_protocol::{
        AbilitySupplyCost, ContentRef, DeviceActivation, DiagnosticField, EffectAppearance,
        EffectCue, EffectDelivery, EffectPresentation, EquipmentView, ItemClass, ItemTarget,
        PublicEffectView, StreamContext, StreamId, SupplyAccess,
    };

    fn carried() -> (View, Carried) {
        let observed = test_support::portable_light_observation(true);
        let state = ClientState::from_snapshot(serde_json::from_value(serde_json::json!({
            "readiness":{"revision":"0","admission":true,"resume":[],"cancel":[]},
            "context":StreamContext{stream:StreamId("fixture".into()),epoch:0},
            "actor":observed.actor,"branch":"play","cursor":{"sequence":"0","tick":observed.tick.to_string()},
            "has_control":true,"intentions":[],"history":{"entries":[],"older_before":null},
            "state":{"snapshot":"sprites","wizard_game":false,"revision":"0","observation":observed}
        })).unwrap()).unwrap();
        let mut v = tor_client_3d_model::view(&state, &Palette::default());
        let i = v.inventory.pop().unwrap();
        (v, i)
    }

    #[test]
    fn lamp_lesson_keeps_empty_and_unknown_devices_apart() {
        let (mut v, mut i) = carried();
        assert!(pack_detail(&v, &i).contains("Lit"));
        assert!(gear_lines(&v, &i).join(" ").contains("100000"));
        i.portable_light = None;
        i.device = Some(DeviceActivation::SelfTarget);
        i.equipped = None;
        i.name = "Wand of Room Light".into();
        i.class = ItemClass::Wand;
        i.model = ItemModel::Wand;
        let mut spare = i.clone();
        spare.id = ItemTarget::from_digest([29; 32]);
        let mut offer = v.equipment.items.pop().unwrap();
        offer.portable_light = None;
        offer.slot = None;
        offer.equipped_slot = None;
        offer.zappable = true;
        offer.device_activation = i.device;
        let mut other = offer.clone();
        other.item = spare.id;
        offer.charges = Some(0);
        v.equipment.items.extend([offer, other]);
        for item in [&i, &spare] {
            let expected = if item.id == i.id {
                "0 charges"
            } else {
                "Charges unknown"
            };
            assert_eq!(pack_detail(&v, item), expected);
            assert_eq!(gear_lines(&v, item), [expected]);
            let zap = tor_client_common::items::ItemOperation::Zap;
            let charged_or_unknown = item.id == spare.id;
            assert_eq!(
                crate::controls::operations(&v, item).contains(&zap),
                charged_or_unknown
            );
            let mut view = v.clone();
            view.inventory = vec![item.clone()];
            let mut game = crate::game::Game {
                ready: true,
                ..Default::default()
            };
            game.receive(Box::new(view), 0);
            game.open(crate::game::Page::Item(item.id));
            let effect = game.act(crate::game::Action::Use(item.id, zap), 1);
            assert_eq!(
                matches!(effect, crate::game::Effect::Send(_)),
                charged_or_unknown
            );
            assert_eq!(game.ready, !charged_or_unknown);
        }
        v.equipment.items[0].charges = Some(1);
        assert_eq!(pack_detail(&v, &i), "1 charge");
    }

    #[test]
    fn ring_details_never_display_internal_keys() {
        let (mut v, mut i) = carried();
        i.portable_light = None;
        i.class = ItemClass::Ring;
        i.name = "Ring of Sustain Strength".into();
        i.model = ItemModel::Ring;
        let field = |id: &str, value| DiagnosticField {
            id: id.into(),
            name: id.into(),
            value,
        };
        let label = |id: &str, text: &str| field(id, DiagnosticValue::Text { value: text.into() });
        let sustain = CombatTraceStep {
            id: "sustain_attribute".into(),
            name: "Sustain attribute".into(),
            fields: vec![
                label("scope", "always"),
                field(
                    "attribute",
                    DiagnosticValue::Content {
                        value: ContentRef {
                            id: "hidden.attribute".into(),
                            name: "Strength".into(),
                        },
                    },
                ),
            ],
        };
        let meal = CombatTraceStep {
            id: "add".into(),
            name: "Add".into(),
            fields: vec![
                label("scope", "always"),
                label("stat", "nutrition_rate_thirtieths"),
                field("value", DiagnosticValue::Signed { value: 30 }),
            ],
        };
        v.equipment.items[0].known_equipment = Some(EquipmentView {
            attack: None,
            modifiers: vec![sustain, meal],
        });
        assert_eq!(
            gear_lines(&v, &i),
            ["Protects Strength", "Food use +100% of normal"]
        );
    }

    #[test]
    fn skill_choices_show_the_disclosed_range_and_resource_cost() {
        let mut o = test_support::observation();
        let mut spell = test_support::ability("private.spark_key");
        spell.name = "Spark (small)".into();
        spell.reach = tor_protocol::AbilityReach::Sight { range: 7 };
        spell.cost = Some(tor_protocol::AbilityCost {
            resource: ContentRef {
                id: "private.mana_key".into(),
                name: "Mana".into(),
            },
            start: 3,
            resolution: 0,
        });
        spell.cooldown_remaining = 1;
        o.combat
            .as_mut()
            .unwrap()
            .own_stats
            .as_mut()
            .unwrap()
            .abilities
            .push(spell);
        let (name, detail) = skill(&crate::tests::observed_view(o), 0);
        assert_eq!(name, "Spark (small)");
        assert!(
            detail.contains("7 tiles") && detail.contains("3 Mana"),
            "{detail}"
        );
        assert!(detail.contains("Ready in 1 moment"));
        assert!(!detail.contains("private.") && !detail.contains("ticks"));
    }

    #[test]
    fn skills_preserve_names_but_translate_shared_action_notes() {
        let mut v = view();
        let mut a = test_support::ability("private.skill_key");
        a.name = "First Aid".into();
        a.weapon_selection = true;
        a.cooldown_remaining = 32;
        a.supply_costs.push(AbilitySupplyCost {
            supply: "private.bandage".into(),
            name: "Bandage".into(),
            quantity: 1,
            access: SupplyAccess::CarriedOrGroundTouch,
        });
        a.target_kind = AbilityTargetKind::SelfOrAlly;
        a.reach = tor_protocol::AbilityReach::SelfOrAlly {
            range: tor_protocol::AbilityAllyRange::Touch,
        };
        v.abilities = vec![Ability::project(&test_support::observation(), a)];
        let (name, detail) = skill(&v, 0);
        assert_eq!(name, "First Aid");
        assert_eq!(
            detail,
            "Ready in 32 moments · You or an adjacent ally · Needs 1 Bandage"
        );
        v.abilities[0].name = "First Aid (expert)".into();
        assert_eq!(skill(&v, 0).0, "First Aid (expert)");
        // Authored text can look like an appended cost. It stays part of the name.
        v.abilities[0].name = "First Aid (needs courage)".into();
        assert_eq!(skill(&v, 0).0, "First Aid (needs courage)");
    }

    #[test]
    fn skill_cost_timing_and_aim_hints_are_specific_to_the_disclosure() {
        use tor_protocol::{AbilityAllyRange, AbilityCost, AbilityReach};
        let mut v = view();
        let mut a = test_support::ability("signal");
        a.cost = Some(AbilityCost {
            resource: test_support::content("focus"),
            start: 2,
            resolution: 3,
        });
        a.target_kind = AbilityTargetKind::SelfOrAlly;
        a.reach = AbilityReach::SelfOrAlly {
            range: AbilityAllyRange::Sight { range: 4 },
        };
        v.abilities = vec![Ability::project(&test_support::observation(), a)];
        assert_eq!(
            skill(&v, 0).1,
            "2 Focus now + 3 on completion · You or an ally within 4 tiles"
        );
        v.abilities[0].cost.as_mut().unwrap().start = 0;
        assert!(skill(&v, 0).1.starts_with("3 Focus on completion"));
        v.abilities[0].cost = None;
        for (kind, reach, expected) in [
            (
                AbilityTargetKind::DirectionalRay,
                AbilityReach::Sight { range: 1 },
                "Aim within 1 tile",
            ),
            (
                AbilityTargetKind::DirectionalRay,
                AbilityReach::UntilObstruction,
                "Aim until blocked",
            ),
            (
                AbilityTargetKind::DirectionalProjectile,
                AbilityReach::Projectile,
                "Choose a projectile, then aim",
            ),
            (AbilityTargetKind::Actor, AbilityReach::Melee, "Melee reach"),
            (
                AbilityTargetKind::SelfStep,
                AbilityReach::SelfOnly,
                "Choose a step",
            ),
        ] {
            v.abilities[0].target = kind;
            v.abilities[0].reach = reach;
            assert_eq!(skill(&v, 0).1, expected);
        }
    }

    #[test]
    fn observed_effects_use_remaining_time_only_when_known() {
        let mut v = view();
        v.tick = 690;
        let effect = PublicEffectView {
            id: "effect.opaque".into(),
            observed_since: 682,
            expires_at: Some(720),
            delivery: EffectDelivery::Area,
            presentation: EffectPresentation::neutral(EffectAppearance::Cloud),
            cue: EffectCue::Neutral,
            segments: vec![vec![v.feet]],
            anchors: vec![],
        };
        v.public_effects = vec![
            effect.clone(),
            PublicEffectView {
                expires_at: None,
                ..effect
            },
        ];
        assert_eq!(effects(&v), ["Cloud · 30 moments left", "Cloud"]);
    }
}
