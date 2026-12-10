//! Request completion is independent of stream repair and gameplay execution.
use crate::Connection;
use tor_protocol::{ErrorCode, RequestReceipt, ServerMessage};

/// One in-flight request. A confirmed reply remains known while its stream is
/// repaired; this object never sends, retries, or infers simulation completion.
pub struct PendingRequest {
    id: String,
    reply: Option<ConfirmedReply>,
}

/// A request outcome that is safe to report after stream synchronization.
/// `None` from [`PendingRequest::observe`] means continue consuming messages.
pub enum RequestCompletion<'a> {
    /// A correlated outcome, possibly retained while the stream was repaired.
    Reply(&'a ConfirmedReply),
    /// A valid recovery snapshot arrived without a correlated reply.
    Unknown,
}

/// Only request outcomes survive recovery. Snapshot/history/palette payloads are
/// already applied or presented by their owner and are not retained a second time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfirmedReply {
    /// The server's receipt; admission is not necessarily finished gameplay.
    Receipt(RequestReceipt),
    /// A correlated server rejection, unlike an uncertain transport failure.
    Rejected { code: ErrorCode, message: String },
    /// A non-receipt reply or fulfilled local observation demand.
    /// Its payload has already been handled by the connection/presentation owner.
    Completed,
}

impl PendingRequest {
    /// Track the identity returned by [`Connection::request`] without sending again.
    pub fn new(id: String) -> Self {
        Self { id, reply: None }
    }

    /// Call after `Connection::next` applies the message. A reply alone cannot
    /// make an unsynchronized frontend ready for subsequent input.
    ///
    /// Returns `None` while waiting or repairing the stream, a retained reply once
    /// synchronized, or [`RequestCompletion::Unknown`] when recovery completes
    /// without a correlated reply. Unknown does not mean rejected or safe to replay.
    pub fn observe<'a>(
        &'a mut self,
        connection: &Connection,
        message: &ServerMessage,
    ) -> Option<RequestCompletion<'a>> {
        if self.reply.is_none() && connection.completed_observation_request(&self.id, message) {
            self.reply = Some(ConfirmedReply::Completed);
        }
        self.record(
            message,
            connection.is_synchronized(),
            connection.is_recovery_snapshot(message),
        )
    }

    fn record<'a>(
        &'a mut self,
        message: &ServerMessage,
        synchronized: bool,
        recovered: bool,
    ) -> Option<RequestCompletion<'a>> {
        let matches = match message {
            ServerMessage::Ack { request_id, .. }
            | ServerMessage::Snapshot { request_id, .. }
            | ServerMessage::History { request_id, .. }
            | ServerMessage::CommandReceipt { request_id, .. }
            | ServerMessage::RogueReport { request_id, .. }
            | ServerMessage::CreatureCatalog { request_id, .. }
            | ServerMessage::WizardReport { request_id, .. }
            | ServerMessage::CreatureInspection { request_id, .. }
            | ServerMessage::CreatureStrikePage { request_id, .. }
            | ServerMessage::AdvancementPage { request_id, .. }
            | ServerMessage::AbilityWeaponPreview { request_id, .. }
            | ServerMessage::ProjectileChoices { request_id, .. }
            | ServerMessage::MapPage { request_id, .. }
            | ServerMessage::ChartPage { request_id, .. }
            | ServerMessage::SavedMappings { request_id, .. }
            | ServerMessage::Discoveries { request_id, .. }
            | ServerMessage::AttachmentUpload { request_id, .. }
            | ServerMessage::AttachmentData { request_id, .. }
            | ServerMessage::CombatDiagnostics { request_id, .. } => request_id == &self.id,
            ServerMessage::Error {
                request_id: Some(request_id),
                ..
            }
            | ServerMessage::Palette {
                request_id: Some(request_id),
                ..
            } => request_id == &self.id,
            _ => false,
        };
        if matches && self.reply.is_none() {
            self.reply = Some(match message {
                ServerMessage::Ack { receipt, .. } => ConfirmedReply::Receipt(receipt.clone()),
                ServerMessage::Error { code, message, .. } => ConfirmedReply::Rejected {
                    code: *code,
                    message: message.clone(),
                },
                _ => ConfirmedReply::Completed,
            });
        }
        if !synchronized {
            return None;
        }
        match self.reply.as_ref() {
            Some(reply) => Some(RequestCompletion::Reply(reply)),
            None if recovered => Some(RequestCompletion::Unknown),
            None => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tor_protocol::*;

    pub(super) fn reply_context() -> ReplyContext {
        ReplyContext {
            snapshot: tor_protocol::SnapshotId("fixture".into()),
            input: InputContext {
                stream: StreamContext {
                    stream: StreamId("test".into()),
                    epoch: 0,
                },
                readiness_revision: 0,
            },
            actor: ActorId(1),
            branch: BranchId("original".into()),
            cursor: StreamCursor {
                sequence: 0,
                tick: 0,
            },
            revision: 0,
        }
    }

    #[test]
    fn command_receipt_completes_the_lookup_id_not_the_original_command_id() {
        let reply = ServerMessage::CommandReceipt {
            context: reply_context(),
            request_id: "lookup".into(),
            receipt: None,
        };
        let mut original = PendingRequest::new("command".into());
        assert!(original.record(&reply, true, false).is_none());
        let mut lookup = PendingRequest::new("lookup".into());
        assert!(matches!(
            lookup.record(&reply, true, false),
            Some(RequestCompletion::Reply(ConfirmedReply::Completed))
        ));
    }

    fn acknowledgement(id: &str) -> ServerMessage {
        ServerMessage::Ack {
            context: reply_context(),
            request_id: id.into(),
            receipt: RequestReceipt::Immediate {
                actor: ActorId(1),
                branch: BranchId("original".into()),
                entry_id: None,
            },
        }
    }

    #[test]
    fn correlated_replies_survive_repair_but_do_not_finish_before_it() {
        let replies = [
            acknowledgement("pending"),
            ServerMessage::CreatureCatalog {
                context: reply_context(),
                request_id: "pending".into(),
                page: Box::new(CreatureCatalogPage {
                    depth: None,
                    entries: vec![],
                    next: None,
                }),
            },
            ServerMessage::CombatDiagnostics {
                context: reply_context(),
                request_id: "pending".into(),
                report: Box::new(crate::combat_diagnostics::tests::report()),
            },
            ServerMessage::CreatureInspection {
                context: reply_context(),
                request_id: "pending".into(),
                report: Box::new(crate::inspection::tests::report()),
            },
            ServerMessage::Error {
                scope: ErrorScope::Attached {
                    context: reply_context(),
                },
                request_id: Some("pending".into()),
                code: ErrorCode::InvalidAction,
                message: "Rejected".into(),
            },
            ServerMessage::History {
                context: reply_context(),
                request_id: "pending".into(),
                page: HistoryPage {
                    entries: vec![],
                    older_before: None,
                },
            },
        ];
        for reply in replies {
            let mut pending = PendingRequest::new("pending".into());
            assert!(pending
                .record(&acknowledgement("other"), false, false)
                .is_none());
            assert!(pending.record(&reply, false, false).is_none());
            // Unrelated replies cannot replace a known original outcome.
            assert!(pending
                .record(&acknowledgement("other"), false, false)
                .is_none());
            let reset = ServerMessage::Waiting { on: Waiting::You };
            let expected = match &reply {
                ServerMessage::Ack { receipt, .. } => ConfirmedReply::Receipt(receipt.clone()),
                ServerMessage::Error { code, message, .. } => ConfirmedReply::Rejected {
                    code: *code,
                    message: message.clone(),
                },
                _ => ConfirmedReply::Completed,
            };
            assert!(matches!(pending.record(&reset, true, true),
                Some(RequestCompletion::Reply(actual)) if actual == &expected));
        }
    }

    #[test]
    fn only_a_completed_recovery_can_end_a_request_with_unknown_outcome() {
        let mut pending = PendingRequest::new("pending".into());
        let unrelated = acknowledgement("other");
        assert!(pending.record(&unrelated, false, true).is_none());
        assert!(pending.record(&unrelated, true, false).is_none());
        assert!(matches!(
            pending.record(&unrelated, true, true),
            Some(RequestCompletion::Unknown)
        ));
    }
}

#[cfg(test)]
mod projectile_completion_tests {
    use super::*;
    use tor_protocol::*;
    #[test]
    fn projectile_page_completes_only_its_own_correlated_request_after_repair() {
        let message = ServerMessage::ProjectileChoices {
            context: super::tests::reply_context(),
            request_id: "projectile".into(),
            page: Box::new(ProjectileChoicePage {
                query: ProjectileChoiceQuery {
                    ability: "throw".into(),
                    phase: ProjectileChoicePhase::Sources {},
                    offset: 0,
                },
                choices: vec![],
                next_offset: Some(128),
            }),
        };
        let mut wrong = PendingRequest::new("other".into());
        assert!(wrong.record(&message, true, false).is_none());
        let mut pending = PendingRequest::new("projectile".into());
        assert!(pending.record(&message, false, false).is_none());
        assert!(matches!(
            pending.record(&message, true, false),
            Some(RequestCompletion::Reply(ConfirmedReply::Completed))
        ));
    }
}
