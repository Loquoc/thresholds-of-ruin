//! Fixed shortcut positions keep a missing stack or cooling skill from
//! exposing a movement target under a second tap.
use super::*;
use model::{Ability, ResolvedSlot, View};

pub(super) fn skill_art(a: &Ability) -> Tile {
    icons::icon(if model::is_search_ability(a) {
        Icon::Search
    } else if a.target == tor_protocol::AbilityTargetKind::DirectionalProjectile {
        Icon::Bow
    } else {
        Icon::Spell
    })
}

pub(super) struct Face {
    pub art: Tile,
    pub name: String,
    cooldown: u64,
}

pub(super) fn face(entry: ResolvedSlot<'_>) -> Option<Face> {
    let (art, name, cooldown) = match entry {
        ResolvedSlot::Empty => return None,
        ResolvedSlot::Ability { ability, .. } => (
            skill_art(ability),
            capital(&ability.name),
            ability.cooldown_remaining,
        ),
        ResolvedSlot::Item { item } => (
            icons::finished(item.model, item.surface),
            capital(&item.name),
            0,
        ),
        ResolvedSlot::DepletedItem { .. } => (icons::icon(Icon::Pack), "No item".into(), 0),
        ResolvedSlot::UnavailableAbility { .. } => (icons::icon(Icon::Spell), "No skill".into(), 0),
    };
    Some(Face {
        art,
        name,
        cooldown,
    })
}

impl Frame {
    pub(super) fn shortcut_controls(
        &mut self,
        g: &Game,
        v: &View,
        c: &mut Canvas,
        start: i32,
    ) -> Option<String> {
        // Leave the movement pad, Pack and the six other controls where they were.
        let left = if !g.touch {
            14
        } else if c.h >= 680 {
            204
        } else {
            186
        };
        let stride = ((start - left - 8) / 2).min(88);
        if stride < 60 {
            return None;
        }
        let mut hint = None;
        for slot in Slot::BOTH {
            let entry = g.shortcut(v, slot);
            let Some(face) = face(entry.clone()) else {
                continue;
            };
            let r = Rect::new(
                start - 8 - (2 - slot as i32) * stride,
                c.h - 93,
                stride - 4,
                76,
            );
            let mid = r.center().0;
            let active = g.shortcut_action(slot).is_some();
            let hot = if active {
                let label = format!("{} · {}", slot.key(), face.name);
                self.plate(c, r, &label, Action::Shortcut(slot), false)
            } else {
                self.blocked.push(r);
                c.panel(r, EDGE, INK);
                self.mouse.is_some_and(|p| r.has(p))
            };
            if hot && g.aim.is_none() {
                hint = Some(match entry {
                    ResolvedSlot::Ability { index, .. } => {
                        format!("{} · {}", face.name, details::skill(v, index).1)
                    }
                    ResolvedSlot::Item { .. } => format!("{} · Open in pack", face.name),
                    _ => "Choose a replacement in the Shortcuts menu.".into(),
                });
            }
            c.text(
                r.x + 6,
                r.y + 13,
                slot.key(),
                16,
                if active { GOLD } else { MUTED },
            );
            if face.cooldown > 0 {
                c.tile(
                    &icons::icon(Icon::Wait),
                    Rect::new(mid - 10, r.y + 4, 20, 20),
                );
                c.centered(mid, r.y + 32, &face.cooldown.to_string(), 16, GOLD, r.w - 8);
            } else {
                c.tile(&face.art, Rect::new(mid - 14, r.y + 6, 32, 32));
            }
            let color = if active { LIGHT } else { MUTED };
            let width = r.w - 6;
            let size = if c.measure(&face.name, 16) <= width {
                16
            } else {
                14
            };
            if let Some((first, rest)) = face.name.split_once(' ').filter(|_| size == 14) {
                c.centered(mid, r.y + 47, first, 16, color, width);
                c.centered(mid, r.y + 63, rest, 16, color, width);
            } else {
                c.centered(mid, r.y + 57, &face.name, size, color, width);
            }
        }
        hint
    }
}
