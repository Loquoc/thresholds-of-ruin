//! The compact status every client can show, from disclosed state only:
//! attributes and place, then health, resource pools, gold, hunger, time,
//! holds and the character's current combat state.
use crate::ClientState;
use tor_protocol::*;

/// Snapshot facts only: a client does not decrement world deadlines or infer
/// that an effect ended globally when it leaves this observer's disclosure.
pub fn public_effects_label(effects: &[PublicEffectView]) -> Option<String> {
    if effects.is_empty() {
        return None;
    }
    let mut labels: Vec<_> = effects
        .iter()
        .take(3)
        .map(|effect| {
            let lifetime = effect.expires_at.map_or_else(
                || "while observed".into(),
                |tick| format!("expires T:{tick}"),
            );
            format!(
                "{}{} ({lifetime})",
                crate::narration::effect_visual_label(effect.presentation.visual),
                crate::narration::effect_appearance_label(effect.presentation.form)
            )
        })
        .collect();
    if effects.len() > 3 {
        labels.push(format!("+{} more", effects.len() - 3));
    }
    Some(format!("Effects:{}", labels.join(", ")))
}

fn place_name(o: &Observation) -> Option<&str> {
    o.places
        .iter()
        .filter_map(|place| {
            o.visible_cells
                .iter()
                .filter(|c| c.key == place.key)
                .map(|c| {
                    let d = c.position;
                    (d.x - o.position.x).pow(2) + (d.y - o.position.y).pow(2)
                })
                .min()
                .map(|distance| (distance, place.name.as_str()))
        })
        .min()
        .map(|(_, name)| name)
}

fn sequence_label(combat: &CombatView) -> Option<String> {
    let sequence = combat.sequence.as_ref()?;
    Some(format!(
        "{}:{}/{} Next:{} Cancel:{}",
        if combat.preparation_active {
            "Sequence"
        } else {
            "Sequence paused"
        },
        sequence.completed,
        sequence.total,
        sequence.next_strike_remaining,
        sequence.cancel_recovery_remaining
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HungerWarning {
    Starving,
    Fainting,
}

impl HungerWarning {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Starving => "Starving",
            Self::Fainting => "Fainting",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Starving => "You are starving.",
            Self::Fainting => "You are fainting from hunger.",
        }
    }
}

/// Use current disclosed facts, never a prior event or a generic input pause.
pub fn hunger_warning(observation: &Observation) -> Option<HungerWarning> {
    let combat = observation
        .combat
        .as_ref()
        .filter(|combat| !combat.dead && !combat.terminal)?;
    let stats = combat.own_stats.as_ref()?;
    let NutritionView::Required {
        hunger, fainting, ..
    } = stats.nutrition
    else {
        return None;
    };
    if fainting {
        Some(HungerWarning::Fainting)
    } else {
        (hunger == Hunger::Empty).then_some(HungerWarning::Starving)
    }
}

/// Two rows of status fields separated by two spaces. Client activities,
/// such as a run, follow travel and precede the wizard marker.
pub fn lines(state: &ClientState, activities: &[&str]) -> [String; 2] {
    lines_with_goal(state, activities, true)
}

/// Render status fields; omit the goal when the frontend gives it a separate row.
pub fn lines_with_goal(
    state: &ClientState,
    activities: &[&str],
    include_goal: bool,
) -> [String; 2] {
    let o = &state.state().observation;
    let me = o
        .visible_actors
        .iter()
        .find(|a| a.id == o.self_target && !a.name.trim().is_empty())
        .map(|a| a.name.as_str());
    let mut first = Vec::new();
    if let Some(level) = &o.level_name {
        first.push(level.clone());
    }
    if let Some(stats) = o
        .combat
        .as_ref()
        .and_then(|combat| combat.own_stats.as_ref())
    {
        let a = &stats.attributes;
        first.push(format!(
            "Str:{} Spd:{} Int:{} Wil:{} Awr:{} Pre:{} HD:{}",
            a.strength,
            a.speed,
            a.intellect,
            a.willpower,
            a.awareness,
            a.presence,
            stats.hit_dice.total,
        ));
    }
    if let Some(place) = place_name(o).or(me) {
        first.push(place.to_owned());
    }
    let mut first = first.join("  ");
    if let Some(goal) = o
        .combat
        .as_ref()
        .and_then(|c| c.goal.as_ref())
        .filter(|_| include_goal)
    {
        if !first.is_empty() {
            first.push_str("   ");
        }
        first.push_str(&crate::narration::goal_text(
            &goal.segments,
            &crate::narration::neutral_control_name,
        ));
    }
    let mut second = Vec::new();
    if let Some(combat) = &o.combat {
        second.push(format!("HP:{}({})", combat.hp, combat.max_hp));
        if let Some(stats) = &combat.own_stats {
            for resource in &stats.resources {
                let label = match resource.resource.id.as_str() {
                    "stamina" => "Stm",
                    "focus" => "Foc",
                    "mana" => "Mana",
                    _ => resource.resource.name.as_str(),
                };
                let mut pool = format!("{label}:{}/{}", resource.balance, resource.maximum);
                if resource.reserved > 0 {
                    pool.push_str(&format!("[-{}]", resource.reserved));
                }
                second.push(pool);
            }
        }
    }
    // Currency is a disclosed typed capability, never inferred from appearance.
    // Sum in u128: the bounded inventory can contain several full u64 stacks.
    let gold: u128 = o
        .inventory
        .iter()
        .filter(|item| item.known_currency == Some(CurrencyKind::Gold))
        .map(|item| u128::from(item.quantity))
        .sum();
    second.push(format!("Gold:{gold}"));
    if let Some(warning) = hunger_warning(o) {
        second.push(warning.label().into());
    } else if let Some(NutritionView::Required { hunger, .. }) = o
        .combat
        .as_ref()
        .and_then(|combat| combat.own_stats.as_ref())
        .map(|stats| stats.nutrition)
    {
        second.push(crate::stats::hunger_label(hunger).into());
    }
    second.push(format!("T:{}", o.tick));
    if let Some(effects) = public_effects_label(&o.public_effects) {
        second.push(effects);
    }
    if !o.linked_holds.is_empty() {
        second.push(format!("Held:{}", o.linked_holds.len()));
    }
    if let Some(combat) = &o.combat {
        if combat.dead {
            second.push("Dead".into());
        } else if combat.victory {
            second.push("Victorious".into());
            if !combat.terminal {
                second.extend(sequence_label(combat));
            }
        } else if let Some(sequence) = sequence_label(combat) {
            second.push(sequence);
        } else if combat.preparation_remaining.is_some() {
            second.push(
                if combat.preparation_active {
                    "Attacking"
                } else {
                    "Attack paused"
                }
                .into(),
            );
        }
    }
    if state
        .travel()
        .is_some_and(|t| t.phase == TravelPhase::Active)
    {
        second.push("Travelling".into());
    }
    second.extend(activities.iter().map(|activity| (*activity).to_string()));
    if state.state().wizard_game {
        second.push("Wizard".into());
    }
    [first, second.join("  ")]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(observation: Observation, wizard: bool) -> ClientState {
        let snapshot: Snapshot = serde_json::from_value(serde_json::json!({
            "readiness": {"revision": "0", "admission": true, "resume": [], "cancel": []},
            "context": StreamContext { stream: StreamId("status".into()), epoch: 0 },
            "actor": observation.actor, "branch": "play",
            "cursor": {"sequence": "0", "tick": observation.tick.to_string()},
            "has_control": true, "intentions": [], "history": {"entries": [], "older_before": null},
            "state": {"snapshot": "status-picture", "wizard_game": wizard, "revision": "0", "observation": observation},
        }))
        .unwrap();
        ClientState::from_snapshot(snapshot).unwrap()
    }

    #[test]
    fn live_rows_keep_health_readable_during_routine_recovery() {
        let mut observation = crate::test_support::observation();
        observation.tick = 42;
        observation.combat.as_mut().unwrap().recovery_remaining = 37;
        let [_, second] = lines(&state(observation, false), &[]);
        assert_eq!(second, "HP:12(12)  Gold:0  T:42");
    }

    #[test]
    fn rows_show_health_gold_and_time_with_activities_before_the_wizard_marker() {
        let mut observation = crate::test_support::observation();
        observation.tick = 42;
        let [first, second] = lines(&state(observation.clone(), false), &["Running"]);
        assert!(first.starts_with("Str:"), "{first}");
        assert_eq!(second, "HP:12(12)  Gold:0  T:42  Running");
        let [_, second] = lines(&state(observation, true), &["Running"]);
        assert_eq!(second, "HP:12(12)  Gold:0  T:42  Running  Wizard");
    }
}

#[cfg(test)]
mod public_effect_tests {
    use super::*;

    #[test]
    fn public_effect_status_describes_server_deadline_without_inventing_permanence() {
        let mut effect = PublicEffectView {
            id: "a".repeat(40),
            observed_since: 5,
            expires_at: Some(20),
            presentation: tor_protocol::EffectPresentation {
                visual: tor_protocol::EffectVisual::Flame,
                ..tor_protocol::EffectPresentation::neutral(EffectAppearance::Cloud)
            },
            cue: EffectCue::Fire,
            delivery: EffectDelivery::Area,
            anchors: vec![EffectAnchor {
                key: "b".repeat(40),
                position: Position { x: 0, y: 0, z: 0 },
            }],
            segments: vec![vec![Position { x: 0, y: 0, z: 0 }]],
        };
        assert_eq!(
            public_effects_label(&[effect.clone()]),
            Some("Effects:fiery cloud (expires T:20)".into())
        );
        effect.expires_at = None;
        assert_eq!(
            public_effects_label(&[effect]),
            Some("Effects:fiery cloud (while observed)".into())
        );
        assert_eq!(public_effects_label(&[]), None);
    }
}
