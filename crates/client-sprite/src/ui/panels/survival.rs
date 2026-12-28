//! Personal conditions and tactical choices, drawn from the current character.
use super::*;
use details::moments;
use model::PersonalAction;
use tor_protocol::{ConditionPhase, RestorableLossesView};

fn losses(stats: RestorableLossesView) -> Vec<String> {
    let a = stats.attributes;
    let mut parts = [
        ("Strength", a.strength),
        ("Speed", a.speed),
        ("Intellect", a.intellect),
        ("Willpower", a.willpower),
        ("Awareness", a.awareness),
        ("Presence", a.presence),
    ]
    .into_iter()
    .filter(|(_, amount)| *amount != 0)
    .map(|(name, amount)| format!("{name} {amount}"))
    .collect::<Vec<_>>();
    if stats.hit_dice > 0 {
        let unit = if stats.hit_dice == 1 {
            "hit die"
        } else {
            "hit dice"
        };
        parts.push(format!("{} {unit}", stats.hit_dice));
    }
    if stats.maximum_health > 0 {
        parts.push(format!("maximum health {}", stats.maximum_health));
    }
    parts
}

pub(super) fn character(s: &mut Sheet, v: &View) {
    let status = &v.hud.personal;
    for effect in &status.conditions {
        let name = &effect.condition.name;
        let label = match effect.phase {
            ConditionPhase::Active => capital(name),
            ConditionPhase::Protection => format!("Protected against {name}"),
        };
        let duration = effect.remaining_ticks.map_or_else(
            || "until removed".into(),
            |n| {
                if n == 1 {
                    "1 active moment left".into()
                } else {
                    format!("{n} active moments left")
                }
            },
        );
        s.prose(format!("{label}  ·  {duration}"));
    }
    if let Some(stats) = status.restorable_losses {
        // Keep even a long list of different deficits legible on a narrow sheet.
        for pair in losses(stats).chunks(2) {
            let title = format!("Restorable · {}", pair.join(", "));
            if v.has_control {
                s.row(
                    icons::icon(Icon::Heart),
                    title,
                    "Look in your pack for remedies",
                    Action::Open(Page::Pack),
                );
            } else {
                s.prose(title);
            }
        }
    }
    if let Some(h) = status.health_recovery {
        let state = if h.stopped {
            "Healing stopped"
        } else if v.hp.is_some_and(|(hp, max)| hp == max) {
            "Full health"
        } else {
            "Wounded"
        };
        let reset = if h.reset_percent == 0 {
            "Damage preserves progress.".into()
        } else {
            format!("Damage removes {}% of progress.", h.reset_percent)
        };
        s.prose(format!(
            "{state}  ·  Healing progress {} / {} active moments per health point. {reset}",
            h.elapsed_ticks, h.period_ticks
        ));
    }
    if let Some(d) = status.defenses {
        s.prose(format!(
            "Defenses  ·  Physical {}   Cognitive {}   Spiritual {}",
            d.physical, d.cognitive, d.spiritual
        ));
    }
}

pub(super) fn work(s: &mut Sheet, v: &View) {
    let status = &v.hud.personal;
    let what = match &status.action {
        Some(PersonalAction::Paused(text) | PersonalAction::Preparing(text)) => text.as_str(),
        Some(PersonalAction::Queued) => "queued action",
        _ => "action",
    };
    let sequence = status.sequence.as_ref();
    if let Some(seq) = sequence {
        s.prose(format!(
            "{} of {} strikes complete. Next strike after {} of fighting.",
            seq.completed,
            seq.total,
            moments(seq.next_strike_remaining)
        ));
    }
    // Plain Stop addresses queued work first. Only describe the recovery as
    // the cost of this button when it controls the ongoing preparation.
    let selected = sequence.filter(|_| {
        matches!(
            status.action,
            Some(PersonalAction::Paused(_) | PersonalAction::Preparing(_))
        )
    });
    if v.can_resume {
        let label = selected.map_or_else(
            || format!("Resume {what}"),
            |seq| {
                format!(
                    "Resume · Next strike in {}",
                    moments(seq.next_strike_remaining)
                )
            },
        );
        s.option(Icon::Play, label, Action::Resume);
    }
    if v.can_cancel {
        let label = selected.map_or_else(
            || format!("Stop {what}"),
            |seq| {
                format!(
                    "Stop · {} to recover",
                    moments(seq.cancel_recovery_remaining)
                )
            },
        );
        s.option(Icon::Stop, label, Action::Cancel);
    }
    if let Some(seq) = sequence.filter(|_| status.can_break_away) {
        s.row(
            icons::icon(Icon::Travel),
            "Break away",
            format!(
                "Stop and step aside · {} to recover",
                moments(seq.cancel_recovery_remaining)
            ),
            Action::BreakAway,
        );
    }
}

pub(super) fn add_holds(s: &mut Sheet, v: &View) {
    if !v.has_control {
        return;
    }
    for (n, hold) in v.holds.iter().enumerate() {
        let action = Action::Escape(hold.target);
        if v.holds.len() == 1 {
            s.option(Icon::Sword, format!("Escape from {}", hold.label), action);
        } else {
            s.row(
                icons::icon(Icon::Sword),
                format!("{}. {}", n + 1, hold.label),
                "Escape this hold",
                action,
            );
        }
    }
}
