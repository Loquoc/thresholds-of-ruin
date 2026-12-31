//! Continue remembers an adventure even when the player spent no turns.
//! Keep this preference outside the game database and its launch information.

use std::{fs, io, path::Path};

const LAST: &str = "last-adventure.txt";

fn folder(save: &Path) -> Option<&str> {
    save.parent()?.file_name()?.to_str()
}

pub(crate) fn remember(data: &Path, save: &Path) -> io::Result<()> {
    let name = folder(save).ok_or(io::ErrorKind::InvalidInput)?;
    fs::write(data.join(LAST), name)
}

/// Only match a game already offered by the local host. Never interpret the
/// contents of the preference as a path. Missing or stale choices leave the
/// host's time ordering in place.
pub(crate) fn previous<'a>(
    data: &Path,
    mut saves: impl Iterator<Item = &'a Path>,
) -> Option<usize> {
    let name = fs::read_to_string(data.join(LAST)).ok()?;
    saves.position(|save| folder(save) == Some(name.as_str()))
}

#[test]
fn resume_matches_only_an_existing_local_game_and_follows_the_next_choice() {
    let root = std::env::temp_dir().join(format!("tor-resume-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&root).unwrap();
    let a = Path::new("saves/game-1-0/game.db");
    let b = Path::new("saves/game-1-1/game.db");
    let find = || previous(&root, [b, a].into_iter());
    assert_eq!(find(), None);
    remember(&root, a).unwrap();
    assert_eq!(find(), Some(1));
    assert_eq!(previous(&root, [b].into_iter()), None);
    remember(&root, b).unwrap();
    assert_eq!(find(), Some(0));
    for invalid in ["", "../game-1-1", "saves/game-1-0/game.db", "game-9-9"] {
        fs::write(root.join(LAST), invalid).unwrap();
        assert_eq!(find(), None);
    }
    fs::remove_file(root.join(LAST)).unwrap();
    fs::remove_dir(root).unwrap();
}
