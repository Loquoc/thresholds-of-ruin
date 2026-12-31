//! A local draft. Only Save can produce an input. The connection checks
//! the current reply context again before issuing either journal command.
use super::*;
use tor_client_3d_model::MAX_PLACE_NAME;
use tor_protocol::{PlaceView, ReplyContext, MAX_NOTE_BYTES};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Insert(String),
    Shift,
    Symbols,
    Backspace,
    Delete,
    Left,
    Right,
    At(usize),
    Save,
}

pub struct Editor {
    opened: ReplyContext,
    pub(crate) place: Option<PlaceView>,
    pub(crate) text: String,
    pub(crate) cursor: usize,
    pub(crate) shift: bool,
    pub(crate) symbols: bool,
}

impl Editor {
    pub(super) fn back(&self) -> Page {
        if self.place.is_some() {
            Page::Places
        } else {
            Page::Journal
        }
    }

    pub(super) fn current(&self, v: &View) -> bool {
        v.has_control
            && v.shown.actor == self.opened.actor
            && v.branch == self.opened.branch
            && v.context == self.opened.input.stream
            && self
                .place
                .as_ref()
                .is_none_or(|place| v.places.contains(place))
    }

    pub(crate) fn limit(&self) -> usize {
        if self.place.is_some() {
            MAX_PLACE_NAME
        } else {
            MAX_NOTE_BYTES
        }
    }

    fn insert(&mut self, s: &str) -> Result<(), &'static str> {
        if s.is_empty() || s.chars().any(char::is_control) {
            return Ok(());
        }
        if s.len() > self.limit() - self.text.len() {
            return Err("No room for that character. Shorten your text first.");
        }
        self.text.insert_str(self.cursor, s);
        self.cursor += s.len();
        self.shift = false;
        Ok(())
    }

    fn apply(&mut self, key: Edit) -> Result<(), &'static str> {
        match key {
            Edit::Insert(s) => self.insert(&s)?,
            Edit::Shift => self.shift = !self.shift,
            Edit::Symbols => {
                self.shift = false;
                self.symbols = !self.symbols;
            }
            Edit::At(pos) if self.text.is_char_boundary(pos) => self.cursor = pos,
            Edit::Left | Edit::Backspace => {
                if let Some((start, _)) = self.text[..self.cursor].char_indices().next_back() {
                    self.cursor = start;
                    if key == Edit::Backspace {
                        self.text.remove(start);
                    }
                }
            }
            Edit::Right => {
                if let Some(ch) = self.text[self.cursor..].chars().next() {
                    self.cursor += ch.len_utf8();
                }
            }
            Edit::Delete if self.cursor < self.text.len() => {
                self.text.remove(self.cursor);
            }
            _ => {}
        }
        Ok(())
    }
}

impl Game {
    pub(super) fn write(&mut self, place: Option<PlaceView>) {
        let Some(v) = self.view.as_deref() else {
            return;
        };
        let editor = Editor {
            opened: v.shown.clone(),
            place,
            text: String::new(),
            cursor: 0,
            shift: false,
            symbols: false,
        };
        if self.ready && self.page == editor.back() && editor.current(v) {
            self.open(Page::Writing);
            self.editor = Some(editor);
        }
    }

    pub(super) fn edit(&mut self, key: Edit, now: u64) -> Effect {
        let (Page::Writing, Some(e), Some(v)) =
            (self.page, self.editor.as_mut(), self.view.as_deref())
        else {
            return Effect::None;
        };
        if !e.current(v) {
            self.open(Page::Journal);
            return Effect::None;
        }
        if key != Edit::Save {
            if let Err(line) = e.apply(key) {
                self.tell(line, now);
            }
            return Effect::None;
        }
        let text = e.text.trim();
        if !self.ready || text.is_empty() {
            return Effect::None;
        }
        let command = if let Some(place) = &e.place {
            Cmd::RenamePlace {
                key: place.key.clone(),
                name: text.to_owned(),
            }
        } else {
            Cmd::Note {
                snapshot: e.opened.snapshot.clone(),
                text: text.to_owned(),
                private: true,
            }
        };
        let input = Input {
            shown: v.shown.clone(),
            command,
        };
        let back = e.back();
        self.ready = false;
        self.open(back);
        Effect::Send(Box::new(input))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::view;
    use tor_protocol::PlaceNameOrigin;

    fn writer(place: bool) -> Game {
        let mut g = Game {
            ready: true,
            ..Game::default()
        };
        let mut v = view();
        v.has_control = true;
        v.can_act = false;
        let target = PlaceView {
            key: "shore".into(),
            name: "Bay".into(),
            origin: PlaceNameOrigin::Authored,
        };
        v.places = vec![target.clone()];
        g.receive(Box::new(v), 0);
        g.open(if place { Page::Places } else { Page::Journal });
        g.write(place.then_some(target));
        assert_eq!(g.page, Page::Writing);
        g
    }

    #[test]
    fn edit_at_utf8_boundaries_and_respect_the_server_limits() {
        for place in [true, false] {
            let mut g = writer(place);
            let e = g.editor.as_mut().unwrap();
            e.insert("Ève").unwrap();
            e.apply(Edit::At(1)).unwrap();
            assert_eq!(e.cursor, 4);
            e.apply(Edit::Left).unwrap();
            e.apply(Edit::Backspace).unwrap();
            assert_eq!(e.text, "Èe");
            e.apply(Edit::Delete).unwrap();
            e.insert("\n").unwrap();
            e.insert(&"a".repeat(e.limit() - 2)).unwrap();
            assert!(e.insert("!").is_err());
            assert_eq!(e.text.len(), e.limit());
            assert!(e.text.starts_with('È'));
        }
    }

    #[test]
    fn a_background_update_does_not_reanchor_the_draft() {
        let mut g = writer(false);
        let mut next = g.view.as_deref().unwrap().clone();
        let start = next.shown.snapshot.clone();
        next.shown.snapshot = tor_protocol::SnapshotId("later".into());
        g.receive(Box::new(next), 1);
        g.edit(Edit::Insert("  path to the south  ".into()), 2);
        let Effect::Send(input) = g.edit(Edit::Save, 3) else {
            panic!()
        };
        assert_eq!(input.shown, g.view.as_ref().unwrap().shown);
        assert!(
            matches!(input.command, Cmd::Note {snapshot,text,private:true} if snapshot==start && text=="path to the south")
        );
        assert!(g.editor.is_none());
        assert!(matches!(g.edit(Edit::Save, 4), Effect::None));
    }

    #[test]
    fn cancel_whitespace_and_unrelated_actions_never_commit() {
        let mut g = writer(false);
        g.edit(Edit::Insert(" ".into()), 1);
        assert!(matches!(g.edit(Edit::Save, 2), Effect::None));
        assert!(matches!(
            g.act(Action::Step(Direction::East), 3),
            Effect::None
        ));
        assert_eq!(g.page, Page::Writing);
        assert!(matches!(g.act(Action::Back, 4), Effect::None));
        assert!(g.editor.is_none() && g.ready);
        assert_eq!(g.page, Page::Journal);
    }

    #[test]
    fn a_changed_or_forgotten_place_and_lost_control_drop_the_draft() {
        for change in 0..4 {
            let mut g = writer(true);
            g.edit(Edit::Insert("Port".into()), 1);
            let mut v = g.view.as_deref().unwrap().clone();
            match change {
                0 => v.places.clear(),
                1 => v.places[0].name = "Cove".into(),
                2 => v.has_control = false,
                _ => v.context.epoch += 1,
            }
            g.receive(Box::new(v), 2);
            assert!(g.editor.is_none() && g.ready);
            assert!(matches!(
                g.act(Action::Editing(Edit::Save), 3),
                Effect::None
            ));
        }
    }
}
