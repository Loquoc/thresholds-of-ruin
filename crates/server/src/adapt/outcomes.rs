//! Event-time narration inputs, projected without building a display picture.
//!
//! Scene iteration deliberately matches `observation`: portal copies and cosmetic
//! names keep their canonical order. The caller applies attachment-role policy
//! before capturing outcomes, just as it does for a complete observation.
use super::*;

#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct OutcomeWork {
    disclosed_cells: usize,
    item_rows: usize,
    object_rows: usize,
    actor_rows: usize,
    location_lookups: usize,
    emitted_rows: usize,
}

#[cfg(test)]
thread_local! {
    static OUTCOME_WORK: std::cell::Cell<OutcomeWork> = const {
        std::cell::Cell::new(OutcomeWork {
            disclosed_cells: 0, item_rows: 0, object_rows: 0, actor_rows: 0,
            location_lookups: 0, emitted_rows: 0,
        })
    };
}

#[cfg(test)]
fn record_work(update: impl FnOnce(&mut OutcomeWork)) {
    OUTCOME_WORK.with(|counter| {
        let mut work = counter.get();
        update(&mut work);
        counter.set(work);
    });
}

/// Per-call grouping of already-projected rows, not a disclosure cache. Each
/// group retains input order; scene occurrences (including portal copies) still
/// select and emit rows only after the location-and-frame disclosure gate.
#[derive(Default)]
struct LocationRows<'a> {
    items: std::collections::BTreeMap<w::Location, Vec<&'a s::GroundItemView>>,
    objects: std::collections::BTreeMap<w::Location, Vec<&'a s::perception::ApparentObjectView>>,
    actors: std::collections::BTreeMap<w::Location, Vec<&'a s::ActorView>>,
}

impl<'a> LocationRows<'a> {
    fn new(view: &'a s::Observation) -> Self {
        let mut rows = Self::default();
        for item in &view.ground_items {
            #[cfg(test)]
            record_work(|work| work.item_rows += 1);
            rows.items.entry(item.location).or_default().push(item);
        }
        for object in &view.apparent_objects {
            #[cfg(test)]
            record_work(|work| work.object_rows += 1);
            rows.objects
                .entry(object.location)
                .or_default()
                .push(object);
        }
        for actor in &view.visible_actors {
            #[cfg(test)]
            record_work(|work| work.actor_rows += 1);
            rows.actors.entry(actor.location).or_default().push(actor);
        }
        rows
    }
}

#[cfg(test)]
pub(crate) fn outcome_observation(
    view: &s::Observation,
    scene: &[w::SightCell],
    salt: &str,
    ready: bool,
    targets: &crate::wire_adapter::TargetScope,
) -> p::OutcomeObservation {
    let mut keys = CellKeys::fresh(salt, view.actor.0);
    outcome_observation_keyed(view, scene, &mut keys, ready, targets, |_| {
        p::OutcomeCompletionName::Observation
    })
}

/// Outcome facts, taking cell keys from an observer's key memo.
pub(crate) fn outcome_observation_keyed(
    view: &s::Observation,
    scene: &[w::SightCell],
    keys: &mut CellKeys,
    ready: bool,
    targets: &crate::wire_adapter::TargetScope,
    completion_name: impl Fn(&s::ItemCompletionView) -> p::OutcomeCompletionName,
) -> p::OutcomeObservation {
    assert_eq!(
        keys.actor(),
        view.actor.0,
        "cell keys belong to the observer"
    );
    let salt = keys.salt().to_owned();
    let salt = salt.as_str();
    let effect_anchors = effect_frame_anchors(view, scene, keys);
    let disclosed: std::collections::BTreeMap<_, _> = view
        .visible_cells
        .iter()
        .map(|visible| ((visible.location, visible.frame), visible))
        .collect();
    let mut visible_cells = Vec::new();
    let mut ground_items = Vec::new();
    // Lookup physical facts once; existing projected rows own the target handles.
    let charges: std::collections::BTreeMap<_, _> =
        view.remembered_charge_facts.iter().copied().collect();
    let mut underfoot = p::OutcomeUnderfoot::default();
    let mut underfoot_cell_seen = false;
    let mut visible_actors = Vec::new();
    // Do not scan or allocate groups when no scene occurrence is authorized.
    let mut location_rows = None;
    for cell in scene {
        let Some(&visible) = disclosed.get(&(cell.location, cell.rotation)) else {
            continue;
        };
        #[cfg(test)]
        record_work(|work| work.disclosed_cells += 1);
        let rows = location_rows.get_or_insert_with(|| LocationRows::new(view));
        let at_feet = cell.offset == (w::Position { x: 0, y: 0, z: 0 });
        if at_feet && !underfoot_cell_seen {
            underfoot_cell_seen = true;
            underfoot.feature =
                if let Some(value) = &visible.object_presentation {
                    Some(p::OutcomeUnderfootFeature::Object {
                        name: p::OutcomeUnderfootItem::from_label(&ground_name(Some(value), ""), 1)
                            .name,
                    })
                } else if view.exits.iter().any(|exit| {
                    exit.location == cell.location && exit.direction == w::Direction::Down
                }) {
                    Some(p::OutcomeUnderfootFeature::StairsDown)
                } else if view.exits.iter().any(|exit| {
                    exit.location == cell.location && exit.direction == w::Direction::Up
                }) {
                    Some(p::OutcomeUnderfootFeature::StairsUp)
                } else {
                    None
                };
        }
        visible_cells.push(p::OutcomeCell {
            key: keys.key(cell.location),
            wall: visible.wall,
            door: visible.door.map(|door| p::OutcomeDoor {
                position: p::Position {
                    x: cell.offset.x,
                    y: cell.offset.y,
                    z: cell.offset.z,
                },
                id: targets.door(door.id),
                open: door.open,
                name: door_appearance(visible.door_secret).0.into(),
            }),
            trap: visible.trap.as_ref().map(|trap| p::OutcomeTrap {
                id: targets.trap(trap.id),
                family: trap.family.map(trap_family),
            }),
        });
        #[cfg(test)]
        record_work(|work| work.location_lookups += 3);
        for item in rows.items.get(&cell.location).into_iter().flatten() {
            #[cfg(test)]
            record_work(|work| work.emitted_rows += 1);
            let label = ground_item_label(item, charges.get(&item.id).copied());
            if at_feet {
                underfoot
                    .items
                    .push(p::OutcomeUnderfootItem::from_label(&label, item.quantity));
            }
            ground_items.push(p::OutcomeGroundName {
                id: targets.item(item.id),
                name: label,
            });
        }
        for object in rows.objects.get(&cell.location).into_iter().flatten() {
            #[cfg(test)]
            record_work(|work| work.emitted_rows += 1);
            let label = ground_name(object.presentation.as_ref(), &object.appearance.name);
            if at_feet {
                underfoot
                    .items
                    .push(p::OutcomeUnderfootItem::from_label(&label, 1));
            }
            ground_items.push(p::OutcomeGroundName {
                id: targets.apparent_object(object.subject),
                name: label,
            });
        }
        for actor in rows.actors.get(&cell.location).into_iter().flatten() {
            #[cfg(test)]
            record_work(|work| work.emitted_rows += 1);
            visible_actors.push(p::OutcomeActorName {
                asset: actor.presentation.as_ref().map_or_else(
                    || actor.asset.clone(),
                    |value| value.asset.as_deref().map(str::to_owned),
                ),
                position: p::Position {
                    x: cell.offset.x,
                    y: cell.offset.y,
                    z: cell.offset.z,
                },
                id: targets.actor_reference(
                    actor.id,
                    actor
                        .disclosure
                        .reference()
                        .expect("selectable actor disclosure"),
                ),
                name: actor
                    .presentation
                    .as_ref()
                    .map_or_else(|| actor.name.clone(), |value| value.name.to_string()),
            });
        }
        if cell.location == view.location && cell.offset != (w::Position { x: 0, y: 0, z: 0 }) {
            visible_actors.push(p::OutcomeActorName {
                asset: view.asset.clone(),
                position: p::Position {
                    x: cell.offset.x,
                    y: cell.offset.y,
                    z: cell.offset.z,
                },
                id: targets.actor(view.actor),
                name: String::new(),
            });
        }
    }
    p::OutcomeObservation {
        self_target: targets.actor(view.actor),
        tick: view.tick,
        ready,
        visible_cells,
        visible_actors,
        ground_items,
        underfoot,
        inventory: view
            .inventory
            .iter()
            .map(|item| p::OutcomeItemName {
                id: targets.item(item.id),
                name: carried_item_label(item, charges.get(&item.id).copied()),
            })
            .collect(),
        motion: view.motion.as_ref().map(|motion| p::OutcomeMotion {
            displaced: motion.displaced,
            impacted: motion.impacted,
        }),
        interactions: view
            .interactions
            .as_ref()
            .map(|interaction| p::OutcomeInteractions {
                completed: interaction
                    .completed
                    .iter()
                    .map(|completion| p::OutcomeItemCompletion {
                        action: crate::wire_adapter::encode_action(
                            &recorded_action(completion.work.action())
                                .expect("completed item action"),
                            targets,
                        ),
                        name: completion_name(completion),
                    })
                    .collect(),
                refused: interaction
                    .refused
                    .iter()
                    .map(|refusal| p::ItemRefusalView {
                        action: crate::wire_adapter::encode_action(
                            &recorded_action(refusal.work.action()).expect("refused item action"),
                            targets,
                        ),
                        reason: match refusal.reason {
                            s::ItemRefusal::TooWeak => p::ItemRefusalReason::TooWeak,
                        },
                    })
                    .collect(),
                curse_blocked: interaction
                    .curse_blocked
                    .iter()
                    .map(|item| targets.item(*item))
                    .collect(),
            }),
        combat: view.combat.as_ref().map(|combat| p::OutcomeCombat {
            status: p::OutcomeStatusFacts {
                hp: combat.hp,
                max_hp: combat.max_hp,
                dead: combat.dead,
                victory: combat.victory,
                terminal: combat.terminal,
                sequence: combat.sequence.as_ref().map(|sequence| p::SequenceView {
                    completed: sequence.completed,
                    total: sequence.total,
                    next_strike_remaining: sequence.next_strike_remaining,
                    cancel_recovery_remaining: sequence.cancel_recovery_remaining,
                }),
                preparation_remaining: combat.preparation_remaining,
                preparation_active: combat.preparation_active,
                recovery_remaining: combat.recovery_remaining,
            },
            abilities: combat
                .own_stats
                .as_ref()
                .map(|facts| {
                    facts
                        .abilities()
                        .iter()
                        .filter_map(|id| facts.rules().ability(id))
                        .map(|ability| p::OutcomeAbility {
                            id: ability.id.to_string(),
                            basic_attack: ability.basic_attack,
                        })
                        .collect()
                })
                .unwrap_or_default(),
            public_plan: combat
                .public_plan
                .as_deref()
                .map(|record| crate::public_plan_view::view(record, salt, view.actor)),
            actors: combat
                .actors
                .iter()
                .map(|&(id, hostile, allied, injury)| p::CombatActorView {
                    actor: targets.actor(id),
                    hostile,
                    allied,
                    injury: injury_view(injury),
                })
                .collect(),
            events: combat
                .events
                .iter()
                .cloned()
                .filter_map(|event| {
                    combat_event_projection(
                        event,
                        targets,
                        &effect_anchors,
                        CombatProjection::Outcome,
                    )
                })
                .collect(),
            goal: combat
                .goal
                .as_ref()
                .and_then(|goal| crate::adapt::message_segments(&goal.segments)),
        }),
    }
}

fn carried_item_label(item: &s::ItemView, charges: Option<u16>) -> p::OutcomeName {
    p::OutcomeName::physical(item.name.clone(), item_knowledge(item.knowledge), charges)
}

fn ground_item_label(item: &s::GroundItemView, charges: Option<u16>) -> p::OutcomeName {
    if item.presentation.is_some() {
        ground_name(item.presentation.as_ref(), &item.name)
    } else {
        p::OutcomeName::physical(
            item.name.clone(),
            item_knowledge(item.knowledge),
            if item.identified { charges } else { None },
        )
    }
}

pub(crate) fn prepared_operand_label(
    game: &s::Game,
    owner: s::ActorId,
    item: s::ItemId,
) -> Option<p::OutcomeName> {
    let (name, knowledge, remembered_charges) = game.carried_operand_label(owner, item)?;
    Some(p::OutcomeName::physical(
        name.to_owned(),
        item_knowledge(knowledge),
        remembered_charges,
    ))
}

pub(crate) fn transfer_label(
    view: &s::Observation,
    event: &crate::journal::Event,
) -> Option<p::OutcomeName> {
    use crate::journal::Event;
    let charge = |id| {
        view.remembered_charge_facts
            .iter()
            .find_map(|&(item, charges)| (item == id).then_some(charges))
    };
    match *event {
        Event::Taken { result, .. } => view
            .inventory
            .iter()
            .find(|item| item.id.0 == result)
            .map(|item| carried_item_label(item, charge(item.id))),
        Event::Dropped { result, .. } => view
            .ground_items
            .iter()
            .find(|item| item.id.0 == result)
            .map(|item| ground_item_label(item, charge(item.id))),
        _ => None,
    }
}

pub(crate) fn singular_landing_label(view: &s::Observation) -> Option<(p::OutcomeName, u64)> {
    let mut at_feet = view
        .ground_items
        .iter()
        .filter(|row| row.location == view.location);
    let item = at_feet.next()?;
    if at_feet.next().is_some()
        || view
            .apparent_objects
            .iter()
            .any(|row| row.location == view.location)
    {
        return None;
    }
    let charges = view
        .remembered_charge_facts
        .iter()
        .find_map(|&(id, charges)| (id == item.id).then_some(charges));
    Some((ground_item_label(item, charges), item.quantity))
}

pub(crate) fn recorded_item_line(
    event: &p::Event,
    kind: crate::engine::ItemPresentationKind,
    label: &p::OutcomeName,
) -> Option<String> {
    use crate::engine::ItemPresentationKind;
    if let (ItemPresentationKind::Operand, p::Event::ItemStarted { action }) = (kind, event) {
        let (work, _) = p::ItemWorkKind::from_action(action)?;
        let line = work.begin_line(&label.item_label());
        return p::valid_history_narration_line(&line).then_some(line);
    }
    let (verb, quantity) = match (kind, event) {
        (ItemPresentationKind::Operand, p::Event::Taken { quantity, .. }) => {
            ("You pick up".to_owned(), *quantity)
        }
        (ItemPresentationKind::Operand, p::Event::Dropped { quantity, .. }) => {
            ("You drop".to_owned(), *quantity)
        }
        (ItemPresentationKind::Landing { quantity }, p::Event::Moved { direction }) => (
            format!("You move {}. You notice", p::direction_name(*direction)),
            quantity,
        ),
        _ => return None,
    };
    let name = p::disclosed_item_name(label.bare_name(), label.knowledge.unwrap_or_default(), None);
    let object = if quantity == 1 {
        format!("the {name}")
    } else {
        format!("{quantity} x {name}")
    };
    let object = p::annotate_last_known_charges(object, label.last_known_charges);
    let line = format!("{verb} {object}.");
    p::valid_history_narration_line(&line).then_some(line)
}

fn ground_name(
    presentation: Option<&s::appearance_catalog::ObjectPresentation>,
    item_name: &str,
) -> p::OutcomeName {
    match presentation {
        Some(value) if value.name.trim().is_empty() => p::OutcomeName {
            knowledge: None,
            last_known_charges: None,
            text: String::new(),
            fallback: match value.kind {
                s::appearance_catalog::ObjectPresentationKind::Item { .. } => {
                    p::OutcomeNameFallback::Object
                }
                s::appearance_catalog::ObjectPresentationKind::Stairs => {
                    p::OutcomeNameFallback::Stairs
                }
            },
        },
        Some(value) => p::OutcomeName {
            knowledge: None,
            last_known_charges: None,
            text: value.name.to_string(),
            fallback: p::OutcomeNameFallback::Item,
        },
        None => p::OutcomeName {
            knowledge: None,
            last_known_charges: None,
            text: item_name.into(),
            fallback: p::OutcomeNameFallback::Item,
        },
    }
}

/// Match the full-view underfoot label without exposing item identity or class.
#[cfg(test)]
#[path = "outcomes_work_tests.rs"]
mod work_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_narration_inputs_match_full_projection_with_cosmetics_and_receipts() {
        let mut game = s::Game::two_room_in_stone(42, crate::engine::diagnostic_content().unwrap());
        let actor = game
            .spawn_actor(
                w::Location {
                    region: w::RegionId(1),
                    position: w::Position { x: 1, y: 1, z: 0 },
                },
                std::num::NonZeroU64::new(100).unwrap(),
            )
            .unwrap();
        let (mut view, scene) = game.observe_scene(actor).unwrap();
        let targets = crate::wire_adapter::TargetScope::new(uuid::Uuid::from_u128(7), actor);
        let assert_projection = |view: &s::Observation, ready| {
            let compact = outcome_observation(view, &scene, "fixture-salt", ready, &targets);
            let full = observation(
                view.clone(),
                &scene,
                "fixture-salt",
                ready,
                &|_| [None, None, None],
                &targets,
            );
            assert_eq!(compact, p::OutcomeObservation::from(&full));
        };
        assert_projection(&view, true);
        let subject = s::ActorId(900);
        view.visible_actors.push(s::ActorView {
            airborne: false,
            id: subject,
            location: view.location,
            disclosure: s::perception::ActorDisclosure::Creature,
            name: "actual creature".into(),
            asset: Some("hidden.actual.creature".into()),
            gender: None,
            worn: Vec::new(),
            presentation: Some(s::appearance_catalog::CreaturePresentation {
                name: "apparent creature".into(),
                asset: Some("creature.dragon.fantastic.jabberwock".into()),
                seed: 3,
            }),
        });
        view.apparent_objects
            .push(s::perception::ApparentObjectView {
                subject,
                location: view.location,
                appearance: s::perception::GuiseAppearance {
                    name: "actual object".into(),
                    description: "not narrated".into(),
                    class: s::ItemClass::Misc,
                    asset: None,
                },
                presentation: Some(s::appearance_catalog::ObjectPresentation {
                    name: "".into(),
                    asset: None,
                    kind: s::appearance_catalog::ObjectPresentationKind::Stairs,
                }),
            });
        view.combat = Some(s::combat::CombatView {
            own_stats: None,
            public_plan: None,
            hp: 7,
            max_hp: 10,
            preparation_remaining: Some(20),
            preparation_active: true,
            recovery_remaining: 30,
            sequence: None,
            actors: vec![(subject, true, false, s::combat::Injury::Wounded)],
            events: vec![s::combat::DisclosedCombatEvent::Ability {
                caster: Some(actor),
                caster_reference: Some(s::perception::ActorReferenceKind::Creature),
                target: Some(subject),
                target_reference: Some(s::perception::ActorReferenceKind::Creature),
                id: s::content_ids::AbilityId::new("fixture_strike").unwrap(),
                name: "Fixture Strike".into(),
                outcome: s::abilities::OutcomeStatus::Miss,
                strike: Some(1),
                prose: None,
            }],
            goal: Some(s::scripting::Goal {
                segments: vec![s::scripting::MessageSegment::Text("Climb out.".into())],
                cell: Some(view.location),
            }),
            victory: false,
            dead: false,
            terminal: false,
        });
        view.combat
            .as_mut()
            .unwrap()
            .events
            .push(s::combat::DisclosedCombatEvent::Effect {
                caster: Some(actor),
                caster_reference: Some(s::perception::ActorReferenceKind::Creature),
                ability: Some((
                    s::content_ids::AbilityId::new("fixture_strike").unwrap(),
                    "Fixture Strike".into(),
                )),
                tick: view.tick,
                timing: s::combat::EffectTiming::Instant,
                appearance: s::combat::EffectAppearance::Flash,
                object: None,
                visual: s::rules::EffectVisual::Neutral,
                style: None,
                delivery: s::combat::EffectDelivery::Target,
                cue: s::combat::EffectCue::Physical,
                segments: vec![vec![w::Position { x: 0, y: 0, z: 0 }]],
            });
        assert_projection(&view, false);
        let full = observation(
            view.clone(),
            &scene,
            "fixture-salt",
            false,
            &|_| [None, None, None],
            &targets,
        );
        let p::CombatEventView::Effect { anchors, .. } =
            full.combat.as_ref().unwrap().events.last().unwrap()
        else {
            panic!("spatial effect missing");
        };
        assert!(!anchors.is_empty());
        for anchor in anchors {
            assert!(full
                .visible_cells
                .iter()
                .any(|cell| cell.position == anchor.position && cell.key == anchor.key));
        }
        let compact = outcome_observation(&view, &scene, "fixture-salt", false, &targets);
        let disclosed = compact
            .visible_actors
            .iter()
            .find(|actor| actor.name == "apparent creature")
            .unwrap();
        assert_eq!(
            disclosed.asset.as_deref(),
            Some("creature.dragon.fantastic.jabberwock")
        );
        assert!(compact
            .visible_actors
            .iter()
            .all(|actor| actor.asset.as_deref() != Some("hidden.actual.creature")));
        // An explicit anonymous presentation must not fall back to the body's
        // actual asset, even when its visible name is also absent.
        view.visible_actors
            .last_mut()
            .unwrap()
            .presentation
            .as_mut()
            .unwrap()
            .asset = None;
        assert_projection(&view, false);
        let compact = outcome_observation(&view, &scene, "fixture-salt", false, &targets);
        assert!(compact
            .visible_actors
            .iter()
            .all(|actor| actor.asset.as_deref() != Some("hidden.actual.creature")));
    }
}
