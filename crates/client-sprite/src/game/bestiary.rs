//! The title gallery only selects local illustrations. Keep it separate
//! from the active adventure, even if a button from an old frame arrives.
use super::{Action, Game, Page};
use crate::cast::{Cycle, PORTRAITS};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Preview {
    pub(crate) index: usize,
    pub(crate) cycle: Cycle,
    since: u64,
}

impl Cycle {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Walk => "Walk",
            Self::Attack => "Attack",
        }
    }
}

impl Preview {
    pub(crate) const PER_PAGE: usize = 8;
    pub(crate) const PAGES: usize = PORTRAITS.len().div_ceil(Self::PER_PAGE);

    pub(crate) fn name(self) -> &'static str {
        PORTRAITS[self.index].name
    }

    pub(crate) fn phase(self, now: u64) -> u8 {
        let elapsed = now.saturating_sub(self.since);
        match self.cycle {
            Cycle::Idle => (elapsed / 460 % 2) as u8,
            Cycle::Walk => (elapsed / 90 % 8) as u8,
            // Give the strike a beat to settle before starting another.
            Cycle::Attack => (elapsed / 90 % 13).min(7) as u8,
        }
    }

    pub(crate) fn show(index: usize, cycle: Cycle) -> Action {
        Action::Open(Page::Bestiary(Self {
            index,
            cycle,
            since: 0,
        }))
    }
}

impl Game {
    pub(super) fn browse_bestiary(&mut self, action: &Action, now: u64) -> bool {
        use Action::{Back, Open, PageBy};
        use Page::{Bestiary, Title};
        let next = match (self.page, action) {
            (Title, Open(Bestiary(_))) if self.view.is_none() => Preview::default(),
            (Bestiary(_), Open(Bestiary(p))) if p.index < PORTRAITS.len() => *p,
            (Bestiary(p), PageBy(step)) => {
                let page = self
                    .page_index
                    .saturating_add_signed(*step as isize)
                    .min(Preview::PAGES - 1);
                Preview {
                    index: page * Preview::PER_PAGE,
                    ..p
                }
            }
            (Bestiary(_), Back) => {
                self.open(Title);
                return true;
            }
            (Bestiary(_), _) | (_, Open(Bestiary(_))) => return true,
            _ => return false,
        };
        self.open(Bestiary(Preview { since: now, ..next }));
        self.page_index = next.index / Preview::PER_PAGE;
        true
    }
}
