//! Read-only complete chart hydration and bounded presentation, independent of
//! observation entities, ordinary map memory, navigation and action referents.
use crate::ClientState;
use std::{borrow::Cow, sync::Arc};
use tor_protocol::{chart_pages::*, *};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartInput {
    Overview,
    Select(ChartKind),
    Next,
    Previous,
    Cancel,
}
pub fn parse(text: &str) -> Result<ChartInput, String> {
    match text.trim().to_ascii_lowercase().as_str() {
        "" | "overview" => Ok(ChartInput::Overview),
        "monster" | "monsters" => Ok(ChartInput::Select(ChartKind::Monsters)),
        "food" => Ok(ChartInput::Select(ChartKind::Food)),
        "magic" => Ok(ChartInput::Select(ChartKind::Magic)),
        "mapping" => Ok(ChartInput::Select(ChartKind::Mapping)),
        "next" => Ok(ChartInput::Next), "previous" => Ok(ChartInput::Previous),
        "cancel" => Ok(ChartInput::Cancel),
        _ => Err("Use charts, chart monsters, chart food, chart magic, chart mapping, chart next, chart previous, or chart cancel.".into()),
    }
}
pub fn kind_label(kind: ChartKind) -> &'static str {
    match kind {
        ChartKind::Monsters => "Monster detection",
        ChartKind::Food => "Food detection",
        ChartKind::Magic => "Magic detection",
        ChartKind::Mapping => "Mapping",
    }
}
pub const DISPLAY_ROWS: usize = 20;
fn canonical_budget() -> ChartAssemblyBudget {
    ChartAssemblyBudget {
        components: MAX_CHART_TRANSFER_RECORDS,
        records: MAX_CHART_TRANSFER_RECORDS,
        encoded_bytes: MAX_CHART_TRANSFER_BYTES,
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Boundary {
    context: StreamContext,
    actor: ActorId,
    branch: BranchId,
    base: ObservationBase,
}
impl Boundary {
    fn saved_mapping_query(&self) -> SavedMappingQuery {
        SavedMappingQuery {
            context: self.context.clone(),
            branch: self.branch.clone(),
            base: self.base.clone(),
        }
    }

    fn of(state: &ClientState) -> Self {
        Self {
            context: state.context().clone(),
            actor: state.state().observation.actor,
            branch: state.branch().clone(),
            base: state.observation_base(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChartDisplay {
    pub player: Option<ChartPlayerPosition>,
    pub kind: ChartKind,
    pub mode: ChartMode,
    pub acquired_at: u64,
    pub components: Vec<ChartComponent>,
    pub rows: Vec<ChartRow>,
    token: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Assembly {
    summary: ChartSummary,
    query: ChartQuery,
    pending: Option<String>,
    proof: ChartStreamValidator,
    components: Vec<ChartComponent>,
    rows: Vec<ChartRow>,
    bytes: u64,
}
/// A kind tracks the latest legacy sample. A saved map selects one exact
/// catalog token: it must never silently become the latest Mapping sample.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ChartChoice {
    Kind(ChartKind),
    Saved(String),
}

impl ChartChoice {
    fn kind(&self) -> ChartKind {
        match self {
            Self::Kind(kind) => *kind,
            Self::Saved(_) => ChartKind::Mapping,
        }
    }
}

/// Native-thread handoff has one shared immutable complete chart, never a copy of
/// the world or a partial set of actionable facts. Only this module constructs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChartPresentation {
    boundary: Boundary,
    selected: Option<ChartChoice>,
    local_attempt: Option<u64>,
    display: Option<Arc<ChartDisplay>>,
    failure: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChartPages {
    budget: ChartAssemblyBudget,
    boundary: Option<Boundary>,
    catalog: Option<Arc<SavedMappingCatalog>>,
    selected: Option<ChartChoice>,
    local_attempt: Option<u64>,
    active: Option<Assembly>,
    display: Option<Arc<ChartDisplay>>,
    failure: Option<String>,
    offset: usize,
}
impl Default for ChartPages {
    fn default() -> Self {
        Self::with_budget(canonical_budget())
    }
}
impl ChartPages {
    pub fn with_budget(budget: ChartAssemblyBudget) -> Self {
        Self {
            budget,
            boundary: None,
            catalog: None,
            selected: None,
            local_attempt: None,
            active: None,
            display: None,
            failure: None,
            offset: 0,
        }
    }
    pub fn selected(&self) -> Option<ChartKind> {
        self.selected.as_ref().map(ChartChoice::kind)
    }
    pub fn selected_saved_mapping(&self) -> bool {
        matches!(self.selected, Some(ChartChoice::Saved(_)))
    }
    /// The native UI's selection attempt. Not a chart token or wire field.
    pub fn local_attempt(&self) -> Option<u64> {
        self.local_attempt
    }
    pub fn set_local_attempt(&mut self, attempt: u64) {
        self.local_attempt = Some(attempt);
    }
    pub fn active_query(&self) -> Option<&ChartQuery> {
        self.active.as_ref().map(|assembly| &assembly.query)
    }
    pub fn display(&self) -> Option<&ChartDisplay> {
        self.display.as_deref()
    }
    pub fn loading(&self) -> bool {
        self.active.is_some()
    }
    pub fn clear(&mut self) {
        self.boundary = None;
        self.catalog = None;
        self.selected = None;
        self.local_attempt = None;
        self.active = None;
        self.display = None;
        self.failure = None;
        self.offset = 0;
    }
    /// Any new view boundary invalidates current presentation. Selection is only
    /// a UI preference; it may start a fresh pure query, never rebind old rows.
    pub fn observe(&mut self, state: &ClientState) {
        let boundary = Boundary::of(state);
        if self.boundary.as_ref() != Some(&boundary) {
            self.boundary = Some(boundary);
            self.catalog = None;
            self.active = None;
            self.display = None;
            self.failure = None;
            self.offset = 0;
            if matches!(self.selected, Some(ChartChoice::Kind(_))) {
                self.begin(state);
            }
        }
    }
    pub fn saved_mapping_query(state: &ClientState) -> SavedMappingQuery {
        Boundary::of(state).saved_mapping_query()
    }

    /// Both worker and UI accept the same validated, exact-picture catalog.
    /// An already admitted catalog is immutable for its picture.
    pub fn install_saved_mappings(
        &mut self,
        catalog: Arc<SavedMappingCatalog>,
        state: &ClientState,
    ) -> Result<(), String> {
        catalog.validate_for(&Self::saved_mapping_query(state))?;
        self.observe(state);
        if let Some(current) = &self.catalog {
            if current.as_ref() != catalog.as_ref() {
                return Err("Saved map catalog changed for the same picture.".into());
            }
        } else {
            self.catalog = Some(catalog);
        }
        Ok(())
    }

    pub fn saved_mappings(&self) -> Option<&[SavedMappingEntry]> {
        self.catalog
            .as_ref()
            .map(|catalog| catalog.entries.as_slice())
    }

    fn saved_entry(&self, token: &str) -> Option<&SavedMappingEntry> {
        self.saved_mappings()?
            .iter()
            .find(|entry| entry.chart == token)
    }

    pub fn select_saved_mapping(
        &mut self,
        token: &str,
        state: &ClientState,
    ) -> Result<ChartQuery, String> {
        self.observe(state);
        if self.saved_entry(token).is_none() {
            return Err("Choose a map from the current catalog.".into());
        }
        self.selected = Some(ChartChoice::Saved(token.to_owned()));
        self.local_attempt = None;
        self.begin(state);
        self.next_query()
            .ok_or_else(|| "No available saved map.".into())
    }

    fn selected_summary<'a>(&self, state: &'a ClientState) -> Option<Cow<'a, ChartSummary>> {
        match self.selected.as_ref()? {
            ChartChoice::Kind(kind) => state
                .state()
                .observation
                .charts
                .iter()
                .find(|summary| summary.kind == *kind)
                .map(Cow::Borrowed),
            ChartChoice::Saved(token) => self
                .saved_entry(token)
                .map(|entry| Cow::Owned(entry.chart_summary())),
        }
    }

    fn begin(&mut self, state: &ClientState) {
        self.active = None;
        self.display = None;
        self.failure = None;
        self.offset = 0;
        let Some(summary) = self.selected_summary(state) else {
            return;
        };
        let Some(token) = summary.chart.clone() else {
            return;
        };
        self.active = Some(Assembly {
            summary: summary.into_owned(),
            query: ChartQuery {
                context: state.context().clone(),
                branch: state.branch().clone(),
                base: state.observation_base(),
                chart: token,
                cursor: None,
            },
            pending: None,
            proof: ChartStreamValidator::new(state.state().observation.actor, self.budget),
            components: Vec::new(),
            rows: Vec::new(),
            bytes: 0,
        });
    }
    pub fn request(
        &mut self,
        input: ChartInput,
        state: &ClientState,
    ) -> Result<Option<Request>, String> {
        self.observe(state);
        match input {
            ChartInput::Overview | ChartInput::Cancel => {
                self.selected = None;
                self.local_attempt = None;
                self.active = None;
                self.display = None;
                self.failure = None;
                self.offset = 0;
            }
            ChartInput::Select(kind) => {
                if !state
                    .state()
                    .observation
                    .charts
                    .iter()
                    .any(|summary| summary.kind == kind)
                {
                    return Err(format!("{} has not been disclosed.", kind_label(kind)));
                }
                self.selected = Some(ChartChoice::Kind(kind));
                self.local_attempt = None;
                self.begin(state);
                return Ok(self.next_query().map(|query| Request::Chart { query }));
            }
            ChartInput::Next => {
                if let Some(display) = &self.display {
                    let end = display.rows.len().saturating_sub(1) / DISPLAY_ROWS * DISPLAY_ROWS;
                    self.offset = self.offset.saturating_add(DISPLAY_ROWS).min(end);
                }
            }
            ChartInput::Previous => self.offset = self.offset.saturating_sub(DISPLAY_ROWS),
        }
        Ok(None)
    }
    pub fn next_query(&self) -> Option<ChartQuery> {
        self.active
            .as_ref()
            .filter(|a| a.pending.is_none())
            .map(|a| a.query.clone())
    }
    pub fn pending(&self, request_id: &str, query: &ChartQuery) -> bool {
        self.active
            .as_ref()
            .is_some_and(|a| a.pending.as_deref() == Some(request_id) && &a.query == query)
    }
    pub fn bind(
        &mut self,
        query: &ChartQuery,
        request_id: &str,
        state: &ClientState,
    ) -> Result<(), String> {
        self.observe(state);
        if self.active.as_ref().is_none_or(|a| &a.query != query) {
            if query.cursor.is_some() {
                return Err("Chart continuation has no matching assembly.".into());
            }
            if query.context != *state.context()
                || query.branch != *state.branch()
                || query.base != state.observation_base()
            {
                return Err("Chart query does not match current view.".into());
            }
            let choice = state
                .state()
                .observation
                .charts
                .iter()
                .find(|summary| summary.chart.as_ref() == Some(&query.chart))
                .map(|summary| ChartChoice::Kind(summary.kind))
                .or_else(|| {
                    self.saved_entry(&query.chart)
                        .map(|_| ChartChoice::Saved(query.chart.clone()))
                })
                .ok_or("Chart token is not in the current catalog.")?;
            self.selected = Some(choice);
            self.begin(state);
        }
        let active = self.active.as_mut().ok_or("No available chart sample.")?;
        if active.pending.is_some() || &active.query != query {
            return Err("Chart query does not match current view.".into());
        }
        active.pending = Some(request_id.into());
        Ok(())
    }
    pub fn reject(&mut self, request_id: &str) -> bool {
        if self
            .active
            .as_ref()
            .is_none_or(|a| a.pending.as_deref() != Some(request_id))
        {
            return false;
        }
        self.active = None;
        self.display = None;
        self.failure =
            Some("The chart page request failed; choose the chart again to retry.".into());
        true
    }
    pub fn accept(
        &mut self,
        context: &ReplyContext,
        request_id: &str,
        page: &ChartPage,
        response_bytes: usize,
        state: &ClientState,
    ) -> Result<bool, String> {
        self.observe(state);
        state
            .validate_reply_context(context)
            .map_err(|_| "Chart reply does not match current view.")?;
        let active = self.active.as_mut().ok_or("No matching chart assembly.")?;
        if active.pending.as_deref() != Some(request_id) {
            return Err("Unexpected chart request identity.".into());
        }
        if page.kind != active.summary.kind
            || page.mode != active.summary.mode
            || Some(page.acquired_at) != active.summary.acquired_at
            || Some(&page.chart) != active.summary.chart.as_ref()
            || (active.summary.status == ChartStatus::Empty)
                != (page.total_records == page.total_components)
        {
            return Err("Chart page disagrees with advertised sample.".into());
        }
        if response_bytes > MAX_CHART_PAGE_BYTES {
            return Err("Chart page exceeds complete frame limit.".into());
        }
        let bytes = active
            .bytes
            .checked_add(u64::try_from(response_bytes).map_err(|_| "Chart byte count overflow.")?)
            .ok_or("Chart byte count overflow.")?;
        if bytes > self.budget.encoded_bytes {
            return Err("Chart display exceeds admitted retention budget.".into());
        }
        let components = page
            .records
            .iter()
            .filter(|record| matches!(record, ChartRecord::Component(_)))
            .count();
        let rows = page.records.len() - components;
        active
            .components
            .try_reserve(components)
            .map_err(|_| "Chart component allocation failed.")?;
        active
            .rows
            .try_reserve(rows)
            .map_err(|_| "Chart occurrence allocation failed.")?;
        // One bounded page clone; no whole retained chart/map clone. A later
        // protocol borrowed-reply helper can remove even this bounded adapter.
        let reply = ChartPageReply {
            message_type: ChartReplyType::ChartPage,
            context: context.clone(),
            request_id: request_id.into(),
            page: page.clone(),
        };
        active.proof.accept(&active.query, request_id, &reply)?;
        for record in &page.records {
            match record {
                ChartRecord::Component(value) => active.components.push(value.clone()),
                ChartRecord::Row(value) => active.rows.push(value.clone()),
            }
        }
        active.bytes = bytes;
        active.pending = None;
        if let Some(next) = page.next {
            active.query.cursor = Some(next);
            return Ok(false);
        }
        let active = self.active.take().expect("validated active chart");
        if !active.proof.is_complete() {
            return Err("Chart ended before complete validation.".into());
        }
        self.display = Some(Arc::new(ChartDisplay {
            player: page.player.clone(),
            kind: page.kind,
            mode: page.mode,
            acquired_at: page.acquired_at,
            token: page.chart.clone(),
            components: active.components,
            rows: active.rows,
        }));
        self.failure = None;
        Ok(true)
    }
    pub fn presentation(&self) -> Option<ChartPresentation> {
        Some(ChartPresentation {
            boundary: self.boundary.clone()?,
            selected: self.selected.clone(),
            local_attempt: self.local_attempt,
            display: self.display.clone(),
            failure: self.failure.clone(),
        })
    }
    pub fn install(
        &mut self,
        update: ChartPresentation,
        state: &ClientState,
    ) -> Result<(), String> {
        self.observe(state);
        if self.boundary.as_ref() != Some(&update.boundary)
            || self.selected != update.selected
            || self.local_attempt != update.local_attempt
        {
            return Err("Chart presentation belongs to another view or selection.".into());
        }
        if let Some(display) = &update.display {
            let summary = self
                .selected_summary(state)
                .ok_or("Chart sample is no longer advertised.")?;
            if summary.kind != display.kind
                || summary.chart.as_deref() != Some(display.token.as_str())
                || summary.mode != display.mode
                || summary.acquired_at != Some(display.acquired_at)
            {
                return Err("Chart sample changed.".into());
            }
        }
        self.active = None;
        self.display = update.display;
        self.failure = update.failure;
        Ok(())
    }
    pub fn lines(&self, state: &ClientState) -> Vec<String> {
        let summaries = &state.state().observation.charts;
        let Some(choice) = &self.selected else {
            let mut lines =
                vec!["Detection charts — read only; never movement or targeting.".into()];
            for summary in summaries {
                lines.extend(summary_lines(summary));
            }
            if summaries.is_empty() {
                lines.push("No detection charts have been disclosed.".into());
            }
            return lines;
        };
        if self.boundary.as_ref() != Some(&Boundary::of(state)) {
            return vec!["Chart view changed; stale rows are withheld.".into()];
        }
        let Some(summary) = self.selected_summary(state) else {
            return vec!["Chart is no longer disclosed. Choose it again.".into()];
        };
        let mut lines = summary_lines(&summary);
        if let ChartChoice::Saved(token) = choice {
            if let Some(label) = self
                .saved_entry(token)
                .and_then(|entry| entry.label.as_ref())
            {
                lines.insert(0, label.clone());
            }
        }
        if let Some(error) = &self.failure {
            lines.push(format!("Chart display unavailable: {error}"));
            return lines;
        }
        if self.active.is_some() {
            lines.push("Loading the complete chart…".into());
            return lines;
        }
        let Some(display) = &self.display else {
            return lines;
        };
        lines.push(format!(
            "{} separate component panel(s). Coordinates never connect different panels.",
            display.components.len()
        ));
        if display.rows.is_empty() {
            lines.push("No occurrences in this captured chart.".into());
            return lines;
        }
        let end = self
            .offset
            .saturating_add(DISPLAY_ROWS)
            .min(display.rows.len());
        lines.push(format!(
            "Occurrences {}–{} of {} (chart next / previous).",
            self.offset + 1,
            end,
            display.rows.len()
        ));
        for row in display.rows.iter().skip(self.offset).take(DISPLAY_ROWS) {
            let mapping_label;
            let label = match &row.mark {
                ChartMark::Monster { name, .. } if !name.is_empty() => name.as_str(),
                ChartMark::Monster { .. } => "creature",
                ChartMark::Food => "food",
                ChartMark::Magic => "magic",
                ChartMark::Mapping { fact } => {
                    mapping_label = match fact {
                        MappingMark::WallFace {
                            normal: Some([x, y, z]),
                        } => format!("wall face (normal {x}, {y}, {z})"),
                        MappingMark::WallFace { normal: None } => {
                            "wall face (orientation unavailable)".into()
                        }
                        MappingMark::Passage => "passage".into(),
                        MappingMark::Doorway => "doorway".into(),
                        MappingMark::Stairs => "stairs presence".into(),
                        MappingMark::SecretDoor => "secret door presence".into(),
                        MappingMark::TrapPresence => "trap presence".into(),
                    };
                    &mapping_label
                }
            };
            match row.position {
                Some([x, y, z]) => lines.push(format!(
                    "Panel {} at ({x}, {y}, {z}): {label}",
                    row.component + 1
                )),
                None => lines.push(format!(
                    "Panel {} — position unavailable (inconsistent joins): {label}",
                    row.component + 1
                )),
            }
        }
        lines
    }
}
fn summary_lines(summary: &ChartSummary) -> Vec<String> {
    let mode = match summary.mode {
        ChartMode::Live => "live",
        ChartMode::Historical => "historical",
    };
    let status = match summary.status {
        ChartStatus::Inactive => "inactive",
        ChartStatus::Empty => "empty",
        ChartStatus::Available => "available",
        ChartStatus::Unavailable => "unavailable",
    };
    let captured = summary
        .acquired_at
        .map(|tick| format!(", captured at tick {tick}"))
        .unwrap_or_default();
    let mut lines = vec![format!(
        "{}: {mode}, {status}{captured}.",
        kind_label(summary.kind)
    )];
    if !summary.supported {
        lines.push(
            "Unsupported in the current scope; retained historical samples remain historical."
                .into(),
        );
    }
    if let Some(attempt) = &summary.latest_attempt {
        let status = match attempt.status {
            ChartAttemptStatus::Empty => "empty",
            ChartAttemptStatus::Positive => "positive",
            ChartAttemptStatus::Unavailable => "unavailable",
        };
        lines.push(format!(
            "Latest attempt at tick {}: {status}.",
            attempt.attempted_at
        ));
    }
    lines
}

#[cfg(test)]
#[path = "charts/tests.rs"]
mod tests;
