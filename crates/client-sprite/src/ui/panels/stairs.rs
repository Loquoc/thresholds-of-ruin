//! Direction and distance refer to the player, never to a region key.
use super::*;

pub(super) fn list(g: &Game, v: &View) -> Sheet {
    let mut s = Sheet::new("Known stairs", Icon::Map);
    let mut stairs: Vec<_> = g.board.stairs().collect();
    stairs.sort_by_key(|(p, _, _)| p.x.abs_diff(v.feet.x).max(p.y.abs_diff(v.feet.y)));
    if stairs.is_empty() {
        s.prose("You haven’t found stairs on this floor.");
    } else {
        s.prose("Choose stairs to inspect the landing.");
    }
    for (at, up, seen) in stairs {
        let (label, icon) = if up {
            ("Stairs up", Icon::Up)
        } else {
            ("Stairs down", Icon::Down)
        };
        let mut detail = Vec::new();
        if at == v.feet {
            detail.push("Here".to_owned());
        } else {
            detail.extend(offsets(v.feet, at));
            detail.push(if seen { "In sight" } else { "Remembered" }.to_owned());
        }
        s.row(
            icons::icon(icon),
            label,
            detail.join("  ·  "),
            Action::Open(Page::Inspect(at)),
        );
    }
    s
}

// An item on the landing owns the main tap. Keep climbing available as
// a separate deliberate choice without assigning new travel permissions.
pub(super) fn covered(
    sheet: &mut Sheet,
    board: &crate::board::Board,
    v: &View,
    at: Position,
    intent: Option<&Intent>,
) {
    if matches!(intent, Some(Intent::Climb(_) | Intent::Travel(_))) {
        return;
    }
    for (_, up, seen) in board.stairs().filter(|(p, _, _)| *p == at) {
        if seen && at == v.feet && v.has_control && v.can_act && !v.hud.finished() {
            if up {
                sheet.option(Icon::Up, "Ascend", Action::Step(Direction::Up));
            } else {
                sheet.option(Icon::Down, "Descend", Action::Step(Direction::Down));
            }
        } else {
            sheet.prose(if up {
                "Stairs leading up"
            } else {
                "Stairs leading down"
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{cell, view};

    #[test]
    fn a_covered_landing_can_still_be_used_after_a_story_victory() {
        let mut v = view();
        let mut landing = cell(0, 0);
        landing.stairs_up = true;
        v.visible = vec![landing];
        v.hud.victorious = true;
        let mut board = crate::board::Board::default();
        for terminal in [false, true] {
            v.hud.terminal = terminal;
            board.update(None, &v, 0);
            let mut s = Sheet::new("Look", Icon::Look);
            covered(&mut s, &board, &v, v.feet, None);
            assert_eq!(
                s.rows
                    .iter()
                    .any(|r| r.action == Some(Action::Step(Direction::Up))),
                !terminal
            );
        }
    }

    #[test]
    fn list_is_read_only_and_uses_only_disclosed_walking_level_landings() {
        let mut v = view();
        let mut here = cell(0, 0);
        here.stairs_up = true;
        v.visible = vec![here];
        let old = cell(-4, 3).position;
        v.memory.push(
            serde_json::from_value(serde_json::json!({
                "key":"secret-anchor", "stairs_down":true,"position":old, "trap":{"family":null}
            }))
            .unwrap(),
        );
        let mut g = Game::default();
        g.board.update(None, &v, 0);
        let s = list(&g, &v);
        assert!(s
            .rows
            .iter()
            .any(|r| r.name == "Stairs up" && r.detail == "Here"));
        let stairs = s.rows.iter().find(|r| r.name == "Stairs down").unwrap();
        assert_eq!(stairs.detail, "4 west  ·  3 south  ·  Remembered");
        assert_eq!(stairs.action, Some(Action::Open(Page::Inspect(old))));
        let detail = inspect(&g.board, &v, old);
        assert!(detail.rows.iter().any(|r| r.name == "Remembered trap"));
        assert!(detail
            .rows
            .iter()
            .all(|r| !matches!(r.action, Some(Action::Interact(_) | Action::StudyTrap(_)))));
        v.memory.clear();
        g.board.update(None, &v, 1);
        assert!(list(&g, &v).rows.iter().all(|r| r.name != "Stairs down"));
    }
}
