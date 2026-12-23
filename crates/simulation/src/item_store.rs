//! Authoritative items and derived region-local location/owner indexes.
//! No mutable map reference escapes this store. Indexes are rebuilt from the
//! authoritative entries on restore, and never form part of a save schema.
use crate::mutation::{MutationChange, MutationCursor, MutationLedger};
use crate::navigation_map::RegionMap;
use crate::{ActorId, Item, ItemId, ItemLocation};
use std::cmp::Reverse;
use std::collections::{btree_map, btree_set, BTreeMap, BTreeSet, BinaryHeap};
use std::ops::Deref;
use tor_world::{Location, Shared};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Locations {
    ground: Shared<RegionMap<Location, Shared<BTreeSet<ItemId>>>>,
    carried: Shared<BTreeMap<ActorId, Shared<BTreeSet<ItemId>>>>,
}

impl Locations {
    fn ids(&self, at: ItemLocation) -> Option<&BTreeSet<ItemId>> {
        match at {
            ItemLocation::Ground(at) => self.ground.get(&at).map(|ids| &**ids),
            ItemLocation::Carried(owner) => self.carried.get(&owner).map(|ids| &**ids),
        }
    }

    fn insert(&mut self, at: ItemLocation, id: ItemId) {
        match at {
            ItemLocation::Ground(at) => {
                if !self.ground.contains_key(&at) {
                    self.ground.insert(at, Shared::default());
                }
                self.ground
                    .get_mut(&at)
                    .expect("location inserted")
                    .insert(id);
            }
            ItemLocation::Carried(owner) => {
                self.carried.entry(owner).or_default().insert(id);
            }
        }
    }

    fn remove(&mut self, at: ItemLocation, id: ItemId) {
        match at {
            ItemLocation::Ground(at) => {
                let ids = self.ground.get_mut(&at).expect("indexed ground item");
                assert!(ids.remove(&id), "indexed item identity");
                if ids.is_empty() {
                    self.ground.remove(&at);
                }
            }
            ItemLocation::Carried(owner) => {
                let ids = self.carried.get_mut(&owner).expect("indexed carried item");
                assert!(ids.remove(&id), "indexed item identity");
                if ids.is_empty() {
                    self.carried.remove(&owner);
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ItemMutation {
    pub(crate) before: Option<ItemLocation>,
    pub(crate) after: Option<ItemLocation>,
    /// Whether the item was an active ground scare before the change.
    pub(crate) was_ground_scare: bool,
}
impl MutationChange for ItemMutation {
    /// The earliest state is the interval's start.
    fn append(&mut self, later: &Self) {
        self.after = later.after;
    }
}

/// A ground item whose scare is active: not warded against being dropped.
pub(crate) fn is_ground_scare(item: &Item) -> bool {
    matches!(item.location, ItemLocation::Ground(_))
        && item.spec.ground_scare.is_some()
        && item.spec.drop_ward_ticks.is_none()
}

#[derive(Clone, Default)]
pub(crate) struct ItemStore {
    entries: Shared<BTreeMap<ItemId, Item>>,
    locations: Locations,
    claimed: Shared<BTreeSet<ItemId>>,
    fuel: Shared<BTreeSet<ItemId>>,
    /// Items for which [`is_ground_scare`] holds.
    ground_scares: Shared<BTreeSet<ItemId>>,
    hunger_items: Shared<BTreeSet<ItemId>>,
    ward_count: usize,
    mutations: MutationLedger<ItemId, ItemMutation>,
}

// Mutation history is derived candidate-local evidence, not authoritative state.
impl std::fmt::Debug for ItemStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ItemStore")
            .field("entries", &self.entries)
            .field("locations", &self.locations)
            .field("claimed", &self.claimed)
            .field("fuel", &self.fuel)
            .finish()
    }
}
impl PartialEq for ItemStore {
    fn eq(&self, other: &Self) -> bool {
        self.entries == other.entries
            && self.locations == other.locations
            && self.claimed == other.claimed
            && self.fuel == other.fuel
    }
}
impl Eq for ItemStore {}

/// Map operations without a recorded counterpart below read every region.
impl Deref for ItemStore {
    type Target = BTreeMap<ItemId, Item>;
    #[track_caller]
    fn deref(&self) -> &Self::Target {
        crate::read_set::scan();
        &self.entries
    }
}

impl std::ops::Index<&ItemId> for ItemStore {
    type Output = Item;
    fn index(&self, id: &ItemId) -> &Item {
        self.get(id).expect("indexed item")
    }
}

impl ItemStore {
    /// The item `id`, recording a read of where it is.
    pub fn get(&self, id: &ItemId) -> Option<&Item> {
        let item = self.entries.get(id);
        match item {
            Some(item) => crate::read_set::item_at(item.location),
            None => crate::read_set::absent(id.0),
        }
        item
    }

    pub fn contains_key(&self, id: &ItemId) -> bool {
        self.get(id).is_some()
    }

    #[track_caller]
    pub fn iter(&self) -> btree_map::Iter<'_, ItemId, Item> {
        crate::read_set::scan();
        self.entries.iter()
    }

    #[track_caller]
    pub fn values(&self) -> btree_map::Values<'_, ItemId, Item> {
        crate::read_set::scan();
        self.entries.values()
    }

    /// Every loaded item, in identity order, read as every loaded region.
    pub(crate) fn loaded_iter(
        &self,
        _: crate::read_set::Loaded,
    ) -> btree_map::Iter<'_, ItemId, Item> {
        self.entries.iter()
    }

    /// Items whose records differ from `base`'s, in identity order.
    pub(crate) fn changed_items(&self, base: &Self) -> Vec<ItemId> {
        if self.entries.shares_storage(&base.entries) {
            return Vec::new();
        }
        crate::write_set::changed_keys(&self.entries, &base.entries)
    }
    pub(crate) fn mutation_cursor(&self) -> MutationCursor<ItemId, ItemMutation> {
        self.mutations.cursor()
    }
    pub(crate) fn mutation_stamp(&self, id: &ItemId) -> Option<crate::mutation::MutationStamp> {
        let _ = self.get(id);
        self.mutations.stamp(id)
    }
    pub(crate) fn changes_since(
        &self,
        cursor: &MutationCursor<ItemId, ItemMutation>,
    ) -> Option<BTreeMap<ItemId, ItemMutation>> {
        self.mutations.changes_since(cursor)
    }
    pub(crate) fn certifies_since(&self, cursor: &MutationCursor<ItemId, ItemMutation>) -> bool {
        self.mutations.certifies_since(cursor)
    }

    pub fn from_entries(entries: BTreeMap<ItemId, Item>) -> Self {
        let mut mutations = MutationLedger::default();
        let mut locations = Locations::default();
        let mut claimed = BTreeSet::new();
        let mut fuel = BTreeSet::new();
        let mut ground_scares = BTreeSet::new();
        let mut ward_count = 0;
        let mut hunger_items = BTreeSet::new();
        for (&id, item) in &entries {
            mutations.publish(
                id,
                ItemMutation {
                    before: None,
                    after: Some(item.location),
                    was_ground_scare: false,
                },
                true,
            );
            locations.insert(item.location, id);
            ward_count += usize::from(item.ward.is_some());
            if suspends_hunger(item) {
                hunger_items.insert(id);
            }
            if item.fuel.is_some() {
                fuel.insert(id);
            }
            if is_ground_scare(item) {
                ground_scares.insert(id);
            }
            if !item.holds.is_empty() {
                claimed.insert(id);
            }
        }
        Self {
            entries: Shared::new(entries),
            locations,
            claimed: Shared::new(claimed),
            fuel: Shared::new(fuel),
            ground_scares: Shared::new(ground_scares),
            hunger_items: Shared::new(hunger_items),
            ward_count,
            mutations,
        }
    }

    /// Derived candidates only; actor, equipment and residency eligibility stay live.
    /// Reads the fuel index, then each fuelled item where it is.
    pub(crate) fn fuel_candidates(&self) -> impl Iterator<Item = (ItemId, &Item)> {
        crate::read_set::world(crate::WorldState::FuelledItems);
        self.fuel.iter().map(|id| {
            let item = &self.entries[id];
            crate::read_set::item_at(item.location);
            (*id, item)
        })
    }

    /// Whether the fuel index differs from `base`'s.
    pub(crate) fn fuel_changed(&self, base: &Self) -> bool {
        !self.fuel.shares_storage(&base.fuel) && *self.fuel != *base.fuel
    }

    /// Whether an active ground scare lies anywhere, loaded or not. Reads the
    /// scare index alone, so only a change in its membership conflicts.
    pub(crate) fn has_ground_scares(&self) -> bool {
        crate::read_set::world(crate::WorldState::GroundScares);
        !self.ground_scares.is_empty()
    }

    /// Whether the ground-scare index differs from `base`'s.
    pub(crate) fn ground_scares_changed(&self, base: &Self) -> bool {
        !self.ground_scares.shares_storage(&base.ground_scares)
            && *self.ground_scares != *base.ground_scares
    }

    #[track_caller]
    pub(crate) fn claimed(&self) -> impl Iterator<Item = (ItemId, &Item)> {
        crate::read_set::scan();
        self.claimed.iter().map(|id| (*id, &self.entries[id]))
    }

    pub fn at(&self, at: ItemLocation) -> impl Iterator<Item = ItemId> + '_ {
        crate::read_set::item_at(at);
        self.locations
            .ids(at)
            .into_iter()
            .flat_map(|ids| ids.iter().copied())
    }

    /// Cursor for candidate-local ownership changes. It does not clone an
    /// inventory, and removing the previous entry cannot invalidate progress.
    pub(crate) fn next_at_after(
        &self,
        at: ItemLocation,
        previous: Option<ItemId>,
    ) -> Option<ItemId> {
        crate::read_set::item_at(at);
        let ids = self.locations.ids(at)?;
        match previous {
            Some(id) => ids
                .range((std::ops::Bound::Excluded(id), std::ops::Bound::Unbounded))
                .next()
                .copied(),
            None => ids.first().copied(),
        }
    }

    pub fn perceived<'a>(
        &'a self,
        actor: ActorId,
        visible: &BTreeSet<Location>,
    ) -> impl Iterator<Item = (ItemId, &'a Item)> + 'a {
        crate::read_set::item_at(ItemLocation::Carried(actor));
        let mut last = None;
        for at in visible {
            if last != Some(at.region) {
                last = Some(at.region);
                crate::read_set::region(at.region);
            }
        }
        let mut buckets: Vec<_> = visible
            .iter()
            .take(if self.locations.ground.iter().next().is_none() {
                0
            } else {
                visible.len()
            })
            .filter_map(|&at| {
                crate::diagnostics::item_ground_probe();
                self.locations.ids(ItemLocation::Ground(at))
            })
            .chain(self.locations.ids(ItemLocation::Carried(actor)))
            .map(BTreeSet::iter)
            .collect();
        // If the buckets cover the complete store, every item is disclosed.
        // Avoid one tree lookup per item in dense visible piles. Partial views
        // still visit only the selected identities, regardless of world size.
        if buckets.iter().map(ExactSizeIterator::len).sum::<usize>() == self.entries.len() {
            return PerceivedItems::All(self.entries.iter());
        }
        let heads = buckets
            .iter_mut()
            .enumerate()
            .filter_map(|(bucket, ids)| ids.next().map(|&id| Reverse((id, bucket))))
            .collect();
        PerceivedItems::Indexed {
            entries: &self.entries,
            buckets,
            heads,
        }
    }

    /// Carriers of hunger-suspending items, read as every loaded region.
    pub(crate) fn hunger_suspending_owners(
        &self,
        _: crate::read_set::Loaded,
    ) -> impl Iterator<Item = ActorId> + '_ {
        self.hunger_items
            .iter()
            .filter_map(|id| match self.entries[id].location {
                ItemLocation::Carried(owner) => Some(owner),
                ItemLocation::Ground(_) => None,
            })
    }
    /// Whether `owner` carries a fuelled item, which may light the world.
    pub(crate) fn carries_fuel(&self, owner: ActorId) -> bool {
        self.at(ItemLocation::Carried(owner))
            .any(|id| self.fuel.contains(&id))
    }
    /// Whether `id` is a fuelled item.
    pub(crate) fn is_fuelled(&self, id: &ItemId) -> bool {
        self.fuel.contains(id)
    }
    /// Whether `owner` carries an item that suspends baseline hunger.
    pub(crate) fn carries_hunger_suspender(&self, owner: ActorId) -> bool {
        self.at(ItemLocation::Carried(owner))
            .any(|id| self.hunger_items.contains(&id))
    }
    #[track_caller]
    pub(crate) fn has_wards(&self) -> bool {
        crate::read_set::scan();
        self.ward_count != 0
    }

    pub fn insert(&mut self, id: ItemId, item: Item) -> Option<Item> {
        self.ward_count += usize::from(item.ward.is_some());
        set_membership(&mut self.hunger_items, id, suspends_hunger(&item));
        set_membership(&mut self.fuel, id, item.fuel.is_some());
        set_membership(&mut self.ground_scares, id, is_ground_scare(&item));
        let at = item.location;
        if item.holds.is_empty() {
            self.claimed.remove(&id);
        } else {
            self.claimed.insert(id);
        }
        let previous = self.entries.insert(id, item);
        if let Some(previous) = &previous {
            self.ward_count -= usize::from(previous.ward.is_some());
            self.locations.remove(previous.location, id);
        }
        self.locations.insert(at, id);
        self.mutations.publish(
            id,
            ItemMutation {
                before: previous.as_ref().map(|item| item.location),
                after: Some(at),
                was_ground_scare: previous.as_ref().is_some_and(is_ground_scare),
            },
            true,
        );
        previous
    }

    pub fn remove(&mut self, id: &ItemId) -> Option<Item> {
        let item = self.entries.remove(id)?;
        self.ward_count -= usize::from(item.ward.is_some());
        if suspends_hunger(&item) {
            self.hunger_items.remove(id);
        }
        self.claimed.remove(id);
        if item.fuel.is_some() {
            self.fuel.remove(id);
        }
        let was_ground_scare = is_ground_scare(&item);
        if was_ground_scare {
            self.ground_scares.remove(id);
        }
        self.locations.remove(item.location, *id);
        self.mutations.publish(
            *id,
            ItemMutation {
                before: Some(item.location),
                after: None,
                was_ground_scare,
            },
            false,
        );
        Some(item)
    }

    pub fn extend(&mut self, entries: impl IntoIterator<Item = (ItemId, Item)>) {
        for (id, item) in entries {
            self.insert(id, item);
        }
    }

    pub fn edit<R>(&mut self, id: ItemId, edit: impl FnOnce(&mut Item) -> R) -> Option<R> {
        let _ = self.get(&id);
        let item = self.entries.get_mut(&id)?;
        let guard = ItemEdit {
            mutations: &mut self.mutations,
            id,
            before: item.location,
            had_fuel: item.fuel.is_some(),
            suspended_hunger: suspends_hunger(item),
            had_ward: item.ward.is_some(),
            was_ground_scare: is_ground_scare(item),
            ward_count: &mut self.ward_count,
            hunger_items: &mut self.hunger_items,
            fuel: &mut self.fuel,
            ground_scares: &mut self.ground_scares,
            item,
            locations: &mut self.locations,
            claimed: &mut self.claimed,
        };
        Some(edit(guard.item))
    }

    pub fn shares_storage(&self, other: &Self) -> bool {
        self.entries.shares_storage(&other.entries)
    }

    pub(crate) fn weak_identity(&self) -> tor_world::SharedIdentity<BTreeMap<ItemId, Item>> {
        self.entries.weak_identity()
    }

    pub(crate) fn matches_identity(
        &self,
        identity: &tor_world::SharedIdentity<BTreeMap<ItemId, Item>>,
    ) -> bool {
        identity.matches(&self.entries)
    }
}

// Buckets have disjoint identities. Merge their ordered iterators without an
// allocation proportional to the number of disclosed items.
enum PerceivedItems<'a> {
    All(btree_map::Iter<'a, ItemId, Item>),
    Indexed {
        entries: &'a BTreeMap<ItemId, Item>,
        buckets: Vec<btree_set::Iter<'a, ItemId>>,
        heads: BinaryHeap<Reverse<(ItemId, usize)>>,
    },
}

impl<'a> Iterator for PerceivedItems<'a> {
    type Item = (ItemId, &'a Item);
    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::All(items) => items.next().map(|(&id, item)| (id, item)),
            Self::Indexed {
                entries,
                buckets,
                heads,
            } => {
                let Reverse((id, bucket)) = heads.pop()?;
                if let Some(&next) = buckets[bucket].next() {
                    heads.push(Reverse((next, bucket)));
                }
                Some((id, &entries[&id]))
            }
        }
    }
}

/// Makes `id`'s membership of `index` match `member`, copying a shared index
/// only when its membership changes.
fn set_membership(index: &mut Shared<BTreeSet<ItemId>>, id: ItemId, member: bool) {
    if index.contains(&id) != member {
        if member {
            index.insert(id);
        } else {
            index.remove(&id);
        }
    }
}

// Maintain indexes on early return and unwinding as well as ordinary edits.
fn suspends_hunger(item: &Item) -> bool {
    item.spec.suspends_baseline_hunger && matches!(item.location, ItemLocation::Carried(_))
}

struct ItemEdit<'a> {
    suspended_hunger: bool,
    had_ward: bool,
    was_ground_scare: bool,
    ward_count: &'a mut usize,
    hunger_items: &'a mut Shared<BTreeSet<ItemId>>,
    mutations: &'a mut MutationLedger<ItemId, ItemMutation>,
    id: ItemId,
    before: ItemLocation,
    had_fuel: bool,
    fuel: &'a mut Shared<BTreeSet<ItemId>>,
    ground_scares: &'a mut Shared<BTreeSet<ItemId>>,
    item: &'a mut Item,
    locations: &'a mut Locations,
    claimed: &'a mut BTreeSet<ItemId>,
}
impl Drop for ItemEdit<'_> {
    fn drop(&mut self) {
        self.mutations.publish(
            self.id,
            ItemMutation {
                before: Some(self.before),
                after: Some(self.item.location),
                was_ground_scare: self.was_ground_scare,
            },
            true,
        );
        if self.had_ward && matches!(self.item.location, ItemLocation::Carried(_)) {
            self.item.ward = None;
        }
        if self.had_ward != self.item.ward.is_some() {
            if self.had_ward {
                *self.ward_count -= 1;
            } else {
                *self.ward_count += 1;
            }
        }
        let suspended = suspends_hunger(self.item);
        if self.suspended_hunger != suspended {
            set_membership(self.hunger_items, self.id, suspended);
        }
        if self.had_fuel != self.item.fuel.is_some() {
            set_membership(self.fuel, self.id, self.item.fuel.is_some());
        }
        let ground_scare = is_ground_scare(self.item);
        if self.was_ground_scare != ground_scare {
            set_membership(self.ground_scares, self.id, ground_scare);
        }
        if self.item.holds.is_empty() {
            self.claimed.remove(&self.id);
        } else {
            self.claimed.insert(self.id);
        }
        if self.item.location != self.before {
            self.locations.remove(self.before, self.id);
            self.locations.insert(self.item.location, self.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ItemSpec, MotionState};
    use tor_world::{Position, RegionId};

    fn ground(region: u64, x: i32) -> ItemLocation {
        ItemLocation::Ground(Location {
            region: RegionId(region),
            position: Position { x, y: 0, z: 0 },
        })
    }

    fn item(location: ItemLocation) -> Item {
        Item {
            origin: crate::ItemOrigin::Direct,
            condition: crate::armor::ItemCondition::default(),
            charges: None,
            ward: None,
            projectile_claims: None,
            relocation_elapsed: None,
            fuel: None,
            corpse: None,
            holds: vec![],
            location,
            quantity: 1,
            spec: tor_world::Shared::new(ItemSpec::ordinary(
                "item.test.weight".parse().unwrap(),
                "weight".into(),
            )),
            motion: MotionState::default(),
            orientation: 0,
        }
    }

    #[test]
    fn fuel_index_tracks_restore_replace_edit_unwind_and_candidate_clones() {
        let fuel = crate::portable_light::FuelState {
            remaining: 10,
            lit: false,
        };
        let mut fueled = item(ground(1, 0));
        fueled.fuel = Some(fuel);
        let mut store = ItemStore::from_entries(BTreeMap::from([
            (ItemId(2), fueled.clone()),
            (ItemId(1), item(ground(1, 1))),
        ]));
        let ids = |s: &ItemStore| s.fuel_candidates().map(|(id, _)| id).collect::<Vec<_>>();
        assert_eq!(ids(&store), vec![ItemId(2)]);
        let retained = store.clone();
        store.edit(ItemId(1), |item| item.fuel = Some(fuel));
        assert_eq!(ids(&store), vec![ItemId(1), ItemId(2)]);
        assert_eq!(ids(&retained), vec![ItemId(2)]);
        let same_membership = store.clone();
        store.edit(ItemId(1), |item| item.fuel.as_mut().unwrap().remaining = 0);
        assert!(store.fuel.shares_storage(&same_membership.fuel));
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            store.edit(ItemId(1), |item| {
                item.fuel = None;
                panic!("edit unwinds");
            });
        }));
        assert!(result.is_err());
        assert_eq!(ids(&store), vec![ItemId(2)]);
        store.insert(ItemId(2), item(ground(1, 0)));
        assert!(ids(&store).is_empty());
        store.extend([(ItemId(3), fueled)]);
        assert_eq!(ids(&store), vec![ItemId(3)]);
        store.remove(&ItemId(3));
        assert!(ids(&store).is_empty());
        assert_eq!(ids(&retained), vec![ItemId(2)]);
    }

    #[test]
    fn empty_ground_index_skips_scene_probes_without_losing_carried_items() {
        let owner = ActorId(1);
        let mut store = ItemStore::default();
        store.insert(ItemId(10), item(ItemLocation::Carried(owner)));
        store.insert(ItemId(20), item(ItemLocation::Carried(ActorId(2))));
        let visible: BTreeSet<_> = (0..8)
            .map(|x| match ground(1, x) {
                ItemLocation::Ground(at) => at,
                _ => unreachable!(),
            })
            .collect();
        let before = crate::diagnostics::work_counts().item_ground_probes;
        let observed: Vec<_> = store.perceived(owner, &visible).map(|(id, _)| id).collect();
        assert_eq!(observed, vec![ItemId(10)]);
        assert_eq!(
            crate::diagnostics::work_counts().item_ground_probes - before,
            0,
            "an empty ground index needs no visible-location lookups"
        );
        let retained = store.clone();
        store.insert(ItemId(5), item(ground(1, 2)));
        assert_eq!(
            store
                .perceived(owner, &visible)
                .map(|(id, _)| id)
                .collect::<Vec<_>>(),
            vec![ItemId(5), ItemId(10)]
        );
        assert_eq!(
            retained
                .perceived(owner, &visible)
                .map(|(id, _)| id)
                .collect::<Vec<_>>(),
            vec![ItemId(10)]
        );
        store.edit(ItemId(5), |item| item.location = ground(2, 2));
        assert_eq!(
            store
                .perceived(owner, &visible)
                .map(|(id, _)| id)
                .collect::<Vec<_>>(),
            vec![ItemId(10)]
        );
        store.remove(&ItemId(5));
        let before = crate::diagnostics::work_counts().item_ground_probes;
        assert_eq!(
            store
                .perceived(owner, &visible)
                .map(|(id, _)| id)
                .collect::<Vec<_>>(),
            vec![ItemId(10)]
        );
        assert_eq!(crate::diagnostics::work_counts().item_ground_probes, before);
    }

    #[test]
    fn mutation_publication_tracks_payload_touches_aba_and_candidate_rollback() {
        let id = ItemId(10);
        let mut store = ItemStore::from_entries(BTreeMap::from([(id, item(ground(1, 0)))]));
        let original = store.clone();
        let cursor = store.mutation_cursor();
        let stamp = store.mutation_stamp(&id).expect("initial publication");
        store.edit(id, |item| item.quantity = 2);
        assert_ne!(store.mutation_stamp(&id), Some(stamp));
        assert_eq!(original.mutation_stamp(&id), Some(stamp));
        let changes = store.changes_since(&cursor).unwrap();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[&id].before, Some(ground(1, 0)));
        assert_eq!(changes[&id].after, Some(ground(1, 0)));
        let middle = store.mutation_cursor();
        let middle_stamp = store.mutation_stamp(&id);
        store.edit(id, |item| item.location = ground(2, 0));
        assert_ne!(store.mutation_stamp(&id), middle_stamp);
        assert_eq!(
            store.changes_since(&middle).unwrap()[&id].after,
            Some(ground(2, 0))
        );
        store.edit(id, |item| {
            item.location = ground(1, 0);
            item.quantity = 1;
        });
        assert_eq!(store, original, "mutation identities are not authoritative");
        assert_eq!(
            store.changes_since(&cursor).unwrap()[&id].after,
            Some(ground(1, 0))
        );
        assert!(store.certifies_since(&cursor));
        assert!(!original.certifies_since(&middle));
        let removed = store.remove(&id).unwrap();
        assert_eq!(store.mutation_stamp(&id), None);
        assert!(store.changes_since(&cursor).unwrap()[&id].after.is_none());
        store.insert(id, removed);
        assert_ne!(store.mutation_stamp(&id), Some(stamp));
        assert_eq!(store, original);
        let restored = ItemStore::from_entries((*store).clone());
        assert_eq!(restored, store);
        assert!(restored.mutation_stamp(&id).is_some());
        assert!(restored.changes_since(&cursor).is_none());
    }

    #[test]
    fn interrupted_edits_publish_before_the_caller_recovers() {
        let id = ItemId(10);
        let mut store = ItemStore::default();
        store.insert(id, item(ground(1, 0)));
        let cursor = store.mutation_cursor();
        let stamp = store.mutation_stamp(&id);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            store.edit(id, |item| {
                item.quantity += 1;
                panic!("interrupted edit");
            });
        }));
        assert!(result.is_err());
        assert_ne!(store.mutation_stamp(&id), stamp);
        assert_eq!(store.changes_since(&cursor).unwrap().len(), 1);
    }

    fn check(store: &ItemStore) {
        let locations = [
            ground(1, 0),
            ground(1, 1),
            ground(2, 0),
            ItemLocation::Carried(ActorId(1)),
            ItemLocation::Carried(ActorId(2)),
        ];
        for at in locations {
            let expected: Vec<_> = store
                .iter()
                .filter_map(|(&id, item)| (item.location == at).then_some(id))
                .collect();
            assert_eq!(store.at(at).collect::<Vec<_>>(), expected);
        }
        let visible = BTreeSet::from_iter([ground(1, 0), ground(2, 0)].map(|at| {
            let ItemLocation::Ground(at) = at else {
                unreachable!()
            };
            at
        }));
        for actor in [ActorId(1), ActorId(2)] {
            let expected: Vec<_> = store
                .iter()
                .filter_map(|(&id, item)| {
                    let seen = match item.location {
                        ItemLocation::Ground(at) => visible.contains(&at),
                        ItemLocation::Carried(owner) => owner == actor,
                    };
                    seen.then_some(id)
                })
                .collect();
            assert_eq!(
                store
                    .perceived(actor, &visible)
                    .map(|(id, _)| id)
                    .collect::<Vec<_>>(),
                expected
            );
        }
        let scares: BTreeSet<_> = store
            .iter()
            .filter_map(|(&id, item)| is_ground_scare(item).then_some(id))
            .collect();
        assert_eq!(*store.ground_scares, scares);
        assert_eq!(store, &ItemStore::from_entries((**store).clone()));
    }

    fn scare(location: ItemLocation) -> Item {
        let mut scare = item(location);
        let mut spec = (*scare.spec).clone();
        spec.ground_scare = Some(crate::control_scrolls::ScareSpec {
            condition: crate::content_ids::ConditionId::new("fixture.scared").unwrap(),
            duration: 10,
        });
        scare.spec = tor_world::Shared::new(spec);
        scare
    }

    #[test]
    fn ground_scare_index_tracks_restore_location_ward_unwind_and_clones() {
        let ids = |s: &ItemStore| s.ground_scares.iter().copied().collect::<Vec<_>>();
        let carried = ItemLocation::Carried(ActorId(1));
        let mut store = ItemStore::from_entries(BTreeMap::from([
            (ItemId(1), scare(ground(1, 0))),
            (ItemId(2), item(ground(1, 1))),
            (ItemId(3), scare(carried)),
        ]));
        assert_eq!(ids(&store), [ItemId(1)]);
        let retained = store.clone();
        // A scare is active on the ground only.
        store.edit(ItemId(1), |item| item.location = carried);
        store.edit(ItemId(3), |item| item.location = ground(2, 0));
        check(&store);
        assert_eq!(ids(&store), [ItemId(3)]);
        assert_eq!(ids(&retained), [ItemId(1)]);
        assert!(store.ground_scares_changed(&retained));
        // An edit that keeps membership leaves the index shared.
        let same_membership = store.clone();
        store.edit(ItemId(3), |item| item.quantity = 2);
        assert!(store
            .ground_scares
            .shares_storage(&same_membership.ground_scares));
        assert!(!store.ground_scares_changed(&same_membership));
        // A drop ward suppresses the scare until it lapses.
        let warded = |item: &mut Item, ticks| {
            let mut spec = (*item.spec).clone();
            spec.drop_ward_ticks = std::num::NonZeroU32::new(ticks);
            item.spec = tor_world::Shared::new(spec);
        };
        store.edit(ItemId(3), |item| warded(item, 5));
        assert!(ids(&store).is_empty());
        store.edit(ItemId(3), |item| warded(item, 0));
        assert_eq!(ids(&store), [ItemId(3)]);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            store.edit(ItemId(3), |item| {
                item.location = carried;
                panic!("edit unwinds");
            });
        }));
        assert!(result.is_err());
        assert!(ids(&store).is_empty());
        store.insert(ItemId(2), scare(ground(1, 1)));
        assert_eq!(ids(&store), [ItemId(2)]);
        check(&store);
        store.remove(&ItemId(2));
        assert!(ids(&store).is_empty());
        check(&store);
    }

    #[test]
    fn ground_scare_presence_is_a_keyed_read() {
        let store = ItemStore::from_entries(BTreeMap::from([(ItemId(1), scare(ground(3, 0)))]));
        let recording = crate::read_set::Recording::start();
        assert!(store.has_ground_scares());
        let reads = recording.finish();
        assert!(!reads.scanned() && reads.regions.is_empty(), "{reads:?}");
        assert_eq!(
            reads.world,
            BTreeSet::from([crate::WorldState::GroundScares])
        );
        assert!(!ItemStore::default().has_ground_scares());
    }

    #[test]
    fn indexed_queries_match_reference_scans_after_every_mutation() {
        let mut store = ItemStore::default();
        // Insert out of order; disclosure must still follow identity order.
        store.extend([
            (ItemId(30), item(ground(2, 0))),
            (ItemId(20), item(ground(1, 0))),
            (ItemId(10), item(ground(1, 0))),
        ]);
        check(&store);
        let snapshot = store.clone();
        assert!(snapshot.shares_storage(&store));
        assert!(snapshot
            .locations
            .ground
            .shares_storage(&store.locations.ground));
        store.edit(ItemId(10), |item| {
            item.location = ItemLocation::Carried(ActorId(1))
        });
        check(&store);
        check(&snapshot);
        assert_eq!(
            snapshot.at(ground(1, 0)).collect::<Vec<_>>(),
            vec![ItemId(10), ItemId(20)]
        );
        let untouched = ground(2, 0);
        let ItemLocation::Ground(at) = untouched else {
            unreachable!()
        };
        assert!(store
            .locations
            .ground
            .get(&at)
            .unwrap()
            .shares_storage(snapshot.locations.ground.get(&at).unwrap()));
        store.edit(ItemId(10), |item| {
            item.location = ItemLocation::Carried(ActorId(2))
        });
        check(&store);
        store.edit(ItemId(10), |item| {
            item.location = ground(1, 1);
            item.quantity = 8;
        });
        check(&store);
        store.insert(ItemId(20), item(ground(2, 0)));
        check(&store);
        for id in [10, 20, 30] {
            store.remove(&ItemId(id));
            check(&store);
        }
        assert_eq!(store.locations.ground.iter().count(), 0);
        assert!(store.locations.carried.is_empty());
    }

    #[test]
    fn interrupted_edit_keeps_the_location_index_consistent() {
        let mut store = ItemStore::default();
        store.insert(ItemId(10), item(ground(1, 0)));
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            store.edit(ItemId(10), |item| {
                item.location = ground(2, 0);
                panic!("interrupted operation");
            });
        }));
        assert!(result.is_err());
        check(&store);
    }
}
