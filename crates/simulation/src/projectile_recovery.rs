//! Private counts on physical ground piles. Never part of item identity or a view.
use crate::{ActorId, GameError};
use serde::{Deserialize, Serialize};
use tor_world::Shared;

type Row = (ActorId, u64);
pub(crate) type Claims = Option<Shared<ProjectileClaims>>;
/// Keep the exceptional metadata bounded even if a durable pile is shared by
/// many actors. Physical stock beyond this limit is still recoverable manually.
const MAX_SHOOTERS: usize = 256;

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub(crate) struct ProjectileClaims(crate::bounded::Bounded<Row, MAX_SHOOTERS>);

impl ProjectileClaims {
    fn from_rows(rows: Vec<Row>) -> Claims {
        (!rows.is_empty()).then(|| Shared::new(Self(crate::bounded::Bounded(rows))))
    }

    pub(crate) fn landed(actor: ActorId) -> Claims {
        Self::from_rows(vec![(actor, 1)])
    }

    fn rows(claims: &Claims) -> &[Row] {
        claims.as_ref().map_or(&[], |claims| &claims.0 .0)
    }

    fn total(rows: &[Row]) -> Option<u64> {
        rows.iter()
            .try_fold(0u64, |sum, (_, count)| sum.checked_add(*count))
    }

    pub(crate) fn valid(&self, quantity: u64, actors: &crate::identity::IdentitySpace) -> bool {
        let rows = &self.0 .0;
        !rows.is_empty()
            && rows.len() <= MAX_SHOOTERS
            && rows.windows(2).all(|r| r[0].0 < r[1].0)
            && rows
                .iter()
                .all(|(actor, count)| actors.issued(actor.0) && *count > 0)
            && Self::total(rows).is_some_and(|total| total <= quantity)
    }

    /// Partition a validated pile into surviving and moved claims. Generic
    /// takes consume loose stock first; own-only takes cannot fall back to it.
    pub(crate) fn split(
        claims: &Claims,
        quantity: u64,
        count: u64,
        preferred: Option<ActorId>,
        own_only: bool,
    ) -> Result<(Claims, Claims), GameError> {
        let rows = Self::rows(claims);
        if rows.is_empty() && !own_only {
            return Ok((None, None));
        }
        let tagged = Self::total(rows).ok_or(GameError::InvalidQuantity)?;
        let loose = quantity
            .checked_sub(tagged)
            .ok_or(GameError::InvalidQuantity)?;
        let mut remaining = if own_only {
            count
        } else {
            count.saturating_sub(loose)
        };
        if remaining == 0 {
            return Ok((claims.clone(), None));
        }
        let mut left = rows.to_vec();
        let mut removed = Vec::new();
        let preferred_index =
            preferred.and_then(|actor| rows.binary_search_by_key(&actor, |r| r.0).ok());
        for index in preferred_index
            .into_iter()
            .chain((0..rows.len()).filter(|i| !own_only && Some(*i) != preferred_index))
        {
            if remaining == 0 {
                break;
            }
            let (actor, available) = &mut left[index];
            let taken = (*available).min(remaining);
            *available -= taken;
            remaining -= taken;
            removed.push((*actor, taken));
        }
        if remaining != 0 {
            return Err(GameError::ItemUnavailable);
        }
        left.retain(|r| r.1 != 0);
        removed.sort_unstable_by_key(|r| r.0);
        Ok((Self::from_rows(left), Self::from_rows(removed)))
    }

    pub(crate) fn merged(existing: &Claims, incoming: Claims) -> Result<Claims, GameError> {
        if existing.is_none() {
            return Ok(incoming);
        }
        if incoming.is_none() {
            return Ok(existing.clone());
        }
        let mut joined = Self::rows(existing).to_vec();
        for &(actor, quantity) in Self::rows(&incoming) {
            match joined.binary_search_by_key(&actor, |row| row.0) {
                Ok(i) => {
                    joined[i].1 = joined[i]
                        .1
                        .checked_add(quantity)
                        .ok_or(GameError::InvalidQuantity)?
                }
                Err(i) if joined.len() < MAX_SHOOTERS => joined.insert(i, (actor, quantity)),
                // Full ledger: the physical unit still lands; it is unmarked.
                Err(_) => {}
            }
        }
        Ok(Self::from_rows(joined))
    }

    pub(crate) fn quantity(claims: &Claims, actor: ActorId) -> u64 {
        let rows = Self::rows(claims);
        rows.binary_search_by_key(&actor, |r| r.0)
            .ok()
            .map_or(0, |i| rows[i].1)
    }
}
