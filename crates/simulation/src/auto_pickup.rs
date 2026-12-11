//! Plan one ordinary pickup batch from an actor's disclosed landing square.
//! The host owns the control lease, journal linkage and actual admission.
use crate::item_transfer::MAX_TRANSFER_ITEMS;
use crate::projectile_recovery::ProjectileClaims;
use crate::{
    ActionOutcome, ActorId, Game, GameError, ItemClass, ItemLocation, OutcomeKind, TransferBatch,
    TransferOperand, TransferTarget,
};
use std::{collections::BTreeSet, num::NonZeroU64};

/// Physical landing evidence obtained from an actual simulation movement.
#[derive(Clone, Copy, Debug)]
pub struct PickupLanding {
    actor: ActorId,
    to: tor_world::Location,
    valid_through: u64,
}

impl PickupLanding {
    /// Derive landing evidence only from a displacement, not another action result.
    pub fn from_outcome(outcome: &ActionOutcome) -> Option<Self> {
        let OutcomeKind::Moved { from, to } = outcome.kind else {
            return None;
        };
        (from != to).then_some(Self {
            actor: outcome.actor,
            to,
            valid_through: outcome.next_tick,
        })
    }
}

impl Game {
    /// Admit a previously selected physical batch at its recorded landing.
    /// The host validates journal provenance before calling this for replay.
    pub fn admit_landing_pickup(
        &mut self,
        actor: ActorId,
        destination: tor_world::Location,
        batch: TransferBatch,
    ) -> Result<crate::IntentionId, GameError> {
        if self.actors.get(&actor).is_none_or(|owner| {
            owner.location != destination || !owner.alive() || owner.locomotion().levitating
        }) {
            return Err(GameError::InvalidLocation);
        }
        if !batch.rows().iter().all(|row| {
            matches!(row.target, TransferTarget::Item(id)
                if self.items.get(&id).is_some_and(|item| item.location == ItemLocation::Ground(destination)))
        }) {
            return Err(GameError::ItemUnavailable);
        }
        self.admit_intention(
            actor,
            crate::Action::TransferBatch(batch),
            crate::IntentionOrigin::AutomaticPickup,
        )
    }

    /// Evaluate only a committed movement result, while the actor is still at
    /// its landing. This does not admit the action or spend any time.
    pub fn plan_landing_pickup(
        &self,
        landing: PickupLanding,
        categories: &[ItemClass],
        recover_own: bool,
    ) -> Result<Option<TransferBatch>, GameError> {
        if categories.is_empty() && !recover_own {
            return Ok(None);
        }
        let PickupLanding {
            actor,
            to,
            valid_through,
        } = landing;
        let owner = self.actors.get(&actor).ok_or(GameError::UnknownActor)?;
        if self.tick() > valid_through
            || owner.location != to
            || !owner.alive()
            || owner.locomotion().levitating
            || self.items.at(ItemLocation::Ground(to)).next().is_none()
        {
            return Ok(None);
        }
        let view = self.observe(actor)?;
        let mut rows = Vec::new();
        let mut seen = BTreeSet::new();
        let mut recovery = 0;
        for disclosed in view.ground_items.iter().filter(|item| item.location == to) {
            if disclosed.presentation.is_some() || !seen.insert(disclosed.id) {
                continue;
            }
            // Category follows the disclosed row, not the item's hidden identity.
            let (quantity, recovery_only) = if categories.contains(&disclosed.class) {
                (disclosed.quantity, false)
            } else if recover_own {
                let Some(item) = self
                    .items
                    .get(&disclosed.id)
                    .filter(|item| item.location == ItemLocation::Ground(to))
                else {
                    continue;
                };
                let own = ProjectileClaims::quantity(&item.projectile_claims, actor);
                (own.min(disclosed.quantity), true)
            } else {
                continue;
            };
            if quantity == 0 {
                continue;
            }
            if rows.len() == MAX_TRANSFER_ITEMS {
                return Err(GameError::InvalidQuantity);
            }
            if recovery_only {
                recovery |= 1u64 << rows.len();
            }
            rows.push(TransferOperand {
                target: TransferTarget::Item(disclosed.id),
                quantity: Some(quantity),
            });
        }
        if rows.is_empty() {
            return Ok(None);
        }
        TransferBatch::new(true, rows)
            .and_then(|batch| batch.with_projectile_recovery_rows(NonZeroU64::new(recovery)))
            .map(Some)
            .ok_or(GameError::ItemUnavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action, ItemId, ItemSpec};
    use tor_world::{Direction, Location, Position, RegionId};

    fn fixture() -> (Game, ActorId, Location, Location) {
        let mut game = Game::region_corridor(42, 1, crate::test_creatures::content());
        let at = Location {
            region: RegionId(1),
            position: Position { x: 1, y: 1, z: 0 },
        };
        let to = Location {
            position: Position {
                x: 2,
                ..at.position
            },
            ..at
        };
        let actor = game.spawn_actor(at, NonZeroU64::new(100).unwrap()).unwrap();
        (game, actor, at, to)
    }

    fn place(game: &mut Game, id: u64, at: Location, class: ItemClass, quantity: u64) -> ItemId {
        let mut spec = ItemSpec::ordinary(
            format!("{}.fixture", class.identity_family())
                .parse()
                .unwrap(),
            format!("test {class:?}"),
        );
        spec.class = class;
        spec.stackable = true;
        game.place_item_stack(id, at, None, quantity, spec).unwrap()
    }

    #[test]
    fn landing_pickup_uses_disclosed_classes_and_exact_owned_quantity() {
        let (mut game, actor, at, to) = fixture();
        let food = place(&mut game, 101, to, ItemClass::Food, 2);
        let _tool = place(&mut game, 102, to, ItemClass::Tool, 1);
        let ammo = place(&mut game, 103, to, ItemClass::Weapon, 4);
        let _behind = place(&mut game, 104, at, ItemClass::Food, 1);
        game.items
            .edit(ammo, |item| {
                item.projectile_claims = ProjectileClaims::landed(actor);
            })
            .unwrap();

        let moved = game.act(actor, Action::Move(Direction::East)).unwrap();
        assert!(matches!(moved.kind, OutcomeKind::Moved { to: actual, .. } if actual == to));
        let landing = PickupLanding::from_outcome(&moved).unwrap();
        let before = game.clone();
        assert_eq!(game.plan_landing_pickup(landing, &[], false).unwrap(), None);
        let selective = game
            .plan_landing_pickup(landing, &[ItemClass::Food], true)
            .unwrap()
            .unwrap();
        assert_eq!(
            selective.rows(),
            [
                TransferOperand {
                    target: TransferTarget::Item(food),
                    quantity: Some(2)
                },
                TransferOperand {
                    target: TransferTarget::Item(ammo),
                    quantity: Some(1)
                },
            ]
        );
        assert_eq!(
            selective.projectile_recovery_rows().map(NonZeroU64::get),
            Some(2)
        );
        let all_ammo = game
            .plan_landing_pickup(landing, &[ItemClass::Weapon], true)
            .unwrap()
            .unwrap();
        assert_eq!(
            all_ammo.rows(),
            [TransferOperand {
                target: TransferTarget::Item(ammo),
                quantity: Some(4)
            }]
        );
        assert!(all_ammo.projectile_recovery_rows().is_none());
        assert_eq!(game, before);

        let picked = game.act(actor, Action::TransferBatch(selective)).unwrap();
        assert_eq!(pictured_cost(&picked), 50);
        assert_eq!(game.items[&ammo].quantity, 3);
        assert!(game.items[&ammo].projectile_claims.is_none());
        assert!(PickupLanding::from_outcome(&picked).is_none());
        assert_eq!(
            game.plan_landing_pickup(landing, &[ItemClass::Weapon], true)
                .unwrap(),
            None
        );
    }

    #[test]
    fn automatic_pickup_waits_for_its_scheduled_turn_after_checkpoint_restore() {
        use crate::{checkpoint::SharedState, IntentionOrigin};

        let (mut game, actor, at, to) = fixture();
        let peer = game
            .spawn_actor(
                Location {
                    position: Position {
                        x: 3,
                        ..at.position
                    },
                    ..at
                },
                NonZeroU64::new(100).unwrap(),
            )
            .unwrap();
        let food = place(&mut game, 101, to, ItemClass::Food, 2);
        let moved = game.act(actor, Action::Move(Direction::East)).unwrap();
        let batch = game
            .plan_landing_pickup(
                PickupLanding::from_outcome(&moved).unwrap(),
                &[ItemClass::Food],
                false,
            )
            .unwrap()
            .unwrap();
        assert_eq!(game.next_actor(), Some(peer));
        let ready = game.actors[&actor].ready_at;
        let id = game
            .admit_intention(
                actor,
                Action::TransferBatch(batch),
                IntentionOrigin::AutomaticPickup,
            )
            .unwrap();
        assert_eq!(game.actors[&actor].ready_at, ready);
        assert_eq!(game.items[&food].location, ItemLocation::Ground(to));

        let mut shared = SharedState::default();
        let encoded = serde_json::to_vec(&game.checkpoint(&mut shared)).unwrap();
        let mut restored = Game::restore_checkpoint(
            serde_json::from_slice(&encoded).unwrap(),
            &shared,
            game.content().clone(),
        )
        .unwrap();
        assert_eq!(restored, game);
        assert!(restored.execute_next_intention().is_none());
        restored.act(peer, Action::Wait).unwrap();
        let execution = restored.execute_next_intention().unwrap();
        assert_eq!(execution.intention.id, id);
        assert_eq!(execution.intention.origin, IntentionOrigin::AutomaticPickup);
        let outcome = execution.outcome.unwrap();
        assert_eq!(restored.actors[&actor].ready_at - outcome.at_tick, 50);
        assert_eq!(restored.items[&food].location, ItemLocation::Carried(actor));
        assert_eq!(restored.items[&food].quantity, 2);
        assert!(restored.queued_intentions().next().is_none());
    }

    #[test]
    fn automatic_pickup_rejects_actions_without_exact_physical_take_rows() {
        use crate::{IntentionOrigin, ScheduleError};

        let (mut game, actor, at, _) = fixture();
        let item = place(&mut game, 101, at, ItemClass::Food, 2);
        let batch = |taking, target, quantity| {
            Action::TransferBatch(
                TransferBatch::new(taking, vec![TransferOperand { target, quantity }]).unwrap(),
            )
        };
        for action in [
            Action::Wait,
            batch(false, TransferTarget::Item(item), Some(1)),
            batch(true, TransferTarget::Item(item), None),
            batch(true, TransferTarget::ApparentObject(actor), Some(1)),
        ] {
            let before = game.clone();
            assert_eq!(
                game.admit_intention(actor, action, IntentionOrigin::AutomaticPickup),
                Err(GameError::Schedule(ScheduleError::InvalidIntention))
            );
            assert_eq!(game, before);
        }
    }

    fn pictured_cost(outcome: &ActionOutcome) -> u64 {
        outcome.next_tick - outcome.at_tick
    }

    #[test]
    fn landing_pickup_rejects_over_bound_without_undoing_movement() {
        let (mut game, actor, _, to) = fixture();
        for id in 101..=165 {
            place(&mut game, id, to, ItemClass::Food, 1);
        }
        let moved = game.act(actor, Action::Move(Direction::East)).unwrap();
        assert_eq!(game.observe(actor).unwrap().location, to);
        let landing = PickupLanding::from_outcome(&moved).unwrap();
        let before = game.clone();
        assert_eq!(
            game.plan_landing_pickup(landing, &[ItemClass::Food], false),
            Err(GameError::InvalidQuantity)
        );
        assert_eq!(game, before);
    }
}
