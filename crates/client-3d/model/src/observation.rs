//! A renderer-independent projection of disclosed client state.
use crate::appearance::surface_for_asset;
use crate::{
    creature_model, item_model, object_model, wearing, CreatureModel, ItemModel, ItemSurface,
    Wearing,
};
use std::collections::{BTreeMap, HashSet};
use tor_client_common::{ClientState, Palette};
use tor_protocol::*;

/// One creature in view.
#[derive(Clone)]
pub struct Actor {
    pub airborne: bool,
    pub appearance_seed: Option<AppearanceSeed>,
    /// Assigned to a disclosed real body. Absent is not an explicit Neither.
    pub gender: Option<AppearanceGender>,
    pub model: CreatureModel,
    /// Disclosed visible equipment, including the observer’s own known held slots.
    /// Empty when none is disclosed.
    pub wearing: Wearing,
    /// The same equipment as names, for describing the creature.
    pub attire: tor_client_common::narration::Attire,
    pub id: ActorTarget,
    pub name: String,
    pub description: String,
    pub position: Position,
    pub hostile: bool,
    pub injury: Option<Injury>,
    pub is_self: bool,
}

/// Use the same representative cell for a body and its vertical aliases.
pub fn body_anchor(actor: &Actor, occupied: &HashSet<(ActorTarget, Position)>) -> Position {
    let mut at = actor.position;
    while let Some(z) = at.z.checked_sub(1) {
        let below = Position { z, ..at };
        if !occupied.contains(&(actor.id, below)) {
            break;
        }
        at = below;
    }
    at
}

/// Everything the window draws, in the observer frame of this moment.
///
/// Build with [`view`] from validated shared state. Geometry belongs to the
/// retained picture; control/readiness may be newer live authority. Use `shown`
/// to pin player selections, and let the connection owner revalidate them.
#[derive(Clone)]
pub struct View {
    /// Complete selection context, not merely the picture's revision number.
    pub shown: ReplyContext,
    pub context: StreamContext,
    pub branch: BranchId,
    /// Stream sequence of the geometry in this view, not the live selection cursor.
    pub picture_sequence: u64,
    /// The displayed geometry covers the latest visually changing outcome.
    pub picture_current: bool,
    pub feet: Position,
    pub visible: Vec<CellView>,
    /// Disclosed cross-plane scenery, separate from the physical map and its memory.
    pub echoes: Vec<PlaneEcho>,
    pub has_planes: bool,
    /// Disclosed atmospheric defaults and procedural decoration rules for the
    /// observer's current area, when authored.
    pub atmosphere: Option<AtmosphereView>,
    /// Bounded table of distinct area styles referenced by `CellView::style`.
    pub cell_styles: Vec<AtmosphereView>,
    /// Palette-resolved sampled cell art; never used for navigation or collision.
    pub object_models: std::collections::BTreeMap<Position, ItemModel>,
    /// Remembered cells aligned to this frame that are not currently seen.
    pub memory: Vec<RememberedMapCell>,
    pub actors: Vec<Actor>,
    /// Distinct non-placeholder creature archetypes currently approved by the palette.
    pub palette_creatures: Vec<CreatureModel>,
    pub items: Vec<GroundItem>,
    pub inventory: Vec<Carried>,
    pub equipment: crate::Equipment,
    /// Holds on the character it may try to escape, labelled by holder.
    pub holds: Vec<tor_client_common::holds::HoldChoice>,
    /// Granted abilities beyond the basic attack, in the server's order.
    pub abilities: Vec<Ability>,
    /// Carried items the server's pending identification choice accepts;
    /// `None` when no choice is waiting.
    pub identify: Option<Vec<ItemTarget>>,
    /// One-shot lines attached by the transport to their outcome. Plain pictures carry none.
    pub narration: Vec<String>,
    /// The built-in perceptions among those lines, as facts.
    pub perceived: Vec<tor_protocol::Perceived>,
    /// The shared status rows: attributes and place, then health, pools,
    /// gold, hunger, time, holds and combat state.
    pub status: [String; 2],
    /// Structured owner-disclosed HUD facts (no string parsing required).
    pub hud: HudFacts,
    pub hp: Option<(u64, u64)>,
    /// Owner-disclosed attributes; absent when the server withholds own stats.
    pub attributes: Option<AttributeView>,
    pub has_control: bool,
    /// Whether a new action would be admitted now (no journey or work under way).
    pub can_act: bool,
    /// The latest retained history, oldest first, as "T:tick  what happened".
    pub history: Vec<String>,
    /// The detection charts disclosed so far, in catalog order.
    pub chart_kinds: Vec<tor_protocol::chart_pages::ChartKind>,
    /// Places the character knows, with where each name came from.
    pub places: Vec<PlaceView>,
    /// Whether the server offers to resume or cancel work now.
    pub can_resume: bool,
    pub can_cancel: bool,
    pub tick: u64,
    /// Changes whenever the server's state does; events belong to one revision.
    pub revision: u64,
    /// What the action this view follows did.
    pub events: Vec<Happening>,
    /// Confirmed work disclosed to the observer in this batch.
    pub work: Vec<crate::WorkCue>,
    /// Complete currently observed public effects. Absence is not proof of world expiry.
    pub public_effects: Vec<PublicEffectView>,
    /// What the update this view follows added to the shared beat timeline.
    pub activity: Activity,
    /// The current or most recent journey, as the server reports it.
    pub travel: Option<TravelStatus>,
}

/// One server-disclosed non-HP resource pool (e.g. Mana, Focus, Stamina).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResourcePool {
    pub id: String,
    pub name: String,
    pub balance: u32,
    pub maximum: u32,
    pub reserved: u32,
}

/// Structured owner-disclosed HUD facts derived directly from `Observation`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HudFacts {
    pub personal: crate::PersonalStatus,
    pub level_name: Option<String>,
    /// The plane in the observer's own words, including the mysterious
    /// description when its identity has not been learned.
    pub plane_description: Option<String>,
    pub place_name: Option<String>,
    pub goal: Option<String>,
    /// Unique visible or remembered goal on the observer's current floor.
    /// For orientation only. This grants no travel or interaction permission.
    pub goal_position: Option<Position>,
    pub gold: u128,
    pub resources: Vec<ResourcePool>,
    pub hunger_warning: Option<tor_client_common::status::HungerWarning>,
    pub sequence: Option<String>,
    pub attacking: Option<&'static str>,
    pub travelling: bool,
    pub dead: bool,
    pub victorious: bool,
    /// A scenario can explicitly continue after its victory condition.
    pub terminal: bool,
    pub wizard: bool,
}

impl HudFacts {
    pub fn finished(&self) -> bool {
        self.dead || self.terminal
    }
}

/// One update's contribution to the shared beat timeline, in its view's frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Activity {
    /// Changes whenever the network worker starts a new timeline.
    pub generation: u64,
    /// The disclosing update's tick; `None` for a picture without an update.
    pub tick: Option<u64>,
    /// Spans this update added or whose end it changed, by timeline index.
    pub spans: Vec<(usize, tor_client_common::compositor::ActorSpan)>,
}

/// Visual source evidence from the effect's own disclosed picture, not from
/// a later picture into which the effect may be folded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EffectSource {
    pub origin: Position,
    pub grips: [Option<ItemModel>; 2],
}

impl EffectSource {
    /// Bind a source only to its actual disclosed body anchor. An absent
    /// caster or a fragment beginning elsewhere cannot authorize the cue.
    pub fn from_picture(
        caster: Option<ActorTarget>,
        origin: Position,
        actors: &[Actor],
    ) -> Option<Self> {
        let caster = caster?;
        let actor = actors.iter().find(|actor| actor.id == caster)?;
        let occupied = actors
            .iter()
            .filter(|actor| actor.id == caster)
            .map(|actor| (actor.id, actor.position))
            .collect();
        if body_anchor(actor, &occupied) != origin {
            return None;
        }
        Some(Self {
            origin,
            grips: actor
                .wearing
                .held_grips()
                .map(|grip| grip.map(|(model, _)| model)),
        })
    }
}

/// Something seen to happen, from the combat events the server disclosed.
#[derive(Clone, Debug)]
pub enum Happening {
    /// Observer-safe geometry resolved by the server, in the accompanying view's frame.
    /// A segment boundary is a disclosure/topology boundary, never a drawable edge.
    Effect {
        caster: Option<ActorTarget>,
        /// Optional immutable visual evidence from this effect’s own picture.
        source: Option<EffectSource>,
        ability: Option<ContentRef>,
        tick: u64,
        timing: EffectTiming,
        presentation: tor_protocol::EffectPresentation,
        object_model: Option<crate::ItemModel>,
        delivery: EffectDelivery,
        cue: EffectCue,
        segments: Vec<Vec<Position>>,
    },
    Ability {
        caster: Option<ActorTarget>,
        target: Option<ActorTarget>,
        id: String,
        name: String,
        outcome: AbilityOutcome,
        /// Ordinal of the blow within a strike sequence.
        strike: Option<u16>,
    },
    Died(ActorTarget),
    /// Health or injury actually worsened between two comparable views.
    Hurt(ActorTarget),
}

/// An item lying in view.
#[derive(Clone)]
pub struct GroundItem {
    pub surface: ItemSurface,
    pub corpse_seed: Option<AppearanceSeed>,
    /// The disclosed body at death, never the living actor's current form.
    pub corpse_gender: Option<AppearanceGender>,
    pub model: ItemModel,
    pub corpse_model: CreatureModel,
    pub id: ItemTarget,
    pub name: String,
    pub class: ItemClass,
    pub quantity: u64,
    pub description: String,
    pub position: Position,
    pub reachable: bool,
}

/// A granted ability as the player chooses it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ability {
    pub id: String,
    /// Its name with cooldown and supply needs, as the shared label reads.
    pub label: String,
    pub target: AbilityTargetKind,
    /// Disclosed separately for menus that lay out name, reach and cost.
    pub name: String,
    pub reach: AbilityReach,
    pub cost: Option<AbilityCost>,
    pub cooldown_remaining: u64,
    pub supply_costs: Vec<AbilitySupplyCost>,
    /// Known sources in the same picture. Counts say nothing about private holds.
    pub supplies: Vec<tor_client_common::abilities::SupplyCandidate>,
    eligible_actors: Vec<ActorTarget>,
}
impl Ability {
    pub fn project(o: &Observation, ability: AbilityView) -> Self {
        use tor_client_common::abilities::{ability_label, supply_candidates, target_eligible};
        let supplies = if ability.supply_costs.is_empty() {
            Vec::new()
        } else {
            supply_candidates(o, &ability)
        };
        let others = match ability.target_kind {
            AbilityTargetKind::Actor | AbilityTargetKind::SelfOrAlly => o.visible_actors.as_slice(),
            _ => &[],
        };
        let eligible_actors = std::iter::once(o.self_target)
            .chain(others.iter().map(|actor| actor.id))
            .filter(|&id| target_eligible(o, &ability, id))
            .collect();
        Self {
            label: ability_label(&ability),
            id: ability.id,
            target: ability.target_kind,
            name: ability.name,
            reach: ability.reach,
            cost: ability.cost,
            cooldown_remaining: ability.cooldown_remaining,
            supply_costs: ability.supply_costs,
            supplies,
            eligible_actors,
        }
    }

    /// The disclosed relationship permits this choice. Only the server decides
    /// whether the target is in reach and the ability can take effect.
    pub fn accepts_actor(&self, id: ActorTarget) -> bool {
        self.eligible_actors.contains(&id)
    }
}

/// An item the character carries, with what can be done with it now.
#[derive(Clone)]
pub struct Carried {
    pub surface: ItemSurface,
    pub model: ItemModel,
    pub id: ItemTarget,
    pub name: String,
    pub class: ItemClass,
    pub quantity: u64,
    pub description: String,
    /// How it is worn or held, when equipped.
    pub equipped: Option<String>,
    pub can_equip: bool,
    pub drinkable: bool,
    pub portable_light: Option<PortableLightView>,
    pub edible: bool,
    pub readable: bool,
    /// How a zappable device is aimed, when it can be zapped now.
    pub device: Option<DeviceActivation>,
    /// Server-disclosed launcher range, when this item is a known projectile launcher.
    pub launch_range: Option<ProjectileRangeView>,
    /// Server-disclosed throw range, when this item has a known throw range.
    pub throw_range: Option<ProjectileRangeView>,
}

/// How much retained history the history screen shows.
pub const HISTORY_LINES: usize = 40;

const CHAPEL_GHOST: &str = "creature.undead.incorporeal.ghost.chapel";

/// The chapel publishes both descriptions of its Ethereal Plane. Keys are
/// opaque; neither whether the pilgrim knows its name nor any echo decides
/// the view. This is a choice of recipe for an already approved appearance.
fn observing_chapel_ethereal(plane: Option<&PlaneView>) -> bool {
    plane.is_some_and(|view| {
        matches!(
            view.plane.description.as_str(),
            "a grey, sourceless mist in which walls are only suggestions"
                | "the Border Ethereal, which lies against the waking world"
        )
    })
}

fn observed_creature(
    palette: &Palette,
    asset: Option<&str>,
    chapel_ethereal: bool,
) -> CreatureModel {
    let model = creature_model(palette, asset);
    if chapel_ethereal
        && model == CreatureModel::Ghost
        && asset.is_some_and(|key| {
            tor_protocol::livery::Livery::split_asset(key).map_or(key, |(base, _)| base)
                == CHAPEL_GHOST
        })
    {
        CreatureModel::SolidGhost
    } else {
        model
    }
}

#[cfg(test)]
#[test]
fn livery_keeps_chapel_ghost_optics_and_requires_palette_approval() {
    let mut palette = Palette::default();
    let asset = tor_protocol::livery::Livery::ROYAL
        .asset(CHAPEL_GHOST)
        .unwrap();
    assert_eq!(
        observed_creature(&palette, Some(&asset), true),
        CreatureModel::Placeholder
    );
    palette.apply(&tor_protocol::PaletteUpdate {
        revision: 1,
        body: tor_protocol::PaletteBody::Full {
            assets: [asset.clone()].into(),
        },
    });
    assert_eq!(
        observed_creature(&palette, Some(&asset), true),
        CreatureModel::SolidGhost
    );
    assert_eq!(
        observed_creature(&palette, Some(&asset), false),
        CreatureModel::Ghost
    );
}

/// Own inventory includes equipped devices that public worn appearance
/// intentionally omits. Resolve the real numeric socket against the disclosed
/// anatomy's slot order, not the inventory order or the translated label.
fn own_held_appearance(o: &Observation, palette: &Palette, wearing: &mut Wearing) {
    let Some(interactions) = &o.interactions else {
        return;
    };
    let slots = interactions
        .slots
        .iter()
        .enumerate()
        .filter(|(_, slot)| slot.id == "weapon");
    for (occurrence, (index, _)) in slots.take(wearing.weapons.len()).enumerate() {
        let Some(equipped) = interactions
            .inventory
            .iter()
            .find(|item| item.equipped_slot == Some(index as u16))
        else {
            continue;
        };
        let Some(item) = o.inventory.iter().find(|item| item.id == equipped.item) else {
            continue;
        };
        if matches!(item.class, ItemClass::Weapon | ItemClass::Wand) {
            let model = item_model(palette, item);
            wearing.weapons[occurrence] = Some(model);
            wearing.weapon_surfaces[occurrence] =
                surface_for_asset(palette, model, item.asset.as_deref());
        }
    }
}

/// Project a validated client state without querying the server or mutating it.
///
/// The living observer's primary body occurrence is placed first. Aligned map
/// memory fills positions not currently visible; it does not recreate actors or
/// action handles. Cosmetic recipes resolve only through the supplied palette.
pub fn view(state: &ClientState, palette: &Palette) -> View {
    let o = &state.state().observation;
    let chapel_ethereal = observing_chapel_ethereal(o.plane.as_ref());
    let hostile = |id| {
        o.combat
            .as_ref()
            .is_some_and(|c| c.actors.iter().any(|a| a.actor == id && a.hostile))
    };
    let mut actors: Vec<Actor> = o
        .visible_actors
        .iter()
        .map(|a| Actor {
            airborne: a.airborne,
            appearance_seed: a.appearance_seed,
            gender: a.gender,
            model: observed_creature(palette, a.asset.as_deref(), chapel_ethereal),
            wearing: Wearing {
                guard_livery: palette.livery(a.asset.as_deref()),
                ..wearing(palette, &a.worn)
            },
            attire: tor_client_common::narration::Attire::with_palette(&a.worn, palette),
            id: a.id,
            name: a.name.clone(),
            description: a.description.clone(),
            position: a.position,
            hostile: hostile(a.id),
            injury: o
                .combat
                .as_ref()
                .and_then(|c| c.actors.iter().find(|row| row.actor == a.id))
                .map(|row| row.injury),
            is_self: a.id == o.self_target,
        })
        .collect();
    // The observer's own body need not be listed among what it sees.
    // A dead observer's body becomes its corpse, so it is no longer added.
    let dead = o.combat.as_ref().is_some_and(|c| c.dead);
    if !dead {
        let primary = actors
            .iter()
            .position(|a| a.is_self && a.position == o.position);
        let mut own = if let Some(index) = primary {
            actors.remove(index)
        } else {
            Actor {
                airborne: o.motion.as_ref().is_some_and(|m| m.airborne),
                appearance_seed: o.self_appearance.as_ref().map(|appearance| appearance.seed),
                gender: o
                    .self_appearance
                    .as_ref()
                    .and_then(|appearance| appearance.gender),
                model: observed_creature(
                    palette,
                    o.self_appearance
                        .as_ref()
                        .and_then(|appearance| appearance.asset.as_deref()),
                    chapel_ethereal,
                ),
                wearing: o
                    .self_appearance
                    .as_ref()
                    .map_or_else(Wearing::default, |appearance| Wearing {
                        guard_livery: palette.livery(appearance.asset.as_deref()),
                        ..wearing(palette, &appearance.worn)
                    }),
                attire: o
                    .self_appearance
                    .as_ref()
                    .map_or_else(Default::default, |appearance| {
                        tor_client_common::narration::Attire::with_palette(
                            &appearance.worn,
                            palette,
                        )
                    }),
                id: o.self_target,
                name: String::new(),
                description: String::new(),
                position: o.position,
                hostile: false,
                injury: None,
                is_self: true,
            }
        };
        own_held_appearance(o, palette, &mut own.wearing);
        // An upper body cell or another projection of this actor does not
        // replace its known location. Reconciliation uses this primary first.
        actors.insert(0, own);
    }
    let seen: std::collections::HashSet<Position> =
        o.visible_cells.iter().map(|c| c.position).collect();
    let memory: Vec<_> = state
        .map_memory()
        .filter(|c| !seen.contains(&c.position))
        .map(|c| c.appearance())
        .collect();
    let object_models = o
        .visible_cells
        .iter()
        .filter_map(|cell| {
            cell.object_presentation
                .as_ref()
                .map(|p| (cell.position, object_model(palette, p)))
        })
        .chain(memory.iter().filter_map(|cell| {
            cell.object_presentation
                .as_ref()
                .map(|p| (cell.position, object_model(palette, p)))
        }))
        .collect();
    let hud = extract_hud_facts(state, &memory);
    View {
        object_models,
        shown: state.reply_context(),
        context: state.context().clone(),
        branch: state.branch().clone(),
        picture_sequence: state.observation_sequence(),
        picture_current: state.observation_current(),
        feet: o.position,
        visible: o.visible_cells.clone(),
        has_planes: o.plane.is_some(),
        echoes: o
            .plane
            .as_ref()
            .map(|p| p.echoes.clone())
            .unwrap_or_default(),
        atmosphere: o.atmosphere.clone(),
        cell_styles: o.cell_styles.clone(),
        memory,
        actors,
        palette_creatures: crate::appearance::palette_creatures(palette, chapel_ethereal),
        items: o
            .ground_items
            .iter()
            .map(|g| {
                let corpse = g.item.corpse.as_ref().filter(|_| g.presentation.is_none());
                GroundItem {
                    surface: corpse
                        .and_then(|a| palette.livery(a.asset.as_deref()))
                        .map(ItemSurface::Uniform)
                        .unwrap_or_else(|| {
                            g.presentation.as_ref().map_or_else(
                                || {
                                    surface_for_asset(
                                        palette,
                                        item_model(palette, &g.item),
                                        g.item.asset.as_deref(),
                                    )
                                },
                                |p| {
                                    surface_for_asset(
                                        palette,
                                        object_model(palette, p),
                                        p.asset.as_deref(),
                                    )
                                },
                            )
                        }),
                    corpse_gender: corpse.and_then(|appearance| appearance.gender),
                    corpse_seed: corpse.map(|appearance| appearance.seed),
                    model: g.presentation.as_ref().map_or_else(
                        || item_model(palette, &g.item),
                        |p| object_model(palette, p),
                    ),
                    corpse_model: observed_creature(
                        palette,
                        corpse.and_then(|appearance| appearance.asset.as_deref()),
                        chapel_ethereal,
                    ),
                    id: g.item.id,
                    name: tor_client_common::items::ground_name(g).to_owned(),
                    class: g.item.class,
                    quantity: g.item.quantity,
                    description: if g.presentation.is_some() {
                        String::new()
                    } else {
                        g.item.description.clone()
                    },
                    position: g.position,
                    reachable: g.reachable,
                }
            })
            .collect(),
        inventory: o
            .inventory
            .iter()
            .map(|item| {
                let interactions = o.interactions.as_ref();
                let affordance =
                    interactions.and_then(|i| i.inventory.iter().find(|a| a.item == item.id));
                let equipped = affordance.and_then(|a| a.equipped_slot).map(|index| {
                    interactions
                        .and_then(|i| i.slots.get(index as usize))
                        .map_or_else(|| "in use".to_string(), |slot| slot.equipped_phrase.clone())
                });
                Carried {
                    surface: surface_for_asset(
                        palette,
                        item_model(palette, item),
                        item.asset.as_deref(),
                    ),
                    model: item_model(palette, item),
                    id: item.id,
                    name: item.name.clone(),
                    class: item.class,
                    quantity: item.quantity,
                    description: item.description.clone(),
                    can_equip: affordance
                        .is_some_and(|a| a.slot.is_some() && a.equipped_slot.is_none()),
                    equipped,
                    drinkable: affordance.is_some_and(|a| a.drinkable),
                    portable_light: affordance.and_then(|a| a.portable_light.clone()),
                    edible: affordance.is_some_and(|a| a.edible),
                    readable: affordance.is_some_and(|a| a.readable),
                    device: affordance
                        .filter(|a| a.zappable)
                        .and_then(|a| a.device_activation),
                    launch_range: o
                        .known_item_uses
                        .iter()
                        .find(|u| u.item == item.id)
                        .and_then(|u| u.launch_range),
                    throw_range: o
                        .known_item_uses
                        .iter()
                        .find(|u| u.item == item.id)
                        .and_then(|u| u.throw_range),
                }
            })
            .collect(),
        equipment: crate::Equipment::from_observation(o),
        holds: tor_client_common::holds::hold_choices(o),
        abilities: tor_client_common::abilities::choices(o)
            .into_iter()
            .map(|ability| Ability::project(o, ability))
            .collect(),
        identify: o
            .interactions
            .as_ref()
            .and_then(|i| i.identification.as_ref())
            .map(|pending| {
                o.inventory
                    .iter()
                    .filter(|item| {
                        pending.items.contains(&item.id) && pending.classes.contains(&item.class)
                    })
                    .map(|item| item.id)
                    .collect()
            }),
        narration: Vec::new(),
        perceived: Vec::new(),
        status: tor_client_common::status::lines(state, &[]),
        hud,
        hp: o.combat.as_ref().map(|c| (c.hp, c.max_hp)),
        attributes: o
            .combat
            .as_ref()
            .and_then(|c| c.own_stats.as_ref())
            .map(|s| s.attributes),
        has_control: state.has_control(),
        can_act: state.can_admit_intention(),
        history: {
            let entries = state.history();
            entries[entries.len().saturating_sub(HISTORY_LINES)..]
                .iter()
                .map(|entry| {
                    format!(
                        "T:{}  {}",
                        entry.tick,
                        tor_client_common::history::text(entry)
                    )
                })
                .collect()
        },
        chart_kinds: o.charts.iter().map(|summary| summary.kind).collect(),
        places: o.places.clone(),
        can_resume: state.can_resume_intention(),
        can_cancel: state.can_cancel_intention(),
        tick: o.tick,
        revision: state.state().revision,
        // Snapshot combat history is not a new occurrence. Native playback
        // consumes accepted ordered Outcome facts instead of replaying this list.
        events: vec![],
        work: vec![],
        activity: Activity::default(),
        travel: state.travel().cloned(),
        public_effects: o
            .public_effects
            .iter()
            .filter_map(|effect| {
                let mut effect = effect.clone();
                effect.segments =
                    align_effect_segments(&effect.segments, &effect.anchors, &o.visible_cells);
                (!effect.segments.is_empty()).then_some(effect)
            })
            .collect(),
    }
}

/// Combat effects disclosed with this observation; never inferred from models.
pub fn happenings(observation: &Observation) -> Vec<Happening> {
    observation
        .combat
        .iter()
        .flat_map(|c| &c.events)
        .filter_map(happening)
        .collect()
}

/// New combat facts from one accepted ordered outcome, never from a reset picture.
pub fn outcome_happenings(
    facts: &OutcomeFacts,
    cells: &[CellView],
    actors: &[Actor],
) -> Vec<Happening> {
    facts
        .facts
        .iter()
        .filter_map(|fact| match fact {
            OutcomeFact::Combat {
                event:
                    event @ CombatEventView::Effect {
                        caster,
                        anchors,
                        segments,
                        ..
                    },
                ..
            } => {
                let points =
                    effect_points(anchors.iter().map(|a| (a.position, a.key.as_str())), cells);
                let projected = remap_segments(segments, &points);
                let origin = segments
                    .first()
                    .and_then(|segment| segment.first())
                    .and_then(|point| points.get(point).copied().flatten());
                if projected.is_empty() {
                    return None;
                }
                let mut result = happening(event)?;
                if let Happening::Effect {
                    segments, source, ..
                } = &mut result
                {
                    *source = origin
                        .filter(|origin| {
                            projected.first().and_then(|segment| segment.first()) == Some(origin)
                        })
                        .and_then(|origin| EffectSource::from_picture(*caster, origin, actors));
                    *segments = projected;
                }
                Some(result)
            }
            OutcomeFact::Combat { event, .. } => happening(event),
            _ => None,
        })
        .collect()
}

/// Align only uniquely keyed cells already present in the retained picture.
/// No stale observer origin, global world coordinates or inferred hidden cells.
fn align_effect_segments(
    segments: &[Vec<Position>],
    anchors: &[EffectAnchor],
    cells: &[CellView],
) -> Vec<Vec<Position>> {
    let anchors = anchors.iter().map(|a| (a.position, a.key.as_str()));
    remap_segments(segments, &effect_points(anchors, cells))
}

fn unique_cells(cells: &[CellView]) -> BTreeMap<&str, Option<Position>> {
    let mut keys = BTreeMap::<&str, Option<Position>>::new();
    for cell in cells {
        keys.entry(&cell.key)
            .and_modify(|p| *p = None)
            .or_insert(Some(cell.position));
    }
    keys
}

fn effect_points<'a>(
    anchors: impl Iterator<Item = (Position, &'a str)>,
    cells: &[CellView],
) -> BTreeMap<Position, Option<Position>> {
    let keys = unique_cells(cells);
    let mut points = BTreeMap::<Position, Option<Position>>::new();
    for (position, key) in anchors {
        let mapped = keys.get(key).copied().flatten();
        points
            .entry(position)
            .and_modify(|p| *p = None)
            .or_insert(mapped);
    }
    points
}

fn remap_segments(
    segments: &[Vec<Position>],
    points: &BTreeMap<Position, Option<Position>>,
) -> Vec<Vec<Position>> {
    let mut result = Vec::new();
    for segment in segments {
        let mut part = Vec::new();
        let mut previous = None;
        for point in segment {
            let Some(mapped) = points.get(point).copied().flatten() else {
                if !part.is_empty() {
                    result.push(std::mem::take(&mut part));
                }
                previous = None;
                continue;
            };
            // A fold/rotation between these cells is not a straight interpolated edge.
            let delta = |a: Position, b: Position| {
                [
                    i64::from(a.x) - i64::from(b.x),
                    i64::from(a.y) - i64::from(b.y),
                    i64::from(a.z) - i64::from(b.z),
                ]
            };
            if previous.is_some_and(|(old, placed)| {
                let step = delta(*point, old);
                step != delta(mapped, placed) || step.iter().any(|axis| axis.abs() > 1)
            }) && !part.is_empty()
            {
                result.push(std::mem::take(&mut part));
            }
            part.push(mapped);
            previous = Some((*point, mapped));
        }
        if !part.is_empty() {
            result.push(part);
        }
    }
    result
}

fn happening(e: &CombatEventView) -> Option<Happening> {
    match e {
        CombatEventView::Effect {
            caster,
            ability,
            tick,
            timing,
            presentation,
            delivery,
            cue,
            segments,
            ..
        } => Some(Happening::Effect {
            caster: *caster,
            source: None,
            ability: ability.clone(),
            tick: *tick,
            timing: *timing,
            presentation: presentation.clone(),
            object_model: None,
            delivery: *delivery,
            cue: *cue,
            segments: segments.clone(),
        }),
        CombatEventView::Ability {
            caster,
            target,
            ability,
            outcome,
            strike,
            ..
        } => Some(Happening::Ability {
            caster: *caster,
            target: *target,
            id: ability.id.clone(),
            name: ability.name.clone(),
            outcome: *outcome,
            strike: *strike,
        }),
        CombatEventView::Died { actor, .. } => Some(Happening::Died(*actor)),
        _ => None,
    }
}

impl Happening {
    /// Carry earlier effects into a newer picture of the same observer.
    /// Reuse only cells uniquely identified on both sides. Keep the effect
    /// even if every point vanished, so a renderer cannot substitute a
    /// straight line between the caster and target.
    pub fn reframe_effects(events: &mut [Self], from: &[CellView], to: &[CellView]) {
        if !events.iter().any(|e| matches!(e, Self::Effect { .. })) {
            return;
        }
        let anchors = unique_cells(from)
            .into_iter()
            .filter_map(|(key, at)| at.map(|p| (p, key)));
        let points = effect_points(anchors, to);
        for event in events {
            if let Self::Effect {
                segments, source, ..
            } = event
            {
                *segments = remap_segments(segments, &points);
                *source = source.and_then(|source| {
                    let origin = points.get(&source.origin).copied().flatten()?;
                    (segments.first().and_then(|segment| segment.first()) == Some(&origin))
                        .then_some(EffectSource { origin, ..source })
                });
            }
        }
    }

    /// Whether the server reports that the effect applied, without implying damage.
    pub fn is_applied(&self) -> bool {
        matches!(
            self,
            Self::Ability {
                outcome: AbilityOutcome::Applied,
                ..
            }
        )
    }
}

/// Disclosed worsening only: a newly visible injury is not a new wound.
pub fn observed_harm(before: &View, after: &View) -> Vec<ActorTarget> {
    if before.context != after.context
        || before.branch != after.branch
        || before.shown.actor != after.shown.actor
    {
        return vec![];
    }
    let rank = |injury| match injury {
        Injury::Healthy => 0,
        Injury::Wounded => 1,
        Injury::BadlyWounded => 2,
        Injury::NearDeath => 3,
    };
    let mut hurt = std::collections::BTreeSet::new();
    for actor in &after.actors {
        if actor.is_self {
            if matches!((before.hp, after.hp), (Some((old, _)), Some((now, _))) if now < old) {
                hurt.insert(actor.id);
            }
        } else if let Some(now) = actor.injury {
            if before.actors.iter().any(|old| {
                old.id == actor.id && old.injury.is_some_and(|old| rank(now) > rank(old))
            }) {
                hurt.insert(actor.id);
            }
        }
    }
    hurt.into_iter().collect()
}

/// A terrain appearance for drawing and exploration. This carries no entity
/// targets, door affordances or occupants. Remembered terrain is always dim.
pub struct Terrain<'a> {
    pub object_presentation: Option<&'a ObjectPresentation>,
    pub object_model: Option<ItemModel>,
    pub key: &'a str,
    pub position: Position,
    pub wall: bool,
    pub stairs_up: bool,
    pub stairs_down: bool,
    pub door: Option<bool>,
    /// True when the disclosed door is a discovered secret entrance.
    pub door_secret: bool,
    /// A discovered trap, by family once that is known.
    pub trap: Option<Option<TrapFamily>>,
    pub seen: bool,
    pub lit: bool,
}
impl View {
    /// Resolve the effective atmosphere for one visible cell. When `cell_styles`
    /// is populated, `cell.style == None` explicitly means an unstyled region
    /// and returns `None` instead of borrowing the observer's current room style.
    pub fn cell_atmosphere(&self, cell: &CellView) -> Option<&AtmosphereView> {
        if let Some(idx) = cell.style {
            self.cell_styles.get(idx as usize)
        } else if self.cell_styles.is_empty() {
            self.atmosphere.as_ref()
        } else {
            None
        }
    }

    /// Resolve the effective atmosphere for one visible face of a cell,
    /// honoring sparse `FaceOverrideView::style` on shared dividing walls.
    pub fn face_atmosphere(&self, cell: &CellView, face: u8) -> Option<&AtmosphereView> {
        if let Some(idx) = cell
            .face_overrides
            .iter()
            .find(|ov| ov.face == face)
            .and_then(|ov| ov.style)
        {
            return self.cell_styles.get(idx as usize);
        }
        self.cell_atmosphere(cell)
    }

    /// Returns the equipped ranged projectile launcher (by server-disclosed
    /// `launch_range`), if any is currently equipped and a projectile ability is disclosed.
    pub fn equipped_ranged_launcher(&self) -> Option<(&Carried, &Ability)> {
        let ability = self
            .abilities
            .iter()
            .find(|a| a.target == AbilityTargetKind::DirectionalProjectile)?;
        let weapon = self
            .inventory
            .iter()
            .find(|item| item.equipped.is_some() && item.launch_range.is_some())?;
        Some((weapon, ability))
    }

    /// Current cell appearances followed by aligned remembered appearances.
    /// Remembered entries are unlit and carry no live door/item/actor targets.
    /// This iterator does not deduplicate repeated disclosed cell identities.
    pub fn terrain(&self) -> impl Iterator<Item = Terrain<'_>> {
        self.visible
            .iter()
            .map(|c| Terrain {
                object_presentation: c.object_presentation.as_ref(),
                object_model: self.object_models.get(&c.position).copied(),
                key: &c.key,
                position: c.position,
                wall: c.wall,
                stairs_up: c.stairs_up,
                stairs_down: c.stairs_down,
                door: c.door.as_ref().map(|d| d.open),
                door_secret: c.door.as_ref().is_some_and(|d| d.name == "secret entrance"),
                trap: c.trap.as_ref().map(|t| t.family),
                seen: true,
                lit: c.lit,
            })
            .chain(self.memory.iter().map(|c| Terrain {
                object_presentation: c.object_presentation.as_ref(),
                object_model: self.object_models.get(&c.position).copied(),
                key: &c.key,
                position: c.position,
                wall: c.wall,
                stairs_up: c.stairs_up,
                stairs_down: c.stairs_down,
                door: c.door.as_ref().map(|d| d.open),
                door_secret: c.door.as_ref().is_some_and(|d| d.name == "secret entrance"),
                trap: c.trap.as_ref().map(|t| t.family),
                seen: false,
                lit: false,
            }))
    }
}

// A goal can be set before its destination has ever been seen. Match only
// against this picture's own geometry and aligned memory. A repeated key or
// position can occur near portals and cannot locate a unique destination.
fn goal_position(o: &Observation, memory: &[RememberedMapCell]) -> Option<Position> {
    let key = o.combat.as_ref()?.goal.as_ref()?.cell.as_deref()?;
    let cells = || {
        o.visible_cells
            .iter()
            .map(|c| (c.key.as_str(), c.position))
            .chain(memory.iter().map(|c| (c.key.as_str(), c.position)))
    };
    let mut goals = cells().filter(|(id, _)| *id == key);
    let (_, at) = goals.next()?;
    (!key.is_empty()
        && at.z == o.position.z
        && goals.next().is_none()
        && cells().filter(|(_, p)| *p == at).nth(1).is_none())
    .then_some(at)
}

fn extract_hud_facts(state: &ClientState, memory: &[RememberedMapCell]) -> HudFacts {
    let o = &state.state().observation;
    let place_name = o
        .places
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
                .map(|distance| (distance, place.name.clone()))
        })
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, name)| name);
    let goal = o
        .combat
        .as_ref()
        .and_then(|c| c.goal.as_ref())
        .map(|goal| {
            tor_client_common::narration::goal_text(
                &goal.segments,
                &tor_client_common::narration::neutral_control_name,
            )
        })
        .filter(|text| !text.is_empty());
    let gold: u128 = o
        .inventory
        .iter()
        .filter(|item| item.known_currency == Some(CurrencyKind::Gold))
        .map(|item| u128::from(item.quantity))
        .sum();
    let resources = o
        .combat
        .as_ref()
        .and_then(|c| c.own_stats.as_ref())
        .map(|stats| {
            stats
                .resources
                .iter()
                .map(|r| ResourcePool {
                    id: r.resource.id.clone(),
                    name: r.resource.name.clone(),
                    balance: r.balance,
                    maximum: r.maximum,
                    reserved: r.reserved,
                })
                .collect()
        })
        .unwrap_or_default();
    let sequence = o.combat.as_ref().and_then(|combat| {
        let seq = combat.sequence.as_ref()?;
        Some(format!(
            "{} {}/{}",
            if combat.preparation_active {
                "Sequence"
            } else {
                "Paused"
            },
            seq.completed,
            seq.total
        ))
    });
    let attacking = o.combat.as_ref().and_then(|combat| {
        if combat.sequence.is_some() || combat.dead || combat.terminal {
            return None;
        }
        combat.preparation_remaining.map(|_| {
            if combat.preparation_active {
                "Attacking"
            } else {
                "Attack paused"
            }
        })
    });
    HudFacts {
        personal: crate::personal::status(state),
        level_name: o.level_name.clone(),
        plane_description: o.plane.as_ref().map(|p| p.plane.description.clone()),
        place_name,
        goal,
        goal_position: if state.observation_current() {
            goal_position(o, memory)
        } else {
            None
        },
        gold,
        resources,
        hunger_warning: tor_client_common::status::hunger_warning(o),
        sequence,
        attacking,
        travelling: state
            .travel()
            .is_some_and(|t| t.phase == TravelPhase::Active),
        dead: o.combat.as_ref().is_some_and(|c| c.dead),
        victorious: o.combat.as_ref().is_some_and(|c| c.victory),
        terminal: o.combat.as_ref().is_some_and(|c| c.terminal),
        wizard: state.state().wizard_game,
    }
}
