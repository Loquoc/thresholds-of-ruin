use super::*;
use tor_protocol::PlaceNameOrigin;

pub(super) fn summary(s: &mut Sheet, g: &Game, v: &View) {
    if v.has_control && g.ready && !g.finished() {
        s.option(Icon::Plus, "Write private note", Action::WriteNote);
    }
    s.option(Icon::Scroll, "Notes & history", Action::Open(Page::Entries));
    if !v.places.is_empty() {
        s.option(Icon::Compass, "Known places", Action::Open(Page::Places));
    }
    if !g.recent.is_empty() || !v.history.is_empty() {
        let mut book = entries(g, v);
        let saved = book.archive.as_ref().map_or(book.rows.len(), |a| a.start);
        let older = book.rows.split_off(saved);
        s.rows.extend(book.rows.into_iter().take(2));
        s.rows.extend(older.into_iter().take(2));
    }
}

// A line can be both a live cue and an entry in the saved record. Store its
// text once, but keep the saved order and every occurrence, including repeated
// notes. There are no event kinds here from which to infer routine actions.
pub(super) struct Archive {
    pub(super) start: usize,
    pub(super) order: Vec<usize>,
}

pub(super) fn entries(g: &Game, v: &View) -> Sheet {
    let mut s = Sheet::new("Notes & history", Icon::Scroll);
    for line in g.recent.iter().rev() {
        s.prose(hints::for_player(line, g.touch));
    }
    let start = s.rows.len();
    let mut order = Vec::new();
    for line in v.history.iter().rev() {
        let text = field::history_text(line);
        if text.trim().is_empty() {
            continue;
        }
        if let Some(index) = s.rows[..start].iter().position(|r| r.name == text) {
            order.push(index);
        } else {
            order.push(s.rows.len());
            s.prose(text);
        }
    }
    match (start > 0, !order.is_empty()) {
        (true, true) => s.archive = Some(Archive { start, order }),
        (true, false) => s.name = "Recent events".into(),
        (false, true) => s.name = "Saved history".into(),
        (false, false) => s.prose("Your notes and recent discoveries will appear here."),
    }
    s
}

// Both sections belong to the same sequence of pages. Swiping and Page Up or
// Page Down move across the boundary, and the header skips to either start.
pub(super) fn heading(f: &mut Frame, c: &mut Canvas, r: Rect, page: usize, saved: usize) {
    let (heading, accent, link, icon, target) = if page < saved {
        ("Recent events", SEA, "Saved history", Icon::Scroll, saved)
    } else {
        ("Saved history", GOLD, "Recent events", Icon::Journal, 0)
    };
    let jump = Rect::new(r.x + r.w - 310, r.y + 18, 220, 52);
    c.line(r.x + 91, r.y + 44, heading, 31, accent, r.w - 409);
    f.button(
        c,
        jump,
        icon,
        link,
        Action::PageBy(target as i32 - page as i32),
        false,
    );
}

pub(super) fn places(v: &View) -> Sheet {
    let mut s = Sheet::new("Known places", Icon::Map);
    if v.has_control && !v.hud.finished() {
        s.prose("Choose a place to give it a new name.");
    }
    for p in &v.places {
        let detail = match p.origin {
            PlaceNameOrigin::Player => "Chosen name",
            PlaceNameOrigin::Authored => "Local name",
            PlaceNameOrigin::Invented => "Remembered landmark",
        };
        if v.has_control && !v.hud.finished() {
            s.row(
                icons::icon(Icon::Compass),
                &p.name,
                detail,
                Action::Rename(p.clone()),
            );
        } else {
            s.prose(format!("{}  ·  {detail}", p.name));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::view;

    #[test]
    fn both_books_lead_with_the_recent_exchange_and_leave_saved_words_intact() {
        let mut v = view();
        let note = "Private note: Stand on > and press > to go down.";
        let authored = "Stand on > and press > to go down.";
        v.history = vec![
            format!("T:4  {authored}"),
            format!("T:5  {note}"),
            format!("T:6  {note}"),
            "T:7  Moved east.".into(),
            "T:8  Prepared Attack.".into(),
        ];
        let mut g = Game {
            touch: true,
            ..Game::default()
        };
        g.recent = vec![
            "A footstep.".into(),
            "You strike the red sentinel.".into(),
            "The red sentinel falls.".into(),
        ];
        let mut brief = Sheet::new("Journal", Icon::Journal);
        summary(&mut brief, &g, &v);
        let excerpt: Vec<_> = brief
            .rows
            .iter()
            .filter(|r| r.action.is_none())
            .map(|r| r.name.as_str())
            .collect();
        assert_eq!(
            excerpt,
            [
                "The red sentinel falls.",
                "You strike the red sentinel.",
                "Prepared Attack.",
                "Moved east.",
            ]
        );
        let book = entries(&g, &v);
        assert!(book.rows.iter().all(|r| r.action.is_none()));
        let text: Vec<_> = book.rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            text,
            [
                "The red sentinel falls.",
                "You strike the red sentinel.",
                "A footstep.",
                "Prepared Attack.",
                "Moved east.",
                note,
                note,
                authored,
            ]
        );
    }

    #[test]
    fn a_recorded_note_that_looks_like_a_control_stays_plain_text() {
        let mut v = view();
        v.history = vec![
            "T:0  Private note: Saved history".into(),
            "T:1  T:unknown  Move north".into(),
            "T:2  Recent events".into(),
            "T:3  Stand on > and press > to go down.".into(),
        ];
        let g = Game::default();
        for book in [journal(&g, &v), entries(&g, &v)] {
            assert!(book
                .rows
                .iter()
                .any(|r| r.name == "Recent events" && r.action.is_none()));
            assert!(book
                .rows
                .iter()
                .any(|r| r.name == "Stand on > and press > to go down." && r.action.is_none()));
        }
        let book = entries(&g, &v);
        assert_eq!(book.rows[2].name, "T:unknown  Move north");
        assert_eq!(book.rows[3].name, "Private note: Saved history");
        assert!(book.rows.iter().all(|r| r.action.is_none()));
    }

    #[test]
    fn both_books_include_prior_notes_as_prose_only() {
        let mut v = view();
        v.history = vec![
            "T:5  Private note: Sails at dawn".into(),
            "T:6  Thunder.".into(),
        ];
        let mut g = Game::default();
        g.recent.push("Thunder.".into());
        for book in [journal(&g, &v), entries(&g, &v)] {
            assert!(book
                .rows
                .iter()
                .any(|r| r.name == "Private note: Sails at dawn" && r.action.is_none()));
            assert_eq!(book.rows.iter().filter(|r| r.name == "Thunder.").count(), 1);
        }
    }

    #[test]
    fn a_finished_adventure_can_still_review_notes_and_place_names() {
        use crate::game::Effect;
        let mut v = view();
        v.hud.victorious = true;
        v.hud.terminal = true;
        v.has_control = true;
        v.places = vec![tor_protocol::PlaceView {
            key: "end".into(),
            name: "Vault".into(),
            origin: PlaceNameOrigin::Authored,
        }];
        let mut g = Game {
            ready: true,
            ..Game::default()
        };
        g.receive(Box::new(v), 0);
        g.act(Action::Open(Page::Journal), 1);
        let book = journal(&g, g.view.as_ref().unwrap());
        assert!(book
            .rows
            .iter()
            .all(|r| r.action != Some(Action::WriteNote)));
        for page in [Page::Places, Page::Entries] {
            assert!(matches!(g.act(Action::Open(page), 2), Effect::None));
            assert_eq!(g.page, page);
            assert!(content(&g)
                .rows
                .iter()
                .all(|r| !matches!(r.action, Some(Action::Rename(_)))));
            g.act(Action::Back, 3);
            assert_eq!(g.page, Page::Journal);
        }
        g.act(Action::Back, 4);
        assert_eq!(g.page, Page::End);
    }

    #[test]
    fn a_watcher_reads_known_place_names_without_keys_or_edit_actions() {
        let mut v = view();
        v.has_control = false;
        v.places = vec![tor_protocol::PlaceView {
            key: "hidden-id".into(),
            name: "Hill Road".into(),
            origin: PlaceNameOrigin::Player,
        }];
        let book = places(&v);
        assert_eq!(book.rows.len(), 1);
        assert!(book.rows[0].name.contains("Hill Road"));
        assert!(!book.rows[0].name.contains("hidden-id"));
        assert!(book.rows[0].action.is_none());
    }
}
