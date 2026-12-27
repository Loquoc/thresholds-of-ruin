//! Exercise the public Game and real rendered buttons with validated pages.
use tor_client_3d_model::{self as model, Cmd, View};
use tor_client_common::{test_support, ClientState, Palette};
use tor_protocol::*;
use tor_sprite::{
    canvas::{Canvas, Picture},
    game::{Action, Effect, Game, Page},
    ui::Frame,
};

fn game() -> Game {
    let mut o = test_support::observation();
    let position = o.visible_actors[0].position;
    o.visible_cells.push(
        serde_json::from_value(serde_json::json!({
            "key":"snare", "position":position, "lit":true,
            "trap":{"id":trap(), "family":null, "reachable":true},
        }))
        .unwrap(),
    );
    let snapshot: Snapshot = serde_json::from_value(serde_json::json!({
        "readiness":{"revision":"0","admission":true,"resume":[],"cancel":[]},
        "context":{"stream":"study","epoch":"0"}, "actor":o.actor,
        "branch":"test","cursor":{"sequence":"0","tick":"0"},
        "has_control":true,"intentions":[],"history":{"entries":[],"older_before":null},
        "state":{"snapshot":"start","wizard_game":false,"revision":"0","observation":o}
    }))
    .unwrap();
    let v = model::view(
        &ClientState::from_snapshot(snapshot).unwrap(),
        &Palette::default(),
    );
    let mut g = Game {
        ready: true,
        ..Game::default()
    };
    g.receive(Box::new(v), 0);
    g
}

fn trap() -> TrapTarget {
    TrapTarget::from_digest([64; 32])
}

fn button(g: &mut Game, label: &str) -> Option<Action> {
    let mut c = Canvas::new(1280, 800);
    let picture = Picture::title();
    let mut frame = Frame::default();
    g.page_index = 0;
    loop {
        frame.draw(g, &mut c, &picture, 5);
        if let Some(b) = frame.buttons.iter().find(|b| b.label.starts_with(label)) {
            let (x, y) = b.rect.center();
            return frame.hit(g, x, y, false);
        }
        if g.page_index + 1 >= frame.page_count {
            return None;
        }
        g.page_index += 1;
    }
}

fn select(g: &mut Game, label: &str) -> Cmd {
    let action = button(g, label).unwrap_or_else(|| panic!("missing {label}"));
    let Effect::Send(input) = g.act(action, 9) else {
        panic!("no request for {label}")
    };
    assert_eq!(input.shown, g.view.as_ref().unwrap().shown);
    input.command
}

#[test]
fn character_requests_an_overview_before_any_spending_options() {
    let mut g = game();
    g.open(Page::Hero);
    assert!(matches!(select(&mut g, "Advancement"), Cmd::Advancement(s) if s == "overview"));
    assert_eq!(g.page, Page::Growth);
}

#[test]
fn studying_a_trap_covered_by_a_creature_cannot_attack_or_step() {
    let mut g = game();
    g.open(Page::Actions);
    assert!(matches!(select(&mut g, "Study trap"), Cmd::ExamineTrap(id) if id == trap()));
    let mut g = game();
    let at = g.view.as_ref().unwrap().visible[0].position;
    g.open(Page::Inspect(at));
    assert!(matches!(select(&mut g, "Study trap"), Cmd::ExamineTrap(id) if id == trap()));
}

fn basis(v: &View) -> AdvancementBasis {
    AdvancementBasis {
        actor: v.shown.actor,
        branch: v.branch.clone(),
        stream: v.context.stream.clone(),
        reset: v.context.epoch,
        build_epoch: 1,
    }
}

fn named(id: &str, name: &str) -> AdvancementContentRef {
    AdvancementContentRef {
        id: id.into(),
        name: name.into(),
    }
}

fn page(g: &mut Game, query: AdvancementQuery, entries: Vec<AdvancementEntry>) {
    let v = g.view.as_ref().unwrap();
    let p = AdvancementPage {
        basis: basis(v),
        revision: v.shown.revision,
        query,
        total: entries.len() as u16,
        entries,
        next: None,
    };
    p.validate().unwrap();
    g.growth = model::AdvancementView {
        context: Some(v.shown.clone()),
        page: Some(p),
        lines: vec!["no text commands should reach the player".into()],
        ..Default::default()
    };
    assert!(matches!(g.finish_input(10), Effect::None));
}

fn overview(g: &mut Game, locked: bool) {
    g.open(Page::Growth);
    page(
        g,
        AdvancementQuery::Overview {},
        vec![AdvancementEntry::Overview {
            value: Box::new(AdvancementOverview {
                strength_acquired: 0,
                starting_skills: [
                    named("discipline", "Discipline"),
                    named("axes", "Heavy Weaponry"),
                ],
                points: AdvancementPoints {
                    earned: 2,
                    spent: 1,
                    unspent: 1,
                },
                timings: AdvancementTimings {
                    purchase_recovery: 5,
                    respec_prepare: 20,
                    respec_recovery: 4,
                    received_loss_interval: 10,
                    provisional: false,
                },
                ration: AdvancementRation {
                    supply: named("food", "Ration"),
                    quantity: 1,
                    access: SupplyAccess::CarriedOnly,
                },
                growth: AdvancementGrowth {
                    body_package_hit_dice: Some(1),
                    highest_applied_tier: 1,
                    restorable_hit_dice: 0,
                    restoration_blocker: None,
                    highest_earned_tier: 1,
                    peak_threat: 2,
                    held_xp: 13,
                    earned_xp: 24,
                    spent_xp: 11,
                    next_threshold: 35,
                    future: if locked {
                        FutureGrowth::Authored {}
                    } else {
                        FutureGrowth::Selected {
                            source: GrowthSource::Class {
                                class: "internal_class".into(),
                            },
                        }
                    },
                },
                received_loss_remaining: 0,
                perceived_threat: false,
                ready: !locked,
                other_preparation: false,
                locked,
                respec: None,
            }),
        }],
    );
}

#[test]
fn automatic_training_still_offers_a_readable_record_without_manual_purchases() {
    let mut g = game();
    overview(&mut g, true);
    assert!(button(&mut g, "Choose training").is_none());
    assert!(matches!(select(&mut g, "Training record"), Cmd::Advancement(s) if s == "ledger"));
}

fn send(g: &mut Game, label: &str, expected: &str) {
    let Cmd::Advancement(command) = select(g, label) else {
        panic!("expected a training request")
    };
    assert_eq!(command, expected);
}

fn threshold(g: &mut Game, locked: bool, status: AdvancementStatus, chosen: bool) {
    overview(g, locked);
    let b = basis(g.view.as_ref().unwrap());
    send(g, "Intellect expertise", "intellect-expertises");
    page(
        g,
        AdvancementQuery::IntellectExpertises {
            basis: b,
            offset: 0,
        },
        vec![AdvancementEntry::IntellectExpertise {
            value: AdvancementIntellectExpertiseRow {
                threshold: 3,
                status,
                expertise: chosen.then(|| named("tracking", "Tracking")),
            },
        }],
    );
}

fn select_expertise(g: &mut Game) -> AdvancementProposal {
    threshold(g, false, AdvancementStatus::Active, false);
    let b = basis(g.view.as_ref().unwrap());
    send(g, "Choose expertise", "expertises");
    page(
        g,
        AdvancementQuery::Catalog {
            basis: b,
            catalog: AdvancementKind::Expertise,
            offset: 0,
        },
        vec![AdvancementEntry::Catalog {
            value: AdvancementCatalogRow {
                selection: PurchaseChoice::Expertise {
                    expertise: "knife".into(),
                },
                name: "Knife work".into(),
                form_choices: vec![],
            },
        }],
    );
    send(g, "Knife work", "intellect-expertise 3 knife");
    AdvancementProposal::IntellectExpertise {
        choice: IntellectExpertiseOperation {
            threshold: 3,
            expertise: "knife".into(),
        },
    }
}

fn confirmable(g: &mut Game, proposal: AdvancementProposal) {
    let b = basis(g.view.as_ref().unwrap());
    let pool = |id, label| AdvancementResourceRow {
        resource: named(id, label),
        balance: 2,
        maximum: 4,
    };
    let summary = AdvancementSummary {
        strength_acquired: 1,
        proposal: proposal.clone(),
        resulting_build_epoch: 2,
        removed_count: 0,
        refund_count: 0,
        removed_condition_count: 0,
        health: AdvancementHealth {
            current: 11,
            maximum: 12,
            injury: 1,
            dead: false,
        },
        health_recovery: AdvancementHealthRecovery {
            period_ticks: 20,
            elapsed_ticks: 4,
            stopped: false,
        },
        resources: AdvancementResources {
            stamina: pool("stamina", "Stamina"),
            focus: pool("focus", "Focus"),
            mana: pool("mana", "Mana"),
        },
        canceled_resource_holds: 0,
    };
    page(
        g,
        AdvancementQuery::Preview {
            basis: b.clone(),
            proposal: proposal.clone(),
            section: AdvancementPreviewSection::Summary,
            offset: 0,
        },
        vec![AdvancementEntry::Summary {
            value: summary.clone(),
        }],
    );
    g.growth.confirmation = Some(tor_client_common::advancement::Confirmation {
        basis: b,
        revision: g.view.as_ref().unwrap().shown.revision,
        proposal,
        summary,
    });
}

#[test]
fn only_an_unfilled_active_threshold_on_a_manual_build_can_offer_expertise() {
    use tor_sprite::game::GrowthPage;
    for (locked, state, chosen) in [
        (true, AdvancementStatus::Active, false),
        (false, AdvancementStatus::Dormant, false),
        (false, AdvancementStatus::Active, true),
    ] {
        let mut g = game();
        threshold(&mut g, locked, state, chosen);
        assert!(button(&mut g, "Choose expertise").is_none());
        assert!(matches!(
            g.act(Action::Growth(GrowthPage::Threshold(3)), 20),
            Effect::None
        ));
    }
}

#[test]
fn a_preview_preserves_the_selected_threshold_and_does_not_commit_until_confirmed() {
    let mut g = game();
    let proposal = select_expertise(&mut g);
    assert!(matches!(g.act(Action::Confirm, 19), Effect::None));
    confirmable(&mut g, proposal);
    assert!(button(&mut g, "Resulting skills").is_some());
    send(&mut g, "Confirm advancement", "confirm");
    assert_eq!(g.page, Page::Field);
    assert!(matches!(g.act(Action::Confirm, 30), Effect::None));
}

#[test]
fn a_substituted_or_stale_proposal_cannot_be_confirmed() {
    let mut g = game();
    let original = select_expertise(&mut g);
    let mut other = original.clone();
    if let AdvancementProposal::IntellectExpertise { choice } = &mut other {
        choice.threshold += 1;
    }
    confirmable(&mut g, other);
    assert!(button(&mut g, "Confirm advancement").is_none());
    assert!(matches!(g.act(Action::Confirm, 21), Effect::None));
    confirmable(&mut g, original);
    g.view.as_mut().unwrap().shown.input.readiness_revision += 1;
    assert!(button(&mut g, "Confirm advancement").is_none());
    assert!(matches!(g.act(Action::Confirm, 22), Effect::None));
}

#[test]
fn a_point_purchase_still_uses_the_exact_chosen_owner_and_named_pool() {
    let mut g = game();
    overview(&mut g, false);
    let b = basis(g.view.as_ref().unwrap());
    send(&mut g, "Choose training", "balances");
    page(
        &mut g,
        AdvancementQuery::Balances {
            basis: b.clone(),
            offset: 0,
        },
        vec![AdvancementEntry::Balance {
            value: AdvancementBalanceRow {
                owner: 1,
                pool: named("practice", "Practice"),
                granted: 2,
                spent: 1,
                unspent: 1,
                allowed: vec![AdvancementKind::Talent],
            },
        }],
    );
    send(&mut g, "Talents", "talents");
    let selection = PurchaseChoice::Talent {
        talent: "strong".into(),
    };
    page(
        &mut g,
        AdvancementQuery::Catalog {
            basis: b,
            catalog: AdvancementKind::Talent,
            offset: 0,
        },
        vec![AdvancementEntry::Catalog {
            value: AdvancementCatalogRow {
                selection: selection.clone(),
                name: "Mighty strike".into(),
                form_choices: vec![],
            },
        }],
    );
    send(&mut g, "Mighty strike", "purchase 2 practice talent strong");
    confirmable(
        &mut g,
        AdvancementProposal::Purchase {
            purchase: PurchaseOperation {
                owner: 1,
                pool: "practice".into(),
                selection,
            },
        },
    );
    send(&mut g, "Resulting talents", "details talents");
    assert_eq!(g.page, Page::Growth);
    let p = g.growth.page.as_mut().unwrap();
    let AdvancementQuery::Preview { section, .. } = &mut p.query else {
        panic!("expected the preview");
    };
    *section = AdvancementPreviewSection::Talents;
    p.entries = vec![AdvancementEntry::Talent {
        value: AdvancementTalentRow {
            talent: named("strong", "Mighty strike"),
            status: AdvancementStatus::Active,
        },
    }];
    p.validate().unwrap();
    g.finish_input(30);
    assert!(button(&mut g, "Confirm advancement").is_none());
    assert!(matches!(g.act(Action::Confirm, 31), Effect::None));
    send(&mut g, "Back to preview", "details summary");
}

#[test]
fn an_old_trap_choice_cannot_study_a_different_or_already_identified_trap() {
    for case in 0..4 {
        let mut g = game();
        g.open(Page::Actions);
        let action = button(&mut g, "Study trap").unwrap();
        let v = g.view.as_mut().unwrap();
        let shown = v.visible[0].trap.as_mut().unwrap();
        match case {
            0 => shown.id = TrapTarget::from_digest([45; 32]),
            1 => shown.family = Some(TrapFamily::Arrow),
            2 => shown.reachable = false,
            _ => v.picture_current = false,
        }
        assert!(matches!(g.act(action, 12), Effect::None));
        assert!(g.ready);
    }
}
