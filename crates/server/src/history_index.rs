//! Derived journal lookup and privacy-scoped pagination. The archive remains
//! authoritative; positions are stable because retained records are append-only.
use crate::engine::Record;
use crate::journal::{AdmittedWork, IntentionChange, JournalContent, JournalEntry};
use std::collections::BTreeMap;
use tor_protocol::{ActorId, Audience, Author, BranchId, EntryId};

#[derive(Clone, Debug, Default)]
struct Scope {
    public: Vec<usize>,
    private: BTreeMap<String, Vec<usize>>,
    refusals: BTreeMap<String, Vec<usize>>,
    /// Observed facts stay with the PC, regardless of the account controlling it.
    character_private: Vec<usize>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct HistoryIndex {
    entries: BTreeMap<EntryId, usize>,
    intentions: BTreeMap<tor_simulation::IntentionId, usize>,
    travel_boundaries: BTreeMap<EntryId, usize>,
    resolutions: BTreeMap<String, BTreeMap<tor_simulation::IntentionId, usize>>,
    item_starts: BTreeMap<String, BTreeMap<tor_simulation::IntentionId, usize>>,
    /// The branch and inclusive position of the restored boundary, not the
    /// branch from which the player issued Rewind.
    forks: BTreeMap<String, (BranchId, usize)>,
    ends: BTreeMap<String, BTreeMap<tor_simulation::IntentionId, usize>>,
    branches: BTreeMap<String, BTreeMap<ActorId, Scope>>,
    // A row can contain both character-private facts and a requester refusal.
    // Only these refusal positions themselves follow the character.
    character_refusals: Vec<usize>,
    resume_by_branch: BTreeMap<String, BTreeMap<tor_simulation::IntentionId, usize>>,
}

#[derive(Clone, Copy)]
pub(crate) struct Viewer<'a> {
    pub actor: ActorId,
    pub user: &'a str,
    pub player: bool,
}

fn branch_mut<'a, V: Default>(map: &'a mut BTreeMap<String, V>, branch: &str) -> &'a mut V {
    if !map.contains_key(branch) {
        map.insert(branch.to_owned(), V::default());
    }
    map.get_mut(branch).expect("branch inserted")
}

impl HistoryIndex {
    #[cfg(test)]
    pub fn rebuild<'a>(entries: impl IntoIterator<Item = &'a JournalEntry>) -> Self {
        let mut index = Self::default();
        for (position, entry) in entries.into_iter().enumerate() {
            index.append(entry, position);
        }
        index
    }

    pub fn rebuild_records(records: &[crate::engine::Record]) -> Self {
        let mut index = Self::default();
        for (position, record) in records.iter().enumerate() {
            index.append_record(record, &records[..position]);
        }
        index
    }

    pub fn append_record(&mut self, record: &Record, preceding: &[Record]) {
        let position = preceding.len();
        self.append(&record.entry, position);
        if let JournalContent::Wizard {
            operation:
                crate::journal::WizardOperation::Rewind {
                    target: Some(target),
                },
            result: crate::journal::WizardResult::Rewound { .. },
            ..
        } = &record.entry.content
        {
            if let Some(boundary) = self.find(target).filter(|&target| target < position) {
                self.forks.insert(
                    record.entry.branch.0.clone(),
                    (preceding[boundary].entry.branch.clone(), boundary),
                );
            }
        }
        if let JournalContent::IntentionStarted {
            intention,
            event: crate::journal::Event::ItemStarted { .. },
            ..
        } = record.entry.content
        {
            if record.item_presentation.is_some() {
                branch_mut(&mut self.item_starts, &record.entry.branch.0)
                    .insert(intention, position);
            }
        }
        self.index_player_refusal(record, preceding);
        for feedback in record.committed_action_feedback() {
            self.index_character_private(
                &record.entry.branch,
                ActorId(feedback.recipient().0),
                position,
            );
        }
        if record.entry.audience != Audience::Actor {
            return;
        }
        let mut cues = record
            .historic_cues()
            .filter(|(recipient, _)| record.accepts_extra_history_cue_for(*recipient))
            .peekable();
        if cues.peek().is_none() {
            return;
        }
        let actors = branch_mut(&mut self.branches, &record.entry.branch.0);
        for (recipient, _) in cues {
            let scope = actors.entry(recipient).or_default();
            if scope.public.last() != Some(&position) {
                scope.public.push(position);
            }
        }
    }

    fn index_character_private(&mut self, branch: &BranchId, actor: ActorId, position: usize) {
        let rows = &mut branch_mut(&mut self.branches, &branch.0)
            .entry(actor)
            .or_default()
            .character_private;
        if rows.last() != Some(&position) {
            rows.push(position);
        }
    }

    fn index_player_refusal(&mut self, record: &Record, preceding: &[Record]) {
        let entry = &record.entry;
        match &entry.content {
            JournalContent::IntentionChanged {
                intention,
                change: IntentionChange::Resumed,
                ..
            } => {
                branch_mut(&mut self.resume_by_branch, &entry.branch.0)
                    .insert(*intention, preceding.len());
            }
            JournalContent::IntentionFailed {
                admission,
                intention,
                refusal: Some(_),
                ..
            } => {
                let resume = self
                    .resume_by_branch
                    .get_mut(&entry.branch.0)
                    .and_then(|entries| entries.remove(intention));
                let Some(admitted) = self.find(admission) else {
                    return;
                };
                let Some(source) = preceding
                    .get(admitted)
                    .filter(|row| row.entry.actor == entry.actor)
                else {
                    return;
                };
                match source.entry.admission() {
                    // No user submitted this follow-on work: it is a consequence
                    // of the character's landing, not a private request receipt.
                    Some((_, AdmittedWork::AutomaticPickup(_))) => {
                        self.character_refusals.push(preceding.len());
                        self.index_character_private(&entry.branch, entry.actor, preceding.len());
                        return;
                    }
                    Some((_, AdmittedWork::Human(_))) => {}
                    _ => return,
                }
                let position = resume.unwrap_or(admitted);
                let Some(receipt) = preceding
                    .get(position)
                    .filter(|source| source.entry.actor == entry.actor)
                    .and_then(|source| source.receipt.as_ref())
                else {
                    return;
                };
                branch_mut(&mut self.branches, &entry.branch.0)
                    .entry(entry.actor)
                    .or_default()
                    .refusals
                    .entry(receipt.user.clone())
                    .or_default()
                    .push(preceding.len());
            }
            JournalContent::IntentionStarted { intention, .. }
            | JournalContent::IntentionFailed { intention, .. }
            | JournalContent::IntentionChanged {
                intention,
                change: IntentionChange::Cancelled | IntentionChange::Escaped { .. },
                ..
            } => {
                if let Some(entries) = self.resume_by_branch.get_mut(&entry.branch.0) {
                    entries.remove(intention);
                }
            }
            _ => {}
        }
    }

    fn append(&mut self, entry: &JournalEntry, position: usize) {
        assert_eq!(
            position,
            self.entries.len(),
            "append-only journal positions"
        );
        assert!(
            !self.entries.contains_key(&entry.id),
            "unique journal identity"
        );
        self.entries.insert(entry.id.clone(), position);
        if !entry.intention_ends.is_empty() {
            let branch_ends = branch_mut(&mut self.ends, &entry.branch.0);
            for end in &entry.intention_ends {
                branch_ends.insert(end.intention, position);
            }
        }
        if let crate::journal::JournalContent::IntentionStarted { intention, .. }
        | crate::journal::JournalContent::IntentionFailed { intention, .. }
        | crate::journal::JournalContent::IntentionContinued { intention, .. }
        | crate::journal::JournalContent::IntentionContinuationFailed { intention, .. } =
            entry.content
        {
            branch_mut(&mut self.resolutions, &entry.branch.0).insert(intention, position);
        }
        use JournalContent::{TravelIntentionAdmitted, TravelStopped};
        if let TravelIntentionAdmitted { journey, .. } | TravelStopped { journey, .. } =
            &entry.content
        {
            self.travel_boundaries.insert(journey.clone(), position);
        }
        if let TravelStopped { .. } = entry.content {
            self.index_character_private(&entry.branch, entry.actor, position);
            return;
        }
        if let Some((intention, _)) = entry.admission() {
            assert!(
                self.intentions.insert(intention, position).is_none(),
                "unique intention identity"
            );
            // An AI turn also resolves its decision, below.
            if entry.content.admission().is_some() {
                return;
            }
        }
        if matches!(
            entry.content,
            crate::journal::JournalContent::IntentionFailed { .. }
                | crate::journal::JournalContent::IntentionContinuationFailed { .. }
                | crate::journal::JournalContent::IntentionChanged { .. }
        ) {
            return;
        }
        // Keep durable identity and lifecycle lookup above, but omit private
        // advancement before choosing or counting ordinary history pages.
        if entry.content.private_advancement() {
            return;
        }
        let scope = branch_mut(&mut self.branches, &entry.branch.0)
            .entry(entry.actor)
            .or_default();
        if entry.audience == Audience::Actor {
            scope.public.push(position);
        } else if let Author::User { user } | Author::Frontend { user, .. } = &entry.author {
            if let Some(entries) = scope.private.get_mut(user) {
                entries.push(position);
            } else {
                scope.private.insert(user.clone(), vec![position]);
            }
        }
    }

    pub fn find(&self, id: &EntryId) -> Option<usize> {
        self.entries.get(id).copied()
    }

    pub fn latest_travel_boundary(&self, journey: &EntryId) -> Option<usize> {
        self.travel_boundaries.get(journey).copied()
    }

    pub fn intention_admission(&self, id: tor_simulation::IntentionId) -> Option<usize> {
        self.intentions.get(&id).copied()
    }

    pub fn intention_resolution(
        &self,
        branch: &BranchId,
        id: tor_simulation::IntentionId,
    ) -> Option<usize> {
        self.resolutions
            .get(&branch.0)
            .and_then(|resolutions| resolutions.get(&id))
            .copied()
    }

    /// First execution on this lineage, ignoring a parent's discarded future
    /// and a continuation that updated the latest resolution index.
    pub fn item_start<'a>(
        &'a self,
        mut branch: &'a BranchId,
        intention: tor_simulation::IntentionId,
    ) -> Option<usize> {
        let mut through = usize::MAX;
        loop {
            if let Some(&position) = self
                .item_starts
                .get(&branch.0)
                .and_then(|starts| starts.get(&intention))
            {
                if position <= through {
                    return Some(position);
                }
            }
            let (parent, boundary) = self.forks.get(&branch.0)?;
            branch = parent;
            through = through.min(*boundary);
        }
    }

    pub fn intention_end(
        &self,
        branch: &BranchId,
        id: tor_simulation::IntentionId,
    ) -> Option<usize> {
        self.ends
            .get(&branch.0)
            .and_then(|ends| ends.get(&id))
            .copied()
    }

    pub fn has_refusal(&self, viewer: Viewer<'_>, branch: &BranchId, position: usize) -> bool {
        viewer.player
            && self
                .scope(viewer.actor, branch)
                .and_then(|scope| scope.refusals.get(viewer.user))
                .is_some_and(|rows| rows.binary_search(&position).is_ok())
    }

    pub fn recorded_refusal_visible_to(
        &self,
        viewer: Viewer<'_>,
        branch: &BranchId,
        position: usize,
    ) -> bool {
        self.has_refusal(viewer, branch, position)
            || (self.has_character_private(viewer, branch, position)
                && self.character_refusals.binary_search(&position).is_ok())
    }

    pub fn has_character_private(
        &self,
        viewer: Viewer<'_>,
        branch: &BranchId,
        position: usize,
    ) -> bool {
        viewer.player
            && self
                .scope(viewer.actor, branch)
                .is_some_and(|scope| scope.character_private.binary_search(&position).is_ok())
    }

    fn scope(&self, actor: ActorId, branch: &BranchId) -> Option<&Scope> {
        self.branches.get(&branch.0)?.get(&actor)
    }

    /// Returns chronological positions plus whether an older visible page exists.
    /// A validated anchor supplies its exclusive archive position. Filtering is
    /// established by the scope, before either binary search or pagination.
    pub fn page(
        &self,
        viewer: Viewer<'_>,
        branch: &BranchId,
        end: usize,
        limit: usize,
    ) -> (Vec<usize>, bool) {
        let Some(scope) = self.scope(viewer.actor, branch) else {
            return (Vec::new(), false);
        };
        let private = scope
            .private
            .get(viewer.user)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let refusals = if viewer.player {
            scope
                .refusals
                .get(viewer.user)
                .map(Vec::as_slice)
                .unwrap_or(&[])
        } else {
            &[]
        };
        let character_private = if viewer.player {
            scope.character_private.as_slice()
        } else {
            &[]
        };
        let mut cursors = [
            scope.public.as_slice(),
            private,
            refusals,
            character_private,
        ]
        .map(|rows| &rows[..rows.partition_point(|&position| position < end)]);
        let mut positions =
            Vec::with_capacity(limit.min(cursors.iter().map(|rows| rows.len()).sum()));
        while positions.len() < limit {
            let Some(position) = cursors.iter().filter_map(|rows| rows.last().copied()).max()
            else {
                break;
            };
            // A record can contribute a public cue as well as private wording.
            // Consume the matching position in each lane so it has one cursor.
            for cursor in &mut cursors {
                if cursor.last() == Some(&position) {
                    *cursor = &cursor[..cursor.len() - 1];
                }
            }
            positions.push(position);
        }
        let older = cursors.iter().any(|rows| !rows.is_empty());
        positions.reverse();
        (positions, older)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::JournalContent;
    use tor_protocol::AnnotationCategory;

    #[test]
    fn unrelated_character_feedback_does_not_authorize_a_requester_refusal() {
        let mut index = HistoryIndex::default();
        let branch = BranchId("branch".into());
        let viewer = Viewer {
            actor: ActorId(1),
            user: "first",
            player: true,
        };
        let successor = Viewer {
            user: "next",
            ..viewer
        };
        let spectator = Viewer {
            player: false,
            ..successor
        };
        let requester_row = 1;
        let automatic_row = 2;
        let scope = branch_mut(&mut index.branches, &branch.0)
            .entry(viewer.actor)
            .or_default();
        scope
            .refusals
            .insert(viewer.user.into(), vec![requester_row]);
        // Both rows also contain character-visible facts. Only the automatic
        // row has a character-scoped refusal itself.
        index.index_character_private(&branch, viewer.actor, requester_row);
        index.index_character_private(&branch, viewer.actor, automatic_row);
        index.character_refusals.push(automatic_row);
        assert!(index.has_character_private(successor, &branch, requester_row));
        assert!(index.recorded_refusal_visible_to(viewer, &branch, requester_row));
        assert!(!index.recorded_refusal_visible_to(successor, &branch, requester_row));
        assert!(index.recorded_refusal_visible_to(successor, &branch, automatic_row));
        assert!(!index.recorded_refusal_visible_to(spectator, &branch, automatic_row));
    }

    #[test]
    fn private_refusals_do_not_change_other_viewers_cursor_or_page() {
        let branch = BranchId("branch".into());
        let owner = Viewer {
            actor: ActorId(1),
            user: "owner",
            player: true,
        };
        for hidden in [16, 256, 4096] {
            let mut index = HistoryIndex::default();
            let scope = index
                .branches
                .entry(branch.0.clone())
                .or_default()
                .entry(owner.actor)
                .or_default();
            scope.public.extend([0, hidden + 1]);
            scope
                .refusals
                .insert(owner.user.into(), (1..=hidden + 1).collect());
            let end = hidden + 2;
            // Last position is in two lanes but contributes a single cursor.
            assert_eq!(
                index.page(owner, &branch, end, 2),
                (vec![hidden, hidden + 1], true)
            );
            assert!(index.has_refusal(owner, &branch, hidden));
            for viewer in [
                Viewer {
                    player: false,
                    ..owner
                },
                Viewer {
                    user: "other",
                    ..owner
                },
            ] {
                assert!(!index.has_refusal(viewer, &branch, hidden));
                assert_eq!(
                    index.page(viewer, &branch, end, 2),
                    (vec![0, hidden + 1], false)
                );
            }
            let other_actor = Viewer {
                actor: ActorId(2),
                ..owner
            };
            assert_eq!(index.page(other_actor, &branch, end, 2), (vec![], false));
            assert!(!index.has_refusal(other_actor, &branch, hidden));
        }
    }

    #[test]
    fn indexed_pages_match_reference_filter_for_every_scope_and_anchor() {
        let authors = [
            Author::User {
                user: "alice".into(),
            },
            Author::User { user: "bob".into() },
            Author::Frontend {
                user: "alice".into(),
                component: "text".into(),
            },
            Author::Backend {
                component: "simulation".into(),
            },
        ];
        let mut entries = Vec::new();
        // Interleave actors, branches and privacy rather than grouping their records.
        for round in 0..3 {
            for author in &authors {
                for audience in [Audience::Actor, Audience::Private] {
                    for branch in ["original", "rewound"] {
                        for actor in [ActorId(1), ActorId(2)] {
                            entries.push(JournalEntry {
                                intention_suspensions: Vec::new(),
                                intention_ends: Vec::new(),
                                id: EntryId(format!("entry-{}", entries.len())),
                                branch: BranchId(branch.into()),
                                actor,
                                tick: round,
                                author: author.clone(),
                                audience,
                                content: JournalContent::Annotation {
                                    attachments: Vec::new(),
                                    anchor: crate::journal::RecordedAnchor::State {
                                        snapshot: tor_protocol::SnapshotId("fixture".into()),
                                        boundary: None,
                                    },
                                    category: AnnotationCategory::Note,
                                    text: "note".into(),
                                },
                            });
                        }
                    }
                }
            }
        }
        let rebuilt = HistoryIndex::rebuild(&entries);
        let mut appended = HistoryIndex::default();
        for (position, entry) in entries.iter().enumerate() {
            appended.append(entry, position);
        }
        for index in [&rebuilt, &appended, &rebuilt.clone()] {
            for (position, entry) in entries.iter().enumerate() {
                assert_eq!(index.find(&entry.id), Some(position));
            }
            assert_eq!(index.find(&EntryId("missing".into())), None);
            for actor in [ActorId(1), ActorId(2), ActorId(99)] {
                for user in ["alice", "bob", "observer", ""] {
                    for branch in ["original", "rewound", "missing"] {
                        let branch = BranchId(branch.into());
                        for end in 0..=entries.len() {
                            let visible: Vec<_> = entries[..end]
                                .iter()
                                .enumerate()
                                .filter(|(_, entry)| {
                                    entry.branch == branch && entry.visible_to(actor, user)
                                })
                                .map(|(position, _)| position)
                                .collect();
                            for limit in [1, 2, 7, 100] {
                                let start = visible.len().saturating_sub(limit);
                                assert_eq!(
                                    index.page(
                                        Viewer {
                                            actor,
                                            user,
                                            player: false
                                        },
                                        &branch,
                                        end,
                                        limit
                                    ),
                                    (visible[start..].to_vec(), start > 0)
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
