//! Derived journal lookup and privacy-scoped pagination. The archive remains
//! authoritative; positions are stable because retained records are append-only.
use crate::journal::JournalEntry;
use std::collections::BTreeMap;
use tor_protocol::{ActorId, Audience, Author, BranchId, EntryId};

#[derive(Clone, Debug, Default)]
struct Scope {
    public: Vec<usize>,
    private: BTreeMap<String, Vec<usize>>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct HistoryIndex {
    entries: BTreeMap<EntryId, usize>,
    intentions: BTreeMap<tor_simulation::IntentionId, usize>,
    travel_steps: BTreeMap<EntryId, usize>,
    resolutions: BTreeMap<String, BTreeMap<tor_simulation::IntentionId, usize>>,
    ends: BTreeMap<String, BTreeMap<tor_simulation::IntentionId, usize>>,
    branches: BTreeMap<String, BTreeMap<ActorId, Scope>>,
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
            index.append_record(record, position);
        }
        index
    }

    pub fn append_record(&mut self, record: &crate::engine::Record, position: usize) {
        self.append(&record.entry, position);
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
        if let crate::journal::JournalContent::TravelIntentionAdmitted { journey, .. } =
            &entry.content
        {
            self.travel_steps.insert(journey.clone(), position);
        }
        if let Some((intention, _)) = entry.content.admission() {
            assert!(
                self.intentions.insert(intention, position).is_none(),
                "unique intention identity"
            );
            return;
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

    pub fn latest_travel_step(&self, journey: &EntryId) -> Option<usize> {
        self.travel_steps.get(journey).copied()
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

    /// Returns chronological positions plus whether an older visible page exists.
    /// A validated anchor supplies its exclusive archive position. Filtering is
    /// established by the scope, before either binary search or pagination.
    pub fn page(
        &self,
        actor: ActorId,
        user: &str,
        branch: &BranchId,
        end: usize,
        limit: usize,
    ) -> (Vec<usize>, bool) {
        let Some(scope) = self
            .branches
            .get(&branch.0)
            .and_then(|actors| actors.get(&actor))
        else {
            return (Vec::new(), false);
        };
        let private = scope.private.get(user).map(Vec::as_slice).unwrap_or(&[]);
        let mut public = scope.public[..scope.public.partition_point(|&position| position < end)]
            .iter()
            .rev()
            .peekable();
        let mut private = private[..private.partition_point(|&position| position < end)]
            .iter()
            .rev()
            .peekable();
        let mut positions = Vec::with_capacity(limit.min(scope.public.len() + private.len()));
        while positions.len() < limit {
            let next = match (public.peek(), private.peek()) {
                (Some(a), Some(b)) if a >= b => public.next(),
                (Some(_), Some(_)) => private.next(),
                (Some(_), None) => public.next(),
                (None, Some(_)) => private.next(),
                (None, None) => break,
            };
            positions.push(*next.expect("selected nonempty history bucket"));
        }
        let older = public.peek().is_some() || private.peek().is_some();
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
                                    index.page(actor, user, &branch, end, limit),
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
