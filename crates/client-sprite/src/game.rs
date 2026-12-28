//! The presentation state machine accepts the same actions from keyboard,
//! mouse and touch. Only explicit game choices may produce a network input.
use crate::{
    board::Board,
    controls::{self, Aim},
};
use tor_client_3d_model::{AdvancementView, Cmd, Input, ProjectileStep, View};
use tor_client_common::charts::ChartInput;
use tor_client_common::items::ItemOperation;
use tor_protocol::chart_pages::ChartKind;
use tor_protocol::{AbilityTargetKind as Kind, Direction, HoldTarget, ItemTarget, Position};

/// The two adventures with a character choice share these starting builds.
/// The bundled package test checks their actual names, skills and selectors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Adventurer {
    #[default]
    Warrior,
    Mage,
}
impl Adventurer {
    pub fn available(scenario: &str) -> bool {
        matches!(scenario, "sunken-wilds" | "rogue-exploration")
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Warrior => "Warrior",
            Self::Mage => "Mage",
        }
    }
    pub fn character(self) -> u64 {
        match self {
            Self::Warrior => 1,
            Self::Mage => 2,
        }
    }
    pub fn for_scenario(self, scenario: &str) -> Option<u64> {
        Self::available(scenario).then(|| self.character())
    }
}

mod bestiary;
pub use bestiary::Preview;
mod ending;
mod fetch;
mod rest;
mod walk;
pub use rest::Rest;
pub use walk::PendingWalk;
mod filters;
mod journal;
mod loadout;
pub(crate) use loadout::held_weapons;
pub use loadout::Loadout;
mod shortcuts;
pub use shortcuts::Slot;
mod skills;
mod transfer;
pub use fetch::PendingFetch;
pub(crate) use filters::GROUPS as PICKUP_GROUPS;
pub use filters::{Filter, Filters};
mod training;
pub use journal::{Edit, Editor};
pub use skills::PendingSkill;
pub use training::{GrowthPage, Training};
pub use transfer::{Edit as AmountEdit, Pickup};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Title,
    Bestiary(Preview),
    Scenarios,
    Seed(usize),
    Saves,
    Opening,
    Saving,
    Error,
    Field,
    Pause,
    AutoPickup,
    Shortcuts,
    Assign(Slot),
    AssignSkill(Slot),
    AssignItem(Slot),
    Help,
    Map,
    Stairs,
    Journal,
    PlaneSight,
    PlaneTravel,
    Entries,
    Places,
    Writing,
    Chart(ChartKind),
    Hero,
    Pack,
    Food,
    Item(ItemTarget),
    Loot,
    Gather,
    Amount,
    Actions,
    Targets,
    AimHeight(Position),
    Holds,
    Skills,
    Supplies,
    Inspect(Position),
    Ground(Position, ItemTarget),
    Challenge(Position, tor_protocol::ActorTarget),
    Identify,
    Projectiles,
    Growth,
    /// A newly observed ending. Time starts after the board's last beat.
    Finale(Option<u64>),
    End,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Open(Page),
    Back,
    Leave(bool),
    Scenario(usize),
    SelectHero(Adventurer),
    Load(usize),
    Begin,
    Digit(u8),
    Erase,
    Roll,
    PageBy(i32),
    Zoom(i32),
    Center,
    Touch,
    Dismiss,
    Rest,
    StopRest,
    Filter(Filter),
    Bind(Slot, Option<tor_client_3d_model::HotbarEntry>),
    Shortcut(Slot),
    Step(Direction),
    Wait,
    Cell(Position, bool),
    Interact(Position),
    Strike(Position, tor_protocol::ActorTarget),
    AimAt(Position, tor_protocol::ActorTarget),
    WalkTo(Position),
    Door(Position),
    Take(ItemTarget),
    Transfer(AmountEdit),
    Fetch(Position, ItemTarget),
    Drop(ItemTarget),
    Use(ItemTarget, ItemOperation),
    Identify(Option<ItemTarget>),
    Escape(HoldTarget),
    BreakAway,
    Ability(String),
    ChooseSupply(ItemTarget),
    UseSelectedSupplies,
    UsePackSupplies,
    Projectile(ProjectileStep),
    Quiver,
    Secondary(ItemTarget),
    SwapWeapons,
    Look,
    Return,
    Resume,
    Cancel,
    Study(usize),
    StudyTrap(tor_protocol::TrapTarget),
    Struggle,
    AttackConfirmed(Position, tor_protocol::ActorTarget),
    ReadChart(ChartKind),
    WriteNote,
    Rename(tor_protocol::PlaceView),
    Editing(Edit),
    Growth(GrowthPage),
    Confirm,
}
#[derive(Default)]
pub enum Effect {
    #[default]
    None,
    Start(usize, u64),
    Load(usize),
    Leave(bool),
    Send(Box<Input>),
}
#[derive(Clone, Default)]
pub struct Shot {
    pub items: Vec<ItemTarget>,
    pub ammunition: bool,
    pub range: Option<tor_protocol::ProjectileRangeView>,
    pub aiming: bool,
    pub next: bool,
    pub previous: bool,
}

pub enum Refusal<'a> {
    Saving,
    Other(&'a str),
}

#[derive(Clone, Copy)]
pub enum WaitReason {
    Action(tor_client_common::compositor::Silence),
    Picture,
    Journey,
}

/// A local save as it is shown to the player. Only the session knows its path.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SaveSummary {
    pub name: String,
    pub saved_at: String,
    pub seed: u64,
}

#[derive(Default)]
pub struct Game {
    pub page: Page,
    pub scenarios: Vec<String>,
    pub saves: Vec<SaveSummary>,
    pub seed: String,
    pub adventurer: Adventurer,
    pub title: String,
    pub message: String,
    pub view: Option<Box<View>>,
    pub ready: bool,
    pub rest: Option<Rest>,
    pub swap: Option<tor_client_3d_model::PendingSwap>,
    pub fetch: Option<PendingFetch>,
    pub walk: Option<PendingWalk>,
    pub skill: Option<PendingSkill>,
    pub pickup: Pickup,
    pub filters: Filters,
    pub shortcuts: tor_client_3d_model::Hotbar,
    pub picture_number: u64,
    pub touch: bool,
    pub board: Board,
    pub zoom: i32,
    pub pan: (i32, i32),
    /// Temporary camera nudge while inspecting or choosing a creature.
    pub cursor_pan: (i32, i32),
    pub map_camera: crate::board::MapCamera,
    pub aim: Option<Aim>,
    pub cursor: Option<Position>,
    pub page_index: usize,
    pub shot: Option<Shot>,
    pub loadout: Loadout,
    pub growth: AdvancementView,
    pub training: Training,
    pub notice: Option<(String, u64)>,
    /// Unsolicited warnings have no effect on a choice or journey in progress.
    pub saving: Option<(&'static str, u64)>,
    pub waiting: Option<WaitReason>,
    pub recent: Vec<String>,
    /// Ordinary narration briefly overlays the goal. Keep the lines in the journal.
    pub narration_until: u64,
    /// A confirmed transfer can merge into another stack. Use the resulting
    /// identity only to look up the item in the current pack.
    pub received_item: Option<ItemTarget>,
    /// A disclosed encounter on a live ending, without attributing a cause of death.
    pub last_exchange: Option<String>,
    pub reading: crate::charts::Presentation,
    pub editor: Option<Editor>,
    pub external: bool,
}

impl Game {
    pub(crate) fn field_pan(&self) -> (i32, i32) {
        let (dx, dy) = self.cursor_pan;
        (self.pan.0 + dx, self.pan.1 + dy)
    }

    pub(crate) fn aim_targets(&self, at: Position) -> Option<Vec<&tor_client_3d_model::Actor>> {
        controls::aim_targets(
            self.view.as_deref()?,
            self.aim.as_ref()?,
            at,
            self.shot.as_ref().and_then(|shot| shot.range),
        )
    }

    pub fn open(&mut self, page: Page) {
        if self.page == Page::Growth && page != Page::Growth {
            self.training = Training::default();
        }
        if page == Page::Map && self.page != Page::Stairs {
            self.map_camera = Default::default();
        }
        if page != Page::Field {
            self.rest = None;
            self.fetch = None;
            self.walk = None;
            self.notice = None;
        }
        if page != Page::Writing {
            self.editor = None;
        }
        if page != Page::Amount {
            self.pickup.amount = None;
            if page != Page::Gather {
                self.pickup.rows.clear();
            }
        }
        self.page = page;
        self.page_index = 0;
        self.skill = None;
        self.aim = None;
        self.cursor = None;
        self.cursor_pan = (0, 0);
    }
    pub fn delayed(&mut self, reason: tor_client_common::compositor::Silence) {
        self.ready = false;
        self.waiting = Some(WaitReason::Action(reason));
        self.rest = None;
        self.swap = None;
        self.loadout.stop_swap();
        self.loadout.interrupt();
        self.fetch = None;
        self.walk = None;
        self.notice = None;
    }
    pub fn picture_delayed(&mut self) {
        self.ready = false;
        self.waiting = Some(WaitReason::Picture);
        self.rest = None;
    }
    pub fn journey_delayed(&mut self) {
        // A gap between steps cannot authorize or cancel the selected pickup.
        // Opening the menu still cancels it, even while the walk is delayed.
        self.ready = false;
        self.waiting = Some(WaitReason::Journey);
    }
    pub fn banner(&self, now: u64) -> Option<&str> {
        use tor_client_common::compositor::Silence;
        if let Some(reason) = self.waiting.filter(|_| self.page == Page::Field) {
            return Some(match reason {
                WaitReason::Picture => "Waiting for a clear view.",
                WaitReason::Journey if self.fetch.is_some() => {
                    "Waiting for your walk. Menu cancels pickup."
                }
                WaitReason::Journey => "Waiting for your walk to finish.",
                WaitReason::Action(Silence::Unanswered) => {
                    "Still waiting. Your action may have worked."
                }
                WaitReason::Action(Silence::FailedWithoutPermissions) => {
                    "That failed. Waiting for your next turn."
                }
            });
        }
        self.notice
            .as_ref()
            .filter(|(_, end)| now < *end)
            .map(|(text, _)| text.as_str())
            .or_else(|| {
                self.saving
                    .filter(|(_, end)| self.page == Page::Field && now < *end)
                    .map(|(text, _)| text)
            })
    }

    pub fn storage_warning(&mut self, warning: &str, now: u64) {
        self.saving = Some((controls::storage_warning(warning), now + 3600));
    }

    pub fn tell(&mut self, line: impl Into<String>, now: u64) {
        self.notice = Some((line.into(), now + 3600))
    }
    /// Stop follow-up actions at the first refusal. Only readiness can
    /// return control, even if the player has already seen the explanation.
    pub fn action_refused(&mut self, reason: Refusal<'_>, now: u64) {
        self.board.clear_intent();
        self.fetch = None;
        self.walk = None;
        self.rest = None;
        self.swap = None;
        self.loadout.refused();
        match reason {
            Refusal::Saving => {
                // This reply supersedes the earlier general warning.
                self.saving = None;
                self.tell("Still saving. That action didn't start.", now);
            }
            Refusal::Other(detail) => {
                self.tell(controls::action_feedback(detail, self.view.as_deref()), now)
            }
        }
    }

    /// Only finish Wield after a successful removal for the same character.
    /// Discard on the first refusal. Never resume on a later turn.
    pub fn finish_input(&mut self, now: u64) -> Effect {
        self.waiting = None;
        // Keep the explanation behind the final step, just like input.
        // A refusal or pickup cancellation already explains that stop.
        if let Some(reason) = self
            .walk
            .take()
            .and_then(|walk| walk.stop_reason(self.view.as_deref()?))
            .filter(|_| self.page == Page::Field && self.notice.is_none())
        {
            self.tell(reason, now);
        }
        // Ordinary readiness is never proof that this journey arrived.
        if let Some(plan) = self
            .fetch
            .take()
            .filter(|_| self.page == Page::Field && self.notice.is_none())
        {
            self.tell(plan.stopped(), now);
        }
        // A locally rejected command has no receipt. Readiness alone never
        // changes the confirmed preferences.
        self.filters.waiting = false;
        self.ready = true;
        self.finish_rest_turn(now);
        if let Some(next) = self.continue_archery(now) {
            return next;
        }
        let Some(swap) = self.swap.take() else {
            self.finish_rotation();
            return Effect::None;
        };
        let Some(view) = self.view.as_deref() else {
            return Effect::None;
        };
        if let tor_client_3d_model::SwapStep::Send(command) = swap.poll(view, self.picture_number) {
            if !view.hud.dead
                && !view.hud.terminal
                && view.identify.is_none()
                && view
                    .equipment
                    .compatible_slots(swap.equip)
                    .next()
                    .is_some_and(|slot| view.equipment.occupant(slot).is_none())
            {
                self.ready = false;
                return Effect::Send(Box::new(Input {
                    shown: view.shown.clone(),
                    command,
                }));
            }
        }
        self.loadout.stop_swap();
        self.tell("You couldn't change weapons.", now);
        Effect::None
    }
    pub fn receive(&mut self, mut v: Box<View>, now: u64) {
        self.board.apply_exits(self.view.as_deref(), &mut v);
        self.picture_number = self.picture_number.saturating_add(1);
        if self.editor.as_ref().is_some_and(|e| !e.current(&v)) {
            self.open(Page::Journal);
        }
        if self.rest.is_some() {
            self.observe_rest(&v);
        }
        let prior = self.view.as_deref();
        if let Some(old) = prior {
            self.filters.observe(old, &v);
        }
        let different_character = prior.is_some_and(|o| {
            o.context != v.context || o.branch != v.branch || o.shown.actor != v.shown.actor
        });
        if different_character || prior.is_none_or(|o| o.has_control != v.has_control) {
            self.shortcuts.reset();
            self.walk = None;
            self.loadout = Loadout::default();
        }
        if different_character {
            self.recent.clear();
            self.narration_until = 0;
            self.received_item = None;
            self.pan = (0, 0);
            self.growth = AdvancementView::default();
            self.training = Training::default();
            self.shot = None;
            self.notice = None;
            self.saving = None;
        }
        let interrupted = self
            .fetch
            .take_if(|plan| plan.interrupted(&v))
            .and_then(|plan| plan.interruption(&v));
        self.board.update(prior, &v, now);
        let changed = prior
            .is_none_or(|p| p.shown != v.shown || p.context != v.context || p.branch != v.branch);
        self.loadout.observe(&v, changed);
        if (self.page == Page::AutoPickup || self.page.edits_shortcuts())
            && (changed || !v.has_control)
        {
            self.open(Page::Pause);
        }
        if changed && matches!(self.page, Page::Map | Page::Stairs) {
            self.cursor = None;
            self.map_camera = Default::default();
        }
        let stale_skill = self.skill.as_ref().is_some_and(|s| s.ability(&v).is_none())
            || matches!(&self.aim, Some(Aim::Ability(id, kind)) if !v.has_control
                || !v.abilities.iter().any(|a| &a.id == id && a.target == *kind && a.cooldown_remaining==0))
            || matches!(&self.aim, Some(Aim::Device(id, kind)) if !v.has_control
                || !v.inventory.iter().any(|i| i.id == *id && i.device == Some(*kind) && controls::can_zap(&v,i)));
        if stale_skill
            || (matches!(self.page, Page::AimHeight(_)) && (!v.has_control || !v.picture_current))
            || (self.aim == Some(Aim::BreakAway) && !v.hud.personal.can_break_away)
            || (self.page == Page::Targets
                && (changed || !v.has_control || controls::nearby_hostiles(&v).is_empty()))
            || (self.page == Page::Holds && (!v.has_control || v.holds.is_empty()))
            || (self.page == Page::PlaneTravel && (changed || !v.has_control || !v.has_planes))
            || (self.page == Page::PlaneSight && !v.has_planes)
            || changed
                && (self.view.is_none()
                    || self.aim.is_some()
                    || matches!(
                        self.page,
                        Page::Inspect(_)
                            | Page::Ground(..)
                            | Page::Challenge(..)
                            | Page::Item(_)
                            | Page::Loot
                            | Page::Gather
                            | Page::Amount
                            | Page::Identify
                            | Page::Supplies
                            | Page::Projectiles
                            | Page::Holds
                    ))
        {
            self.open(Page::Field);
        }
        if !self.observe_ending(&v, now)
            && v.has_control
            && v.identify.is_some()
            && self.page != Page::Pause
        {
            self.open(Page::Identify)
        }
        if !v.work.is_empty() || v.narration.iter().any(|line| !line.trim().is_empty()) {
            self.received_item = match v.work.as_slice() {
                [tor_client_3d_model::WorkCue::Took { result, .. }] => Some(*result),
                _ => None,
            };
        }
        for message in &v.narration {
            if !message.trim().is_empty() {
                self.narration_until = now.saturating_add(3400);
                self.recent.push(message.clone())
            }
        }
        if self.recent.len() > 50 {
            self.recent.drain(..self.recent.len() - 50);
        }
        if changed || !v.has_control {
            self.training = Training::default();
        }
        if changed {
            self.reading = None;
        }
        if let Some(text) = interrupted.filter(|_| self.page == Page::Field) {
            self.tell(text, now);
        }
        self.view = Some(v);
    }
    fn back(&mut self, now: u64) -> Effect {
        if matches!(self.page, Page::AimHeight(_)) {
            // Only dismiss the height question. The same bow and arrow,
            // spell or device remain selected until the next cancellation.
            self.page = Page::Field;
            self.page_index = 0;
            return Effect::None;
        }
        if matches!(self.page, Page::Chart(_)) {
            return self.chart(ChartInput::Cancel, Page::Journal);
        }
        if self.aim == Some(Aim::Shot) || self.page == Page::Projectiles {
            return self.act(Action::Projectile(ProjectileStep::Cancel), now);
        }
        if self.page == Page::Amount {
            let (page, index) = self
                .pickup
                .amount
                .as_ref()
                .map_or((Page::Field, 0), |a| (a.from, a.index));
            self.open(page);
            self.page_index = index;
            return Effect::None;
        }
        let next = match self.page {
            Page::Gather => Page::Loot,
            Page::Ground(at, _) | Page::Challenge(at, _) => Page::Inspect(at),
            Page::Opening | Page::Saving | Page::Title => return Effect::None,
            Page::Finale(_) => Page::End,
            Page::End => Page::Field,
            Page::Field | Page::Journal | Page::Map if self.finished() => Page::End,
            Page::Error if self.external => return Effect::Leave(true),
            Page::Saves | Page::Scenarios | Page::Error => Page::Title,
            Page::Seed(_) => Page::Scenarios,
            Page::Help if self.view.is_none() => Page::Title,
            Page::Help | Page::AutoPickup | Page::Shortcuts => Page::Pause,
            Page::Assign(_) => Page::Shortcuts,
            Page::AssignSkill(i) | Page::AssignItem(i) => Page::Assign(i),
            Page::Item(_) => Page::Pack,
            Page::Growth => Page::Hero,
            Page::Supplies => Page::Skills,
            Page::Entries | Page::Places | Page::PlaneSight => Page::Journal,
            Page::PlaneTravel => Page::Actions,
            Page::Stairs => Page::Map,
            Page::Writing => self.editor.as_ref().map_or(Page::Journal, Editor::back),
            Page::Field if self.aim.is_none() => Page::Pause,
            Page::Identify => Page::Pause,
            Page::Pause
                if self
                    .view
                    .as_ref()
                    .is_some_and(|v| v.identify.is_some() && v.has_control) =>
            {
                Page::Identify
            }
            _ => Page::Field,
        };
        self.open(next);
        Effect::None
    }
    // These panels can refresh as a side effect of loading the map, even
    // while they are closed. Only the panel on screen needs new hit targets.
    pub(crate) fn advancement_page(&mut self, data: AdvancementView) -> bool {
        self.growth = data;
        if self.page != Page::Growth {
            return false;
        }
        self.page_index = 0;
        true
    }

    pub(crate) fn chart_page(&mut self, reading: crate::charts::Presentation) -> bool {
        self.reading = reading.filter(|r| {
            self.page == Page::Chart(r.kind)
                && self.view.as_ref().is_some_and(|v| v.shown == r.shown)
        });
        if !matches!(self.page, Page::Chart(_)) {
            return false;
        }
        self.page_index = 0;
        true
    }

    // Browsing is read-only, including for a spectator. It still has to use
    // the current character's advertised choices and session boundary.
    fn chart(&mut self, input: ChartInput, after: Page) -> Effect {
        let Some(v) = self.view.as_deref() else {
            return Effect::None;
        };
        if !self.ready || matches!(input,ChartInput::Select(kind) if !v.chart_kinds.contains(&kind))
        {
            return Effect::None;
        }
        let shown = v.shown.clone();
        self.ready = false;
        self.reading = None;
        self.open(after);
        Effect::Send(Box::new(Input {
            shown,
            command: Cmd::Chart(input),
        }))
    }
    pub fn act(&mut self, a: Action, now: u64) -> Effect {
        use Action::*;
        if self.browse_bestiary(&a, now) {
            return Effect::None;
        }
        // Pressing Stop (or any other action during a rest) only cancels
        // future turns. It never queues a movement under the stop button.
        if self.rest.take().is_some() || a == StopRest {
            return Effect::None;
        }
        if a == Dismiss {
            self.notice = None;
            self.saving = None;
            return Effect::None;
        }
        if self.finished() && !self.review_action(&a) {
            return Effect::None;
        }
        // A delayed click must not select an old target, fire a direction
        // underneath the sheet or open it without an active aim.
        if matches!(a, Open(Page::AimHeight(_)))
            || matches!(self.page, Page::AimHeight(_))
                && !matches!(a, AimAt(..) | Back | PageBy(_) | Leave(_))
            || matches!(a, AimAt(..)) && !matches!(self.page, Page::AimHeight(_))
        {
            return Effect::None;
        }

        // Pause the current aim for a free inspection. Even stale bindings
        // cannot use a skill, consume the delivery or make a second attack
        // through the sheet. Only other layers in this column are linked.
        if self.aim.is_some() {
            if let Page::Inspect(at) | Page::Ground(at, _) = self.page {
                match a {
                    PageBy(_) | Leave(_) => {}
                    Back => {
                        self.page = if matches!(self.page, Page::Ground(..)) {
                            Page::Inspect(at)
                        } else {
                            Page::Field
                        };
                        self.page_index = 0;
                        return Effect::None;
                    }
                    Open(p @ (Page::Inspect(to) | Page::Ground(to, _)))
                        if matches!(self.page, Page::Inspect(_))
                            && (at.x, at.y) == (to.x, to.y) =>
                    {
                        self.page = p;
                        self.page_index = 0;
                        return Effect::None;
                    }
                    _ => return Effect::None,
                }
            }
        }
        // Reading the pile beneath a creature never queues a step or a pickup.
        if matches!(self.page, Page::Ground(..)) && !matches!(a, Back | PageBy(_) | Leave(_)) {
            return Effect::None;
        }
        let a = match a {
            Open(Page::Ground(at, _)) if self.page != Page::Inspect(at) => return Effect::None,
            Shortcut(slot) => {
                let Some(action) = self.shortcut_action(slot) else {
                    return Effect::None;
                };
                action
            }
            Bind(slot, entry) => {
                self.bind(slot, entry);
                return Effect::None;
            }
            Open(p)
                if p.edits_shortcuts()
                    && !(self.can_edit_shortcuts()
                        && (self.page == Page::Pause || self.page.edits_shortcuts())) =>
            {
                return Effect::None
            }
            _ if self.page.edits_shortcuts() && !matches!(a, Back | Open(_) | PageBy(_)) => {
                return Effect::None
            }
            _ => a,
        };
        // A repeated tap on the item we are already fetching is still the
        // same request. Do not lose it while a walk is awaiting a reply.
        if let (Cell(at, false), Some(fetch), Some(view)) = (&a, &self.fetch, self.view.as_deref())
        {
            if fetch.target(view).is_some_and(|item| item.position == *at) {
                return Effect::None;
            }
        }
        // Changing the camera preserves a walk. A new intention, including
        // Escape or opening a menu, cancels the pending explicit fetch.
        if !matches!(a, Zoom(_) | Center | Touch) {
            self.fetch = None;
        }
        if matches!(a, Back | Open(_) | Leave(_) | Look | Cell(_, true)) {
            // Stop only the unsent draw. A stow or draw already sent still
            // gets its result and may update the secondary weapon.
            if self.swap.take().is_some() {
                self.loadout.stop_swap();
            }
            self.loadout.interrupt();
        }
        if self.page == Page::AutoPickup && self.filters.waiting {
            return Effect::None;
        }
        match a {
            Filter(edit) => return self.filter(edit),
            _ if self.page == Page::AutoPickup && !matches!(a, Back) => return Effect::None,
            Open(Page::AutoPickup) => self.edit_filters(),
            Editing(key) => return self.edit(key, now),
            Rest => return self.start_rest(),
            _ if self.page == Page::Writing && !matches!(a, Back) => return Effect::None,
            Open(Page::Writing) => return Effect::None,
            WriteNote => self.write(None),
            Rename(place) => self.write(Some(place)),
            ReadChart(kind) if self.page == Page::Journal => {
                return self.chart(ChartInput::Select(kind), Page::Chart(kind));
            }
            _ if matches!(self.page, Page::Chart(_)) && !matches!(a, Back | PageBy(_)) => {
                return Effect::None
            }
            Open(p) if self.aim == Some(Aim::Shot) => {
                // The session still owns the selected delivery until cancelled.
                let effect = self.back(now);
                if matches!(effect, Effect::Send(_)) {
                    self.open(p);
                }
                return effect;
            }
            Open(p) => self.open(p),
            Back => return self.back(now),
            Leave(quit) => return Effect::Leave(quit),
            Touch => self.touch = !self.touch,
            Scenario(i) if i < self.scenarios.len() => {
                self.seed.clear();
                self.adventurer = Adventurer::default();
                self.open(Page::Seed(i));
            }
            SelectHero(role) if matches!(self.page,Page::Seed(i) if self.scenarios.get(i).is_some_and(|s|Adventurer::available(s))) => {
                self.adventurer = role
            }
            Digit(n) if n < 10 => {
                let digits = if self.seed == "0" {
                    n.to_string()
                } else {
                    format!("{}{n}", self.seed)
                };
                if digits.parse::<u64>().is_ok() {
                    self.seed = digits
                }
            }
            Erase => {
                self.seed.pop();
            }
            Roll => self.seed = ((uuid::Uuid::new_v4().as_u128() as u64) & 0xffff_ffff).to_string(),
            Begin => {
                if let Page::Seed(i) = self.page {
                    if self.seed.is_empty() {
                        self.act(Roll, now);
                    }
                    if let Ok(seed) = self.seed.parse() {
                        return Effect::Start(i, seed);
                    }
                }
            }
            Load(i) if i < self.saves.len() => return Effect::Load(i),
            PageBy(delta) => {
                self.page_index = self.page_index.saturating_add_signed(delta as isize)
            }
            Zoom(delta) if self.page == Page::Map => self.map_camera.zoom_by(delta),
            Center if self.page == Page::Map => {
                self.map_camera = Default::default();
                self.cursor = None;
            }
            Zoom(delta) => self.zoom = (self.zoom + delta).clamp(-2, 3),
            Center => {
                self.pan = (0, 0);
                self.cursor_pan = (0, 0);
                self.cursor = None;
            }
            Look => {
                self.open(Page::Field);
                self.aim = Some(Aim::Inspect);
            }
            _ => return self.play(a, now),
        }
        Effect::None
    }

    fn play(&mut self, a: Action, now: u64) -> Effect {
        use Action::*;
        let Some(v) = self.view.as_deref() else {
            return Effect::None;
        };
        if self.page == Page::PlaneSight || (self.page == Page::PlaneTravel && !matches!(a, Return))
        {
            return Effect::None;
        }
        // A delayed key or tap must never move the player underneath the
        // picker, or use a selection after the picker has closed.
        if (self.page == Page::Supplies)
            != matches!(a, ChooseSupply(_) | UseSelectedSupplies | UsePackSupplies)
        {
            return Effect::None;
        }
        if let Step(direction) = a {
            // Only directional actions fire immediately. Looking and selecting
            // an actor move the cursor on both the pad and the keyboard.
            if self.page == Page::Map
                || self.finished()
                || matches!(
                    self.aim,
                    Some(Aim::Inspect | Aim::Ability(_, Kind::SelfOrAlly | Kind::Actor))
                )
            {
                let current = self.cursor.unwrap_or(v.feet);
                let (dx, dy, _) = tor_client_3d_model::offset(direction);
                let xy = (current.x.saturating_add(dx), current.y.saturating_add(dy));
                let target = if self.page == Page::Map {
                    self.board.map_target(v, xy)
                } else {
                    self.board.at(v, xy)
                };
                if let Some(target) = target {
                    if self.page == Page::Map {
                        self.map_camera.follow(target);
                    }
                    self.cursor = Some(target);
                }
                return Effect::None;
            }
        }
        if let Cell(at, inspect) = a {
            if inspect
                || self.aim == Some(Aim::Inspect)
                || !v.has_control
                || self.page == Page::Map
                || self.finished()
            {
                if self.aim.is_some() && self.aim != Some(Aim::Inspect) && self.page == Page::Field
                {
                    self.page = Page::Inspect(at);
                    self.page_index = 0;
                } else {
                    self.open(Page::Inspect(at))
                }
                return Effect::None;
            }
            if self.aim.is_none()
                && controls::bow_target(v, at).is_none()
                && v.items
                    .iter()
                    .filter(|i| i.position == at && i.reachable)
                    .count()
                    > 1
            {
                self.open(Page::Loot);
                return Effect::None;
            }
        }
        if !v.has_control {
            self.tell("Watching this adventure", now);
            return Effect::None;
        }
        // A live cursor can still be paired with the previous floor layout.
        // Never turn that older tile into a step, bump attack or door action.
        if self.waiting.is_some()
            || (!v.picture_current && matches!(a, Cell(..) | Step(_) | Interact(_) | Door(_)))
        {
            return Effect::None;
        }
        if !self.ready {
            self.tell("Finish your current action first.", now);
            return Effect::None;
        }
        if v.identify.is_some() && !matches!(a, Identify(_)) {
            self.open(Page::Identify);
            return Effect::None;
        }
        if matches!(a, Growth(_) | Study(_) | Confirm) {
            return self.train(a, now);
        }
        let mut fetch = None;
        let cmd = match a {
            AimAt(at, id) => {
                let Page::AimHeight(column) = self.page else {
                    return Effect::None;
                };
                if !v.picture_current
                    || !self.aim_targets(column).is_some_and(|choices| {
                        choices.iter().any(|a| a.position == at && a.id == id)
                    })
                {
                    return Effect::None;
                }
                self.aim
                    .as_ref()
                    .and_then(|aim| controls::aim_at(v, aim, at))
            }
            Cell(at, _) | Interact(at) => {
                if let Some(aim) = &self.aim {
                    match self.aim_targets(at) {
                        Some(choices) if choices.is_empty() => None,
                        Some(_) => {
                            // Preserve the cursor, current aim and any selected ammunition.
                            self.page = Page::AimHeight(at);
                            self.page_index = 0;
                            self.notice = None;
                            return Effect::None;
                        }
                        None => controls::aim_at(v, aim, at),
                    }
                } else if let Some(enemy) = controls::bow_target(v, at) {
                    match self.loadout.start(v, Some((at, enemy))) {
                        Ok(cmd) => Some(cmd),
                        Err(reason) => {
                            self.tell(reason, now);
                            return Effect::None;
                        }
                    }
                } else if let Some((command, item)) = controls::tap_plan(v, at) {
                    fetch = item;
                    Some(command)
                } else {
                    self.open(Page::Inspect(at));
                    return Effect::None;
                }
            }
            Step(direction) => {
                if let Some(aim) = &self.aim {
                    controls::aim_direction(aim, direction)
                } else {
                    Some(controls::direction(v, direction))
                }
            }
            Strike(at, id)
                if matches!(self.page, Page::Field | Page::Targets | Page::Actions)
                    && self.aim.is_none()
                    && v.can_act
                    && v.picture_current
                    && !v.hud.finished() =>
            {
                let nearby = controls::nearby_hostiles(v);
                ((self.page != Page::Field || nearby.len() == 1)
                    && nearby.iter().any(|a| a.id == id && a.position == at))
                .then_some(Cmd::Attack(id))
            }
            AttackConfirmed(at, id)
                if self.page == Page::Challenge(at, id)
                    && self.aim.is_none()
                    && controls::challenge(v, at, id) =>
            {
                Some(Cmd::Attack(id))
            }
            // The active bear trap resolves the attempted step in place,
            // independent of direction. Never send it once free.
            Struggle
                if self.page == Page::Actions
                    && v.picture_current
                    && v.can_act
                    && v.hud.personal.bear_trapped() =>
            {
                Some(Cmd::Move(Direction::North))
            }
            Wait if v.hud.personal.is_recovering() => Some(Cmd::Recover),
            Wait => Some(Cmd::Wait),
            StudyTrap(id) if v.can_act && v.picture_current && self.aim.is_none() => v
                .visible
                .iter()
                .filter(|c| self.page == Page::Actions || self.page == Page::Inspect(c.position))
                .filter_map(|c| c.trap.as_ref())
                .any(|t| t.id == id && t.reachable && t.family.is_none())
                .then_some(Cmd::ExamineTrap(id)),
            Door(at) => v
                .visible
                .iter()
                .filter(|c| c.position == at)
                .filter_map(|c| c.door.as_ref())
                .find(|d| d.reachable)
                .map(|d| Cmd::Door(d.id, !d.open)),
            WalkTo(at) if self.page == Page::Inspect(at) && self.aim.is_none() => {
                controls::item_journey(v, at)
            }
            Fetch(at, id)
                if self.page == Page::Inspect(at)
                    && self.aim.is_none()
                    && v.items
                        .iter()
                        .any(|i| i.id == id && i.position == at && !i.reachable) =>
            {
                fetch = Some(id);
                controls::item_journey(v, at)
            }
            Transfer(edit) => match self.pickup.edit(v, self.page, self.page_index, edit) {
                Ok(transfer::Change::Send(cmd)) => Some(cmd),
                Ok(transfer::Change::Show(page, index)) => {
                    self.open(page);
                    self.page_index = index;
                    return Effect::None;
                }
                Ok(transfer::Change::Stay) => return Effect::None,
                Err(message) => {
                    self.tell(message, now);
                    return Effect::None;
                }
            },
            Take(id) => v
                .items
                .iter()
                .any(|i| i.id == id && i.reachable)
                .then_some(Cmd::Take(id)),
            Drop(id) => v
                .inventory
                .iter()
                .any(|i| i.id == id)
                .then_some(Cmd::Drop(id)),
            Use(id, op) => {
                let Some(item) = v
                    .inventory
                    .iter()
                    .find(|i| i.id == id && controls::operations(v, i).contains(&op))
                else {
                    return Effect::None;
                };
                if op == ItemOperation::Wield {
                    let outgoing = v
                        .equipment
                        .compatible_slots(id)
                        .next()
                        .and_then(|slot| v.equipment.occupant(slot));
                    if let Some(old) = outgoing {
                        if !v.can_act
                            || !v
                                .inventory
                                .iter()
                                .any(|i| i.id == old && i.equipped.is_some())
                        {
                            self.tell("You can't change weapons now.", now);
                            return Effect::None;
                        }
                        let (pending, remove) = tor_client_3d_model::PendingSwap::start(
                            v,
                            self.picture_number,
                            old,
                            id,
                        );
                        self.swap = Some(pending);
                        Some(remove)
                    } else {
                        Some(Cmd::Use(id, op))
                    }
                } else if op == ItemOperation::Zap {
                    if let Some(mode) = item.device {
                        if mode != tor_protocol::DeviceActivation::SelfTarget {
                            self.open(Page::Field);
                            self.aim = Some(Aim::Device(id, mode));
                            return Effect::None;
                        }
                    }
                    Some(Cmd::ZapSelf(id))
                } else {
                    Some(Cmd::Use(id, op))
                }
            }
            Identify(item) => v
                .identify
                .as_ref()
                .filter(|items| item.is_none_or(|id| items.contains(&id)))
                .map(|_| Cmd::Identify(item)),
            BreakAway if self.page == Page::Actions && v.hud.personal.can_break_away => {
                self.open(Page::Field);
                self.aim = Some(Aim::BreakAway);
                return Effect::None;
            }
            Escape(id) => v
                .holds
                .iter()
                .any(|h| h.target == id)
                .then_some(Cmd::Escape(id)),
            Ability(id) => {
                let Some(ability) = v.abilities.iter().find(|a| a.id == id) else {
                    return Effect::None;
                };
                if ability.cooldown_remaining > 0 {
                    self.tell("That skill needs time to recover.", now);
                    return Effect::None;
                }
                match ability.target {
                    Kind::SelfOnly => {
                        controls::aim_at(v, &Aim::Ability(id, Kind::SelfOnly), v.feet)
                    }
                    Kind::DirectionalProjectile => Some(Cmd::Projectile(ProjectileStep::Start(id))),
                    kind => {
                        self.open(Page::Field);
                        self.aim = Some(Aim::Ability(id, kind));
                        return Effect::None;
                    }
                }
            }
            ChooseSupply(item) => {
                if let Some(pending) = &mut self.skill {
                    pending.toggle(v, item);
                }
                return Effect::None;
            }
            UseSelectedSupplies | UsePackSupplies => {
                let Some(cmd) = self
                    .skill
                    .as_ref()
                    .and_then(|pending| pending.confirm(v, matches!(a, UsePackSupplies)))
                else {
                    return Effect::None;
                };
                Some(cmd)
            }
            Secondary(id) => return self.designate(id, now),
            SwapWeapons => return self.swap_weapons(now),
            Quiver if matches!(self.page, Page::Field | Page::Actions) && self.aim.is_none() => {
                match self.loadout.start(v, None) {
                    Ok(cmd) => Some(cmd),
                    Err(reason) => {
                        self.tell(reason, now);
                        return Effect::None;
                    }
                }
            }
            Projectile(step) if self.page == Page::Projectiles || self.aim == Some(Aim::Shot) => {
                self.loadout.manual(self.shot.as_ref(), &step);
                self.shot = None;
                Some(Cmd::Projectile(step))
            }
            Return
                if self.page == Page::PlaneTravel
                    && self.aim.is_none()
                    && controls::can_try_return(v) =>
            {
                Some(Cmd::ReturnPlane)
            }
            Resume if v.can_resume => Some(Cmd::Resume),
            Cancel if v.can_cancel => Some(Cmd::Cancel),
            _ => None,
        };
        let Some(command) = cmd else {
            let reason = match &self.aim {
                Some(Aim::Ability(_, Kind::SelfOrAlly)) => "Choose yourself or an ally.",
                Some(Aim::Ability(_, Kind::Actor)) => "Choose another creature.",
                Some(Aim::BreakAway) => "Choose an adjacent tile to step away.",
                _ => "Choose a different target.",
            };
            self.tell(reason, now);
            return Effect::None;
        };
        if self.page != Page::Supplies {
            if let Some(pending) = PendingSkill::start(v, &command) {
                self.notice = None;
                self.open(Page::Supplies);
                self.skill = Some(pending);
                return Effect::None;
            }
        }
        if let Cmd::Travel(key) = &command {
            if let Some(id) = fetch {
                self.fetch = Some(PendingFetch::new(v, id, key));
            } else {
                self.walk = Some(PendingWalk::new(v, key));
            }
        }
        self.loadout.expect_prompt(v, &command);
        let shown = v.shown.clone();
        self.ready = false;
        self.notice = None;
        self.pan = (0, 0);
        self.open(Page::Field);
        Effect::Send(Box::new(Input { shown, command }))
    }
}

pub fn scenario_name(id: &str) -> String {
    id.split('-').map(capital).collect::<Vec<_>>().join(" ")
}
pub fn capital(s: &str) -> String {
    let mut text = s.chars();
    match text.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), text.as_str()),
        None => String::new(),
    }
}
pub fn synopsis(id: &str) -> &'static str {
    match id {
        "rogue" => "Find the Amulet and fight your way back to the surface.",
        "rogue-tutorial" => "Start here for a guided introduction to Rogue.",
        "understone-passage" => "Cross a limestone gallery, a basalt tube and an ancient cistern.",
        "sunken-wilds" => "Bring the heartstone back from the dragon’s hoard.",
        "peaceful-menagerie" => "Meet the creatures of Rogue in a quiet hall.",
        "rogue-exploration" => "Explore shifting dungeon floors at your own pace.",
        "haunted-chapel" => "Walk the border between the living and the dead.",
        "tutorial" => "Learn movement and interaction in a small adventure.",
        "first-dungeon" => "Take your first steps underground.",
        "two-room" => "A small encounter on either side of a door.",
        "mob-arena" => "Fight alongside an ally in a two-on-two battle.",
        _ => "Start a new adventure.",
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{cell, view};
    fn live() -> Game {
        let mut v = view();
        v.visible = vec![cell(0, 0), cell(0, 1)];
        v.feet = v.visible[0].position;
        let mut game = Game {
            ready: true,
            ..Game::default()
        };
        game.receive(Box::new(v), 0);
        game
    }
    #[test]
    fn the_mob_arena_synopsis_invites_the_player_into_the_battle() {
        assert_eq!(
            synopsis("mob-arena"),
            "Fight alongside an ally in a two-on-two battle."
        );
    }

    #[test]
    fn a_living_player_sees_the_last_hit_before_any_end_menu() {
        let mut g = live();
        let mut v = g.view.as_deref().unwrap().clone();
        let id = v.actors.iter().find(|a| a.is_self).unwrap().id;
        v.shown.revision += 1;
        v.hud.dead = true;
        v.actors.retain(|a| !a.is_self);
        v.events = vec![tor_client_3d_model::Happening::Died(id)];
        g.receive(Box::new(v), 10);
        assert!(g.board.presenting(10));
        assert_ne!(g.page, Page::End, "the killing blow is still on screen");
    }

    #[test]
    fn a_story_win_preserves_input_and_only_a_terminal_result_stops_play() {
        let mut g = live();
        let mut o = tor_client_common::test_support::observation();
        let combat = o.combat.as_mut().unwrap();
        combat.victory = true;
        combat.terminal = false;
        g.receive(Box::new(crate::tests::observed_view(o.clone())), 1);
        assert_eq!(g.page, Page::Field);
        assert!(!g.finished());
        assert_eq!(
            g.notice.as_ref().unwrap().0,
            "Victory! Your adventure continues."
        );
        g.notice = None;
        g.receive(Box::new(crate::tests::observed_view(o.clone())), 2);
        assert!(g.notice.is_none(), "a lasting victory does not repeat");
        assert!(matches!(g.act(Action::Wait, 3), Effect::Send(_)));
        o.combat.as_mut().unwrap().terminal = true;
        g.receive(Box::new(crate::tests::observed_view(o)), 4);
        assert!(g.finished());
        assert!(matches!(g.page, Page::Finale(_)));
        assert!(matches!(g.act(Action::Wait, 5), Effect::None));
    }

    #[test]
    fn closing_the_final_journal_returns_to_the_summary() {
        let mut v = view();
        v.hud.victorious = true;
        v.hud.terminal = true;
        let mut g = Game::default();
        g.receive(Box::new(v), 1);
        assert_eq!(g.page, Page::End);
        g.act(Action::Open(Page::Journal), 2);
        assert!(matches!(g.act(Action::Back, 3), Effect::None));
        assert_eq!(g.page, Page::End);
    }

    #[test]
    fn a_late_picture_notice_lasts_through_the_menu_until_input_returns() {
        let mut g = live();
        assert!(matches!(
            g.act(Action::Step(Direction::South), 0),
            Effect::Send(_)
        ));
        g.picture_delayed();
        assert!(!g.ready);
        assert_eq!(g.banner(3100), Some("Waiting for a clear view."));
        g.act(Action::Back, 3200);
        assert!(g.banner(3200).is_none());
        g.act(Action::Back, 3201);
        assert_eq!(g.banner(3201), Some("Waiting for a clear view."));
        assert!(matches!(
            g.act(Action::Step(Direction::South), 3202),
            Effect::None
        ));
        assert!(matches!(g.finish_input(3500), Effect::None));
        assert!(g.ready && g.banner(3500).is_none());
    }

    #[test]
    fn a_stale_picture_cannot_turn_a_cell_or_direction_into_an_extra_step() {
        let mut g = live();
        let at = cell(0, 1).position;
        g.view.as_mut().unwrap().picture_current = false;
        for action in [
            Action::Cell(at, false),
            Action::Interact(at),
            Action::Step(Direction::South),
        ] {
            assert!(matches!(g.act(action, 1), Effect::None));
            assert!(g.ready && g.fetch.is_none());
        }
        assert!(matches!(g.act(Action::Cell(at, true), 2), Effect::None));
        assert_eq!(g.page, Page::Inspect(at));
        g.act(Action::Back, 3);
        g.view.as_mut().unwrap().picture_current = true;
        let Effect::Send(input) = g.act(Action::Cell(at, false), 4) else {
            panic!("the next deliberate tap should work once the picture catches up");
        };
        assert!(matches!(input.command, Cmd::Move(Direction::South)));
    }

    #[test]
    fn delayed_requests_survive_a_menu_visit_but_never_repeat_the_action() {
        use tor_client_common::compositor::Silence;
        let mut g = live();
        assert!(matches!(g.act(Action::Wait, 1), Effect::Send(_)));
        g.delayed(Silence::Unanswered);
        assert_eq!(
            g.banner(30000),
            Some("Still waiting. Your action may have worked.")
        );
        assert!(matches!(
            g.act(Action::Step(Direction::East), 30001),
            Effect::None
        ));
        assert!(matches!(g.act(Action::Back, 30002), Effect::None));
        assert_eq!(g.page, Page::Pause);
        assert!(g.banner(30002).is_none());
        g.act(Action::Back, 30003);
        g.delayed(Silence::FailedWithoutPermissions);
        assert_eq!(
            g.banner(30004),
            Some("That failed. Waiting for your next turn.")
        );
        assert!(matches!(g.finish_input(30005), Effect::None));
        assert!(g.ready && g.banner(30006).is_none());
    }

    #[test]
    fn reviewing_the_final_board_never_spends_a_turn() {
        let mut g = live();
        let mut v = g.view.as_deref().unwrap().clone();
        v.hud.dead = true;
        g.receive(Box::new(v), 0);
        g.open(Page::Field);
        assert!(matches!(g.act(Action::Wait, 1), Effect::None));
        assert!(matches!(
            g.act(Action::Step(Direction::South), 2),
            Effect::None
        ));
        assert!(g.ready);
    }

    #[test]
    fn long_press_and_look_are_free_then_explicit_walk_uses_the_shown_picture() {
        let mut g = live();
        let at = cell(0, 1).position;
        assert!(matches!(g.act(Action::Cell(at, true), 20), Effect::None));
        assert_eq!(g.page, Page::Inspect(at));
        assert!(matches!(g.act(Action::Back, 30), Effect::None));
        g.act(Action::Look, 31);
        g.act(Action::Cell(at, false), 32);
        assert_eq!(g.page, Page::Inspect(at));
        let Effect::Send(input) = g.act(Action::Interact(at), 45) else {
            panic!("no movement")
        };
        assert!(matches!(input.command, Cmd::Move(Direction::South)));
        assert_eq!(input.shown, g.view.as_ref().unwrap().shown);
        assert!(matches!(g.act(Action::Wait, 46), Effect::None));
    }
    #[test]
    fn background_pages_leave_field_input_and_other_menu_positions_alone() {
        let mut game = live();
        for page in [Page::Field, Page::Map, Page::Pack] {
            game.open(page);
            game.page_index = 2;
            let growth = AdvancementView {
                lines: vec!["New training available".into()],
                ..Default::default()
            };
            assert!(!game.advancement_page(growth.clone()));
            assert_eq!(game.growth, growth);
            assert!(!game.chart_page(None));
            assert_eq!(game.page_index, 2);
        }

        game.open(Page::Growth);
        game.page_index = 2;
        assert!(game.advancement_page(Default::default()));
        assert_eq!(game.page_index, 0);
        game.open(Page::Chart(ChartKind::Food));
        game.page_index = 2;
        assert!(game.chart_page(None));
        assert_eq!(game.page_index, 0);
    }

    #[test]
    fn detection_is_read_only_and_only_advertised_readings_can_be_browsed() {
        let mut g = live();
        let v = g.view.as_mut().unwrap();
        v.has_control = false;
        v.chart_kinds = vec![ChartKind::Food];
        g.open(Page::Journal);
        assert!(matches!(
            g.act(Action::ReadChart(ChartKind::Monsters), 1),
            Effect::None
        ));
        let Effect::Send(input) = g.act(Action::ReadChart(ChartKind::Food), 2) else {
            panic!()
        };
        assert!(matches!(
            input.command,
            Cmd::Chart(ChartInput::Select(ChartKind::Food))
        ));
        g.ready = true;
        assert!(matches!(
            g.act(Action::Step(Direction::South), 3),
            Effect::None
        ));
        assert!(matches!(
            g.act(Action::Cell(cell(0, 1).position, false), 3),
            Effect::None
        ));
        assert_eq!(g.page, Page::Chart(ChartKind::Food));
        let Effect::Send(input) = g.act(Action::Back, 4) else {
            panic!()
        };
        assert!(matches!(input.command, Cmd::Chart(ChartInput::Cancel)));
        assert_eq!(g.page, Page::Journal);
    }
    #[test]
    fn spectator_can_inspect_but_never_spend_a_turn() {
        let mut g = live();
        g.view.as_mut().unwrap().has_control = false;
        for action in [
            Action::Wait,
            Action::Step(Direction::North),
            Action::Cell(cell(0, 1).position, false),
        ] {
            assert!(matches!(g.act(action, 20), Effect::None));
        }
        assert_eq!(g.page, Page::Inspect(cell(0, 1).position));
    }
    #[test]
    fn failed_remote_join_has_no_empty_local_library() {
        let mut g = Game {
            external: true,
            page: Page::Error,
            ..Game::default()
        };
        assert!(matches!(g.act(Action::Back, 7), Effect::Leave(true)));
        g.external = false;
        assert!(matches!(g.act(Action::Back, 8), Effect::None));
        assert_eq!(g.page, Page::Title);
    }
    #[test]
    fn a_changed_picture_cancels_a_target_instead_of_rebinding() {
        let mut g = live();
        g.act(Action::Cell(cell(0, 1).position, true), 0);
        let mut changed = g.view.clone().unwrap();
        changed.shown.revision += 1;
        g.receive(changed, 7);
        assert_eq!(g.page, Page::Field);
        assert!(g.aim.is_none());
    }
    #[test]
    fn inspection_pad_moves_a_cursor_without_spending_a_turn() {
        let mut g = live();
        g.act(Action::Look, 1);
        assert!(matches!(
            g.act(Action::Step(Direction::South), 2),
            Effect::None
        ));
        assert_eq!(g.cursor, Some(cell(0, 1).position));
        assert!(g.ready && g.notice.is_none());
        let at = g.cursor.unwrap();
        g.act(Action::Cell(at, false), 3);
        assert_eq!(g.page, Page::Inspect(at));
    }
    #[test]
    fn opening_the_map_while_aiming_cancels_the_delivery_before_leaving() {
        let mut g = live();
        g.projectile(Some(Shot {
            aiming: true,
            ..Shot::default()
        }));
        let Effect::Send(input) = g.act(Action::Open(Page::Map), 1) else {
            panic!("Leaving aim must cancel the current shot")
        };
        assert!(matches!(
            input.command,
            Cmd::Projectile(ProjectileStep::Cancel)
        ));
        g.projectile(None);
        assert_eq!(g.page, Page::Map);
        assert!(g.aim.is_none());
    }
    #[test]
    fn inspection_cannot_move_beyond_the_known_picture() {
        let mut g = live();
        g.act(Action::Look, 0);
        let mut frame = crate::ui::Frame::default();
        if let Some(action) = frame.key(&mut g, winit::keyboard::KeyCode::ArrowLeft) {
            g.act(action, 1);
        }
        assert!(g.cursor.is_none_or(|p| p == cell(0, 0).position));
        assert!(g.ready);
    }
    #[test]
    fn seed_keypad_preserves_zero_and_handles_overflow() {
        let mut g = Game {
            scenarios: vec!["rogue".into()],
            ..Game::default()
        };
        g.act(Action::Scenario(0), 0);
        g.act(Action::Digit(0), 1);
        assert!(matches!(g.act(Action::Begin, 2), Effect::Start(0, 0)));
        g.seed = u64::MAX.to_string();
        g.act(Action::Digit(9), 3);
        assert_eq!(g.seed, u64::MAX.to_string());
    }
}
