//! Public effect presentation.
use super::*;

/// Authoritative delivery geometry, not a particular visual animation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectDelivery {
    Ray,
    Projectile,
    Target,
    Area,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectCue {
    Neutral,
    Physical,
    Fire,
    Cold,
    Lightning,
    Poison,
    Healing,
    Status,
}

/// A resolved instantaneous event; cosmetic duration belongs to the client.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectTiming {
    Instant,
}

/// Semantic presentation form, separate from delivery geometry and element cue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectAppearance {
    Bolt,
    Missile,
    Flash,
    Halo,
    Cloud,
    StatusIndicator,
}

/// Observer-scoped identity of a disclosed geometry point, for frame alignment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectAnchor {
    pub key: String,
    pub position: Position,
}

pub const MAX_PUBLIC_EFFECTS: usize = 128;

/// A currently observed sustained effect, not a new simulation mechanic.
/// IDs are opaque within one observer stream; reset discards their identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicEffectView {
    pub id: String,
    /// First observed tick, never an undisclosed original creation timestamp.
    #[serde(with = "crate::integers::unsigned")]
    pub observed_since: u64,
    /// Disclosed absolute world-tick deadline, not wall-clock or actor-active time.
    /// Null means no deadline is disclosed, not a promise of infinite duration.
    #[serde(with = "crate::integers::optional_unsigned")]
    pub expires_at: Option<u64>,
    pub delivery: EffectDelivery,
    pub presentation: crate::EffectPresentation,
    pub cue: EffectCue,
    #[serde(deserialize_with = "read_effect_positions")]
    pub segments: Vec<Vec<Position>>,
    #[serde(deserialize_with = "crate::bounded::bounded::<_, EffectAnchor, MAX_EFFECT_POINTS>")]
    pub anchors: Vec<EffectAnchor>,
}

impl PublicEffectView {
    pub(crate) fn valid(&self, tick: u64) -> bool {
        valid_effect_key(&self.id)
            && self.observed_since <= tick
            && self.expires_at.is_none_or(|deadline| deadline > tick)
            && self.presentation.form != EffectAppearance::StatusIndicator
            && self.presentation.validate().is_ok()
            && valid_effect_geometry(self.delivery, &self.segments, &self.anchors)
            && self
                .segments
                .iter()
                .flatten()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == self.anchors.len()
    }
}

pub(crate) fn valid_effect_key(key: &str) -> bool {
    key.len() == 40
        && key
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(crate) fn valid_effect_geometry(
    delivery: EffectDelivery,
    segments: &[Vec<Position>],
    anchors: &[EffectAnchor],
) -> bool {
    if anchors.is_empty()
        || anchors.len() > MAX_EFFECT_POINTS
        || segments.is_empty()
        || segments.iter().any(Vec::is_empty)
        || segments
            .iter()
            .try_fold(0usize, |n, s| n.checked_add(s.len()))
            .is_none_or(|n| n > MAX_EFFECT_POINTS)
    {
        return false;
    }
    let positions: std::collections::BTreeSet<_> = segments.iter().flatten().copied().collect();
    let unique: std::collections::BTreeSet<_> = anchors.iter().map(|a| a.position).collect();
    unique.len() == anchors.len()
        && anchors
            .iter()
            .all(|a| positions.contains(&a.position) && valid_effect_key(&a.key))
        && (!matches!(delivery, EffectDelivery::Ray | EffectDelivery::Projectile)
            || segments.iter().all(|segment| {
                segment.windows(2).all(|pair| {
                    pair[0].x.abs_diff(pair[1].x) <= 1
                        && pair[0].y.abs_diff(pair[1].y) <= 1
                        && pair[0].z.abs_diff(pair[1].z) <= 1
                })
            }))
}
