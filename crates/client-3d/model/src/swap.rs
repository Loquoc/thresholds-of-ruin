//! Client-sequenced equipment swap (`Unequip` -> `Equip`).
//!
//! Because the wire protocol treats Unequip and Equip as separate actions,
//! dragging or right-clicking a carried item onto an occupied equipment slot
//! sends `Unequip` first and queues `Equip` for the next ready view on the same
//! actor/branch. Any refusal, fatal error, or disappearance aborts cleanly.
use crate::{Cmd, View};
use tor_client_common::items::ItemOperation;
use tor_protocol::{ActorId, BranchId, ItemTarget, StreamContext};

pub enum SwapStep {
    /// Waiting for the server's next ready view after `Unequip` was sent.
    Waiting,
    /// `Unequip` succeeded; send `Equip` now.
    Send(Cmd),
    /// Swap aborted because the target disappeared or context changed.
    Abort(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingSwap {
    pub unequip: ItemTarget,
    pub equip: ItemTarget,
    actor: ActorId,
    branch: BranchId,
    context: StreamContext,
    sent_serial: u64,
}

impl PendingSwap {
    /// Begin a swap: returns the pending state and the first command (`Unequip`).
    pub fn start(
        view: &View,
        view_serial: u64,
        unequip: ItemTarget,
        equip: ItemTarget,
    ) -> (Self, Cmd) {
        (
            Self {
                unequip,
                equip,
                actor: view.shown.actor,
                branch: view.branch.clone(),
                context: view.context.clone(),
                sent_serial: view_serial,
            },
            Cmd::Use(unequip, ItemOperation::Unequip),
        )
    }

    /// Poll against the latest `View`. Only advances once a newer ready view arrives.
    pub fn poll(&self, view: &View, view_serial: u64) -> SwapStep {
        if view.shown.actor != self.actor
            || view.branch != self.branch
            || view.context != self.context
        {
            return SwapStep::Abort("Equipment swap cancelled: view context changed.");
        }
        if view_serial <= self.sent_serial || !view.can_act || !view.has_control {
            return SwapStep::Waiting;
        }
        // Check that the old item is no longer equipped.
        let still_equipped = view
            .inventory
            .iter()
            .any(|item| item.id == self.unequip && item.equipped.is_some());
        if still_equipped {
            return SwapStep::Abort("Could not remove the currently equipped item.");
        }
        // Check that the replacement item is still carried and equippable.
        let ready_to_equip = view
            .inventory
            .iter()
            .any(|item| item.id == self.equip && item.can_equip && item.equipped.is_none());
        if !ready_to_equip {
            return SwapStep::Abort("The replacement item can no longer be equipped.");
        }
        SwapStep::Send(Cmd::Use(self.equip, ItemOperation::Equip))
    }
}
