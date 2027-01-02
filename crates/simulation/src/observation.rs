use std::{
    collections::BTreeSet,
    sync::{Arc, OnceLock},
};
use tor_world::{Direction, Location, Position, Region, RegionId};

use crate::{ActorId, Game, GameError, ItemId, ItemLocation};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SceneWitness {
    world: tor_world::PerceptionSnapshot,
    emitters: crate::portable_light::EmitterSignature,
    actor: ActorSceneWitness,
}

/// Actor-local part of the shared scene dependency proof. No emitter copies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ActorSceneWitness {
    location: Location,
    orientation: u8,
    body: tor_world::Shared<crate::BodySpec>,
    disclosed: bool,
    sight: bool,
    nonvisual_range: u8,
}

/// Derived actor scenes for observations and streaming pins. Shared across
/// candidate clones, bounded, omitted from saves and ignored by simulation equality.
/// Rich disclosure and authority are always current. Actor classifications may
/// share immutable storage only under the exact visibility epoch and scene proof.
#[derive(Debug)]
pub(crate) struct CachedScene {
    witness: SceneWitness,
    cells: Arc<Vec<tor_world::SightCell>>,
    sight: Arc<Vec<tor_world::SightCell>>,
    // Preserve independent laziness/accounting for supply-membership queries.
    locations: OnceLock<BTreeSet<Location>>,
    projection: OnceLock<ProjectionIndexes>,
    nearby_projectile_sight: OnceLock<BTreeSet<Location>>,
    streaming: OnceLock<(BTreeSet<RegionId>, Vec<RegionId>)>,
    footprint: OnceLock<Arc<BTreeSet<RegionId>>>,
    contact: std::sync::Mutex<Option<SourceContactGeometry>>,
    classifications: std::sync::Mutex<Option<ClassifiedActors>>,
    raw_world: std::sync::Mutex<Option<Arc<RawWorldFacts>>>,
}

/// Geometric endpoints only: current combat/life and target body remain live.
/// Besides the world and the scene, the endpoints read only the source's body
/// and the bodies standing beside it, so a visibility change elsewhere keeps
/// them.
#[derive(Debug)]
struct SourceContactGeometry {
    world: tor_world::SharedIdentity<tor_world::World>,
    visibility: u64,
    source: Option<u64>,
    sides: Vec<Location>,
    occupants: Vec<(ActorId, Option<u64>)>,
    locations: Arc<BTreeSet<Location>>,
}

/// Only canonical actor-reference classifications and resolved bodies, never
/// health, hostility, events, inventory, cosmetic views or mutable actors.
#[derive(Debug)]
struct ClassifiedActors {
    visibility: u64,
    projection: Arc<crate::perception::PerceptionProjection>,
    /// The observer's and every classified subject's visibility revision.
    observer: Option<u64>,
    subjects: std::collections::BTreeMap<ActorId, u64>,
}

#[derive(Debug)]
struct ProjectionIndexes {
    cells: BTreeSet<Location>,
    eyes: BTreeSet<Location>,
    occurrences: BTreeSet<(Location, u8)>,
}

impl CachedScene {
    fn new(
        witness: SceneWitness,
        cells: Vec<tor_world::SightCell>,
        sight: Vec<tor_world::SightCell>,
    ) -> Self {
        Self {
            witness,
            cells: Arc::new(cells),
            sight: Arc::new(sight),
            locations: OnceLock::new(),
            projection: OnceLock::new(),
            nearby_projectile_sight: OnceLock::new(),
            streaming: OnceLock::new(),
            footprint: OnceLock::new(),
            contact: std::sync::Mutex::new(None),
            classifications: std::sync::Mutex::new(None),
            raw_world: std::sync::Mutex::new(None),
        }
    }

    /// Every region whose cells this scene's observer can see or sense by
    /// local awareness, the eye scene and the physical contact it bounds,
    /// and the region of the observer's own cell: its footprint. Hearing
    /// needs no footprint of its own: a sound reaches a listener only at its
    /// cell, so a sound whose regions miss these reaches no listener here.
    pub(crate) fn seen_regions(&self, game: &Game) -> Arc<BTreeSet<RegionId>> {
        self.footprint
            .get_or_init(|| {
                let actor = &self.witness.actor;
                // The scene already merges eye sight and local awareness, but
                // the merge keeps one cell per offset, so a sight or local
                // cell naming another location there must still count.
                Arc::new(
                    self.cells
                        .iter()
                        .chain(self.sight.iter())
                        .chain(&game.local_awareness_at(
                            actor.location,
                            actor.orientation,
                            &actor.body,
                        ))
                        .map(|cell| cell.location.region)
                        .chain(std::iter::once(actor.location.region))
                        .collect(),
                )
            })
            .clone()
    }

    /// The caller checks living combat presence before consulting geometry.
    /// Use the canonical physical endpoint enumeration, not a target decision
    /// or selected hit witness. Arbitrary scenes and placements never enter here.
    pub(crate) fn contact_locations(
        &self,
        game: &Game,
        source: ActorId,
    ) -> Arc<BTreeSet<Location>> {
        let visibility = game.actors.visibility_epoch();
        let version = game.actors.visibility_version(source);
        {
            let mut cache = self.contact.lock().expect("contact geometry");
            if let Some(entry) = cache
                .as_mut()
                .filter(|entry| entry.world.matches(&game.world))
            {
                if entry.visibility == visibility {
                    return entry.locations.clone();
                }
                if entry.source == version
                    && entry.occupants == game.contact_side_occupants(source, &entry.sides)
                {
                    crate::diagnostics::contact_neighborhood_reuse();
                    #[cfg(debug_assertions)]
                    crate::diagnostics::uncounted(|| {
                        assert_eq!(
                            *entry.locations,
                            game.melee_contact_locations_in_scene(source, &self.cells, None),
                            "retained contact endpoints match a fresh computation"
                        );
                    });
                    entry.visibility = visibility;
                    return entry.locations.clone();
                }
            }
        }
        // Physical contact may depend on World facts narrower perception does
        // not track. Nonowning identity prevents retaining entire old Worlds;
        // one payload per bounded scene replaces, rather than accumulates, versions.
        let locations = Arc::new(game.melee_contact_locations_in_scene(source, &self.cells, None));
        let sides = game.contact_side_cells(source);
        let occupants = game.contact_side_occupants(source, &sides);
        *self.contact.lock().expect("contact geometry") = Some(SourceContactGeometry {
            world: game.world.weak_identity(),
            visibility,
            source: version,
            sides,
            occupants,
            locations: locations.clone(),
        });
        locations
    }

    pub(crate) fn classified_actors(
        &self,
        game: &Game,
        observer: ActorId,
    ) -> Result<Arc<crate::perception::PerceptionProjection>, GameError> {
        let visibility = game.actors.visibility_epoch();
        let observer_version = game.actors.visibility_version(observer);
        let indexes = self.projection();
        let earlier = {
            let mut cache = self.classifications.lock().expect("actor classifications");
            match cache.as_mut() {
                Some(facts) if facts.visibility == visibility => {
                    return Ok(facts.projection.clone());
                }
                // Only actors elsewhere changed: nobody came into view, left
                // it or changed in it.
                Some(facts)
                    if observer_version.is_some()
                        && facts.observer == observer_version
                        && self.changed_out_of_view(game, observer, facts) =>
                {
                    facts.visibility = visibility;
                    #[cfg(test)]
                    assert_eq!(
                        *facts.projection,
                        crate::diagnostics::uncounted(|| {
                            game.perception_projection_in_cells(
                                observer,
                                &self.cells,
                                &indexes.cells,
                                None,
                            )
                        })?,
                        "changes out of view must not change a projection"
                    );
                    return Ok(facts.projection.clone());
                }
                // Another actor's visibility changed, not this observer's:
                // unchanged subjects keep their classification.
                Some(facts) if observer_version.is_some() && facts.observer == observer_version => {
                    Some((facts.projection.clone(), facts.subjects.clone()))
                }
                _ => None,
            }
        };
        // This scene proves world, emitters, observer body/chart and senses.
        // VisibilityInputs tracks every classify_body input, including actor
        // presence/life, body, invisibility, sight and guise recognition. It
        // intentionally invalidates more broadly than these reference facts.
        // Do not reuse this component for arbitrary/placement scenes.
        let projection = Arc::new(
            game.perception_projection_reusing(
                observer,
                &self.cells,
                &indexes.cells,
                None,
                earlier
                    .as_ref()
                    .map(|(projection, subjects)| (&**projection, subjects)),
            )?,
        );
        #[cfg(test)]
        if earlier.is_some() {
            let fresh = crate::diagnostics::uncounted(|| {
                game.perception_projection_in_cells(observer, &self.cells, &indexes.cells, None)
            })?;
            assert_eq!(
                *projection, fresh,
                "kept classifications must equal a full projection"
            );
        }
        let subjects = projection
            .keys()
            .filter_map(|&subject| Some((subject, game.actors.visibility_version(subject)?)))
            .collect();
        *self.classifications.lock().expect("actor classifications") = Some(ClassifiedActors {
            visibility,
            projection: projection.clone(),
            observer: observer_version,
            subjects,
        });
        Ok(projection)
    }

    /// Whether every actor whose visibility inputs changed since `facts` is
    /// outside this scene, and was then. Anonymous contact depends on who
    /// stands beside the observer, so it is always projected again.
    fn changed_out_of_view(
        &self,
        game: &Game,
        observer: ActorId,
        facts: &ClassifiedActors,
    ) -> bool {
        let Some(mut changed) = game.actors.visibility_changes_since(facts.visibility) else {
            return false;
        };
        let indexes = self.projection();
        let unaffected = changed.all(|subject| {
            subject != observer
                && !facts.projection.contains_key(&subject)
                && !game
                    .actors
                    .occupies_any(&game.world, subject, &indexes.cells)
        }) && facts
            .projection
            .values()
            .all(|row| row.disclosure != crate::perception::ActorDisclosure::AnonymousContact);
        if unaffected {
            // The answer still rests on who is in every visible region.
            for region in self.seen_regions(game).iter() {
                crate::read_set::region(*region);
            }
        }
        unaffected
    }

    fn raw_world_facts(&self, game: &Game) -> Arc<RawWorldFacts> {
        let cached = self
            .raw_world
            .lock()
            .expect("raw World facts")
            .as_ref()
            .filter(|facts| facts.world.matches(&game.world))
            .cloned();
        if let Some(cached) = cached {
            return cached;
        }
        // The scene payload already proves exact geometry and emitter inputs.
        // Its raw facts need the complete World identity as well: hints and
        // concealed metadata need not invalidate the narrower scene witness.
        // Never hold a cache lock while building facts or projecting disclosure.
        let facts = Arc::new(RawWorldFacts::capture(game, self));
        *self.raw_world.lock().expect("raw World facts") = Some(facts.clone());
        facts
    }

    fn projection(&self) -> &ProjectionIndexes {
        self.projection.get_or_init(|| ProjectionIndexes {
            cells: crate::perception::projection_locations(&self.cells),
            eyes: crate::perception::projection_locations(&self.sight),
            occurrences: self
                .cells
                .iter()
                .map(|cell| (cell.location, cell.rotation))
                .collect(),
        })
    }

    pub(crate) fn eye_cells(&self) -> &[tor_world::SightCell] {
        &self.sight
    }

    /// The disclosed scene cells, shared rather than copied.
    pub(crate) fn disclosed_cells(&self) -> &[tor_world::SightCell] {
        &self.cells
    }

    pub(crate) fn has_illuminated_eye_sight(&self, at: Location) -> bool {
        self.sight
            .iter()
            .any(|cell| cell.physical && cell.location == at)
    }

    /// A physical optical sample newly visible because its ambient light changed.
    /// Tactile awareness and already-visible portable light are not new sight.
    pub(crate) fn reveals_new_ambient_light(
        &self,
        previous: &Self,
        before: &tor_world::World,
        after: &tor_world::World,
    ) -> bool {
        let previously_illuminated = &previous.projection().eyes;
        self.sight.iter().any(|cell| {
            cell.physical
                && !previously_illuminated.contains(&cell.location)
                && before.is_lit(cell.location) == Some(false)
                && after.is_lit(cell.location) == Some(true)
        })
    }

    pub(crate) fn projection_cells(&self) -> &BTreeSet<Location> {
        &self.projection().cells
    }

    /// Optical cells within three steps of the eye. Use projected offsets so
    /// the distance remains meaningful across physical region joins.
    pub(crate) fn nearby_projectile_sight(&self) -> &BTreeSet<Location> {
        const FLYBY_RANGE: u32 = 3;
        self.nearby_projectile_sight.get_or_init(|| {
            self.sight
                .iter()
                .filter(|cell| {
                    let p = cell.offset;
                    cell.physical
                        && p.x
                            .unsigned_abs()
                            .max(p.y.unsigned_abs())
                            .max(p.z.unsigned_abs())
                            <= FLYBY_RANGE
                })
                .map(|cell| cell.location)
                .collect()
        })
    }

    pub(crate) fn shared_cells(&self) -> Arc<Vec<tor_world::SightCell>> {
        self.cells.clone()
    }

    fn contains(&self, at: Location) -> bool {
        self.locations
            .get_or_init(|| {
                crate::diagnostics::scene_membership_cells(self.cells.len());
                self.cells.iter().map(|cell| cell.location).collect()
            })
            .contains(&at)
    }
}

// Raw World-derived templates only. Observer knowledge, physical interaction,
// terminal policy and hallucination are deliberately absent from this payload.
#[derive(Debug)]
struct RawWorldFacts {
    world: tor_world::SharedIdentity<tor_world::World>,
    cells: tor_world::Shared<Vec<CellView>>,
    features: Vec<RawFeature>,
    exits: Vec<ExitView>,
    open_cells: BTreeSet<Location>,
}

#[derive(Debug)]
struct RawFeature {
    index: usize,
    door: Option<tor_world::Door>,
    secret: bool,
    door_base: bool,
    trap: Option<(u64, tor_world::TrapFamily)>,
}

const VIEW_EXIT_DIRECTIONS: [Direction; 6] = [
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::West,
    Direction::Up,
    Direction::Down,
];

impl RawWorldFacts {
    fn capture(game: &Game, snapshot: &CachedScene) -> Self {
        let indexes = snapshot.projection();
        crate::diagnostics::raw_world_facts(indexes.occurrences.len());
        let portable_lit = game.portable_lit_cells();
        let mut sight_faces: std::collections::BTreeMap<(Location, u8), u8> =
            std::collections::BTreeMap::new();
        for cell in snapshot.sight.iter() {
            *sight_faces
                .entry((cell.location, cell.rotation))
                .or_insert(0) |= cell.visible_faces;
        }
        let mut features = Vec::new();
        let cells = indexes
            .occurrences
            .iter()
            .enumerate()
            .map(|(index, &(location, frame))| {
                let door = game.world.door(location);
                let secret = game.world.secret_door(location).is_some();
                let trap = game
                    .world
                    .trap(location)
                    .map(|trap| (trap.id, trap.kind.family()));
                if door.is_some() || secret || trap.is_some() {
                    features.push(RawFeature {
                        index,
                        door,
                        secret,
                        door_base: door.is_some_and(|door| {
                            game.world.door_location(door.id) == Some(location)
                        }),
                        trap,
                    });
                }
                let terrain = game.world.terrain(location);
                let wall = matches!(terrain, Some(tor_world::Terrain::Solid(_)));
                let face_overrides = if wall {
                    game.world
                        .face_overrides_at(location)
                        .map(|(face, ov)| (face, ov.clone()))
                        .collect()
                } else {
                    Vec::new()
                };
                CellView {
                    object_presentation: None,
                    lit: game.world.is_lit(location) == Some(true)
                        || portable_lit.contains(&location),
                    frame,
                    door: None,
                    trap: None,
                    door_reachable: false,
                    door_secret: false,
                    door_approaches: Vec::new(),
                    material: terrain_material(&game.world, location, terrain),
                    location,
                    wall,
                    place_hint: game.world.has_place_hint(location),
                    visible_faces: sight_faces.get(&(location, frame)).copied().unwrap_or(0),
                    face_overrides,
                }
            })
            .collect::<Vec<CellView>>();
        // Occurrences list every disclosed location, in order.
        let open_cells: BTreeSet<_> = cells
            .iter()
            .filter(|cell| !cell.wall)
            .map(|cell| cell.location)
            .collect();
        let exits = open_cells
            .iter()
            .flat_map(|&location| {
                // One lookup finds every passage here; most cells have none.
                let mut passages = [false; VIEW_EXIT_DIRECTIONS.len()];
                for passage in game.world.passages_at(location) {
                    for (found, direction) in passages.iter_mut().zip(VIEW_EXIT_DIRECTIONS) {
                        *found |= passage.direction == direction;
                    }
                }
                VIEW_EXIT_DIRECTIONS
                    .into_iter()
                    .zip(passages)
                    .filter(move |(direction, passage)| {
                        if matches!(direction, Direction::Up | Direction::Down) {
                            game.world.is_stair(location, *direction)
                        } else {
                            *passage
                        }
                    })
                    .map(|(direction, _)| direction)
                    .map(move |direction| ExitView {
                        location,
                        direction,
                    })
            })
            .collect();
        Self {
            world: game.world.weak_identity(),
            cells: tor_world::Shared::new(cells),
            features,
            exits,
            open_cells,
        }
    }

    fn project(
        &self,
        game: &Game,
        observer: ActorId,
        scene: &[tor_world::SightCell],
    ) -> (tor_world::Shared<Vec<CellView>>, Vec<ExitView>) {
        let actor = &game.actors[&observer];
        let mut cells = self.cells.clone();
        let contacts = std::cell::OnceCell::new();
        for feature in &self.features {
            let cell = &mut observation_cells_mut(&mut cells)[feature.index];
            let concealed = game.door_concealed(observer, feature.door, feature.secret);
            cell.door = (!concealed).then_some(feature.door).flatten();
            cell.door_secret = cell.door.is_some() && feature.secret;
            if concealed {
                cell.wall = true;
                cell.material = "stone";
            }
            if cell.door.is_some() && feature.door_base {
                cell.door_reachable = game.door_reachable_from(actor.location, cell.location);
                cell.door_approaches = game.disclosed_door_approaches(scene, cell.location);
            }
            cell.trap = feature
                .trap
                .filter(|(id, _)| {
                    game.feature_known(observer, tor_world::ConcealedFeatureId::Trap(*id))
                })
                .map(|(id, family)| TrapView {
                    id,
                    family: game
                        .feature_family_known(observer, tor_world::ConcealedFeatureId::Trap(id))
                        .then_some(family),
                    reachable: contacts
                        .get_or_init(|| game.trap_contacts_in_scene(observer, scene))
                        .contains(&cell.location),
                });
        }
        let mut exits = self.exits.clone();
        if let Some(policy) = game
            .unique_retrieval_policy()
            .filter(|policy| policy.protagonist == observer)
        {
            let terminal = ExitView {
                location: policy.exit.at,
                direction: policy.exit.direction,
            };
            if let Some(rank) = VIEW_EXIT_DIRECTIONS
                .iter()
                .position(|direction| *direction == terminal.direction)
                .filter(|_| self.open_cells.contains(&terminal.location))
            {
                let index = exits.partition_point(|exit| {
                    (
                        exit.location,
                        VIEW_EXIT_DIRECTIONS
                            .iter()
                            .position(|direction| *direction == exit.direction)
                            .expect("static exit direction"),
                    ) < (terminal.location, rank)
                });
                if exits.get(index) != Some(&terminal) {
                    exits.insert(index, terminal);
                }
            }
        }
        (cells, exits)
    }
}

type SceneEntries = std::collections::BTreeMap<ActorId, Arc<CachedScene>>;
#[derive(Clone, Debug, Default)]
pub(crate) struct ActorScenes(std::sync::Arc<std::sync::Mutex<SceneEntries>>);

/// Manhattan sight range in cells, measured from the eye cell.
pub(crate) const SIGHT_RANGE: u8 = 16;

impl crate::Actor {
    /// Personal artwork belongs to the birth body. A replacement body's visible
    /// artwork comes only from its current authored species, never a guessed ID.
    pub(crate) fn current_body_asset(&self) -> Option<String> {
        if let Some(creature) = self.combat.as_ref().map(|combat| combat.creature()) {
            if creature.build().has_replacement_body() {
                return creature
                    .build()
                    .content()
                    .detection_appearance(creature.build().species_id())
                    .and_then(|appearance| appearance.asset.as_deref())
                    .map(str::to_owned);
            }
        }
        self.asset.clone()
    }
    /// The visible body can differ from the creature's immutable birth gender.
    pub(crate) fn current_body_gender(&self) -> Option<crate::creatures::Gender> {
        if self
            .combat
            .as_ref()
            .is_some_and(|combat| combat.creature().build().has_replacement_body())
        {
            self.form_gender
        } else {
            self.birth_gender
        }
    }

    /// Effective Awareness governs nonvisual disclosure, not genuine sight.
    /// The source table is in feet; the user's explicit adaptation caps every
    /// tier, including 9+, at the unchanged ordinary sight limit.
    pub(crate) fn nonvisual_range(&self) -> u8 {
        let awareness = self.combat.as_ref().map_or(0, |combat| {
            combat
                .creature()
                .derived()
                .attributes
                .get(crate::attributes::Attribute::Awareness)
        });
        let feet = match awareness {
            0 => 5,
            1..=2 => 10,
            3..=4 => 20,
            5..=6 => 50,
            7..=8 => 100,
            _ => return SIGHT_RANGE,
        };
        (feet / tor_world::CELL_SIZE_FEET).min(u32::from(SIGHT_RANGE)) as u8
    }
}

/// Where the scene places the landing of the abstract stair the actor stands
/// on: straight up or down, just beyond any physically visible offset, so it
/// never collides with a real cell. Travel learns stair links from it.
pub(crate) fn stair_landing_offset(body: &crate::BodySpec, direction: Direction) -> Position {
    let [x, y, z] = body.eye;
    let body_z = body
        .cells
        .iter()
        .map(|cell| cell[2].abs())
        .max()
        .unwrap_or(0);
    // Nonvisual geometry may originate above/below the eye on a large body.
    // Keep the existing offset wherever it already exceeds that physical span.
    let beyond = i32::from(SIGHT_RANGE) + (x.abs() + y.abs() + z.abs()).max(body_z) + 1;
    Position {
        x: 0,
        y: 0,
        z: if direction == Direction::Down {
            -beyond
        } else {
            beyond
        },
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupplyView {
    pub id: crate::content_ids::SupplyId,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorpseAppearance {
    pub actor: ActorId,
    pub asset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gender: Option<crate::creatures::Gender>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemView {
    pub identity: crate::ItemIdentity,
    pub knowledge: crate::ItemKnowledge,
    pub corpse: Option<CorpseAppearance>,
    pub class: crate::ItemClass,
    pub description: String,
    pub id: ItemId,
    pub name: String,
    pub quantity: u64,
    pub appearance: String,
    pub identified: bool,
    pub known_supply: Option<SupplyView>,
    pub known_currency: Option<crate::CurrencyKind>,
    pub asset: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroundItemView {
    pub identity: crate::ItemIdentity,
    pub knowledge: crate::ItemKnowledge,
    pub presentation: Option<crate::appearance_catalog::ObjectPresentation>,
    pub corpse: Option<CorpseAppearance>,
    pub class: crate::ItemClass,
    pub description: String,
    pub id: ItemId,
    pub name: String,
    pub quantity: u64,
    pub appearance: String,
    pub identified: bool,
    pub known_supply: Option<SupplyView>,
    pub known_currency: Option<crate::CurrencyKind>,
    /// Disclosed physical contact, independent of private holds.
    pub supply_reachable: bool,
    pub location: Location,
    pub asset: Option<String>,
}

fn ground_charge_rows(items: &[GroundItemView]) -> impl Iterator<Item = ItemId> + '_ {
    items
        .iter()
        .filter(|item| item.identified && item.presentation.is_none())
        .map(|item| item.id)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownPlace {
    pub id: RegionId,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorView {
    /// True while powered flight holds the body clear of supporting terrain.
    pub airborne: bool,
    pub presentation: Option<crate::appearance_catalog::CreaturePresentation>,
    pub disclosure: crate::perception::ActorDisclosure,
    /// Empty when nothing names it.
    pub name: String,
    pub id: ActorId,
    pub location: Location,
    pub asset: Option<String>,
    /// The current body's gender, only when its true form is disclosed.
    pub gender: Option<crate::creatures::Gender>,
    /// Visibly worn and held items; empty unless its true form is disclosed.
    pub worn: Vec<WornView>,
}

/// One equipped item as any onlooker sees it worn or held: no more than it
/// would show lying on the ground. Weapons and armour are disclosed; rings,
/// amulets and other small or concealable things never are, so wearing them
/// changes nothing an observer receives.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct WornView {
    pub slot: crate::content_ids::EquipmentSlot,
    /// Which of the wearer's sockets of that slot, counted in anatomy order.
    pub occurrence: u8,
    pub class: crate::ItemClass,
    pub appearance: String,
    pub asset: Option<String>,
    /// A weapon that shoots, such as a bow: its shape shows it, whatever it
    /// is called. Thrown weapons are not marked, since they serve in hand too.
    pub ranged: bool,
}

/// Whether a held item visibly shoots: a weapon with a launcher, such as a
/// bow. Its shape shows that whatever the item is called.
pub(crate) fn shoots(item: &crate::ItemSpec) -> bool {
    item.class == crate::ItemClass::Weapon
        && item
            .equipment
            .as_ref()
            .and_then(|equipment| equipment.weapon_profile.as_ref())
            .is_some_and(|profile| profile.launcher.is_some())
}

/// Classes whose equipped items are visible on the body.
fn worn_visibly(class: crate::ItemClass) -> bool {
    matches!(class, crate::ItemClass::Weapon | crate::ItemClass::Armor)
}

impl Game {
    /// A wearer's visible equipment in canonical order, independent of
    /// inventory order, item identity and anything known only privately.
    pub(crate) fn worn_view(&self, wearer: &crate::Actor) -> Vec<WornView> {
        let slots = &wearer.anatomy.slots;
        let mut worn: Vec<WornView> = wearer
            .equipment
            .iter()
            .filter_map(|(socket, item)| {
                let index = usize::from(socket.0);
                let slot = slots.get(index)?;
                let item = &self.items.get(item)?.spec;
                worn_visibly(item.class).then(|| WornView {
                    slot: slot.clone(),
                    occurrence: slots[..index].iter().filter(|s| *s == slot).count() as u8,
                    class: item.class,
                    appearance: item.appearance.clone(),
                    asset: item.asset.clone(),
                    ranged: shoots(item),
                })
            })
            .collect();
        worn.sort();
        worn
    }
}

/// Name projection after the caller establishes visible-actor eligibility.
/// Both ordinary perception and paid observations use this observer-aware seam.
/// Empty means unnamed, which clients present using their generic figure label.
pub(crate) fn projected_actor_name<'a>(
    _observer: &crate::Actor,
    subject: &'a crate::Actor,
) -> &'a str {
    let name = subject
        .combat
        .as_ref()
        .map_or("", |combat| combat.identity.name.as_str());
    if name.trim().is_empty() {
        ""
    } else {
        name
    }
}

/// An observable exit, without the unexplored destination's identity or contents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExitView {
    pub location: Location,
    pub direction: Direction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrapView {
    pub id: u64,
    pub family: Option<tor_world::TrapFamily>,
    pub reachable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellView {
    pub object_presentation: Option<crate::appearance_catalog::ObjectPresentation>,
    /// Illumination of this disclosed occurrence, including dark awareness.
    pub lit: bool,
    pub frame: u8,
    pub door: Option<tor_world::Door>,
    pub trap: Option<TrapView>,
    pub door_reachable: bool,
    pub door_secret: bool,
    pub door_approaches: Vec<Location>,
    pub material: &'static str,
    pub location: Location,
    pub wall: bool,
    pub place_hint: bool,
    /// Observer-frame face bitmask derived strictly from eye-visible sight
    /// (never nonvisual awareness); gated by `wall` at the wire adapter.
    pub visible_faces: u8,
    /// Sparse local-frame face overrides on this solid cell; projected and
    /// gated by `visible_faces` at the wire adapter boundary.
    pub face_overrides: Vec<(u8, tor_world::FaceOverride)>,
}

/// The cosmetic material name a disclosed cell reports.
pub(crate) fn material_name(world: &tor_world::World, location: Location) -> &'static str {
    terrain_material(world, location, world.terrain(location))
}

fn terrain_material(
    world: &tor_world::World,
    location: Location,
    terrain: Option<tor_world::Terrain>,
) -> &'static str {
    match terrain {
        Some(tor_world::Terrain::Solid(material)) => material.name(),
        _ if world.is_chamber(location.region) => "",
        _ => "stone",
    }
}

/// Mutate only an observation-owned projection, never a retained raw template.
/// Shared-handle clones copy no rows; the first actual COW detachment does.
pub(crate) fn observation_cells_mut(
    cells: &mut tor_world::Shared<Vec<CellView>>,
) -> &mut Vec<CellView> {
    if cells.is_shared() {
        crate::diagnostics::observation_cells_copied(cells.len());
    }
    cells
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MotionView {
    /// True while powered flight holds the body clear of supporting terrain.
    pub airborne: bool,
    pub velocity: [i64; 3],
    pub displaced: bool,
    pub impacted: bool,
}

/// Disclosed facts for one actor, separate from the authoritative game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observation {
    pub linked_holds: Vec<crate::linked_hold::LinkedHoldObservation>,
    pub interactions: Option<crate::interactions::InteractionView>,
    pub combat: Option<crate::combat::CombatView>,
    pub motion: Option<MotionView>,
    pub actor: ActorId,
    pub tick: u64,
    pub location: Location,
    pub region: Region,
    /// The observer's own asset, for views of itself from another angle.
    pub asset: Option<String>,
    /// The observer's current body gender, for views of itself.
    pub gender: Option<crate::creatures::Gender>,
    /// What the observer visibly wears and holds, as onlookers see it.
    pub worn: Vec<WornView>,
    /// Immutable raw cells may share storage; edits detach this view's copy.
    pub visible_cells: tor_world::Shared<Vec<CellView>>,
    pub ground_items: Vec<GroundItemView>,
    /// Last known per-instance balances for disclosed floor and own carried items.
    /// These private facts are not part of the map-learning projection.
    pub remembered_charge_facts: Vec<(ItemId, u16)>,
    pub apparent_objects: Vec<crate::perception::ApparentObjectView>,
    pub inventory: Vec<ItemView>,
    pub visible_actors: Vec<ActorView>,
    pub exits: Vec<ExitView>,
    pub known_places: Vec<KnownPlace>,
    /// The observer's plane and echoes of others; `None` without planes.
    pub plane: Option<crate::planes::PlaneObservation>,
}

/// Ordinary map-learning appearance facts, without inventory, combat or charts.
/// Shares the canonical projection and cosmetic policy with full Observation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapObservation {
    pub remembered_charge_facts: Vec<(ItemId, u16)>,
    pub visible_cells: tor_world::Shared<Vec<CellView>>,
    pub ground_items: Vec<GroundItemView>,
    pub exits: Vec<ExitView>,
}

/// Minimal fresh ordinary actor-reference rows, without cosmetic or item facts.
/// Duplicate body rows and their canonical order match full Observation exactly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ActorReferenceRow {
    pub id: ActorId,
    pub disclosure: crate::perception::ActorDisclosure,
}

pub(crate) struct ActorReferenceObservation {
    pub location: Location,
    pub visible_actors: Vec<ActorReferenceRow>,
}

/// One decision's disclosure plus the original illuminated eye-relative cells.
/// Tactile awareness and projected stair landings never become sight targeting.
pub(crate) struct DecisionSnapshot {
    pub view: Observation,
    /// Existing body-relative disclosure chart, including nonvisual awareness.
    pub scene: Arc<Vec<tor_world::SightCell>>,
    pub sight: Arc<Vec<tor_world::SightCell>>,
}

#[derive(Clone, Copy)]
enum ScenePurpose {
    Decision,
    Ordinary,
}

impl Game {
    pub(crate) fn decision_snapshot(&self, id: ActorId) -> Result<DecisionSnapshot, GameError> {
        let snapshot = self.scene_snapshot_shared_for(id, ScenePurpose::Decision)?;
        // Geometry and exactly witnessed classifications may be shared. Rich
        // entities, knowledge, effects and decision-visible facts remain fresh.
        let view = self.observe_in_snapshot(id, &snapshot)?;
        Ok(DecisionSnapshot {
            view,
            scene: snapshot.cells.clone(),
            sight: snapshot.sight.clone(),
        })
    }

    /// A free read using bounded exact three-dimensional sight through rotated
    /// portals, with ambient lighting and body-local awareness.
    /// Neither querying nor seeing through a portal counts as visiting a place.
    pub fn observe(&self, id: ActorId) -> Result<Observation, GameError> {
        self.observe_cached_scene(id).map(|(view, _)| view)
    }

    /// Construct fresh disclosure and return independently owned scene cells.
    /// Backend consumers that retain immutable geometry use `observe_shared_scene`.
    pub fn observe_scene(
        &self,
        id: ActorId,
    ) -> Result<(Observation, Vec<tor_world::SightCell>), GameError> {
        let (view, scene) = self.observe_shared_scene(id)?;
        crate::diagnostics::scene_cells_copied(scene.len());
        Ok((view, (*scene).clone()))
    }

    /// Fresh disclosure with shared geometry and exactly witnessed classifications.
    /// A caller that mutates its Arc-owned Vec must first detach its own copy.
    pub fn observe_shared_scene(
        &self,
        id: ActorId,
    ) -> Result<(Observation, Arc<Vec<tor_world::SightCell>>), GameError> {
        let (view, snapshot) = self.observe_cached_scene(id)?;
        Ok((view, snapshot.shared_cells()))
    }

    pub(crate) fn observe_cached_scene(
        &self,
        id: ActorId,
    ) -> Result<(Observation, Arc<CachedScene>), GameError> {
        let snapshot = self.scene_snapshot_shared(id)?;
        let view = self.observe_in_snapshot(id, &snapshot)?;
        Ok((view, snapshot))
    }

    /// Recompute current actor disclosure, borrowing only exact cached geometry.
    pub(crate) fn observe_actor_references(
        &self,
        id: ActorId,
    ) -> Result<ActorReferenceObservation, GameError> {
        let snapshot = self.scene_snapshot_shared(id)?;
        self.observe_actor_references_in_snapshot(id, &snapshot)
    }

    /// Same ordinary classifier/row ordering at a caller's exact immutable scene.
    pub(crate) fn observe_actor_references_in_snapshot(
        &self,
        id: ActorId,
        snapshot: &CachedScene,
    ) -> Result<ActorReferenceObservation, GameError> {
        let indexes = snapshot.projection();
        let perceived = snapshot.classified_actors(self, id)?;
        let location = self
            .actors
            .get(&id)
            .ok_or(GameError::UnknownActor)?
            .location;
        let visible_actors =
            self.project_actor_rows(id, &indexes.cells, &perceived, |id, disclosure, _| {
                move |_| ActorReferenceRow { id, disclosure }
            });
        crate::diagnostics::actor_reference_vector(visible_actors.len());
        Ok(ActorReferenceObservation {
            location,
            visible_actors,
        })
    }

    /// One canonical row filter/order shared by rich and reference-only views.
    /// The per-subject mapper is constructed once, preserving worn-view work.
    fn project_actor_rows<'a, T, F>(
        &'a self,
        observer: ActorId,
        cells: &BTreeSet<Location>,
        perceived: &crate::perception::PerceptionProjection,
        mut project: impl FnMut(ActorId, crate::perception::ActorDisclosure, &'a crate::Actor) -> F,
    ) -> Vec<T>
    where
        F: FnMut(Location) -> T,
    {
        let mut rows = Vec::new();
        for (&subject, perceived) in perceived {
            let actor = &self.actors[&subject];
            let Some(locations) =
                self.projected_actor_locations(observer, subject, cells, perceived)
            else {
                continue;
            };
            let mut project = project(subject, perceived.disclosure, actor);
            for at in locations {
                rows.push(project(at));
            }
        }
        rows
    }

    /// The exact ordinary row-existence rule, shared with event authority.
    /// A classification alone is insufficient: its body must produce a row,
    /// and an observer's own anchor is never such a row.
    fn projected_actor_locations<'a>(
        &'a self,
        observer: ActorId,
        subject: ActorId,
        cells: &'a BTreeSet<Location>,
        perceived: &'a crate::perception::PerceivedActor,
    ) -> Option<impl Iterator<Item = Location> + 'a> {
        if !self.actors[&subject].alive() || perceived.disclosure.reference().is_none() {
            return None;
        }
        let anchor = self.actors[&observer].location;
        Some(perceived.body.iter().filter_map(move |&(at, _)| {
            (cells.contains(&at) && (subject != observer || at != anchor)).then_some(at)
        }))
    }

    /// Query canonical ordinary reference authority without materializing rows.
    /// Callers supply one current classification and its exact scene cells.
    pub(crate) fn projected_actor_reference(
        &self,
        observer: ActorId,
        subject: ActorId,
        cells: &BTreeSet<Location>,
        projection: &crate::perception::PerceptionProjection,
    ) -> Option<crate::perception::ActorReferenceKind> {
        let perceived = projection.get(&subject)?;
        self.projected_actor_locations(observer, subject, cells, perceived)?
            .next()?;
        perceived.disclosure.reference()
    }

    /// Internal dependency membership includes apparent objects and concealed
    /// bodies, not merely actors for which a client reference can be minted.
    pub(crate) fn observation_depends_on_any(
        &self,
        observer: ActorId,
        subjects: &BTreeSet<ActorId>,
    ) -> Result<bool, GameError> {
        if subjects.is_empty() {
            return Ok(false);
        }
        let scene = self.scene_snapshot_shared(observer)?;
        Ok(scene
            .classified_actors(self, observer)?
            .keys()
            .any(|id| subjects.contains(id)))
    }

    /// Validate fallible observer projection inputs without constructing a view.
    /// This does not capture event authority or update observation knowledge.
    pub fn validate_observer_projection(&self, observer: ActorId) -> Result<(), GameError> {
        self.validate_observation_projection_inputs(observer)?;
        self.validate_event_observation_capacity(observer)
    }

    /// Fallible rich-projection checks not performed by minimal event facts.
    /// Keep this list adjacent to the canonical projection below.
    ///
    /// Anatomy slots need no check: an actor's [`crate::Anatomy`] is resolved
    /// against the game's rules when it is built.
    pub(crate) fn validate_observation_projection_inputs(
        &self,
        id: ActorId,
    ) -> Result<(), GameError> {
        let actor = self.actors.get(&id).ok_or(GameError::UnknownActor)?;
        self.world
            .region(actor.location.region)
            .ok_or(GameError::InvalidLocation)?;
        // An empty scene selects precisely the carried-item bucket.
        for (_, item) in self.items.perceived(id, &BTreeSet::new()) {
            if let Some(equipment) = &item.spec.equipment {
                self.content
                    .rules
                    .equipment_slot(&equipment.slot)
                    .ok_or(GameError::Rule(
                        crate::abilities::RuleError::InvalidDefinition,
                    ))?;
            }
        }
        self.projected_hallucination(id)?;
        Ok(())
    }

    fn project_item_identity<'a>(
        &self,
        id: ActorId,
        item: &'a crate::Item,
        eyes: &BTreeSet<Location>,
    ) -> (bool, bool, &'a str, Option<SupplyView>) {
        let actor = &self.actors[&id];
        let corpse_disclosed = item.corpse.is_some()
            && match item.location {
                ItemLocation::Carried(owner) => owner == id,
                ItemLocation::Ground(location) => eyes.contains(&location),
            };
        let identified = item_identity_known(actor, item, corpse_disclosed);
        let anonymous_corpse = item.corpse.is_some() && !identified;
        let name = if identified {
            &item.spec.name
        } else if anonymous_corpse {
            "corpse"
        } else {
            &item.spec.appearance
        };

        let known_supply = identified
            .then(|| item.spec.supply.as_ref())
            .flatten()
            .and_then(|supply| self.content.rules.supply(supply))
            .map(|supply| SupplyView {
                id: supply.id.clone(),
                name: supply.name.clone(),
            });
        (identified, anonymous_corpse, name, known_supply)
    }

    /// The name `observer` would give an item another actor carries: its
    /// identity only when already known, otherwise its unidentified appearance.
    /// This teaches nothing and grants no targeting handle.
    pub fn observed_carried_item_name(&self, observer: ActorId, item: ItemId) -> Option<String> {
        if !self.actors.contains_key(&observer) {
            return None;
        }
        let item = self.items.get(&item)?;
        let (_, _, name, _) = self.project_item_identity(observer, item, &BTreeSet::new());
        Some(name.to_owned())
    }

    /// Name and remembered facts of a physical item currently carried by the
    /// character. This projection does not read the device's actual balance or
    /// build a scene, and must be called on the pre-payment game.
    pub fn carried_operand_label(
        &self,
        owner: ActorId,
        item_id: ItemId,
    ) -> Option<(&str, crate::ItemKnowledge, Option<u16>)> {
        let actor = self.actors.get(&owner)?;
        let item = self.items.get(&item_id)?;
        if item.location != ItemLocation::Carried(owner) {
            return None;
        }
        let (identified, _, name, _) = self.project_item_identity(owner, item, &BTreeSet::new());
        let knowledge = Self::item_presentation_knowledge(actor, item_id, item, identified);
        let charges = identified
            .then(|| actor.known_charges.remembered(item_id))
            .flatten();
        Some((name, knowledge, charges))
    }

    /// Fast, non-disclosing prefilter for recording a move's item encounter.
    /// Actual presentation must still use the disclosed committed view.
    pub fn has_physical_items_underfoot(&self, observer: ActorId) -> bool {
        self.actors.get(&observer).is_some_and(|actor| {
            self.items
                .at(ItemLocation::Ground(actor.location))
                .next()
                .is_some()
        })
    }

    fn item_presentation_knowledge(
        observer: &crate::Actor,
        item_id: ItemId,
        item: &crate::Item,
        identified: bool,
    ) -> crate::ItemKnowledge {
        let known = observer.known_equipment.disclosed(item_id);
        if identified {
            item.spec.identified_presentation_knowledge(known)
        } else {
            known
        }
    }

    fn project_ground_item(
        &self,
        id: ActorId,
        item_id: ItemId,
        item: &crate::Item,
        location: Location,
        eyes: &BTreeSet<Location>,
    ) -> GroundItemView {
        let (identified, anonymous_corpse, name, known_supply) =
            self.project_item_identity(id, item, eyes);
        GroundItemView {
            identity: if identified {
                item.spec.identity.clone()
            } else {
                item.spec.class.unknown_identity()
            },
            knowledge: Self::item_presentation_knowledge(
                &self.actors[&id],
                item_id,
                item,
                identified,
            ),
            presentation: None,
            corpse: item
                .corpse
                .as_ref()
                .filter(|_| identified)
                .map(crate::CorpseState::appearance),
            class: item.spec.class,
            description: item_description(name),
            id: item_id,
            name: name.to_owned(),
            quantity: item.quantity,
            appearance: if anonymous_corpse {
                "corpse".into()
            } else {
                item.spec.appearance.clone()
            },
            identified,
            supply_reachable: known_supply.is_some() && self.touches_supply(id, location),
            known_supply,
            known_currency: identified.then_some(item.spec.currency).flatten(),
            location,
            asset: (!anonymous_corpse)
                .then(|| item.spec.asset.clone())
                .flatten(),
        }
    }

    /// Synchronous canonical appearance projection for committed map learning.
    /// This does not acquire event receipts or prepare detection charts.
    pub fn observe_map_shared_scene(
        &self,
        id: ActorId,
    ) -> Result<(MapObservation, Arc<Vec<tor_world::SightCell>>), GameError> {
        self.validate_observation_projection_inputs(id)?;
        let snapshot = self.scene_snapshot_shared(id)?;
        let indexes = snapshot.projection();
        let mut ground_items = Vec::new();
        for (item_id, item) in self.items.perceived(id, &indexes.cells) {
            if let ItemLocation::Ground(location) = item.location {
                if indexes.cells.contains(&location) {
                    crate::diagnostics::item_view(item.spec.concealed);
                    ground_items.push(self.project_ground_item(
                        id,
                        item_id,
                        item,
                        location,
                        &indexes.eyes,
                    ));
                }
            }
        }
        let (visible_cells, exits) =
            snapshot
                .raw_world_facts(self)
                .project(self, id, &snapshot.cells);
        let mut view = MapObservation {
            remembered_charge_facts: Vec::new(),
            visible_cells,
            ground_items,
            exits,
        };
        self.apply_hallucinated_map_presentation(id, &mut view, &snapshot.sight)?;
        let actor = &self.actors[&id];
        if !actor.known_charges.is_empty() {
            view.remembered_charge_facts = ground_charge_rows(&view.ground_items)
                .filter_map(|item| {
                    actor
                        .known_charges
                        .remembered(item)
                        .map(|count| (item, count))
                })
                .collect();
        }
        self.validate_event_observation_capacity(id)?;
        Ok((view, snapshot.shared_cells()))
    }

    /// The carried item's disclosed interactions, as its holder knows them.
    fn project_item_interaction(
        &self,
        id: ActorId,
        actor: &crate::Actor,
        item_id: ItemId,
        item: &crate::Item,
        identified: bool,
        knowledge: crate::ItemKnowledge,
    ) -> Result<crate::interactions::ItemInteractionView, GameError> {
        let profile = if identified && item.spec.equipment.is_some() {
            self.projectile_item_profile(id, item_id)
        } else {
            None
        };
        Ok(crate::interactions::ItemInteractionView {
            identifies: if identified {
                item.spec
                    .readable
                    .as_ref()
                    .and_then(|spec| spec.identify.clone())
                    .unwrap_or_default()
            } else {
                Vec::new()
            },
            throw_range: profile.as_ref().and_then(|p| p.thrown()),
            launch_range: profile
                .as_ref()
                .and_then(|p| p.launcher())
                .map(|launcher| launcher.range),
            portable_light: self.portable_light_view(id, item_id),
            item: item_id,
            slot: item
                .spec
                .equipment
                .as_ref()
                .map(|equipment| {
                    self.content
                        .rules
                        .equipment_slot(&equipment.slot)
                        .map(crate::EquipmentSlotView::from)
                        .ok_or(GameError::Rule(
                            crate::abilities::RuleError::InvalidDefinition,
                        ))
                })
                .transpose()?,
            equipped_slot: actor
                .equipment
                .iter()
                .find_map(|(slot, item)| (*item == item_id).then_some(*slot)),
            known_equipment: self.known_equipment_view(id, item_id),
            known_projectile_bonus: self.known_projectile_bonus_view(id, item_id),
            known_cursed: actor.known_equipment.curse(item_id),
            known_protected: knowledge.condition.protected,
            drinkable: item.spec.consumable.is_some(),
            readable: item.spec.readable.is_some(),
            zappable: item.spec.device.is_some(),
            device_activation: item.spec.device.as_ref().map(|device| {
                if identified
                    && self
                        .content
                        .rules
                        .ability(&device.ability)
                        .is_some_and(crate::abilities::self_device_definition_valid)
                {
                    crate::DeviceActivation::SelfTarget
                } else if identified
                    && self
                        .content
                        .rules
                        .ability(&device.ability)
                        .is_some_and(crate::abilities::self_polymorph_device_definition_valid)
                {
                    crate::DeviceActivation::DirectionOrSelf
                } else {
                    crate::DeviceActivation::Direction
                }
            }),
            charges: actor.known_charges.exact_balance(item_id),
            edible: item.spec.edible.is_some(),
        })
    }

    fn observe_in_snapshot(
        &self,
        id: ActorId,
        snapshot: &CachedScene,
    ) -> Result<Observation, GameError> {
        let _diagnostic_span = crate::diagnostics::spans::span("observe_projection");
        crate::diagnostics::observation();
        let actor = self.actors.get(&id).ok_or(GameError::UnknownActor)?;
        let scene = snapshot.cells.as_slice();
        let sight = snapshot.sight.as_slice();
        let ProjectionIndexes { cells, eyes, .. } = snapshot.projection();
        let visible = |location: Location| cells.contains(&location);
        let perceived = snapshot.classified_actors(self, id)?;
        let mut ground_items = Vec::new();
        let mut inventory = Vec::new();
        let mut item_interactions = Vec::new();
        for (item_id, item) in self.items.perceived(id, cells) {
            crate::diagnostics::item_view(item.spec.concealed);
            if let ItemLocation::Ground(location) = item.location {
                if visible(location) {
                    ground_items.push(self.project_ground_item(id, item_id, item, location, eyes));
                }
                continue;
            }
            let (identified, anonymous_corpse, name, known_supply) =
                self.project_item_identity(id, item, eyes);
            match item.location {
                ItemLocation::Carried(owner) if owner == id => {
                    let knowledge =
                        Self::item_presentation_knowledge(actor, item_id, item, identified);
                    if item.spec.equipment.is_some()
                        || item.spec.projectile.is_some()
                        || item.spec.consumable.is_some()
                        || item.spec.edible.is_some()
                        || item.spec.readable.is_some()
                        || item.spec.device.is_some()
                    {
                        item_interactions.push(self.project_item_interaction(
                            id, actor, item_id, item, identified, knowledge,
                        )?);
                    }
                    inventory.push(ItemView {
                        identity: if identified {
                            item.spec.identity.clone()
                        } else {
                            item.spec.class.unknown_identity()
                        },
                        knowledge,
                        corpse: item
                            .corpse
                            .as_ref()
                            .filter(|_| identified)
                            .map(crate::CorpseState::appearance),
                        class: item.spec.class,
                        description: item_description(name),
                        id: item_id,
                        name: name.to_owned(),
                        quantity: item.quantity,
                        appearance: if anonymous_corpse {
                            "corpse".into()
                        } else {
                            item.spec.appearance.clone()
                        },
                        identified,
                        known_supply,
                        known_currency: identified.then_some(item.spec.currency).flatten(),
                        asset: (!anonymous_corpse)
                            .then(|| item.spec.asset.clone())
                            .flatten(),
                    });
                }
                _ => {}
            }
        }
        let completed: Vec<_> = self
            .event_log
            .iter()
            .enumerate()
            .filter_map(|(index, event)| match event {
                crate::combat::CombatEvent::ItemCompleted {
                    actor,
                    work,
                    intention,
                } if *actor == id && self.owns_event_receipt(id, index) => {
                    Some(crate::interactions::ItemCompletionView {
                        work: work.clone(),
                        intention: *intention,
                    })
                }
                _ => None,
            })
            .collect();
        let refused: Vec<_> = self
            .event_log
            .iter()
            .enumerate()
            .filter_map(|(index, event)| match event {
                crate::combat::CombatEvent::ItemRefused {
                    actor,
                    work,
                    reason,
                    ..
                } if *actor == id && self.owns_event_receipt(id, index) => {
                    Some(crate::ItemRefusalView {
                        work: work.clone(),
                        reason: *reason,
                    })
                }
                _ => None,
            })
            .collect();
        let curse_blocked: Vec<_> = self
            .event_log
            .iter()
            .enumerate()
            .filter_map(|(index, event)| match event {
                crate::combat::CombatEvent::ItemCurseBlocked { actor, item, .. }
                    if *actor == id && self.owns_event_receipt(id, index) =>
                {
                    Some(*item)
                }
                _ => None,
            })
            .collect();
        let slots = (0..actor.anatomy.slots.len())
            .map(|socket| {
                actor
                    .anatomy
                    .slot(socket, &self.content.rules)
                    .map(crate::EquipmentSlotView::from)
                    .ok_or(GameError::Rule(
                        crate::abilities::RuleError::InvalidDefinition,
                    ))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let raw_world = snapshot.raw_world_facts(self);
        let (visible_cells, exits) = raw_world.project(self, id, scene);
        let mut view = Observation {
            linked_holds: self.linked_holds(id),
            interactions: (!actor.anatomy.slots.is_empty()
                || actor.pending.is_some()
                || actor.identification.is_some()
                || !item_interactions.is_empty()
                || !completed.is_empty()
                || !curse_blocked.is_empty()
                || !refused.is_empty())
            .then(|| crate::interactions::InteractionView {
                identification: self.identification_view(id),
                completed,
                curse_blocked,
                refused,
                slots,
                preparation: actor.pending.as_ref().map(|progress| {
                    crate::interactions::PreparationView {
                        work: progress.plan.work(),
                        remaining: if progress.active {
                            progress.remaining.saturating_sub(
                                self.actor_clock(id).saturating_sub(progress.started),
                            )
                        } else {
                            progress.remaining
                        },
                        active: progress.active,
                    }
                }),
                inventory: item_interactions,
            }),
            combat: self.combat_view(id, &perceived),
            motion: self.motion_view_active(id).then_some(MotionView {
                airborne: self.airborne(id),
                velocity: actor.motion.velocity,
                displaced: self.physics.displaced.contains(&id),
                impacted: self
                    .physics
                    .impacts
                    .iter()
                    .any(|e| e.entity == crate::PhysicsEntity::Actor(id)),
            }),
            actor: id,
            tick: self.tick,
            location: actor.location,
            asset: actor.current_body_asset(),
            gender: actor.current_body_gender(),
            worn: self.worn_view(actor),
            region: self
                .world
                .region(actor.location.region)
                .ok_or(GameError::InvalidLocation)?
                .clone(),
            ground_items,
            remembered_charge_facts: Vec::new(),
            apparent_objects: perceived
                .iter()
                .filter_map(|(subject, perceived)| {
                    if perceived.disclosure != crate::perception::ActorDisclosure::ApparentObject
                        || !self.actors[subject].alive()
                    {
                        return None;
                    }
                    let state = &self.actors[subject];
                    visible(state.location).then(|| crate::perception::ApparentObjectView {
                        presentation: None,
                        subject: *subject,
                        location: state.location,
                        appearance: state.guise.appearance().expect("classified guise").clone(),
                    })
                })
                .collect(),
            visible_cells,
            inventory,
            visible_actors: self.project_actor_rows(
                id,
                cells,
                &perceived,
                |other_id, disclosure, other| {
                    let true_form = disclosure == crate::perception::ActorDisclosure::Creature;
                    let airborne = true_form && self.airborne(other_id);
                    let gender = true_form.then(|| other.current_body_gender()).flatten();
                    let worn = if true_form {
                        self.worn_view(other)
                    } else {
                        Vec::new()
                    };
                    move |location| ActorView {
                        airborne,
                        presentation: None,
                        disclosure,
                        name: if true_form {
                            projected_actor_name(actor, other).to_owned()
                        } else {
                            String::new()
                        },
                        id: other_id,
                        location,
                        asset: true_form.then(|| other.current_body_asset()).flatten(),
                        gender,
                        worn: worn.clone(),
                    }
                },
            ),
            exits,
            known_places: actor
                .visited
                .iter()
                .map(|&id| KnownPlace {
                    id,
                    name: self
                        .world
                        .known_region(id)
                        .expect("visited region is known")
                        .name
                        .clone(),
                })
                .collect(),
            plane: self.plane_observation(id),
        };
        if self.planes.is_some() {
            // Actors on other planes perceived as if here: a cross-plane
            // striker's channel sight and glimpses, reusing `view.plane` echoes.
            for (other_id, location) in self.cross_plane_rows_with_plane(id, view.plane.as_ref()) {
                if !cells.contains(&location) {
                    continue;
                }
                if let Some(combat) = &mut view.combat {
                    if !combat.actors.iter().any(|(actor, ..)| *actor == other_id) {
                        if let Some(row) = self.combat_actor_view(
                            id,
                            other_id,
                            crate::perception::ActorDisclosure::Creature,
                        ) {
                            combat.actors.push(row);
                        }
                    }
                }
                let other = &self.actors[&other_id];
                view.visible_actors.push(ActorView {
                    airborne: self.airborne(other_id),
                    presentation: None,
                    disclosure: crate::perception::ActorDisclosure::Creature,
                    name: projected_actor_name(actor, other).to_owned(),
                    id: other_id,
                    location,
                    asset: other.current_body_asset(),
                    gender: other.current_body_gender(),
                    worn: self.worn_view(other),
                });
            }
        }
        self.apply_hallucinated_presentation(&mut view, sight)?;
        if !actor.known_charges.is_empty() {
            view.remembered_charge_facts = ground_charge_rows(&view.ground_items)
                .chain(
                    view.inventory
                        .iter()
                        .filter(|item| item.identified)
                        .map(|item| item.id),
                )
                .filter_map(|item| {
                    actor
                        .known_charges
                        .remembered(item)
                        .map(|count| (item, count))
                })
                .collect();
        }
        Ok(view)
    }

    /// Closed undiscovered entrances disclose the same solid appearance as the wall.
    /// Opening remains one shared physical world change for every observer.
    // Retain the direct concealment witness used by the independent awareness tests.
    #[cfg(test)]
    fn concealed_door_wall(&self, actor: ActorId, location: Location) -> bool {
        self.door_concealed(
            actor,
            self.world.door(location),
            self.world.secret_door(location).is_some(),
        )
    }

    fn door_concealed(&self, actor: ActorId, door: Option<tor_world::Door>, secret: bool) -> bool {
        secret
            && door.is_some_and(|door| {
                !door.open
                    && !self.feature_known(actor, tor_world::ConcealedFeatureId::Door(door.id))
            })
    }

    /// Classify the same canonical door feature as observation, without
    /// treating a raw concealed fixture as a perceptible obstacle.
    pub(crate) fn disclosed_door_at(
        &self,
        actor: ActorId,
        location: Location,
    ) -> Option<tor_world::Door> {
        let door = self.world.door(location)?;
        let secret = self.world.secret_door(location).is_some();
        (!self.door_concealed(actor, Some(door), secret)).then_some(door)
    }

    fn trap_contacts_in_scene(
        &self,
        actor: ActorId,
        scene: &[tor_world::SightCell],
    ) -> BTreeSet<Location> {
        let mut contacts = self.physical_contact_locations_in_scene(actor, scene);
        if let Some(owner) = self.actors.get(&actor) {
            if let Some(body) = self.body_cells(owner.location, owner.orientation, &owner.body) {
                contacts.extend(body.into_iter().map(|(location, _)| location));
            }
        }
        contacts
    }

    pub(crate) fn trap_reachable(&self, actor: ActorId, location: Location) -> bool {
        self.scene_snapshot(actor).is_ok_and(|(scene, _)| {
            scene.iter().any(|cell| cell.location == location)
                && self
                    .trap_contacts_in_scene(actor, &scene)
                    .contains(&location)
        })
    }

    fn disclosed_door_approaches(
        &self,
        scene: &[tor_world::SightCell],
        door: Location,
    ) -> Vec<Location> {
        self.door_approaches_among(scene, door, true)
    }

    /// With `filtered`, only cells beside an occurrence of the door are
    /// considered. Tests compare that against considering every cell.
    fn door_approaches_among(
        &self,
        scene: &[tor_world::SightCell],
        door: Location,
        filtered: bool,
    ) -> Vec<Location> {
        let mut approaches = BTreeSet::new();
        // An approach needs the door seen one horizontal step away, so only
        // cells beside one of its occurrences can qualify. Checking that first
        // skips only candidates the final test below would reject.
        let doors: Vec<Position> = scene
            .iter()
            .filter(|cell| cell.location == door)
            .map(|cell| cell.offset)
            .collect();
        for from in scene {
            let beside = |x: i32, y: i32| {
                let target = Position {
                    x: from.offset.x + x,
                    y: from.offset.y + y,
                    z: from.offset.z,
                };
                doors.contains(&target)
            };
            if filtered && !(-1..=1).any(|x| (-1..=1).any(|y| (x, y) != (0, 0) && beside(x, y)))
                || !self.world.walkable(from.location)
            {
                continue;
            }
            for direction in Direction::HORIZONTAL {
                let (dx, dy, _) = direction.delta();
                if filtered && !beside(dx, dy) {
                    continue;
                }
                let local = direction.rotated(from.rotation);
                let reach = if let Some((a, b)) = direction.components() {
                    self.world.diagonal_reach(from.location, local, |side| {
                        !self.occupied(side)
                            && [a, b].into_iter().any(|first| {
                                let Some((next, turns)) = self
                                    .world
                                    .movement_neighbor(from.location, first.rotated(from.rotation))
                                else {
                                    return false;
                                };
                                let (sx, sy, _) = first.delta();
                                next == side
                                    && scene.iter().any(|seen| {
                                        seen.location == side
                                            && seen.rotation
                                                == tor_world::compose_rotation(from.rotation, turns)
                                            && seen.offset
                                                == Position {
                                                    x: from.offset.x + sx,
                                                    y: from.offset.y + sy,
                                                    z: from.offset.z,
                                                }
                                    })
                            })
                    })
                } else {
                    self.reach(from.location, local)
                };
                let Some((to, turns)) = reach else {
                    continue;
                };
                if to != door {
                    continue;
                }
                let rotation = tor_world::compose_rotation(from.rotation, turns);
                if scene.iter().any(|target| {
                    target.location == door
                        && target.rotation == rotation
                        && target.offset
                            == Position {
                                x: from.offset.x + dx,
                                y: from.offset.y + dy,
                                z: from.offset.z,
                            }
                }) {
                    approaches.insert(from.location);
                }
            }
        }
        approaches.into_iter().collect()
    }

    /// Backend-resolved view occurrences. A location may be seen at several
    /// offsets. Sight starts at the centre of the body's eye cell; offsets are
    /// relative to the actor's reference cell in its body frame.
    pub fn scene(&self, id: ActorId) -> Result<Vec<tor_world::SightCell>, GameError> {
        let mut sight = Vec::new();
        let scene = self.compute_scene(id, &mut |cells: &[tor_world::SightCell]| {
            sight.extend_from_slice(cells)
        })?;
        self.cache_scene(id, &scene, &sight)?;
        Ok(scene)
    }

    fn cache_scene(
        &self,
        id: ActorId,
        scene: &[tor_world::SightCell],
        sight: &[tor_world::SightCell],
    ) -> Result<(), GameError> {
        let witness = self.scene_witness(id)?;
        crate::diagnostics::scene_cells_copied(scene.len() + sight.len());
        self.insert_scene(
            id,
            Arc::new(CachedScene::new(witness, scene.to_vec(), sight.to_vec())),
        );
        Ok(())
    }

    fn insert_scene(&self, id: ActorId, scene: Arc<CachedScene>) {
        let mut cache = self.lifecycle.scenes.0.lock().expect("actor scene cache");
        if cache.len() >= 512 && !cache.contains_key(&id) {
            cache.pop_first();
        }
        cache.insert(id, scene);
    }

    pub(crate) fn scene_witness(&self, id: ActorId) -> Result<SceneWitness, GameError> {
        Ok(SceneWitness {
            world: self.world.perception_snapshot(),
            emitters: self.emitter_signature(),
            actor: self.actor_scene_witness(id)?,
        })
    }
    pub(crate) fn actor_scene_witness(&self, id: ActorId) -> Result<ActorSceneWitness, GameError> {
        let actor = self.actors.get(&id).ok_or(GameError::UnknownActor)?;
        Ok(ActorSceneWitness {
            location: actor.location,
            orientation: actor.orientation,
            body: actor.body.clone(),
            disclosed: self.alive(id) || self.combat.selected == Some(id),
            sight: actor.perception().sight,
            nonvisual_range: actor.nonvisual_range(),
        })
    }

    /// Geometry and exact eye sight share one cache witness and one computation.
    /// The mutex is released before any projection, index construction or nested read.
    pub(crate) fn scene_snapshot_shared(&self, id: ActorId) -> Result<Arc<CachedScene>, GameError> {
        self.scene_snapshot_shared_for(id, ScenePurpose::Ordinary)
    }

    fn scene_snapshot_shared_for(
        &self,
        id: ActorId,
        purpose: ScenePurpose,
    ) -> Result<Arc<CachedScene>, GameError> {
        let witness = self.scene_witness(id)?;
        let cached = {
            let cache = self.lifecycle.scenes.0.lock().expect("actor scene cache");
            cache
                .get(&id)
                .filter(|cached| cached.witness == witness)
                .cloned()
        };
        if let Some(cached) = cached {
            return Ok(cached);
        }
        let mut sight = Vec::new();
        let scene =
            self.compute_scene_for(id, purpose, &mut |cells: &[tor_world::SightCell]| {
                sight.extend_from_slice(cells)
            })?;
        // Move fresh arrays into shared ownership. No element clone is needed.
        let snapshot = Arc::new(CachedScene::new(witness, scene, sight));
        self.insert_scene(id, snapshot.clone());
        Ok(snapshot)
    }

    pub(crate) fn scene_snapshot(
        &self,
        id: ActorId,
    ) -> Result<(Vec<tor_world::SightCell>, Vec<tor_world::SightCell>), GameError> {
        let snapshot = self.scene_snapshot_shared(id)?;
        crate::diagnostics::scene_cells_copied(snapshot.cells.len() + snapshot.sight.len());
        Ok(((*snapshot.cells).clone(), (*snapshot.sight).clone()))
    }

    /// Streaming's compatibility result owns only disclosed cells; eye sight stays shared.
    pub(crate) fn streaming_scene(
        &self,
        id: ActorId,
    ) -> Result<Vec<tor_world::SightCell>, GameError> {
        let snapshot = self.scene_snapshot_shared(id)?;
        crate::diagnostics::scene_cells_copied(snapshot.cells.len());
        Ok((*snapshot.cells).clone())
    }

    /// Ordinary disclosed-location membership. Physical contact is a separate gate.
    pub(crate) fn scene_contains(&self, id: ActorId, at: Location) -> Result<bool, GameError> {
        crate::diagnostics::scene_membership_lookup();
        Ok(self.scene_snapshot_shared(id)?.contains(at))
    }

    fn compute_scene(
        &self,
        id: ActorId,
        sight_observer: &mut impl FnMut(&[tor_world::SightCell]),
    ) -> Result<Vec<tor_world::SightCell>, GameError> {
        self.compute_scene_for(id, ScenePurpose::Ordinary, sight_observer)
    }

    fn compute_scene_for(
        &self,
        id: ActorId,
        purpose: ScenePurpose,
        sight_observer: &mut impl FnMut(&[tor_world::SightCell]),
    ) -> Result<Vec<tor_world::SightCell>, GameError> {
        let actor = self.actors.get(&id).ok_or(GameError::UnknownActor)?;
        self.compute_scene_at(
            id,
            actor.location,
            actor.orientation,
            purpose,
            sight_observer,
        )
    }

    pub(crate) fn scene_snapshot_at_placement(
        &self,
        id: ActorId,
        placement: crate::abilities::Placement,
    ) -> Result<(Vec<tor_world::SightCell>, Vec<tor_world::SightCell>), GameError> {
        let actor = self.actors.get(&id).ok_or(GameError::UnknownActor)?;
        if actor.location == placement.location && actor.orientation == placement.orientation {
            return self.scene_snapshot(id);
        }
        let mut sight = Vec::new();
        let scene = self.compute_scene_at(
            id,
            placement.location,
            placement.orientation,
            ScenePurpose::Ordinary,
            &mut |cells: &[tor_world::SightCell]| sight.extend_from_slice(cells),
        )?;
        Ok((scene, sight))
    }
    fn compute_scene_at(
        &self,
        id: ActorId,
        location: Location,
        orientation: u8,
        purpose: ScenePurpose,
        sight_observer: &mut impl FnMut(&[tor_world::SightCell]),
    ) -> Result<Vec<tor_world::SightCell>, GameError> {
        if !self.alive(id) && self.combat.selected != Some(id) && self.actors.contains_key(&id) {
            return Ok(Vec::new());
        }
        crate::diagnostics::scene();
        match purpose {
            ScenePurpose::Decision => crate::diagnostics::decision_scene(),
            ScenePurpose::Ordinary => crate::diagnostics::ordinary_scene(),
        }
        let actor = self.actors.get(&id).ok_or(GameError::UnknownActor)?;
        let body = &actor.body;
        let Some((eye, eye_frame)) = self.eye_at(location, orientation, body) else {
            return Ok(Vec::new());
        };
        // The body frame is carried across any portal inside the body, so
        // eye-frame offsets are body-frame offsets from the eye cell.
        let [ex, ey, ez] = body.eye;
        let mut scene = if actor.perception().sight {
            self.illuminated_scene(eye, eye_frame, SIGHT_RANGE)
        } else {
            Vec::new()
        };
        sight_observer(&scene);
        for cell in &mut scene {
            cell.offset.x += ex;
            cell.offset.y += ey;
            cell.offset.z += ez;
        }
        let nonvisual = self.nonvisual_awareness_at(
            location,
            orientation,
            body,
            actor.nonvisual_range(),
            actor.perception().sight,
        );
        let local = merge_perception(
            self.local_awareness_at(location, orientation, body),
            nonvisual,
        );
        let mut scene = merge_perception(local, scene);
        // Abstract stair links are traversal, not geometry: standing on one
        // discloses its landing as a separate occurrence beyond physical sight.
        for direction in [Direction::Up, Direction::Down] {
            if self.world.is_stair(location, direction) {
                let Some(to) = self.world.link_destination(location, direction) else {
                    continue;
                };
                if !self.world.contains(to) {
                    continue;
                }
                scene.push(tor_world::SightCell {
                    physical: false,
                    location: to,
                    rotation: tor_world::compose_rotation(
                        orientation,
                        self.world.crossing_rotation(location, direction),
                    ),
                    offset: stair_landing_offset(body, direction),
                    wall: self.world.is_wall(to),
                    visible_faces: 0,
                });
            }
        }
        scene.sort_by_key(|c| c.offset);
        Ok(scene)
    }

    pub(crate) fn local_awareness(&self, id: ActorId) -> Vec<tor_world::SightCell> {
        let Some(actor) = self.actors.get(&id) else {
            return Vec::new();
        };
        self.local_awareness_at(actor.location, actor.orientation, &actor.body)
    }

    pub(crate) fn local_awareness_at(
        &self,
        location: Location,
        orientation: u8,
        body: &crate::BodySpec,
    ) -> Vec<tor_world::SightCell> {
        let mut scene = Vec::new();
        if let Some(occupied) = self.body_cells(location, orientation, body) {
            let mut occupied: Vec<_> = body.cells.iter().copied().zip(occupied).collect();
            occupied.sort_by_key(|(offset, _)| *offset);
            // Authored cell order must not let a neighbour projection replace
            // another occupied cell at a join with different reverse geometry.
            for &(offset, (location, frame)) in &occupied {
                scene.push(tor_world::SightCell {
                    physical: true,
                    location,
                    rotation: frame,
                    offset: Position {
                        x: offset[0],
                        y: offset[1],
                        z: offset[2],
                    },
                    wall: self.world.is_wall(location),
                    visible_faces: 0,
                });
            }
            for (offset, (location, frame)) in occupied {
                for mut cell in self.world.neighborhood_scene(location, frame) {
                    cell.offset.x += offset[0];
                    cell.offset.y += offset[1];
                    cell.offset.z += offset[2];
                    scene.push(cell);
                }
            }
        }
        scene
    }

    /// Unlike the preserved immediate neighbourhood, extended nonvisual
    /// perception obeys ordinary physical occlusion and Manhattan distance.
    /// Body origins preserve range for tall/wide actors and portal-local frames.
    /// This layer never enters the separate eye-sight vector.
    fn nonvisual_awareness_at(
        &self,
        location: Location,
        orientation: u8,
        body: &crate::BodySpec,
        range: u8,
        sight: bool,
    ) -> Vec<tor_world::SightCell> {
        if range <= 1 {
            return Vec::new();
        }
        let Some(occupied) = self.body_cells(location, orientation, body) else {
            return Vec::new();
        };
        let mut origins: Vec<_> = body.cells.iter().copied().zip(occupied).collect();
        origins.sort_by_key(|(offset, _)| *offset);
        let mut result = Vec::new();
        let portable_lit = self.portable_lit_cells();
        for (offset, (at, frame)) in origins {
            for mut cell in self.world.eye_scene(at, frame, range) {
                // Usable illuminated sight retains its normal eye-origin gate.
                // Blindness uses this same range, not a second reduced layer.
                if sight
                    && (self.world.is_lit(cell.location) == Some(true)
                        || portable_lit.contains(&cell.location))
                {
                    continue;
                }
                // Nonvisual sensing discloses the shape of an obstruction.
                // Surface markings require an eye-visible occurrence.
                cell.visible_faces = 0;
                cell.offset.x += offset[0];
                cell.offset.y += offset[1];
                cell.offset.z += offset[2];
                result.push(cell);
            }
        }
        result
    }

    /// The geometry-only pair used by streaming; live relationship pins are
    /// deliberately computed by the settlement pass, not retained here.
    pub(crate) fn streaming_actor_regions(
        &self,
        id: ActorId,
    ) -> (BTreeSet<RegionId>, Vec<RegionId>) {
        crate::diagnostics::streaming_actor_region_query();
        let compute = || (self.reach_regions(id), self.perception_scene_regions(id));
        let cached = self.scene_witness(id).ok().and_then(|witness| {
            self.lifecycle
                .scenes
                .0
                .lock()
                .expect("actor scene cache")
                .get(&id)
                .filter(|snapshot| snapshot.witness == witness)
                .cloned()
        });
        // Never manufacture a scene solely for streaming or retain live pins.
        // The existing scene witness proves body, senses, world and emitters;
        // it deliberately over-invalidates this narrower geometric component.
        match cached {
            Some(snapshot) => snapshot.streaming.get_or_init(compute).clone(),
            None => compute(),
        }
    }

    /// Load-only geometry dependencies for exactly the actor scene above.
    /// Disclosure remains the merged scene; loading a blocker is not seeing it.
    pub(crate) fn perception_scene_regions(&self, id: ActorId) -> Vec<RegionId> {
        let Some(actor) = self.actors.get(&id) else {
            return Vec::new();
        };
        let mut regions = BTreeSet::new();
        if let Some((eye, frame)) = self.eye(id) {
            regions.extend(
                self.world
                    .illuminated_eye_scene_regions(eye, frame, SIGHT_RANGE)
                    .unwrap_or_default(),
            );
        }
        if !self.emitter_signature().0.is_empty() {
            regions.extend(self.light_required_regions());
            if let Some((eye, frame)) = self.eye(id) {
                regions.extend(
                    self.world
                        .eye_scene_regions(eye, frame, SIGHT_RANGE)
                        .unwrap_or_default(),
                );
            }
        }
        let range = actor.nonvisual_range();
        if range > 1 {
            if let Some(body) = self.body_cells(actor.location, actor.orientation, &actor.body) {
                for (at, frame) in body {
                    regions.extend(
                        self.world
                            .eye_scene_regions(at, frame, range)
                            .unwrap_or_default(),
                    );
                }
            }
        }
        regions.into_iter().collect()
    }

    /// The loaded actor's eye cell and frame, if its body resolves.
    pub(crate) fn eye(&self, id: ActorId) -> Option<(Location, u8)> {
        let actor = self.actors.get(&id)?;
        self.eye_at(actor.location, actor.orientation, &actor.body)
    }

    fn eye_at(
        &self,
        location: Location,
        orientation: u8,
        body: &crate::BodySpec,
    ) -> Option<(Location, u8)> {
        let eye_index = body.cells.iter().position(|cell| *cell == body.eye)?;
        self.body_cells(location, orientation, body)
            .map(|cells| cells[eye_index])
    }
}

/// Local awareness takes precedence over eye projection in the body chart.
/// Stable ordering keeps occupied cells (first in local awareness) authoritative.
pub(crate) fn merge_perception(
    mut local: Vec<tor_world::SightCell>,
    distant: Vec<tor_world::SightCell>,
) -> Vec<tor_world::SightCell> {
    local.extend(distant);
    local.sort_by_key(|cell| cell.offset);
    local.dedup_by(|later, kept| {
        if later.offset != kept.offset {
            return false;
        }
        // Preserve the authoritative body-chart occupant. Eye sight may add
        // face detail only for the same occurrence in the same local frame.
        if later.location == kept.location && later.rotation == kept.rotation {
            kept.visible_faces |= later.visible_faces;
        }
        true
    });
    local
}

/// Initial authored appearance catalog. These cosmetic stubs do not add item rules.
/// Empty when nothing is authored; clients decide how to say so.
fn item_description(name: &str) -> String {
    match name {
        "copper token" => "A small copper disc, stamped with a worn spiral.",
        "silver token" => "A small silver disc, stamped with a worn spiral.",
        "iron token" => "A small iron disc, stamped with a worn spiral.",
        "stone tablet" => "A weathered slab of stone. Shallow marks run across its surface.",
        _ => "",
    }
    .into()
}

#[cfg(test)]
#[path = "observation_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "observation_awareness_tests.rs"]
mod awareness_tests;

#[cfg(test)]
#[path = "observation_body_tests.rs"]
mod body_tests;

#[cfg(test)]
#[path = "observation_contact_tests.rs"]
mod contact_tests;

/// Shared identity disclosure rule. The caller determines whether the
/// observer owns or can see a corpse at the relevant instant.
pub(crate) fn item_identity_known(
    actor: &crate::Actor,
    item: &crate::Item,
    corpse_disclosed: bool,
) -> bool {
    actor.knowledge.contains(&item.spec.identity)
        || if item.corpse.is_some() {
            corpse_disclosed
        } else {
            !item.spec.concealed
        }
}
