//! Rules randomness, keyed by the owner of each random event.
//!
//! Each owner draws from its own SplitMix64 stream. An owner's stream starts
//! from a value derived from the game's draw root and the owner alone, so one
//! owner's draws never depend on how many draws any other owner made. That
//! independence is what lets separate regions' actions run ahead in parallel
//! and still match the serial order exactly.
//!
//! Only streams that have advanced are stored. A stream back at its start is
//! removed, so the stored form is canonical: two games that made the same
//! draws compare equal whatever passes they ran without drawing.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use tor_world::{RegionId, Shared};

use crate::ActorId;

/// Who a random event belongs to.
///
/// Draw on behalf of the actor whose check, roll or time it is. Use a region
/// only for events no actor owns, such as item placement without a carrier,
/// and the world only for floor-wide events, which never run ahead.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum DrawOwner {
    Actor(ActorId),
    Region(RegionId),
    World,
}

/// Every owner's stream state. See the module documentation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Draws {
    root: u64,
    streams: Shared<BTreeMap<DrawOwner, u64>>,
}

/// Streams that advanced while a region was built, before any game held it:
/// item condition and charges, a creature's guise. The record of the built
/// region carries them, and the game that first attaches it takes them over,
/// so a region built on demand draws on exactly as one built with the rest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildDraws {
    root: u64,
    streams: Vec<(DrawOwner, u64)>,
}

impl BuildDraws {
    pub(crate) fn owners(&self) -> impl Iterator<Item = DrawOwner> + '_ {
        self.streams.iter().map(|(owner, _)| *owner)
    }
}

impl Draws {
    /// The advanced streams of the owners `owns` accepts, if any.
    pub(crate) fn build_draws(&self, owns: impl Fn(DrawOwner) -> bool) -> Option<BuildDraws> {
        let streams: Vec<_> = self.advanced().filter(|(owner, _)| owns(*owner)).collect();
        (!streams.is_empty()).then_some(BuildDraws {
            root: self.root,
            streams,
        })
    }

    /// Take over a built region's streams. Refuses, changing nothing, draws
    /// from another root, a stream this game has already advanced, and a
    /// stored form that is not canonical (unsorted, repeated or at its start).
    pub(crate) fn adopt(&mut self, build: &BuildDraws) -> bool {
        let canonical = build.streams.windows(2).all(|pair| pair[0].0 < pair[1].0)
            && build
                .streams
                .iter()
                .all(|(owner, state)| *state != start(build.root, *owner));
        if build.root != self.root
            || !canonical
            || build
                .streams
                .iter()
                .any(|(owner, _)| self.streams.contains_key(owner))
        {
            return false;
        }
        for (owner, state) in &build.streams {
            self.streams.insert(*owner, *state);
        }
        true
    }

    /// Owners whose streams moved since `base`.
    pub(crate) fn changed_owners(&self, base: &Self) -> Vec<DrawOwner> {
        if self.root != base.root {
            return self
                .streams
                .keys()
                .chain(base.streams.keys())
                .copied()
                .collect();
        }
        if self.streams.shares_storage(&base.streams) {
            return Vec::new();
        }
        crate::write_set::changed_keys(&self.streams, &base.streams)
    }

    pub(crate) fn new(root: u64) -> Self {
        Self {
            root,
            streams: Shared::new(BTreeMap::new()),
        }
    }

    /// The owner's current stream state, to draw from with `crate::dice`.
    /// Store the advanced state with [`Draws::store`].
    pub(crate) fn stream(&self, owner: DrawOwner) -> u64 {
        self.streams
            .get(&owner)
            .copied()
            .unwrap_or_else(|| start(self.root, owner))
    }

    pub(crate) fn store(&mut self, owner: DrawOwner, state: u64) {
        if state == start(self.root, owner) {
            if self.streams.contains_key(&owner) {
                self.streams.remove(&owner);
            }
        } else if self.streams.get(&owner) != Some(&state) {
            self.streams.insert(owner, state);
        }
    }

    /// Draw with `f` from the owner's stream and keep the advanced state.
    pub(crate) fn with<T>(&mut self, owner: DrawOwner, f: impl FnOnce(&mut u64) -> T) -> T {
        let mut state = self.stream(owner);
        let value = f(&mut state);
        self.store(owner, state);
        value
    }

    pub(crate) fn root(&self) -> u64 {
        self.root
    }

    pub(crate) fn advanced(&self) -> impl Iterator<Item = (DrawOwner, u64)> + '_ {
        self.streams.iter().map(|(owner, state)| (*owner, *state))
    }

    /// Restore from saved parts; rejects a stored stream that is at its start,
    /// which the canonical form never stores.
    pub(crate) fn from_parts(
        root: u64,
        streams: impl IntoIterator<Item = (DrawOwner, u64)>,
    ) -> Option<Self> {
        let mut map = BTreeMap::new();
        for (owner, state) in streams {
            if state == start(root, owner) || map.insert(owner, state).is_some() {
                return None;
            }
        }
        Some(Self {
            root,
            streams: Shared::new(map),
        })
    }
}

/// An owner's first stream state: a domain-separated FNV-1a mix of the root
/// and the owner, finished by one SplitMix64 word so nearby IDs diverge.
fn start(root: u64, owner: DrawOwner) -> u64 {
    let (tag, id): (u8, u64) = match owner {
        DrawOwner::Actor(id) => (1, id.0),
        DrawOwner::Region(id) => (2, id.0),
        DrawOwner::World => (3, 0),
    };
    let mut hash = 0xcbf29ce484222325u64;
    for byte in b"tor-rules-draws-v1"
        .iter()
        .chain(&root.to_le_bytes())
        .chain(&[tag])
        .chain(&id.to_le_bytes())
    {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
    }
    crate::dice::random_word(&mut hash)
}

impl crate::Game {
    /// An owner's current rules draw stream state, for tools and tests that
    /// replay a roll.
    pub fn draw_state(&self, owner: DrawOwner) -> u64 {
        self.draws.stream(owner)
    }
}

#[cfg(test)]
impl crate::Game {
    /// Set `actor`'s draw stream to `state`, as if its draws had reached it.
    pub(crate) fn pin_draws(&mut self, actor: ActorId, state: u64) {
        self.draws.store(DrawOwner::Actor(actor), state);
    }

    /// `actor`'s current draw stream state.
    pub(crate) fn draw_stream(&self, actor: ActorId) -> u64 {
        self.draws.stream(DrawOwner::Actor(actor))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owners_draw_independently() {
        let a = DrawOwner::Actor(ActorId(1));
        let b = DrawOwner::Actor(ActorId(2));
        let mut first = Draws::new(7);
        let mut second = Draws::new(7);
        // Only `second` draws for `b` first; `a`'s draws must not notice.
        second.with(b, crate::dice::random_word);
        let left: Vec<_> = (0..4)
            .map(|_| first.with(a, crate::dice::random_word))
            .collect();
        let right: Vec<_> = (0..4)
            .map(|_| second.with(a, crate::dice::random_word))
            .collect();
        assert_eq!(left, right);
        assert_ne!(
            Draws::new(7).with(a, crate::dice::random_word),
            Draws::new(7).with(b, crate::dice::random_word)
        );
        assert_ne!(
            Draws::new(7).with(a, crate::dice::random_word),
            Draws::new(8).with(a, crate::dice::random_word)
        );
    }

    /// Saved games and process tests depend on these exact values; the Python
    /// oracle in `scripts/rules_draws.py` asserts the same answers.
    #[test]
    fn stream_starts_are_stable_known_answers() {
        let draws = Draws::new(42);
        assert_eq!(
            draws.stream(DrawOwner::Actor(ActorId(1))),
            0x1631_ad30_75f9_369f
        );
        assert_eq!(
            draws.stream(DrawOwner::Region(RegionId(1))),
            0x0a11_b701_abe2_3e20
        );
        assert_eq!(draws.stream(DrawOwner::World), 0x8baa_3aae_a2af_dd77);
    }

    #[test]
    fn the_stored_form_is_canonical() {
        let owner = DrawOwner::Region(RegionId(3));
        let mut draws = Draws::new(5);
        let untouched = draws.clone();
        // Reading without drawing stores nothing.
        draws.with(owner, |_| ());
        assert_eq!(draws, untouched);
        draws.with(owner, crate::dice::random_word);
        assert_ne!(draws, untouched);
        assert_eq!(draws.advanced().count(), 1);
        let restored = Draws::from_parts(draws.root(), draws.advanced()).unwrap();
        assert_eq!(restored, draws);
        // A saved stream at its start is not canonical.
        assert!(Draws::from_parts(5, [(owner, untouched.stream(owner))]).is_none());
        assert!(Draws::from_parts(5, [(owner, 1), (owner, 2)]).is_none());
    }
}
