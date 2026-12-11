//! The current control lease decides whether a fresh landing may start a pickup.
//! Once accepted, the normal scheduler owns the recorded batch.
use super::{ActorId, Failure, Service};
use crate::CommandResult;
use tor_simulation::ItemClass;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Lease {
    actor: ActorId,
    owner: u64,
    generation: u64,
}

pub(super) struct Preference {
    revision: u64,
    categories: Vec<ItemClass>,
    recover_own: bool,
}

impl Preference {
    fn enabled(&self) -> bool {
        !self.categories.is_empty() || self.recover_own
    }
}

#[derive(Clone, Copy)]
pub(super) struct Attempt {
    lease: Lease,
    revision: u64,
}

impl Service {
    fn pickup_lease(&self, actor: ActorId) -> Option<Lease> {
        Some(Lease {
            actor,
            owner: *self.controllers.get(&actor)?,
            generation: (*self.control_generations.get(&actor)?)?,
        })
    }

    pub(super) fn configure_pickup(
        &mut self,
        id: u64,
        actor: ActorId,
        context: &tor_protocol::InputContext,
        branch: &tor_protocol::BranchId,
        revision: u64,
        policy: tor_protocol::AutoPickupPolicy,
    ) -> Result<(), Failure> {
        use tor_protocol::ErrorCode;

        let lease = self
            .pickup_lease(actor)
            .filter(|lease| lease.owner == id)
            .ok_or_else(|| {
                Failure::new(
                    ErrorCode::NotController,
                    "Acquire control before changing auto-pickup",
                )
            })?;
        self.require_current_input_context(id, context, branch)?;
        if policy.categories.len() > tor_protocol::MAX_AUTO_PICKUP_CATEGORIES || revision == 0 {
            return Err(Failure::new(
                ErrorCode::InvalidRequest,
                "Invalid auto-pickup settings",
            ));
        }
        let categories = policy
            .categories
            .into_iter()
            .map(crate::adapt::simulation_item_class)
            .collect();
        if !self.set_pickup_preference(lease, revision, categories, policy.recover_own) {
            return Err(Failure::new(
                ErrorCode::StaleContext,
                "Auto-pickup settings changed; use a newer revision",
            ));
        }
        Ok(())
    }

    fn set_pickup_preference(
        &mut self,
        lease: Lease,
        revision: u64,
        mut categories: Vec<ItemClass>,
        recover_own: bool,
    ) -> bool {
        if self.pickup_lease(lease.actor) != Some(lease) || revision == 0 {
            return false;
        }
        categories.sort_unstable();
        categories.dedup();
        if let Some(old) = self.pickup_settings.get(&lease.actor) {
            if old.revision >= revision {
                // An identical retransmission is safe. Reusing the same
                // revision for different settings cannot silently alter policy.
                return old.revision == revision
                    && old.categories == categories
                    && old.recover_own == recover_own;
            }
        }
        self.pickup_settings.insert(
            lease.actor,
            Preference {
                revision,
                categories,
                recover_own,
            },
        );
        true
    }

    pub(super) fn pickup_attempt(&self, actor: ActorId) -> Option<Attempt> {
        let preference = self
            .pickup_settings
            .get(&actor)
            .filter(|settings| settings.enabled())?;
        Some(Attempt {
            lease: self.pickup_lease(actor)?,
            revision: preference.revision,
        })
    }

    pub(super) fn admit_landing_pickup(&mut self, attempt: Attempt, movement: &CommandResult) {
        let actor = attempt.lease.actor;
        // The movement publication can drop a connection. Neither that
        // controller nor a successor inherits an unadmitted pickup.
        let result = (|| -> Result<_, Failure> {
            let Some(settings) = self
                .pickup_settings
                .get(&actor)
                .filter(|settings| settings.revision == attempt.revision && settings.enabled())
            else {
                return Ok(None);
            };
            if self.pickup_lease(actor) != Some(attempt.lease) {
                return Ok(None);
            }
            let Some(batch) = self
                .engine
                .plan_pickup_after_move(movement, &settings.categories, settings.recover_own)
                .map_err(|error| {
                    Failure::batch_transfer_refusal(error).unwrap_or_else(|| {
                        Failure::new(
                            tor_protocol::ErrorCode::InvalidAction,
                            "Automatic pickup is unavailable",
                        )
                    })
                })?
            else {
                // No write or publication is needed: leave the settled views
                // available to the next real action.
                return Ok(None);
            };
            self.require_write_capacity()?;
            let before = self.semantic_states()?;
            let admitted = self.engine.admit_planned_landing_pickup(movement, batch)?;
            Ok(Some((before, admitted)))
        })();
        match result {
            Ok(Some((before, admitted))) => {
                if let Err(failure) = self.action_result_update(&before, &admitted) {
                    // Publication is after commitment; don't imply refusal or
                    // attempt a second admission for this same move.
                    self.save_warning = Some(failure.to_string());
                }
            }
            Err(failure) if self.pickup_lease(actor) == Some(attempt.lease) => {
                self.send_action_refusal(attempt.lease.owner, &failure);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{Account, Connection, Step};
    use crate::{Engine, Scenario};
    use tor_protocol::{AccessRole, Action, Command, Direction, Request, ServerMessage};

    const ACTOR: ActorId = ActorId(1);

    fn pickup_scenario() -> Scenario {
        let package = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/magic-items");
        crate::scenario_package::load(&package, 42, None, true).unwrap()
    }

    fn authored_service() -> Service {
        Service::new(Engine::memory(pickup_scenario()).unwrap())
    }

    fn client(service: &mut Service, role: AccessRole, user: &str) -> Connection {
        let client = service
            .connect(
                &Account {
                    role,
                    user: user.into(),
                    token: "test".into(),
                    actors: [ACTOR].into_iter().collect(),
                },
                "auto-pickup-test".into(),
            )
            .unwrap();
        service.handle(client.id, "attach".into(), Request::Attach { actor: ACTOR });
        if role != AccessRole::Spectator {
            service.handle(client.id, "control".into(), Request::AcquireControl);
        }
        client
    }

    fn drain(connection: &mut Connection) -> Vec<ServerMessage> {
        std::iter::from_fn(|| connection.messages.try_recv().ok()).collect()
    }

    fn walk(service: &mut Service, owner: &mut Connection, direction: Direction, id: &str) {
        service.handle(
            owner.id,
            id.into(),
            Request::Command {
                context: service.input_context(owner.id).unwrap(),
                branch: service.engine.branch().clone(),
                command: Command::Act {
                    action: Action::Move { direction },
                },
            },
        );
        assert!(drain(owner)
            .iter()
            .any(|msg| matches!(msg, ServerMessage::Ack { request_id, .. } if request_id == id)));
        assert!(matches!(service.step(), Step::Progress));
    }

    fn request_preferences(
        service: &Service,
        client: &Connection,
        revision: u64,
        categories: Vec<tor_protocol::ItemClass>,
    ) -> Request {
        Request::SetAutoPickup {
            context: service.input_context(client.id).unwrap(),
            branch: service.engine.branch().clone(),
            revision,
            policy: tor_protocol::AutoPickupPolicy {
                categories,
                recover_own: false,
            },
        }
    }

    fn request_settings(
        service: &mut Service,
        client: &mut Connection,
        id: &str,
        request: &Request,
    ) -> Vec<ServerMessage> {
        let bytes = serde_json::to_vec(request).unwrap();
        service.handle(
            client.id,
            id.into(),
            serde_json::from_slice(&bytes).unwrap(),
        );
        drain(client)
    }

    #[test]
    fn auto_pickup_wire_setting_is_time_free_owner_only_and_safe_to_retransmit() {
        use tor_protocol::{ErrorCode, RequestReceipt};
        let mut service = authored_service();
        let mut owner = client(&mut service, AccessRole::Player, "owner");
        let mut spectator = client(&mut service, AccessRole::Spectator, "spectator");
        drain(&mut owner);
        drain(&mut spectator);
        let before = service.engine.state(ACTOR).unwrap();
        let counts = service.engine.profile_counts();
        let enable = request_preferences(&service, &owner, 2, vec![tor_protocol::ItemClass::Wand]);
        let denied = request_preferences(
            &service,
            &spectator,
            1,
            vec![tor_protocol::ItemClass::Potion],
        );
        assert!(
            request_settings(&mut service, &mut spectator, "spectator-settings", &denied)
                .iter()
                .any(|msg| matches!(
                    msg,
                    ServerMessage::Error {
                        code: ErrorCode::Unauthorized,
                        ..
                    }
                ))
        );
        for id in ["settings", "settings-retry"] {
            let messages = request_settings(&mut service, &mut owner, id, &enable);
            assert!(
                messages.iter().any(|msg| matches!(msg, ServerMessage::Ack {
                request_id, receipt: RequestReceipt::Immediate { entry_id: None, .. }, ..
            } if request_id == id)),
                "{messages:?}"
            );
        }
        for revision in [0, 1, 2] {
            let conflicting = request_preferences(&service, &owner, revision, vec![]);
            let messages =
                request_settings(&mut service, &mut owner, "invalid-settings", &conflicting);
            let code = if revision == 0 {
                ErrorCode::InvalidRequest
            } else {
                ErrorCode::StaleContext
            };
            assert!(
                messages
                    .iter()
                    .any(|msg| matches!(msg, ServerMessage::Error { code: c, .. } if *c == code)),
                "{messages:?}"
            );
        }
        assert!(drain(&mut spectator).is_empty());
        assert_eq!(service.engine.state(ACTOR).unwrap(), before);
        assert_eq!(service.engine.profile_counts(), counts);
        assert_eq!(
            service.pickup_settings[&ACTOR].categories,
            vec![ItemClass::Wand]
        );
        service.handle(owner.id, "release".into(), Request::ReleaseControl);
        service.handle(owner.id, "reacquire".into(), Request::AcquireControl);
        drain(&mut owner);
        let stale = request_settings(&mut service, &mut owner, "old-context", &enable);
        assert!(stale.iter().any(|msg| matches!(
            msg,
            ServerMessage::Error {
                code: ErrorCode::StaleContext,
                ..
            }
        )));
        assert!(service.pickup_attempt(ACTOR).is_none());
    }

    #[test]
    fn auto_pickup_settings_are_default_off_and_stale_changes_cannot_win() {
        let mut service = authored_service();
        let mut owner = client(&mut service, AccessRole::Player, "owner");
        let spectator = client(&mut service, AccessRole::Spectator, "spectator");
        assert!(service.pickup_attempt(ACTOR).is_none());
        let lease = service.pickup_lease(ACTOR).unwrap();
        assert_ne!(lease.owner, spectator.id);
        assert!(!service.set_pickup_preference(
            Lease {
                owner: spectator.id,
                ..lease
            },
            1,
            vec![ItemClass::Wand],
            false
        ));
        assert!(service.set_pickup_preference(lease, 2, vec![], false));
        assert!(!service.set_pickup_preference(lease, 1, vec![ItemClass::Wand], false));
        walk(&mut service, &mut owner, Direction::North, "away");
        walk(&mut service, &mut owner, Direction::South, "back");
        assert!(!service.engine.has_pending_intention(ACTOR));
        service.handle(owner.id, "release".into(), Request::ReleaseControl);
        service.handle(owner.id, "reacquire".into(), Request::AcquireControl);
        assert_ne!(service.pickup_lease(ACTOR), Some(lease));
        assert!(!service.set_pickup_preference(lease, 3, vec![ItemClass::Wand], false));
        assert!(service.pickup_attempt(ACTOR).is_none());
    }

    #[test]
    fn empty_auto_pickup_landing_preserves_the_settled_views() {
        for enabled in [false, true] {
            let mut service = authored_service();
            let mut owner = client(&mut service, AccessRole::Player, "owner");
            if enabled {
                let lease = service.pickup_lease(ACTOR).unwrap();
                assert!(service.set_pickup_preference(lease, 1, vec![ItemClass::Wand], false));
            }
            walk(
                &mut service,
                &mut owner,
                Direction::North,
                "leave the wand square",
            );
            assert!(!service.engine.has_pending_intention(ACTOR));
            assert!(service.settled_views.is_some(), "enabled = {enabled}");
        }
    }

    #[test]
    fn auto_pickup_at_travel_arrival_does_not_count_as_another_step() {
        let mut service = authored_service();
        let mut owner = client(&mut service, AccessRole::Player, "owner");
        let lease = service.pickup_lease(ACTOR).unwrap();
        assert!(service.set_pickup_preference(lease, 1, vec![ItemClass::Wand], false));
        walk(&mut service, &mut owner, Direction::North, "leave");
        service.handle(owner.id, "travel-picture".into(), Request::Observe);
        drain(&mut owner);
        let state = service.clients[&owner.id]
            .last_observation
            .as_ref()
            .unwrap()
            .state
            .clone();
        let wand_cell = state
            .observation
            .ground_items
            .iter()
            .find(|row| row.item.class == tor_protocol::ItemClass::Wand)
            .expect("the wands are visible one step away")
            .position;
        let destination = state
            .observation
            .visible_cells
            .iter()
            .find(|cell| cell.position == wand_cell)
            .unwrap()
            .key
            .clone();
        service.handle(
            owner.id,
            "travel".into(),
            Request::Command {
                context: service.input_context(owner.id).unwrap(),
                branch: service.engine.branch().clone(),
                command: Command::Travel {
                    expected_revision: state.revision,
                    destination,
                },
            },
        );
        let reply = drain(&mut owner);
        assert!(
            reply.iter().any(
                |msg| matches!(msg, ServerMessage::Ack { request_id, .. } if request_id == "travel")
            ),
            "{reply:?}"
        );
        assert!(matches!(service.step(), Step::Progress)); // admit the route's ordinary move
        assert!(matches!(service.step(), Step::Progress)); // settle the move, then admit pickup
        assert_eq!(service.travel_status[&ACTOR].completed_steps, 1);
        assert_eq!(
            service.travel_status[&ACTOR].phase,
            tor_protocol::TravelPhase::Arrived
        );
        assert_eq!(
            service.engine.next_intention_origin(),
            Some(tor_simulation::IntentionOrigin::AutomaticPickup)
        );
        assert!(matches!(service.step(), Step::Progress));
        assert_eq!(service.travel_status[&ACTOR].completed_steps, 1);
        assert!(matches!(service.step(), Step::Blocked));
    }

    #[test]
    fn auto_pickup_after_walk_is_separately_scheduled_without_an_extra_ack() {
        let mut service = authored_service();
        let mut owner = client(&mut service, AccessRole::Player, "owner");
        let mut spectator = client(&mut service, AccessRole::Spectator, "spectator");
        let setting = request_preferences(&service, &owner, 1, vec![tor_protocol::ItemClass::Wand]);
        assert!(
            request_settings(&mut service, &mut owner, "settings", &setting)
                .iter()
                .any(|msg| {
                    matches!(msg, ServerMessage::Ack { request_id, .. } if request_id == "settings")
                })
        );
        walk(&mut service, &mut owner, Direction::North, "away");
        assert!(!service.engine.has_pending_intention(ACTOR));
        drain(&mut owner);
        drain(&mut spectator);
        walk(&mut service, &mut owner, Direction::South, "back");
        assert_eq!(
            service.engine.next_intention_origin(),
            Some(tor_simulation::IntentionOrigin::AutomaticPickup)
        );
        assert!(service.engine.has_pending_intention(ACTOR));
        let private_messages = drain(&mut owner);
        assert!(!private_messages
            .iter()
            .any(|msg| matches!(msg, ServerMessage::Ack { .. })));
        assert!(!drain(&mut spectator)
            .iter()
            .any(|msg| matches!(msg, ServerMessage::Ack { .. })));
        assert!(matches!(service.step(), Step::Progress));
        assert!(!service.engine.has_pending_intention(ACTOR));
        let state = service.engine.state(ACTOR).unwrap();
        assert!(!state
            .observation
            .ground_items
            .iter()
            .any(|row| row.item.class == tor_protocol::ItemClass::Wand));
        assert!(matches!(service.step(), Step::Blocked));
    }

    fn queue_wand_pickup(service: &mut Service, owner: &mut Connection) {
        let lease = service.pickup_lease(ACTOR).unwrap();
        assert!(service.set_pickup_preference(lease, 1, vec![ItemClass::Wand], false));
        walk(service, owner, Direction::North, "leave-wands");
        walk(service, owner, Direction::South, "return-to-wands");
        assert_eq!(
            service.engine.next_intention_origin(),
            Some(tor_simulation::IntentionOrigin::AutomaticPickup)
        );
    }

    #[test]
    fn auto_pickup_out_of_reach_failure_costs_no_time_and_is_private() {
        let mut service = authored_service();
        service.engine.enable_wizard().unwrap();
        let mut owner = client(&mut service, AccessRole::Wizard, "owner");
        let mut spectator = client(&mut service, AccessRole::Spectator, "spectator");
        queue_wand_pickup(&mut service, &mut owner);
        drain(&mut owner);
        drain(&mut spectator);
        service.handle(
            owner.id,
            "move-by-wizard".into(),
            Request::Command {
                context: service.input_context(owner.id).unwrap(),
                branch: service.engine.branch().clone(),
                command: Command::Wizard {
                    expected_revision: service.reply_context(owner.id).unwrap().revision,
                    operation: "teleport 1 1 4 2 0".into(),
                },
            },
        );
        assert!(drain(&mut owner).iter().any(|msg| matches!(msg, ServerMessage::Ack { request_id, .. } if request_id == "move-by-wizard")));
        drain(&mut spectator);
        assert!(service.engine.has_pending_intention(ACTOR));
        let before = service.engine.state(ACTOR).unwrap().observation;
        let wands: Vec<_> = before
            .ground_items
            .iter()
            .filter(|row| row.item.class == tor_protocol::ItemClass::Wand)
            .collect();
        assert_eq!(wands.len(), 2);
        assert!(wands.iter().all(|row| !row.reachable));
        assert!(matches!(service.step(), Step::Progress));
        assert!(!service.engine.has_pending_intention(ACTOR));
        let after = service.engine.state(ACTOR).unwrap().observation;
        assert_eq!(after.tick, before.tick);
        assert_eq!(after.position, before.position);
        assert_eq!(after.inventory, before.inventory);
        assert_eq!(after.ground_items, before.ground_items);
        let errors = |messages: Vec<ServerMessage>| {
            messages
                .into_iter()
                .filter(|msg| {
                    matches!(
                        msg,
                        ServerMessage::Error {
                            request_id: None,
                            code: tor_protocol::ErrorCode::InvalidAction,
                            ..
                        }
                    )
                })
                .count()
        };
        assert_eq!(errors(drain(&mut owner)), 1);
        assert_eq!(errors(drain(&mut spectator)), 0);
    }

    #[test]
    fn auto_pickup_write_refusal_keeps_the_exact_batch_and_deduplicates_pause() {
        let mut service = authored_service();
        let mut owner = client(&mut service, AccessRole::Player, "owner");
        queue_wand_pickup(&mut service, &mut owner);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("queued.db");
        let engine = service.engine.attach_profile_save(&path).unwrap();
        engine.flush().unwrap();
        drop(engine);

        let rejected = Engine::open_with_policy(
            &path,
            pickup_scenario(),
            crate::SavePolicy {
                max_pending_bytes: 1,
                ..Default::default()
            },
        )
        .unwrap();
        let mut service = Service::new(rejected);
        let mut owner = client(&mut service, AccessRole::Player, "owner");
        let mut spectator = client(&mut service, AccessRole::Spectator, "spectator");
        drain(&mut owner);
        drain(&mut spectator);
        let admission = service
            .engine
            .queued_intention_admission(ACTOR)
            .unwrap()
            .clone();
        let before = service.engine.state(ACTOR).unwrap();
        let sequence = service.engine.save_status().accepted_sequence;
        for expected in [1, 0] {
            assert!(matches!(service.step(), Step::Blocked));
            assert_eq!(service.engine.state(ACTOR).unwrap(), before);
            assert_eq!(
                service.engine.queued_intention_admission(ACTOR),
                Some(&admission)
            );
            assert_eq!(service.engine.save_status().accepted_sequence, sequence);
            let count = |messages: Vec<ServerMessage>| {
                messages
                    .into_iter()
                    .filter(|msg| {
                        matches!(
                            msg,
                            ServerMessage::Error {
                                request_id: None,
                                code: tor_protocol::ErrorCode::StorageFailure,
                                ..
                            }
                        )
                    })
                    .count()
            };
            assert_eq!(count(drain(&mut owner)), expected);
            assert_eq!(count(drain(&mut spectator)), 0);
        }
        drop(service);
        let mut restored = Service::new(Engine::open(&path, pickup_scenario()).unwrap());
        let mut owner = client(&mut restored, AccessRole::Player, "owner");
        drain(&mut owner);
        assert!(restored.pickup_attempt(ACTOR).is_none());
        assert_eq!(
            restored.engine.queued_intention_admission(ACTOR),
            Some(&admission)
        );
        assert!(matches!(restored.step(), Step::Progress));
        assert!(!restored.engine.has_pending_intention(ACTOR));
        assert_eq!(
            restored
                .engine
                .state(ACTOR)
                .unwrap()
                .observation
                .inventory
                .iter()
                .filter(|row| row.class == tor_protocol::ItemClass::Wand)
                .count(),
            2
        );
        assert!(matches!(restored.step(), Step::Blocked));
    }
}
