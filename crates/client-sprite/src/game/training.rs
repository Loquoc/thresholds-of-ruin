//! Bind an overview, a source of training and a preview to one character.
//! The shared reducer interprets requests. No display text becomes input.
use super::{Action, Cmd, Effect, Game, Input, Page};
use tor_client_3d_model::{AdvancementAction, AdvancementBrowser, AdvancementView, View};
use tor_protocol::{
    AdvancementBasis, AdvancementEntry as Entry, AdvancementKind, AdvancementPage,
    AdvancementPreviewSection as Section, AdvancementProposal as Proposal,
    AdvancementQuery as Query, AdvancementStatus, IntellectExpertiseOperation, PurchaseChoice,
    PurchaseOperation, ReplyContext,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrowthPage {
    Overview,
    Record,
    Points,
    Intellect,
    Threshold(u16),
    Details(Section),
    Next,
    Previous,
}

struct Visit {
    shown: ReplyContext,
    basis: AdvancementBasis,
    automatic: bool,
    can_commit: bool,
}

#[derive(Default)]
pub struct Training {
    visit: Option<Visit>,
    browser: AdvancementBrowser,
    threshold: Option<u16>,
    preview: Option<(Proposal, String)>,
}

impl Training {
    pub(crate) fn current<'a>(
        &self,
        growth: &'a AdvancementView,
        v: &View,
    ) -> Option<&'a AdvancementPage> {
        let page = growth.current_page(&v.shown)?;
        (v.has_control
            && !growth.supplies
            && (matches!(page.query, Query::Overview {})
                || self
                    .visit
                    .as_ref()
                    .is_some_and(|p| p.shown == v.shown && p.basis == page.basis)))
        .then_some(page)
    }

    pub(crate) fn manual(&self) -> bool {
        self.visit.as_ref().is_some_and(|p| !p.automatic)
    }

    pub(crate) fn threshold(&self) -> Option<u16> {
        self.threshold
    }

    pub(crate) fn browser(&self) -> &AdvancementBrowser {
        &self.browser
    }

    pub(crate) fn title(&self, growth: &AdvancementView, v: &View) -> Option<&str> {
        let (expected, title) = self.preview.as_ref()?;
        let page = self.current(growth, v)?;
        let Query::Preview { proposal, .. } = &page.query else {
            return None;
        };
        let confirmed = growth.confirmation.as_ref()?;
        (proposal == expected
            && confirmed.proposal == *expected
            && confirmed.summary.proposal == *expected
            && confirmed.basis == page.basis
            && confirmed.revision == page.revision)
            .then_some(title)
    }

    pub(crate) fn confirmation(&self, growth: &AdvancementView, v: &View) -> Option<&'static str> {
        self.title(growth, v)?;
        if !matches!(
            self.current(growth, v)?.query,
            Query::Preview {
                section: Section::Summary,
                ..
            }
        ) {
            return None;
        }
        let allowed = self.visit.as_ref()?.can_commit && v.can_act && !v.hud.finished();
        growth.confirm_command(&v.shown, allowed)
    }

    fn navigate(
        &mut self,
        destination: GrowthPage,
        page: &AdvancementPage,
        v: &View,
    ) -> Option<&'static str> {
        use GrowthPage::*;
        if let [Entry::Overview { value }] = page.entries.as_slice() {
            self.visit = Some(Visit {
                shown: v.shown.clone(),
                basis: page.basis.clone(),
                automatic: value.locked,
                can_commit: !value.locked
                    && value.ready
                    && !value.other_preparation
                    && value.respec.is_none(),
            });
        }
        let command = match destination {
            Next if page.next.is_some() => return Some("next"),
            Previous if page.query.offset() > 0 => return Some("previous"),
            Details(section) if matches!(&page.query, Query::Preview { .. }) => {
                return Some(match section {
                    Section::Summary => "details summary",
                    Section::Skills => "details skills",
                    Section::Talents => "details talents",
                    Section::Expertises => "details expertises",
                    Section::Balances => "details balances",
                    Section::Removed => "details removed",
                    Section::Refunds => "details refunds",
                    Section::RemovedConditions => "details conditions",
                });
            }
            Record => "ledger",
            Points if self.manual() => "balances",
            Intellect => "intellect-expertises",
            Threshold(threshold)
                if self.manual()
                    && matches!(page.query, Query::IntellectExpertises { .. })
                    && page.entries.iter().any(|e| {
                        matches!(e, Entry::IntellectExpertise { value }
                    if value.threshold == threshold && value.status == AdvancementStatus::Active
                        && value.expertise.is_none())
                    }) =>
            {
                "expertises"
            }
            _ => return None,
        };
        self.preview = None;
        self.browser = AdvancementBrowser::default();
        self.threshold = match destination {
            Threshold(t) => Some(t),
            _ => None,
        };
        Some(command)
    }

    fn study(
        &mut self,
        growth: &AdvancementView,
        v: &View,
        page: &AdvancementPage,
        index: usize,
    ) -> Option<String> {
        if !self.manual() {
            return None;
        }
        self.preview = None;
        if let Some(threshold) = self.threshold {
            // These slots come from Intellect, not a point-bearing pool.
            if !matches!(
                page.query,
                Query::Catalog {
                    catalog: AdvancementKind::Expertise,
                    ..
                }
            ) {
                return None;
            }
            let Entry::Catalog { value } = page.entries.get(index)? else {
                return None;
            };
            let PurchaseChoice::Expertise { expertise } = &value.selection else {
                return None;
            };
            let choice = IntellectExpertiseOperation {
                threshold,
                expertise: expertise.clone(),
            };
            self.preview = Some((Proposal::IntellectExpertise { choice }, value.name.clone()));
            return Some(format!("intellect-expertise {threshold} {expertise}"));
        }
        let option = self
            .browser
            .options(growth, &v.shown)
            .into_iter()
            .nth(index)?;
        if !option.available
            || matches!(&option.action, AdvancementAction::Pool { row, .. } if row.unspent == 0)
        {
            return None;
        }
        let command = self.browser.choose(growth, &v.shown, &option.action)?;
        if let AdvancementAction::Preview(selection) = option.action {
            let funding = self.browser.funding(growth, &v.shown)?;
            let purchase = PurchaseOperation {
                owner: funding.owner,
                pool: funding.pool.id.clone(),
                selection,
            };
            self.preview = Some((Proposal::Purchase { purchase }, option.label));
        }
        Some(command)
    }

    fn request(
        &mut self,
        from: Page,
        action: Action,
        growth: &AdvancementView,
        v: &View,
    ) -> Option<String> {
        if matches!(action, Action::Growth(GrowthPage::Overview))
            && matches!(from, Page::Hero | Page::Growth)
        {
            *self = Self::default();
            return Some("overview".into());
        }
        if from != Page::Growth {
            return None;
        }
        let page = self.current(growth, v)?;
        match action {
            Action::Growth(target) => {
                if matches!(target, GrowthPage::Details(_)) {
                    self.title(growth, v)?;
                }
                self.navigate(target, page, v).map(str::to_owned)
            }
            Action::Study(index) => self.study(growth, v, page, index),
            Action::Confirm => self.confirmation(growth, v).map(str::to_owned),
            _ => None,
        }
    }
}

impl Game {
    pub(super) fn train(&mut self, action: Action, now: u64) -> Effect {
        let Some(v) = self.view.as_deref() else {
            return Effect::None;
        };
        let commit = action == Action::Confirm;
        let Some(command) = self.training.request(self.page, action, &self.growth, v) else {
            self.tell("Review your training choices again.", now);
            return Effect::None;
        };
        let shown = v.shown.clone();
        self.ready = false;
        self.notice = None;
        self.open(if commit { Page::Field } else { Page::Growth });
        Effect::Send(Box::new(Input {
            shown,
            command: Cmd::Advancement(command),
        }))
    }
}
