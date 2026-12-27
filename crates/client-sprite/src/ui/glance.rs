//! A free first look. A quiet pointer, inspection cursor or held finger gets a
//! portrait and useful facts. Releasing the hold still opens the full sheet.
use super::*;
use crate::{cast, terrain};
use model::View;

struct Detail {
    kind: &'static str,
    icon: Tile,
    facts: String,
    accent: u32,
}

fn details(g: &Game, v: &View, at: Position) -> Detail {
    if let Some(a) = v.actors.iter().find(|a| a.position == at) {
        let mut facts = vec![];
        if a.is_self {
            facts.push("Your character");
        }
        if a.hostile {
            facts.push("Hostile");
        }
        if let Some(injury) = a.injury {
            facts.push(panels::injury_label(injury));
        }
        if a.airborne {
            facts.push("Flying");
        }
        if v.items.iter().any(|i| i.position == at) {
            facts.push("Items here");
        }
        return Detail {
            kind: "creature",
            icon: cast::actor(a, 0),
            facts: facts.join("  ·  "),
            accent: if a.hostile { ROSE } else { GOLD },
        };
    }
    let mut items = v.items.iter().filter(|i| i.position == at);
    if let Some(i) = items.next() {
        let more = items.count();
        let facts = if more > 0 {
            format!("{} stacks here", more + 1)
        } else if i.quantity > 1 {
            format!("{} in this stack", i.quantity)
        } else if !i.description.is_empty() {
            i.description
                .split_inclusive(". ")
                .next()
                .unwrap_or_default()
                .trim()
                .to_owned()
        } else if i.reachable {
            "Within reach".into()
        } else {
            "On the ground".into()
        };
        return Detail {
            kind: "item",
            icon: icons::finished(i.model, i.surface),
            facts,
            accent: GOLD,
        };
    }
    let mut facts = Vec::new();
    if let Some(warning) = g.board.warning(at) {
        facts.push(warning.to_owned());
    }
    if let Some(look) = g.board.appearance(v, at) {
        use tor_client_common::atmosphere::{describe_atmosphere_mix, describe_surface};
        if let Some((area, mix)) = look.area.and_then(|a| a.mix.as_ref().map(|mix| (a, mix))) {
            facts.push(describe_atmosphere_mix(area, mix));
        } else if let Some(surface) = look.surface {
            facts.push(capital(describe_surface(surface)));
        }
        if !look.details.is_empty() {
            facts.push(capital(&look.details.join(", ")));
        }
    }
    let mut accent = SEA;
    let icon = if let Some(cell) = v.visible.iter().find(|c| c.position == at) {
        if !cell.lit {
            facts.push("Dim light".into());
        }
        if let Some(door) = &cell.door {
            terrain::door(door.open)
        } else if cell.stairs_up || cell.stairs_down {
            terrain::stairs(cell.stairs_up)
        } else if cell.trap.is_some() {
            accent = ROSE;
            icons::icon(Icon::Skull)
        } else {
            g.board
                .tile_preview(v, at)
                .unwrap_or_else(|| icons::icon(Icon::Look))
        }
    } else {
        facts.push("Remembered  ·  Out of sight".into());
        icons::icon(Icon::Map)
    };
    if facts.is_empty() {
        let (_, description, _) = model::describe(v, at);
        if !description.is_empty() {
            facts.push(description);
        }
    }
    Detail {
        kind: "terrain",
        icon,
        facts: facts.join("  ·  "),
        accent,
    }
}

// Keep the card off the focused tile and all actionable controls. Never
// turn a click on the preview into a movement, journal entry or attack.
impl Frame {
    pub(super) fn glance(
        &mut self,
        g: &Game,
        c: &mut Canvas,
        at: Position,
        label: &str,
        now: u64,
        held: bool,
    ) -> bool {
        let Some(v) = g.view.as_deref() else {
            return false;
        };
        let Some((_, lens)) = self.lens else {
            return false;
        };
        let held = held
            && self
                .pressed
                .is_some_and(|(x, y)| self.hit(g, x, y, true) == Some(Action::Cell(at, true)));
        let age = now.saturating_sub(self.hold_since);
        let duration = crate::touch::INSPECT_MS;
        let action = if held && age >= duration {
            "Release for details"
        } else if held {
            "Hold for details"
        } else if g.cursor.is_some() && g.aim != Some(Aim::Inspect) {
            if g.touch {
                "Choose to confirm"
            } else {
                "Enter to confirm"
            }
        } else if g.cursor.is_some() {
            if g.touch {
                "Tap Choose for details"
            } else {
                "Enter for details"
            }
        } else if g.aim == Some(Aim::Shot) {
            "Choose where to fire"
        } else {
            "Right-click for details"
        };
        let width = (c.w - if g.touch { 446 } else { 190 }).min(506);
        let rect = Rect::new((c.w - width) / 2, c.h - 174, width, 70);
        let r = self.guidance_rect(
            v,
            Some(at),
            lens,
            rect,
            if g.banner(now).is_some() {
                c.h / 4 + 30
            } else {
                80
            },
        );
        let Some(r) = r else {
            return false;
        };
        let d = details(g, v, at);
        self.glance = Some((d.kind, r));
        self.blocked.push(r);
        c.panel(r, mix(d.accent, INK, 120), 0x101a2a);
        let image = Rect::new(r.x + 8, r.y + 8, 54, 54);
        c.panel(image, 0x43506a, 0x091120);
        c.tile(&d.icon, image.inset(2));
        let x = r.x + 72;
        let available = r.w - 84;
        let hint = c.measure(action, 16);
        c.line(x, r.y + 21, label, 21, d.accent, available);
        if !d.facts.is_empty() {
            c.line(x, r.y + 47, &d.facts, 17, LIGHT, available - hint - 18);
        }
        c.line(x + available - hint, r.y + 47, action, 16, MUTED, hint);
        if held {
            let w = (age.min(duration) * (r.w - 8) as u64 / duration) as i32;
            c.fill(
                Rect::new(r.x + 4, r.y + r.h - 6, w, 3),
                if age >= duration { SEA } else { GOLD },
            );
        }
        true
    }
}
