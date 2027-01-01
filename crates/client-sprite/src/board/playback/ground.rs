//! Presentation ownership of an observed ground item during a confirmed
//! transfer. The latest server picture still owns every interaction and
//! inventory row; this is only the board's visual projection.
use super::*;
use model::{GroundItem, WorkCue};
use tor_protocol::ItemTarget;

#[derive(Clone, Copy)]
pub(super) struct GroundOrigin {
    pub at: Position,
    pub slot: usize,
}

#[derive(Default)]
pub(super) struct GroundTransfers {
    // An outcome may precede its picture. Keep only effects not yet covered
    // by the retained picture, even when a later view interrupts playback.
    outstanding: BTreeMap<u64, Vec<(ItemTarget, i128)>>,
    previous: BTreeMap<ItemTarget, i128>,
    before: BTreeMap<ItemTarget, i128>,
    after: BTreeMap<ItemTarget, i128>,
    restored: Vec<(GroundItem, usize)>,
    contact: u64,
    last_sequence: Option<u64>,
    new_sequences: BTreeSet<u64>,
}

fn delta(cue: WorkCue) -> Option<(u64, ItemTarget, i128)> {
    match cue {
        WorkCue::Took {
            item,
            quantity,
            sequence,
            ..
        } => Some((sequence, item, i128::from(quantity))),
        WorkCue::Dropped {
            result,
            quantity,
            sequence,
            ..
        } => Some((sequence, result, -i128::from(quantity))),
        _ => None,
    }
}

fn totals(rows: impl Iterator<Item = (ItemTarget, i128)>) -> BTreeMap<ItemTarget, i128> {
    let mut result = BTreeMap::<_, i128>::new();
    for (id, change) in rows {
        let total = result.entry(id).or_default();
        *total = total.saturating_add(change);
    }
    result.retain(|_, quantity| *quantity != 0);
    result
}

fn consumed(totals: &BTreeMap<ItemTarget, i128>, item: &GroundItem) -> bool {
    totals
        .get(&item.id)
        .is_some_and(|&quantity| quantity >= i128::from(item.quantity))
}

fn mapped(old: &View, v: &View, at: Position) -> Option<Position> {
    let cell = old
        .visible
        .iter()
        .find(|cell| cell.position == at && cell.lit)?;
    v.visible
        .iter()
        .find(|now| now.key == cell.key && now.lit)
        .map(|now| now.position)
}

impl GroundTransfers {
    pub fn finish(&mut self) {
        self.before.clone_from(&self.after);
        self.restored.clear();
    }

    pub fn begin(&mut self, old: &View, v: &View, contact: u64) {
        self.previous.clone_from(&self.after);
        self.outstanding
            .retain(|sequence, _| *sequence > v.picture_sequence);
        self.before = totals(self.outstanding.values().flatten().copied());
        let mut incoming = BTreeMap::<_, Vec<_>>::new();
        self.new_sequences.clear();
        for (sequence, id, amount) in v.work.iter().copied().filter_map(delta) {
            if self.last_sequence.is_some_and(|last| sequence <= last) {
                continue;
            }
            self.new_sequences.insert(sequence);
            if sequence > v.picture_sequence {
                incoming.entry(sequence).or_default().push((id, amount));
            }
        }
        if let Some(&last) = self.new_sequences.last() {
            self.last_sequence = Some(last);
        }
        for (sequence, rows) in incoming {
            self.outstanding.entry(sequence).or_insert(rows);
        }
        self.after = totals(self.outstanding.values().flatten().copied());
        self.contact = contact;
        self.restored.clear();
        // A newer picture can already have removed the item. Restore the
        // previously observed whole stack only until the reach makes contact.
        // Current visible rows take precedence; a partial transfer does not
        // manufacture a second floor icon.
        let confirmed = totals(
            v.work
                .iter()
                .copied()
                .filter_map(delta)
                .filter(|(sequence, _, _)| self.new_sequences.contains(sequence))
                .map(|(_, id, n)| (id, n)),
        );
        for item in &old.items {
            // The old picture may itself predate a partial pickup. Restore
            // only the remaining observed stack, after subtracting the
            // previously presented outcomes from that picture's quantity.
            let previous = self.previous.get(&item.id).copied().unwrap_or(0);
            let remaining = i128::from(item.quantity).saturating_sub(previous);
            let taken = confirmed.get(&item.id).copied().unwrap_or(0);
            if remaining <= 0
                || taken < remaining
                || v.items.iter().any(|current| current.id == item.id)
            {
                continue;
            }
            if let Some(origin) = self.origin(old, v, item.id) {
                let mut previous = item.clone();
                previous.position = origin.at;
                self.restored.push((previous, origin.slot));
            }
        }
        self.restored
            .sort_by_key(|(item, slot)| (item.position, *slot));
    }

    pub fn is_new(&self, cue: WorkCue) -> bool {
        delta(cue).is_none_or(|(sequence, _, _)| self.new_sequences.contains(&sequence))
    }

    pub fn origin(&self, old: &View, v: &View, id: ItemTarget) -> Option<GroundOrigin> {
        let item = old.items.iter().find(|item| item.id == id)?;
        let slot = old
            .items
            .iter()
            .filter(|other| other.position == item.position && !consumed(&self.previous, other))
            .position(|other| other.id == id)?;
        if slot >= crate::board::PILE_OFFSETS.len() {
            return None;
        }
        Some(GroundOrigin {
            at: mapped(old, v, item.position)?,
            slot,
        })
    }

    /// Source geometry comes from the newest picture that still precedes
    /// this outcome, or the previous visible picture for an already
    /// materialized transfer. No origin is inferred from the pack.
    pub fn pickup_source<'a>(
        &self,
        old: &'a View,
        v: &'a View,
        id: ItemTarget,
        sequence: u64,
    ) -> Option<(&'a GroundItem, GroundOrigin)> {
        if sequence > v.picture_sequence {
            if let Some(item) = v.items.iter().find(|item| item.id == id) {
                let slot = v
                    .items
                    .iter()
                    .filter(|other| {
                        other.position == item.position && !consumed(&self.before, other)
                    })
                    .position(|other| other.id == id)?;
                if slot < crate::board::PILE_OFFSETS.len() {
                    return Some((
                        item,
                        GroundOrigin {
                            at: mapped(v, v, item.position)?,
                            slot,
                        },
                    ));
                }
                return None;
            }
        }
        let item = old.items.iter().find(|item| item.id == id)?;
        Some((item, self.origin(old, v, id)?))
    }

    /// The ordinary board loops over the observed rows directly. Only a
    /// confirmed outstanding transfer needs a short-lived visual projection.
    pub fn rows<'a>(&'a self, v: &'a View, now: u64) -> Option<Vec<&'a GroundItem>> {
        let before_contact = now < self.contact;
        let amounts = if before_contact {
            &self.before
        } else {
            &self.after
        };
        if amounts.is_empty() && (!before_contact || self.restored.is_empty()) {
            return None;
        }
        let mut rows: Vec<_> = v
            .items
            .iter()
            .filter(|item| !consumed(amounts, item))
            .collect();
        if before_contact {
            for (item, slot) in &self.restored {
                // Reinsert the old icon at its original slot, preserving
                // neighbouring ground items until the real handoff.
                let index = rows
                    .iter()
                    .enumerate()
                    .filter(|(_, current)| current.position == item.position)
                    .nth(*slot)
                    .map_or(rows.len(), |(i, _)| i);
                rows.insert(index, item);
            }
        }
        Some(rows)
    }
}
