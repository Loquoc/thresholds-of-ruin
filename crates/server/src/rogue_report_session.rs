//! Player-account authorization and bounded retrieval of a frozen Rogue report.
use super::*;
use std::num::{NonZeroU32, NonZeroU64};
use tor_simulation::content_ids::SpeciesId;
use tor_simulation::run_policy::{RogueEnding, RogueReportItem};

const ROWS: usize = tor_protocol::MAX_ROGUE_REPORT_ROWS;

/// A page is attached to the current connection and branch, not an actor
/// supplied by the requester. The frozen body is immutable within that branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RogueReportSection {
    Summary,
    Inventory { offset: u16 },
    Kills { offset: u16 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RogueReportSummary {
    pub ending: RogueEnding,
    pub deepest_floor: Option<NonZeroU32>,
    pub gold: Option<u64>,
    pub death_tax: Option<u64>,
    pub final_score: Option<u64>,
    pub inventory_rows: Option<usize>,
    pub kill_rows: Option<usize>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct RogueReportRows<T> {
    pub rows: Vec<T>,
    pub next: Option<u16>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RogueReportPage<'a> {
    Summary(RogueReportSummary),
    /// None is unavailable, distinct from a known empty section.
    Inventory(Option<RogueReportRows<RogueReportItem<'a>>>),
    Kills(Option<RogueReportRows<(&'a SpeciesId, NonZeroU64)>>),
}

impl Service {
    pub(crate) fn rogue_report_payload(
        &self,
        id: u64,
        stream: &StreamContext,
        branch: &BranchId,
        query: tor_protocol::RogueReportSection,
    ) -> Result<tor_protocol::RogueReportPayload, Failure> {
        use tor_protocol::{
            RogueReportEnding, RogueReportHeader, RogueReportItemRow, RogueReportKillRow,
            RogueReportPayload as Payload, RogueReportSection as Query,
        };
        let (section, offset) = match query {
            Query::Summary {} => (RogueReportSection::Summary, 0),
            Query::Inventory { offset } => (RogueReportSection::Inventory { offset }, offset),
            Query::Kills { offset } => (RogueReportSection::Kills { offset }, offset),
        };
        let invalid = || Failure::new(ErrorCode::InvalidRequest, "Invalid Rogue report data");
        let count =
            |rows: Option<usize>| rows.map(u16::try_from).transpose().map_err(|_| invalid());
        Ok(match self.rogue_report_page(id, stream, branch, section)? {
            None => Payload::NoReport {},
            Some(RogueReportPage::Summary(summary)) => Payload::Summary {
                header: RogueReportHeader {
                    ending: match summary.ending {
                        RogueEnding::Victory => RogueReportEnding::Victory,
                        RogueEnding::Defeat => RogueReportEnding::Defeat,
                        RogueEnding::Quit => RogueReportEnding::Quit,
                    },
                    deepest_floor: summary.deepest_floor,
                    gold: summary.gold,
                    death_tax: summary.death_tax,
                    final_score: summary.final_score,
                    inventory_rows: count(summary.inventory_rows)?,
                    kill_rows: count(summary.kill_rows)?,
                },
            },
            Some(RogueReportPage::Inventory(None)) => Payload::InventoryUnavailable {},
            Some(RogueReportPage::Kills(None)) => Payload::KillsUnavailable {},
            Some(RogueReportPage::Inventory(Some(page))) => Payload::Inventory {
                offset,
                next: page.next,
                rows: page
                    .rows
                    .into_iter()
                    .map(|row| {
                        Ok(RogueReportItemRow {
                            identity: row.identity.as_str().parse().map_err(|_| invalid())?,
                            name: row.name.to_owned(),
                            quantity: row.quantity,
                            equipped_slot: row.equipped_slot.map(|slot| slot.0),
                            charges: row.charges,
                            effective_armor: row.effective_armor,
                            hit_enchantment: row.hit_enchantment,
                            damage_enchantment: row.damage_enchantment,
                            potency: row.potency,
                            corrosion: row.corrosion,
                            armor_deterioration: row.armor_deterioration,
                            armor_enchantment: row.armor_enchantment,
                            cursed: row.cursed,
                            protected: row.protected,
                            sale_value: row.sale_value,
                        })
                    })
                    .collect::<Result<_, Failure>>()?,
            },
            Some(RogueReportPage::Kills(Some(page))) => Payload::Kills {
                offset,
                next: page.next,
                rows: page
                    .rows
                    .into_iter()
                    .map(|(species, count)| RogueReportKillRow {
                        species: species.as_str().into(),
                        count: count.get(),
                    })
                    .collect(),
            },
        })
    }

    /// Fetch at most one page from an authenticated player's attached actor.
    /// This is read-only and requires no lease, so an owner can reconnect after
    /// the end without trying to resume play. No alternate-actor query exists.
    pub fn rogue_report_page(
        &self,
        id: u64,
        stream: &StreamContext,
        branch: &BranchId,
        section: RogueReportSection,
    ) -> Result<Option<RogueReportPage<'_>>, Failure> {
        let unauthorized = || Failure::new(ErrorCode::Unauthorized, "Player access is required");
        let client = self.clients.get(&id).ok_or_else(unauthorized)?;
        if client.role != AccessRole::Player {
            return Err(unauthorized());
        }
        let actor = client
            .actor
            .ok_or_else(|| Failure::new(ErrorCode::NotAttached, "Attach an actor first"))?;
        if !client.allowed.contains(&actor) {
            return Err(unauthorized());
        }
        let Some(observed) = client.last_observation.as_ref().filter(|picture| {
            client.context.as_ref() == Some(stream)
                && &picture.branch == branch
                && self.engine.branch() == branch
        }) else {
            return Err(Failure::new(
                ErrorCode::StaleContext,
                "Rogue report context changed",
            ));
        };
        if !observed
            .state
            .observation
            .combat
            .as_ref()
            .is_some_and(|combat| combat.terminal)
        {
            return Ok(None);
        }
        let Some(report) = self.engine.rogue_run_report(actor) else {
            return Ok(None);
        };
        if report.ending == RogueEnding::Quit
            && self.rogue_quit_report_fences.get(&actor).is_some_and(
                |(original_branch, sequence)| {
                    branch == original_branch
                        && self.engine.save_status().durable_sequence < *sequence
                },
            )
        {
            return Err(Failure::new(
                ErrorCode::SaveBehind,
                "The Rogue quit is not yet durable.",
            ));
        }
        let page = match section {
            RogueReportSection::Summary => RogueReportPage::Summary(RogueReportSummary {
                ending: report.ending,
                deepest_floor: report.deepest_floor,
                gold: report.gold(),
                death_tax: report.death_tax(),
                final_score: report.final_score(),
                inventory_rows: report.items().map(|rows| rows.len()),
                kill_rows: report.kills().map(|rows| rows.len()),
            }),
            RogueReportSection::Inventory { offset } => {
                RogueReportPage::Inventory(page_rows(report.items(), offset)?)
            }
            RogueReportSection::Kills { offset } => {
                RogueReportPage::Kills(page_rows(report.kills(), offset)?)
            }
        };
        Ok(Some(page))
    }
}

fn page_rows<T>(
    rows: Option<impl ExactSizeIterator<Item = T>>,
    offset: u16,
) -> Result<Option<RogueReportRows<T>>, Failure> {
    let invalid = || Failure::new(ErrorCode::InvalidRequest, "Invalid Rogue report page");
    let Some(rows) = rows else {
        return if offset == 0 {
            Ok(None)
        } else {
            Err(invalid())
        };
    };
    let start = usize::from(offset);
    let total = rows.len();
    if start % ROWS != 0 || (start != 0 && start >= total) {
        return Err(invalid());
    }
    let end = (start + ROWS).min(total);
    let next = if end == total {
        None
    } else {
        Some(u16::try_from(end).map_err(|_| invalid())?)
    };
    Ok(Some(RogueReportRows {
        rows: rows.skip(start).take(end - start).collect(),
        next,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stock() -> Engine {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/rogue");
        Engine::memory(crate::scenario_package::load(&root, 42, None, false).unwrap()).unwrap()
    }

    fn attached(service: &mut Service, role: AccessRole) -> (Connection, StreamContext) {
        let connection = service
            .connect(
                &Account {
                    user: "same-test-user".into(),
                    token: "test".into(),
                    role,
                    actors: BTreeSet::from([ActorId(1)]),
                },
                "test".into(),
            )
            .unwrap();
        let id = connection.id;
        service.handle(
            id,
            "attach-report".into(),
            Request::Attach { actor: ActorId(1) },
        );
        let stream = service.clients[&id].context.clone().unwrap();
        (connection, stream)
    }

    #[test]
    fn rogue_scoring_welcome_requires_a_player_grant_to_the_scored_owner() {
        use tor_protocol::{decode_response, ServerMessage};

        fn advertised(service: &mut Service, role: AccessRole, actors: BTreeSet<ActorId>) -> bool {
            let mut connection = service
                .connect(
                    &Account {
                        user: "test".into(),
                        token: "test".into(),
                        role,
                        actors,
                    },
                    "test".into(),
                )
                .unwrap();
            let frame = connection.messages.try_recv_frame().unwrap();
            let ServerMessage::Welcome { capabilities, .. } = decode_response(&frame.text).unwrap()
            else {
                panic!("expected the connection welcome");
            };
            capabilities.rogue_scoring
        }

        let owner = BTreeSet::from([ActorId(1)]);
        let mut rogue = Service::new(stock());
        assert!(advertised(&mut rogue, AccessRole::Player, owner.clone()));
        assert!(!advertised(&mut rogue, AccessRole::Player, BTreeSet::new()));
        assert!(!advertised(
            &mut rogue,
            AccessRole::Spectator,
            owner.clone()
        ));
        assert!(!advertised(&mut rogue, AccessRole::Wizard, owner.clone()));

        let mut ordinary = Service::new(Engine::memory(crate::Scenario::two_room(42)).unwrap());
        assert!(!advertised(&mut ordinary, AccessRole::Player, owner));
    }

    #[test]
    fn rogue_report_session_requires_player_on_published_terminal_picture() {
        let mut service = Service::new(stock());
        let (id, stream) = attached(&mut service, AccessRole::Player);
        let branch = service.engine.branch().clone();
        let query = RogueReportSection::Summary;
        assert_eq!(
            service
                .rogue_report_page(id.id, &stream, &branch, query)
                .unwrap(),
            None
        );
        service.engine.rogue_report_fixture_finish(0);
        // A terminal game that has not been sent to this attachment is not a disclosure.
        assert_eq!(
            service
                .rogue_report_page(id.id, &stream, &branch, query)
                .unwrap(),
            None
        );
        let (fresh, fresh_stream) = attached(&mut service, AccessRole::Player);
        let Some(RogueReportPage::Summary(summary)) = service
            .rogue_report_page(fresh.id, &fresh_stream, &branch, query)
            .unwrap()
        else {
            panic!("terminal owner should receive report without an active controller");
        };
        assert_eq!(summary.ending, RogueEnding::Quit);
        assert_eq!(summary.deepest_floor.map(NonZeroU32::get), Some(1));
        for role in [AccessRole::Spectator, AccessRole::Wizard] {
            let (observer, observer_stream) = attached(&mut service, role);
            assert_eq!(
                service
                    .rogue_report_page(observer.id, &observer_stream, &branch, query)
                    .unwrap_err()
                    .code,
                ErrorCode::Unauthorized
            );
        }
        assert_eq!(
            service
                .rogue_report_page(fresh.id, &stream, &branch, query)
                .unwrap_err()
                .code,
            ErrorCode::StaleContext
        );
        assert_eq!(
            service
                .rogue_report_page(fresh.id, &fresh_stream, &BranchId("old".into()), query)
                .unwrap_err()
                .code,
            ErrorCode::StaleContext
        );
    }

    #[test]
    fn rogue_report_session_encoded_wire_is_correlated_and_owner_only() {
        use tor_protocol::{
            decode_request, decode_response, ClientMessage, RogueReportEnding, RogueReportPayload,
            RogueReportSection as Query, ServerMessage,
        };
        fn request(
            service: &mut Service,
            connection: &mut Connection,
            stream: &StreamContext,
            branch: &BranchId,
            query: Query,
        ) -> Vec<ServerMessage> {
            let text = serde_json::json!({
                "type": "request",
                "request_id": "finished",
                "request": {"type":"rogue_report","stream":stream,"branch":branch,"query":query}
            });
            let ClientMessage::Request {
                request_id,
                request,
            } = decode_request(&text.to_string()).unwrap()
            else {
                panic!("request must parse");
            };
            service.handle(connection.id, request_id, *request);
            std::iter::from_fn(|| connection.messages.try_recv_frame().ok())
                .map(|frame| decode_response(&frame.text).unwrap())
                .collect()
        }

        let mut service = Service::new(stock());
        let branch = service.engine.branch().clone();
        let (mut early, early_stream) = attached(&mut service, AccessRole::Player);
        let early_reply = request(
            &mut service,
            &mut early,
            &early_stream,
            &branch,
            Query::Summary {},
        );
        assert!(early_reply
            .iter()
            .any(|m| matches!(m, ServerMessage::RogueReport {
            request_id, payload, ..
        } if request_id == "finished" && **payload == (RogueReportPayload::NoReport {}))));

        let starters = service.engine.rogue_report_fixture_finish(40);
        let (mut owner, owner_stream) = attached(&mut service, AccessRole::Player);
        let before = service.engine.rogue_report_fixture_state();
        assert!(!std::iter::from_fn(|| owner.messages.try_recv_frame().ok())
            .any(|f| f.text.contains("\"rogue_report\"") || f.text.contains("\"final_score\"")));
        let get = |service: &mut Service, owner: &mut Connection, query| {
            let messages = request(service, owner, &owner_stream, &branch, query);
            let mut replies = messages.into_iter().filter_map(|m| match m {
                ServerMessage::RogueReport {
                    context,
                    request_id,
                    payload,
                } => {
                    assert_eq!(request_id, "finished");
                    assert_eq!(context.actor, ActorId(1));
                    assert_eq!(context.branch, branch);
                    assert_eq!(context.input.stream, owner_stream);
                    Some(*payload)
                }
                ServerMessage::Error { code, message, .. } => panic!("{code:?}: {message}"),
                _ => None,
            });
            let payload = replies.next().expect("one correlated reply");
            assert!(replies.next().is_none());
            payload
        };
        assert!(matches!(
            get(&mut service, &mut owner, Query::Summary {}),
            RogueReportPayload::Summary { header } if header.ending == RogueReportEnding::Quit
                && header.inventory_rows.map(usize::from) == Some(starters + 40)
        ));
        let RogueReportPayload::Inventory {
            offset: 0,
            next: Some(next),
            rows: first,
        } = get(&mut service, &mut owner, Query::Inventory { offset: 0 })
        else {
            panic!("first inventory page");
        };
        assert_eq!(usize::from(next), ROWS);
        let RogueReportPayload::Inventory {
            offset,
            next: None,
            rows: second,
        } = get(&mut service, &mut owner, Query::Inventory { offset: next })
        else {
            panic!("last inventory page");
        };
        assert_eq!(offset, next);
        assert_eq!(first.len() + second.len(), starters + 40);
        assert_eq!(
            first
                .iter()
                .chain(&second)
                .filter(|row| row.name == "test torch")
                .count(),
            40
        );
        for role in [AccessRole::Spectator, AccessRole::Wizard] {
            let (mut peer, stream) = attached(&mut service, role);
            let replies = request(&mut service, &mut peer, &stream, &branch, Query::Summary {});
            assert!(!replies
                .iter()
                .any(|m| matches!(m, ServerMessage::RogueReport { .. })));
            assert!(replies.iter().any(|m| matches!(m, ServerMessage::Error {
                request_id: Some(id), code: ErrorCode::Unauthorized, ..
            } if id == "finished")));
        }
        let stale = request(
            &mut service,
            &mut owner,
            &early_stream,
            &branch,
            Query::Summary {},
        );
        assert!(stale.iter().any(|m| matches!(m, ServerMessage::Error {
            request_id: Some(id), code: ErrorCode::StaleContext, ..
        } if id == "finished")));
        assert!(!stale
            .iter()
            .any(|m| matches!(m, ServerMessage::RogueReport { .. })));
        assert_eq!(service.engine.rogue_report_fixture_state(), before);
    }

    #[test]
    fn rogue_report_session_refuses_lower_host_budget_without_disconnect() {
        use tor_protocol::{decode_response, RogueReportSection as Query, ServerMessage};
        let mut engine = stock();
        engine.rogue_report_fixture_finish(40);
        let mut service = Service::with_outbound_limits(
            engine,
            crate::OutboundLimits {
                frame_bytes: 8192,
                ..Default::default()
            },
        )
        .unwrap();
        let (mut owner, stream) = attached(&mut service, AccessRole::Player);
        let branch = service.engine.branch().clone();
        while owner.messages.try_recv_frame().is_ok() {}
        for (query, id) in [
            (Query::Inventory { offset: 0 }, "large"),
            (Query::Summary {}, "small"),
        ] {
            service.handle(
                owner.id,
                id.into(),
                Request::RogueReport {
                    stream: stream.clone(),
                    branch: branch.clone(),
                    query,
                },
            );
        }
        let replies: Vec<_> = std::iter::from_fn(|| owner.messages.try_recv_frame().ok())
            .map(|frame| decode_response(&frame.text).unwrap())
            .collect();
        assert!(replies.iter().any(|m| matches!(m, ServerMessage::Error {
            request_id: Some(id), code: ErrorCode::ResourceLimit, ..
        } if id == "large")));
        assert!(replies
            .iter()
            .any(|m| matches!(m, ServerMessage::RogueReport {
            request_id, ..
        } if request_id == "small")));
        assert!(service.is_connected(owner.id));
    }

    #[test]
    fn rogue_report_session_pages_exactly_without_mutating_the_run() {
        let mut engine = stock();
        let initial = engine.rogue_report_fixture_finish(40);
        let mut service = Service::new(engine);
        let (id, stream) = attached(&mut service, AccessRole::Player);
        let branch = service.engine.branch().clone();
        let frozen = service.engine.rogue_report_fixture_state();
        let read = |offset| {
            service.rogue_report_page(
                id.id,
                &stream,
                &branch,
                RogueReportSection::Inventory { offset },
            )
        };
        let Some(RogueReportPage::Inventory(Some(first))) = read(0).unwrap() else {
            panic!("first inventory page");
        };
        let Some(RogueReportPage::Inventory(Some(second))) = read(first.next.unwrap()).unwrap()
        else {
            panic!("second inventory page");
        };
        assert_eq!(first.rows.len(), ROWS);
        assert_eq!(second.rows.len(), initial + 40 - ROWS);
        assert_eq!(second.next, None);
        assert_eq!(
            first
                .rows
                .iter()
                .chain(&second.rows)
                .filter(|row| row.name == "test torch")
                .count(),
            40
        );
        assert_eq!(
            read(0).unwrap(),
            Some(RogueReportPage::Inventory(Some(first)))
        );
        for invalid in [1, 64, u16::MAX] {
            assert_eq!(read(invalid).unwrap_err().code, ErrorCode::InvalidRequest);
        }
        assert_eq!(
            service
                .rogue_report_page(
                    id.id,
                    &stream,
                    &branch,
                    RogueReportSection::Kills { offset: 0 }
                )
                .unwrap(),
            Some(RogueReportPage::Kills(Some(RogueReportRows {
                rows: vec![],
                next: None
            })))
        );
        assert_eq!(service.engine.rogue_report_fixture_state(), frozen);
    }
}
