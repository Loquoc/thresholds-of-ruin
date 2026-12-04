//! Shared helpers for the server integration tests: playing through an
//! [`Engine`] the way the session does, locating scenario packages, and
//! reading or forging save files.
#![allow(dead_code)]
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tor_protocol::ActorId;
use tor_server::journal::Action;
use tor_server::journal::Command;
use tor_server::{scenario_package, CommandResult, Engine, Failure, Scenario};

/// The character most tests play.
pub const CHARACTER: ActorId = ActorId(1);

/// A scenario package by name: a shipped package (`scenarios/<name>`) or a
/// test package (`scenarios/tests/<name>`).
pub fn package(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios");
    if root.join(name).join("scenario.toml").exists() {
        root.join(name)
    } else {
        root.join("tests").join(name)
    }
}

/// Load a validated package for its default character.
pub fn load(name: &str, seed: u64) -> Scenario {
    scenario_package::load(&package(name), seed, None, false)
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[path = "../../test_support/packages.rs"]
mod packages;
pub use packages::all_packages;

/// Submit a command for `actor` under a fresh request id.
pub fn submit(
    engine: &mut Engine,
    actor: ActorId,
    command: Command,
) -> Result<CommandResult, Failure> {
    let branch = engine.branch().clone();
    let request = uuid::Uuid::new_v4().to_string();
    engine.command("player", "test", actor, &request, &branch, command)
}

/// Decode fresh wire input for a trusted Engine test driver. Session authority
/// remains covered by the actual Service/WebSocket tests.
pub fn decode_command(
    engine: &Engine,
    actor: ActorId,
    command: &tor_protocol::Command,
) -> Result<Command, Failure> {
    let decoded = tor_server::wire_adapter::decode_command(command)?;
    // This helper is an explicit trusted backend driver, not a simulated
    // attachment. Parse developer syntax, then bind private causal freshness.
    // Actual display-generation authority is exercised by Service tests.
    if let tor_server::wire_adapter::DecodedCommand::Display { operation, .. } = decoded.clone() {
        use tor_server::wire_adapter::DisplayCommand;
        let expected_boundary = engine.causal_boundary(actor)?;
        return Ok(match operation {
            DisplayCommand::Wizard { operation } => Command::Wizard {
                display_basis: None,
                expected_boundary,
                operation,
            },
            DisplayCommand::RenamePlace { key, name } => Command::RenamePlace {
                display_basis: None,
                expected_boundary,
                key,
                name,
            },
            DisplayCommand::Travel { destination } => Command::Travel {
                display_basis: None,
                expected_boundary,
                destination,
            },
        });
    }
    if let tor_server::wire_adapter::DecodedCommand::Backend(mut command) = decoded.clone() {
        match &mut command {
            Command::Wizard {
                display_basis,
                expected_boundary,
                ..
            }
            | Command::RenamePlace {
                display_basis,
                expected_boundary,
                ..
            }
            | Command::Travel {
                display_basis,
                expected_boundary,
                ..
            } => {
                *display_basis = None;
                *expected_boundary = engine.causal_boundary(actor)?;
                return Ok(command);
            }
            _ => {}
        }
    }
    engine.resolve_command(actor, engine.branch(), decoded)
}

/// Drive the existing immediate simulation test path using a disclosed target.
pub fn act_disclosed(
    engine: &mut Engine,
    actor: ActorId,
    action: tor_protocol::Action,
) -> Result<CommandResult, Failure> {
    let action = engine.decode_action(actor, &action)?;
    act_as(engine, actor, action)
}

/// Act for `actor` at its current revision.
pub fn act_as(
    engine: &mut Engine,
    actor: ActorId,
    action: Action,
) -> Result<CommandResult, Failure> {
    let expected_revision = engine.causal_boundary(actor)?;
    submit(
        engine,
        actor,
        Command::Act {
            expected_boundary: expected_revision,
            action,
        },
    )
}

/// Act as the character at its current revision.
pub fn act(engine: &mut Engine, action: Action) -> Result<CommandResult, Failure> {
    act_as(engine, CHARACTER, action)
}

/// Run a developer command for `actor`, in the text client's `wizard` form.
/// The game must allow wizard commands ([`Engine::enable_wizard`]).
pub fn wizard(
    engine: &mut Engine,
    actor: ActorId,
    operation: &str,
) -> Result<CommandResult, Failure> {
    let command = decode_command(
        engine,
        actor,
        &tor_protocol::Command::Wizard {
            expected_revision: 0,
            operation: operation.into(),
        },
    )?;
    submit(engine, actor, command)
}

/// Take every AI turn that is due before a controlled actor's, as the session
/// runs until it needs client input. Returns the number of turns taken.
pub fn run_ai_turns(engine: &mut Engine) -> usize {
    let mut turns = 0;
    while let Some(actor) = engine.next_actor().filter(|id| engine.is_ai(*id)) {
        engine.advance_ai(actor).unwrap();
        turns += 1;
        assert!(
            turns <= 10_000,
            "AI turns never returned to a controlled actor"
        );
    }
    turns
}

/// One turn of play: the AI turns that are due, then the character's action.
pub fn play(engine: &mut Engine, action: Action) -> Result<CommandResult, Failure> {
    run_ai_turns(engine);
    act(engine, action)
}

fn crc32c_slices(slices: &[&[u8]]) -> u32 {
    let mut crc = !0u32;
    for slice in slices {
        for &b in *slice {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0x82f63b78 & 0u32.wrapping_sub(crc & 1));
            }
        }
    }
    !crc
}

/// Fixture encoder intentionally independent of production decoding (Frame Format 8, raw).
pub fn frame(sequence: u64, save_id: Option<&str>, value: &Value) -> Vec<u8> {
    frame_with_kind(
        sequence,
        if sequence == 0 { 0 } else { 1 },
        save_id,
        &serde_json::to_vec(value).unwrap(),
    )
}

pub fn frame_with_kind(sequence: u64, kind: u8, save_id: Option<&str>, payload: &[u8]) -> Vec<u8> {
    let magic = match kind {
        0 => b"TORB",
        1 | 2 => b"TORJ",
        6 => b"TORS",
        _ => panic!("unsupported test frame kind {kind}"),
    };
    let mut bytes = Vec::with_capacity(24 + payload.len());
    bytes.extend_from_slice(magic);
    bytes.extend_from_slice(&8u16.to_le_bytes());
    bytes.push(kind);
    bytes.push(0u8); // raw encoding
    bytes.extend_from_slice(&sequence.to_le_bytes());
    bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    let crc = match save_id {
        Some(id) if sequence > 0 => crc32c_slices(&[id.as_bytes(), &bytes[4..20], payload]),
        _ => crc32c_slices(&[&bytes[4..20], payload]),
    };
    bytes.extend_from_slice(&crc.to_le_bytes());
    bytes.extend_from_slice(payload);
    bytes
}

pub fn source_frame(region: u64, text: &str) -> Vec<u8> {
    frame_with_kind(region, 6, None, text.as_bytes())
}

pub fn decode_frame_payload(bytes: &[u8]) -> Vec<u8> {
    assert!(bytes.len() >= 24);
    assert_eq!(
        u16::from_le_bytes([bytes[4], bytes[5]]),
        8,
        "Frame Format 8"
    );
    let raw_len = u32::from_le_bytes(bytes[16..20].try_into().unwrap()) as usize;
    let body = &bytes[24..];
    let payload = match bytes[7] {
        0 => body.to_vec(),
        1 => zstd::bulk::decompress(body, raw_len).unwrap(),
        other => panic!("unexpected frame encoding {other}"),
    };
    assert_eq!(payload.len(), raw_len);
    payload
}

/// Independently decodes the stored `TORC` checkpoint frame: its header must
/// name `sequence`, and its checksum must bind the save identity.
pub fn checkpoint_frame_payload(bytes: &[u8], sequence: u64, save_id: &str) -> Vec<u8> {
    assert_eq!(&bytes[..4], b"TORC");
    assert_eq!(bytes[6], 7, "checkpoint frame kind");
    assert_eq!(
        u64::from_le_bytes(bytes[8..16].try_into().unwrap()),
        sequence
    );
    let crc = u32::from_le_bytes(bytes[20..24].try_into().unwrap());
    assert_eq!(
        crc,
        crc32c_slices(&[save_id.as_bytes(), &bytes[4..20], &bytes[24..]]),
        "checkpoint checksum binds the save identity"
    );
    decode_frame_payload(bytes)
}

pub fn save_id_of(conn: &rusqlite::Connection) -> String {
    let base: Vec<u8> = conn
        .query_row("SELECT frame FROM journal WHERE sequence=0", [], |r| {
            r.get(0)
        })
        .unwrap();
    let base: Value = serde_json::from_slice(&decode_frame_payload(&base)).unwrap();
    base["save_id"].as_str().unwrap().to_owned()
}

/// Unpack all compressed `TORH` history segments back into individual `journal` frames
/// and delete `history` and `checkpoint` for independent full-replay oracle tests.
pub fn uncompact_history(conn: &mut rusqlite::Connection) {
    let save_id = save_id_of(conn);
    let segments: Vec<(i64, i64, Vec<u8>)> = {
        let mut stmt = conn
            .prepare("SELECT first_seq, last_seq, payload FROM history ORDER BY first_seq")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    let tx = conn.transaction().unwrap();
    for (first_seq, last_seq, payload) in segments {
        let raw = decode_frame_payload(&payload);
        let mut offset = 0usize;
        let mut seq = first_seq as u64;
        while offset < raw.len() {
            let kind = raw[offset];
            let len = u32::from_le_bytes(raw[offset + 1..offset + 5].try_into().unwrap()) as usize;
            offset += 5;
            let entry_bytes = &raw[offset..offset + len];
            offset += len;
            tx.execute(
                "INSERT INTO journal(sequence, frame) VALUES (?1, ?2)",
                rusqlite::params![
                    seq as i64,
                    frame_with_kind(seq, kind, Some(&save_id), entry_bytes)
                ],
            )
            .unwrap();
            seq += 1;
        }
        assert_eq!(seq - 1, last_seq as u64);
    }
    tx.execute("DELETE FROM history", []).unwrap();
    tx.execute("DELETE FROM checkpoint", []).unwrap();
    tx.commit().unwrap();
}

pub fn read(path: impl AsRef<Path>) -> Value {
    tor_server::inspect_save(path).unwrap()
}
pub fn write(path: impl AsRef<Path>, mut archive: Value) {
    let mut conn = rusqlite::Connection::open(path).unwrap();
    let id = save_id_of(&conn);
    let records = archive
        .as_object_mut()
        .unwrap()
        .remove("records")
        .unwrap_or_else(|| json!([]));
    let tx = conn.transaction().unwrap();
    tx.execute("DELETE FROM journal", []).unwrap();
    tx.execute("DELETE FROM history", []).unwrap();
    tx.execute("DELETE FROM checkpoint", []).unwrap();
    tx.execute(
        "INSERT INTO journal VALUES (0,?1)",
        [frame(0, None, &json!({"save_id": id, "archive": archive}))],
    )
    .unwrap();
    for (i, record) in records.as_array().unwrap().iter().enumerate() {
        let seq = i as u64 + 1;
        tx.execute(
            "INSERT INTO journal VALUES (?1,?2)",
            rusqlite::params![seq as i64, frame(seq, Some(&id), record)],
        )
        .unwrap();
    }
    tx.commit().unwrap();
}

#[test]
fn copy_package_preserves_modular_regionless_source_closure() {
    let directory = tempfile::tempdir().unwrap();
    let original = directory.path().join("original");
    let copied = directory.path().join("copied");
    std::fs::create_dir_all(original.join("catalog/nested")).unwrap();
    std::fs::create_dir_all(original.join("rules/nested")).unwrap();
    std::fs::write(
        original.join("scenario.toml"),
        r#"
format = 38
id = "copy-compact"
version = "1.0"
ruleset = "rules/nested/base.toml"
modules = ["catalog/nested/world.toml"]
default_character = 1
[[characters]]
id = 1
anchor = "caves.depths/1/start"
turn_ticks = 100
"#,
    )
    .unwrap();
    std::fs::write(
        original.join("rules/nested/base.toml"),
        "import = \"interactions-v73\"\n",
    )
    .unwrap();
    std::fs::write(
        original.join("catalog/nested/world.toml"),
        r#"
namespace = "caves"
[generation_recipes."caves.rooms"]
kind = "grid_rooms"
version = 1
room_width = [4, 6]
room_height = [3, 5]
extra_connections = [0, 1]
[procedural_worlds."caves.depths"]
kind = "grid_chain"
version = 1
grid = [1, 1]
size = [12, 10, 2]
recipe = "caves.rooms"
domain = { kind = "finite", count = 2 }
"#,
    )
    .unwrap();
    let expected = scenario_package::validate(&original).unwrap();
    assert!(!original.join("regions").exists());
    assert!(original.join(".compiled").exists());
    std::fs::write(original.join("unrelated.txt"), "not an authored input").unwrap();
    copy_package(&original, &copied);
    for file in [
        "scenario.toml",
        "catalog/nested/world.toml",
        "rules/nested/base.toml",
        "index.json",
        "validation.json",
    ] {
        assert_eq!(
            std::fs::read(original.join(file)).unwrap(),
            std::fs::read(copied.join(file)).unwrap(),
            "{file}"
        );
    }
    assert!(!copied.join("regions").exists());
    assert!(!copied.join(".compiled").exists());
    assert!(!copied.join("unrelated.txt").exists());
    assert_eq!(scenario_package::check(&copied).unwrap(), expected);
}

/// Copy authored inputs and optional index/certificate, never the compiled cache.
/// Module membership comes from the production resolver. Region inputs follow
/// its flat `regions/*.toml` layout; a compact package need not have that directory.
pub fn copy_package(from: &Path, to: &Path) {
    use std::collections::BTreeSet;
    use std::path::Component;

    let resolved = scenario_package::resolve_source(from).unwrap();
    let mut files: BTreeSet<_> = resolved.source_hashes.into_keys().collect();
    files.insert(resolved.manifest.ruleset);
    if let Some(scripting) = &resolved.manifest.scripting {
        files.extend(scripting.scripts.iter().cloned());
    }
    for name in ["index.json", "validation.json"] {
        if from.join(name).exists() {
            files.insert(name.to_owned());
        }
    }
    let regions = from.join("regions");
    match std::fs::symlink_metadata(&regions) {
        Ok(metadata) => {
            assert!(metadata.is_dir(), "regions must be a regular directory");
            for entry in std::fs::read_dir(&regions).unwrap() {
                let path = entry.unwrap().path();
                if path
                    .extension()
                    .is_some_and(|extension| extension == "toml")
                {
                    files.insert(format!(
                        "regions/{}",
                        path.file_name().unwrap().to_str().unwrap()
                    ));
                }
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => panic!("Cannot inspect region sources: {error}"),
    }
    assert!(
        files.len() <= 65_536 + 128,
        "Test source closure is too large"
    );
    let mut bytes = 0_u64;
    for name in files {
        let relative = Path::new(&name);
        assert!(
            relative
                .components()
                .all(|part| matches!(part, Component::Normal(value) if value != ".compiled")),
            "Unsafe source path: {name}"
        );
        let mut source = from.to_path_buf();
        for part in relative.components() {
            source.push(part);
            let metadata = std::fs::symlink_metadata(&source).unwrap();
            assert!(!metadata.file_type().is_symlink(), "Symlink source: {name}");
        }
        let metadata = std::fs::symlink_metadata(&source).unwrap();
        assert!(metadata.is_file(), "Source must be a regular file: {name}");
        bytes = bytes
            .checked_add(metadata.len())
            .expect("Source byte overflow");
        assert!(
            bytes <= 256 * 1024 * 1024,
            "Test source closure is too large"
        );
        let destination = to.join(relative);
        std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
        std::fs::copy(source, destination).unwrap();
    }
}

/// Replace `from` with `to` in the one region file of a package holding it.
pub fn edit_region(package: &Path, from: &str, to: &str) {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(package.join("regions")).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        if text.contains(from) {
            found.push((path, text));
        }
    }
    assert_eq!(found.len(), 1, "Expected one region file holding {from}");
    let (path, text) = found.pop().unwrap();
    std::fs::write(path, text.replacen(from, to, 1)).unwrap();
}
