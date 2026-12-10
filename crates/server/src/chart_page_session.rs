//! Advertised immutable chart capabilities with post-admission cursor commits.
use super::*;
use tor_protocol::chart_pages::*;
use tor_simulation::chart::{self, delivery::PageLimits};

#[derive(Clone)]
pub(super) struct ChartTransfer {
    context: StreamContext,
    actor: ActorId,
    branch: BranchId,
    base: ObservationBase,
    summary: ChartSummary,
    chart: Arc<chart::Chart>,
    player: Option<ChartPlayerPosition>,
    next: usize,
    bytes: usize,
}
/// A complete catalog admitted on one immutable picture, indexed alongside
/// server-local acquisition keys. No map data or separate snapshot is retained.
pub(super) struct AdmittedSavedMappings {
    catalog: SavedMappingCatalog,
    keys: Vec<tor_simulation::chart_history::SavedMappingKey>,
}

impl AdmittedSavedMappings {
    fn select(
        &self,
        chart: &str,
    ) -> Option<(
        ChartSummary,
        &tor_simulation::chart_history::SavedMappingKey,
    )> {
        self.catalog
            .entries
            .iter()
            .zip(&self.keys)
            .find(|(entry, _)| entry.chart == chart)
            .map(|(entry, key)| (entry.chart_summary(), key))
    }
}

fn selected_sample<'a>(
    observed: &'a super::presentation_history::IssuedPresentation,
    chart: &str,
) -> Option<(
    ChartSummary,
    Option<&'a tor_simulation::chart_history::SavedMappingKey>,
)> {
    if let Some(summary) = observed
        .charts
        .iter()
        .find(|summary| summary.chart.as_deref() == Some(chart))
    {
        return Some((summary.clone(), None));
    }
    observed
        .saved_mappings
        .as_ref()?
        .select(chart)
        .map(|(summary, key)| (summary, Some(key)))
}

fn stale() -> Failure {
    Failure::new(ErrorCode::StaleContext, "Chart context changed")
}
fn resource() -> Failure {
    Failure::new(ErrorCode::ResourceLimit, "Chart exceeds transfer limits")
}
fn invalid() -> Failure {
    Failure::new(ErrorCode::InvalidArchive, "Invalid chart projection")
}

impl Service {
    pub(super) fn forget_mapping_layout(&mut self, id: u64) {
        if self
            .last_mapping_layout
            .as_ref()
            .is_some_and(|(owner, _)| *owner == id)
        {
            self.last_mapping_layout = None;
        }
    }

    pub(super) fn publish_saved_mapping_catalog(
        &mut self,
        id: u64,
        request_id: &str,
        query: SavedMappingQuery,
    ) -> Result<(), Failure> {
        query
            .validate()
            .map_err(|_| Failure::new(ErrorCode::InvalidRequest, "Invalid saved map query"))?;
        let client = self.clients.get(&id).ok_or_else(stale)?;
        let actor = client.actor.ok_or_else(stale)?;
        let observed = self.issued_presentation(id, &query.base)?;
        if observed.branch != query.branch || client.context.as_ref() != Some(&query.context) {
            return Err(stale());
        }
        let mut prepared = None;
        let catalog = if let Some(cached) = &observed.saved_mappings {
            &cached.catalog
        } else {
            let game = self.engine.presentation_game(&observed.boundary)?;
            let mut entries = Vec::new();
            let mut keys = Vec::new();
            for root in game
                .chart_history(tor_simulation::ActorId(actor.0))
                .into_iter()
                .flat_map(|owner| owner.saved_mappings())
            {
                let key = root.saved_mapping_key().ok_or_else(invalid)?;
                if keys.len() == MAX_SAVED_MAPPINGS {
                    return Err(resource());
                }
                entries.push(SavedMappingEntry {
                    chart: uuid::Uuid::new_v4().to_string(),
                    acquired_at: root.acquired_tick(),
                    label: None,
                });
                keys.push(key);
            }
            &prepared
                .insert(AdmittedSavedMappings {
                    catalog: SavedMappingCatalog {
                        request: query.clone(),
                        entries,
                    },
                    keys,
                })
                .catalog
        };
        let context = self.reply_context(id).ok_or_else(stale)?;
        let limit =
            (self.outbound.capabilities().max_response_bytes as usize).min(MAX_CHART_PAGE_BYTES);
        catalog.validate().map_err(|_| invalid())?;
        let message = ServerMessage::SavedMappings {
            context,
            request_id: request_id.into(),
            catalog: Box::new(catalog.clone()),
        };
        if encoded_length(&message, limit)
            .map_err(|_| invalid())?
            .is_none()
        {
            return Err(resource());
        }
        if self.admit_output(id, &message) {
            if let Some(prepared) = prepared {
                self.commit_saved_mapping_catalog(id, &query.base, prepared);
            }
            self.clients
                .get_mut(&id)
                .expect("admitted attachment")
                .waiting = None;
        }
        Ok(())
    }

    pub(super) fn prepare_chart_page(
        &self,
        id: u64,
        query: ChartQuery,
    ) -> Result<ChartTransfer, Failure> {
        query
            .validate()
            .map_err(|_| Failure::new(ErrorCode::InvalidRequest, "Invalid chart query"))?;
        let client = self.clients.get(&id).ok_or_else(stale)?;
        let actor = client.actor.ok_or_else(stale)?;
        let observed = self.issued_presentation(id, &query.base)?;
        if client.context.as_ref() != Some(&query.context)
            || observed.branch != query.branch
            || observed.base != query.base
            || self.engine.branch() != &query.branch
        {
            return Err(stale());
        }
        let (summary, saved_key) = selected_sample(observed, &query.chart).ok_or_else(stale)?;
        if let Some(cursor) = query.cursor {
            let transfer = client.chart_transfer.as_ref().ok_or_else(stale)?;
            if transfer.context != query.context
                || transfer.actor != actor
                || transfer.branch != query.branch
                || transfer.base != query.base
                || transfer.summary != summary
                || transfer.next as u64 != cursor
            {
                return Err(stale());
            }
            return Ok(transfer.clone());
        }
        // Mapping lays out the existing survey only on demand. Reuse the one
        // admitted layout after the same stream and exact picture are verified;
        // no ordinary observation builds or owns a derived map.
        let (chart, player) = if summary.kind == ChartKind::Mapping {
            if let Some((owner, cached)) = &self.last_mapping_layout {
                if *owner == id
                    && cached.actor == actor
                    && cached.context == query.context
                    && cached.branch == query.branch
                    && cached.base == query.base
                    && cached.summary == summary
                {
                    return Ok(cached.clone());
                }
            }
            self.engine
                .presented_mapping_at(&observed.boundary, actor, saved_key)?
                .map(|display| {
                    (
                        display.chart,
                        display.player.map(|player| ChartPlayerPosition {
                            component: player.component as u64,
                            position: player.position,
                        }),
                    )
                })
        } else {
            // Current detection charts reuse the existing prepared census;
            // older issued boundaries reconstruct once for the transfer.
            self.engine
                .prepared_detection_charts_at(&observed.boundary, actor)?
                .chart(summary.kind)
                .map(|chart| (chart, None))
        }
        .ok_or_else(stale)?;
        Ok(ChartTransfer {
            context: query.context,
            actor,
            branch: query.branch,
            base: query.base,
            summary,
            chart,
            player,
            next: 0,
            bytes: 0,
        })
    }
    pub(super) fn publish_chart_page(
        &mut self,
        id: u64,
        request_id: &str,
        mut transfer: ChartTransfer,
    ) -> Result<(), Failure> {
        let client = self.clients.get(&id).ok_or_else(stale)?;
        let observed = self.issued_presentation(id, &transfer.base)?;
        if client.context.as_ref() != Some(&transfer.context)
            || client.actor != Some(transfer.actor)
            || observed.branch != transfer.branch
            || observed.base != transfer.base
            || self.engine.branch() != &transfer.branch
            || transfer
                .summary
                .chart
                .as_deref()
                .and_then(|chart| selected_sample(observed, chart))
                .is_none_or(|(summary, _)| summary != transfer.summary)
        {
            return Err(stale());
        }
        let context = self.reply_context(id).ok_or_else(stale)?;
        let limit =
            (self.outbound.capabilities().max_response_bytes as usize).min(MAX_CHART_PAGE_BYTES);
        let (page, bytes) = fit_page(&transfer, &context, request_id, limit)?;
        let next = page.next;
        let total_bytes = transfer.bytes.checked_add(bytes).ok_or_else(resource)?;
        if total_bytes as u64 > MAX_CHART_TRANSFER_BYTES {
            return Err(resource());
        }
        let message = ServerMessage::ChartPage {
            context,
            request_id: request_id.into(),
            page: Box::new(page),
        };
        if !self.admit_output(id, &message) {
            return Ok(());
        }
        if transfer.summary.kind == ChartKind::Mapping && transfer.next == 0 {
            self.last_mapping_layout = Some((id, transfer.clone()));
        }
        if let Some(client) = self.clients.get_mut(&id) {
            client.waiting = None;
            client.chart_transfer = next.map(|next| {
                transfer.next = next as usize;
                transfer.bytes = total_bytes;
                transfer
            });
        }
        Ok(())
    }
}

fn fit_page(
    transfer: &ChartTransfer,
    context: &ReplyContext,
    request_id: &str,
    limit: usize,
) -> Result<(ChartPage, usize), Failure> {
    let limits = PageLimits {
        bytes: limit,
        ..PageLimits::canonical()
    };
    let span = transfer
        .chart
        .page_span(transfer.next, limits)
        .map_err(|_| resource())?;
    let total = transfer.chart.record_count().map_err(|_| invalid())?;
    let page = ChartPage {
        player: transfer.player.clone(),
        context: transfer.context.clone(),
        branch: transfer.branch.clone(),
        base: transfer.base.clone(),
        chart: transfer.summary.chart.clone().ok_or_else(invalid)?,
        kind: transfer.summary.kind,
        mode: transfer.summary.mode,
        acquired_at: transfer.summary.acquired_at.ok_or_else(invalid)?,
        total_components: transfer.chart.components().len() as u64,
        total_records: total as u64,
        start: transfer.next as u64,
        records: (transfer.next..span.end)
            .map(|ordinal| crate::chart_view::record(&transfer.chart, ordinal).ok_or_else(invalid))
            .collect::<Result<_, _>>()?,
        next: (span.end < total).then_some(span.end as u64),
    };
    page.validate().map_err(|_| invalid())?;
    // Validate the complete actual correlated envelope, including escaped IDs,
    // before admission. The independently tested canonical bound must dominate it.
    let message = ServerMessage::ChartPage {
        context: context.clone(),
        request_id: request_id.into(),
        page: Box::new(page.clone()),
    };
    let bytes = encoded_length(&message, limit)
        .map_err(|_| invalid())?
        .ok_or_else(resource)?;
    if bytes > span.encoded_bytes_bound {
        return Err(invalid());
    }
    Ok((page, bytes))
}

#[cfg(test)]
#[path = "chart_page_session_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "chart_envelope_tests.rs"]
mod envelope_tests;
