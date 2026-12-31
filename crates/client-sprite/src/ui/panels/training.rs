//! Player-facing names and effects come from typed advancement pages.
use super::*;
use tor_protocol::{
    AdvancementEntry as Entry, AdvancementOverview, AdvancementPage,
    AdvancementPreviewSection as Section, AdvancementProposal, AdvancementQuery as Query,
    AdvancementStatus, FutureGrowth, GrowthSource,
};

fn status(state: AdvancementStatus) -> &'static str {
    match state {
        AdvancementStatus::Active => "Active",
        AdvancementStatus::Dormant => "Dormant",
    }
}

fn overview(s: &mut Sheet, data: &AdvancementOverview) {
    let xp = &data.growth;
    let points = &data.points;
    s.prose(format!(
        "Experience   ·   {} / {} XP toward your next hit die",
        xp.held_xp, xp.next_threshold
    ));
    s.prose(format!(
        "{} XP earned   ·   {} spent   ·   {} of {} points unspent",
        xp.earned_xp, xp.spent_xp, points.unspent, points.earned
    ));
    s.prose(format!(
        "Starting skills   ·   {} and {}",
        data.starting_skills[0].name, data.starting_skills[1].name
    ));
    if data.locked {
        s.prose("Your training is automatic. Each new hit die grants its own advances.");
    } else {
        s.prose(match xp.future {
            FutureGrowth::Selected {
                source: GrowthSource::Class { .. },
            } => "Future hit dice follow your class.",
            FutureGrowth::Selected {
                source: GrowthSource::Racial {},
            } => "Future hit dice follow your ancestry.",
            FutureGrowth::Authored {} => "Future hit dice follow your character’s training plan.",
            FutureGrowth::Disabled {} => "You keep earned XP, but further growth is paused.",
        });
        if !data.ready || data.other_preparation || data.respec.is_some() {
            s.prose("Finish your current work and recovery before confirming new training.");
        }
        if points.unspent > 0 {
            s.option(
                Icon::Star,
                "Choose training",
                Action::Growth(GrowthPage::Points),
            );
        }
    }
    s.option(
        Icon::Journal,
        "Training record",
        Action::Growth(GrowthPage::Record),
    );
    s.option(
        Icon::Look,
        "Intellect expertise",
        Action::Growth(GrowthPage::Intellect),
    );
}

fn choices(s: &mut Sheet, g: &Game, v: &View, page: &AdvancementPage) {
    if !g.training.manual() {
        return;
    }
    if let Some(threshold) = g.training.threshold() {
        s.prose(format!(
            "Intellect {threshold}   ·   No point cost. Preview a choice to check eligibility."
        ));
        for (i, entry) in page.entries.iter().enumerate() {
            if let Entry::Catalog { value } = entry {
                if matches!(
                    value.selection,
                    tor_protocol::PurchaseChoice::Expertise { .. }
                ) {
                    s.option(Icon::Star, &value.name, Action::Study(i));
                }
            }
        }
        s.option(
            Icon::Back,
            "Return to expertise",
            Action::Growth(GrowthPage::Intellect),
        );
        return;
    }
    let catalog = matches!(page.query, Query::Catalog { .. });
    if catalog {
        s.prose("Preview a choice to check its effects and eligibility. Only confirmation spends points.");
    }
    let before = s.rows.len();
    for (i, choice) in g
        .training
        .browser()
        .options(&g.growth, &v.shown)
        .into_iter()
        .enumerate()
    {
        if !choice.available {
            continue;
        }
        if let model::AdvancementAction::Pool { row, kind } = choice.action {
            if row.unspent == 0 {
                continue;
            }
            let category = match kind {
                tor_protocol::AdvancementKind::SkillRank => "Skills",
                tor_protocol::AdvancementKind::Talent => "Talents",
                tor_protocol::AdvancementKind::Expertise => "Expertise",
            };
            s.row(
                icons::icon(Icon::Star),
                category,
                format!(
                    "{}   ·   Hit die {}   ·   {} of {} points left",
                    row.pool.name,
                    row.owner.saturating_add(1),
                    row.unspent,
                    row.granted
                ),
                Action::Study(i),
            );
        } else {
            s.option(Icon::Star, choice.label, Action::Study(i));
        }
    }
    if s.rows.len() == before {
        s.prose("No training choices are available on this page.");
    }
    if catalog {
        s.option(
            Icon::Back,
            "Other training",
            Action::Growth(GrowthPage::Points),
        );
    }
}

fn preview(s: &mut Sheet, g: &Game, v: &View, page: &AdvancementPage, section: Section) {
    let (Some(title), Some(confirmation)) =
        (g.training.title(&g.growth, v), &g.growth.confirmation)
    else {
        s.prose("Your training choices have changed. Start again from the overview.");
        return;
    };
    let details = |section| Action::Growth(GrowthPage::Details(section));
    if section != Section::Summary {
        s.prose(format!("After learning {title}"));
        for entry in &page.entries {
            s.prose(match entry {
                Entry::Skill { value } => format!("{}   ·   Rank {}", value.skill.name, value.rank),
                Entry::Talent { value } => {
                    format!("{}   ·   {}", value.talent.name, status(value.status))
                }
                Entry::Expertise { value } => {
                    format!("{}   ·   {}", value.expertise.name, status(value.status))
                }
                Entry::Balance { value } => format!(
                    "{}   ·   Hit die {}   ·   {} points left",
                    value.pool.name,
                    value.owner.saturating_add(1),
                    value.unspent
                ),
                Entry::Removed { value } => format!("Lose {}", value.name),
                Entry::Refund { value } => {
                    format!("{}   ·   {} points refunded", value.pool.name, value.points)
                }
                Entry::RemovedCondition { value } => format!(
                    "Clear {}   ·   {} stacks",
                    value.condition.name, value.stacks
                ),
                _ => continue,
            });
        }
        if page.entries.is_empty() {
            s.prose("Nothing in this category.");
        }
        s.option(Icon::Back, "Back to preview", details(Section::Summary));
        return;
    }
    let summary = &confirmation.summary;
    let source = match &confirmation.proposal {
        AdvancementProposal::Purchase { .. } => {
            let Some(row) = g.training.browser().funding(&g.growth, &v.shown) else {
                return;
            };
            format!(
                "{}   ·   Hit die {}",
                row.pool.name,
                row.owner.saturating_add(1)
            )
        }
        AdvancementProposal::IntellectExpertise { choice } => {
            format!("Intellect {}   ·   No point cost", choice.threshold)
        }
        _ => return,
    };
    s.prose(format!("Learn {title}?   ·   {source}"));
    let h = &summary.health;
    s.prose(format!(
        "Health {} / {}   ·   Injury {}   ·   Strength from training {}",
        h.current, h.maximum, h.injury, summary.strength_acquired
    ));
    let r = &summary.resources;
    s.prose(
        [&r.stamina, &r.focus, &r.mana]
            .into_iter()
            .map(|pool| format!("{} {} / {}", pool.resource.name, pool.balance, pool.maximum))
            .collect::<Vec<_>>()
            .join("    ·    "),
    );
    if h.dead {
        s.prose("This change would leave you dead.");
    }
    if summary.health_recovery.stopped {
        s.prose("Health recovery will stop.");
    }
    if summary.canceled_resource_holds > 0 {
        s.prose(format!(
            "{} resource reservations will end.",
            summary.canceled_resource_holds
        ));
    }
    for (count, label, section) in [
        (summary.removed_count, "Lost training", Section::Removed),
        (summary.refund_count, "Refunds", Section::Refunds),
        (
            summary.removed_condition_count,
            "Cleared conditions",
            Section::RemovedConditions,
        ),
    ] {
        if count > 0 {
            s.option(
                Icon::Look,
                format!("{label}   ·   {count}"),
                details(section),
            );
        }
    }
    if g.training.confirmation(&g.growth, v).is_some() {
        s.option(Icon::Star, "Confirm advancement", Action::Confirm);
    } else {
        s.prose("You must be ready to train before confirming.");
    }
    let back = if g.training.threshold().is_some() {
        GrowthPage::Intellect
    } else {
        GrowthPage::Points
    };
    s.option(Icon::Back, "Other choices", Action::Growth(back));
    for (label, section) in [
        ("Resulting skills", Section::Skills),
        ("Resulting talents", Section::Talents),
        ("Resulting expertise", Section::Expertises),
        ("Remaining points", Section::Balances),
    ] {
        s.option(Icon::Look, label, details(section));
    }
}

pub(super) fn sheet(g: &Game, v: &View) -> Sheet {
    let mut s = Sheet::new("Advancement", Icon::Star);
    if !g.ready {
        s.prose("Reviewing your training…");
        return s;
    }
    let Some(page) = g.training.current(&g.growth, v) else {
        s.prose("Your training record is unavailable. Open the overview again.");
        if v.has_control {
            s.option(Icon::Star, "Overview", Action::Growth(GrowthPage::Overview));
        }
        s.option(Icon::Back, "Return to character", Action::Open(Page::Hero));
        return s;
    };
    match page.query {
        Query::Overview {} => {
            if let [Entry::Overview { value }] = page.entries.as_slice() {
                overview(&mut s, value);
            }
            return s;
        }
        Query::Ledger { .. } => {
            s.name = "Training record".into();
            if page.entries.is_empty() {
                s.prose("No additional training recorded yet.");
            }
            for entry in &page.entries {
                if let Entry::Purchase { value } = entry {
                    s.prose(format!(
                        "{}   ·   {}   ·   {}   ·   Hit die {}",
                        value.name,
                        status(value.status),
                        value.pool.name,
                        value.source.owner.saturating_add(1)
                    ));
                }
            }
        }
        Query::IntellectExpertises { .. } => {
            s.name = "Intellect expertise".into();
            if page.entries.is_empty() {
                s.prose("No expertise from Intellect yet.");
            }
            for entry in &page.entries {
                if let Entry::IntellectExpertise { value } = entry {
                    if let Some(known) = &value.expertise {
                        s.prose(format!(
                            "Intellect {}   ·   {}   ·   {}",
                            value.threshold,
                            known.name,
                            status(value.status)
                        ));
                    } else if g.training.manual() && value.status == AdvancementStatus::Active {
                        s.row(
                            icons::icon(Icon::Star),
                            format!("Choose expertise   ·   Intellect {}", value.threshold),
                            "No point cost",
                            Action::Growth(GrowthPage::Threshold(value.threshold)),
                        );
                    } else {
                        s.prose(format!(
                            "Intellect {}   ·   No choice available",
                            value.threshold
                        ));
                    }
                }
            }
        }
        Query::Preview { section, .. } => preview(&mut s, g, v, page, section),
        Query::Balances { .. } | Query::Catalog { .. } => choices(&mut s, g, v, page),
    }
    if page.next.is_some() {
        s.option(Icon::Down, "More entries", Action::Growth(GrowthPage::Next));
    }
    if page.query.offset() > 0 {
        s.option(
            Icon::Up,
            "Earlier entries",
            Action::Growth(GrowthPage::Previous),
        );
    }
    s.option(Icon::Back, "Overview", Action::Growth(GrowthPage::Overview));
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use tor_protocol::{
        AdvancementContentRef, AdvancementGrowth, AdvancementPoints, AdvancementRation,
        AdvancementTimings, SupplyAccess,
    };

    #[test]
    fn overview_explains_earned_xp_training_and_the_automatic_build_in_player_language() {
        let named = |id: &str, name: &str| AdvancementContentRef {
            id: id.into(),
            name: name.into(),
        };
        let data = AdvancementOverview {
            strength_acquired: 1,
            starting_skills: [
                named("internal_1", "Fencing"),
                named("internal_2", "Sneaking"),
            ],
            points: AdvancementPoints {
                earned: 3,
                spent: 3,
                unspent: 0,
            },
            timings: AdvancementTimings {
                purchase_recovery: 0,
                respec_prepare: 4,
                respec_recovery: 0,
                received_loss_interval: 5,
                provisional: false,
            },
            ration: AdvancementRation {
                supply: named("internal_3", "Bread"),
                quantity: 1,
                access: SupplyAccess::CarriedOnly,
            },
            growth: AdvancementGrowth {
                body_package_hit_dice: Some(1),
                highest_applied_tier: 2,
                restorable_hit_dice: 0,
                restoration_blocker: None,
                highest_earned_tier: 2,
                peak_threat: 3,
                held_xp: 32,
                earned_xp: 132,
                spent_xp: 100,
                next_threshold: 200,
                future: FutureGrowth::Authored {},
            },
            received_loss_remaining: 0,
            perceived_threat: false,
            ready: false,
            other_preparation: false,
            locked: true,
            respec: None,
        };
        let mut s = Sheet::new("Advancement", Icon::Star);
        overview(&mut s, &data);
        let text = s
            .rows
            .iter()
            .map(|row| row.name.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        for detail in [
            "32 / 200 XP",
            "132 XP earned",
            "0 of 3 points",
            "Fencing",
            "Sneaking",
            "automatic",
            "Training record",
        ] {
            assert!(text.contains(detail), "missing {detail}");
        }
        assert!(!text.contains("internal_"));
        assert!(!text.contains("Choose training"));
    }
}
