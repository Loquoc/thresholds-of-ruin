//! Application journal and checkpoints. SQLite supplies atomic batches and recovery.
//!
//! The worker owns background writes after bootstrap. Lazy region/source reads use
//! separate connections on their caller's thread and can wait for SQLite. Producers
//! encode journal records before admission; chart-history growth also checks the
//! complete checkpoint encoding before publication. Neither path holds the worker's
//! shared status lock during encoding or I/O.
use crate::{
    engine::{invalid_archive, storage_failure, Archive, Checkpoint, DiskCheckpoint, Record},
    entry_ids::{EntryKeys, KEY_LEN},
    Failure,
};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[path = "checkpoint_codec.rs"]
pub(crate) mod checkpoint_codec;
#[path = "save_codec.rs"]
pub(crate) mod codec;
#[path = "journal_lock.rs"]
mod journal_lock;
pub(crate) use journal_lock::JournalLock;
#[path = "storage_admission.rs"]
mod admission;
#[path = "storage_attachments.rs"]
mod attachments;
#[path = "storage_commit.rs"]
mod commit;
#[path = "storage_load.rs"]
mod load;
#[path = "storage_policy.rs"]
mod policy;
#[path = "storage_rows.rs"]
mod rows;
#[path = "save_schema.rs"]
pub(crate) mod schema;
#[path = "storage_worker.rs"]
mod worker;
use admission::*;
#[cfg(test)]
pub(crate) use admission::{HistoryAdmissionTestLimit, RegionAdmissionTestLimit};
use attachments::AttachmentWrite;
use codec::region_frame;
use commit::*;
pub use load::inspect_save;
use load::*;
pub use policy::{SavePolicy, SaveStatus};
use rows::*;
use worker::*;

pub(crate) fn encode_region(
    id: u64,
    record: &tor_simulation::RegionRecord,
) -> Result<Vec<u8>, Failure> {
    region_frame(id, record)
}
pub use codec::MAX_PAYLOAD;
use codec::{
    decode_base, decode_history_segment, decode_journal, decode_package, decode_region,
    decode_source, encode_base, encode_history_segment, encode_journal, encode_package,
    encode_source, strict, FRAME_HEADER_LEN, KIND_RECORD, KIND_WIZARD_MARKER, MAX_HISTORY_SEGMENT,
};

const MAX_CHECKPOINT: usize = checkpoint_codec::LIMIT;
const APP_ID: i64 = 0x544f524a;
/// SQLite `user_version`: the save format, as `ARCHIVE_VERSION`.
const SAVE_FORMAT: i64 = crate::engine::ARCHIVE_VERSION as i64;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Base {
    save_id: String,
    archive: Archive,
}
#[derive(Serialize)]
struct BaseRef<'a> {
    save_id: &'a str,
    archive: &'a Archive,
}

/// Region record rows a checkpoint's transaction writes, and the rows it
/// keeps; it deletes every other row.
pub(crate) struct RegionWrite {
    rows: Vec<(u64, Vec<u8>)>,
    keep: BTreeSet<u64>,
}
impl RegionWrite {
    fn encode(checkpoint: &Checkpoint) -> Result<Self, Failure> {
        Ok(Self {
            rows: checkpoint
                .records
                .iter()
                .map(|(id, record)| Ok((id.0, region_frame(id.0, record)?)))
                .collect::<Result<_, Failure>>()?,
            keep: checkpoint.referenced().into_iter().map(|id| id.0).collect(),
        })
    }
}
fn read_region_row(
    conn: &Connection,
    id: tor_simulation::RecordId,
    content: Arc<tor_simulation::creatures::Content>,
) -> Result<Option<tor_simulation::RegionRecord>, Failure> {
    read_blob(
        conn,
        concat!(
            "SELECT ",
            bounded_blob!("frame", "?2"),
            " FROM regions WHERE record=?1"
        ),
        id.0 as i64,
        codec::MAX_REGION + FRAME_HEADER_LEN,
        |bytes| decode_region(bytes, id.0, content),
    )
}
/// Test witness for the exact current detached record; uses the production
/// bounded framing/CRC/schema/content decoder, never an alternate JSON reader.
#[cfg(test)]
pub(crate) fn test_read_region_record(
    path: &Path,
    id: tor_simulation::RecordId,
    content: Arc<tor_simulation::creatures::Content>,
) -> Result<Option<tor_simulation::RegionRecord>, Failure> {
    let conn = read_only_connection(path)?;
    read_region_row(&conn, id, content)
}

/// Authority for admitted authored inputs, shared without retaining the writer
/// or its checkpoints. Pending bytes are the same Arcs charged to queue capacity
/// and survive worker batch draining. A failed write leaves accepted live inputs
/// readable as pending; SaveStatus still reports failure and blocks admission.
#[derive(Debug, Default)]
struct InputOwnership {
    known: BTreeSet<u64>,
    pending: BTreeMap<u64, (u64, Arc<str>)>,
}
impl InputOwnership {
    fn admit(&mut self, sequence: u64, sources: &[(u64, Arc<str>)]) {
        for (id, input) in sources {
            self.known.insert(*id);
            self.pending.insert(*id, (sequence, input.clone()));
        }
    }
    fn committed(&mut self, sequence: u64, sources: &[(u64, Arc<str>)]) {
        for (id, _) in sources {
            // A later admission of this ID may still be queued or in flight.
            if self
                .pending
                .get(id)
                .is_some_and(|(owner, _)| *owner == sequence)
            {
                self.pending.remove(id);
            }
        }
    }
}

/// Reads admitted immutable input bytes, including pending and in-flight copies.
/// Only IDs never captured by this save may fall back to the compiled artifact.
/// Durable bytes are read with a separate connection and checked by the caller.
#[derive(Debug)]
pub(crate) struct SourceReader {
    path: PathBuf,
    conn: Option<Connection>,
    inputs: Arc<Mutex<InputOwnership>>,
}
impl SourceReader {
    pub(crate) fn independent(&self) -> Self {
        Self {
            path: self.path.clone(),
            conn: None,
            inputs: self.inputs.clone(),
        }
    }
    pub(crate) fn read(&mut self, region: u64) -> Result<Option<Arc<str>>, Failure> {
        {
            let inputs = self.inputs.lock().unwrap();
            if let Some((_, input)) = inputs.pending.get(&region) {
                return Ok(Some(input.clone()));
            }
            if !inputs.known.contains(&region) {
                return Ok(None);
            }
        }
        // Never hold input ownership while waiting for SQLite. A known ID
        // without pending bytes has committed, so absence is corruption.
        if self.conn.is_none() {
            self.conn = Some(read_only_connection(&self.path)?);
        }
        let decoded = read_blob(
            self.conn.as_ref().unwrap(),
            concat!(
                "SELECT ",
                bounded_blob!("source", "?2"),
                " FROM region_sources WHERE region=?1"
            ),
            region as i64,
            crate::scenario_package::MAX_REGION_BYTES as usize + FRAME_HEADER_LEN,
            |bytes| decode_source(bytes, region),
        )?;
        match decoded {
            Some(input) => Ok(Some(Arc::from(input))),
            None => Err(Failure::new(
                tor_protocol::ErrorCode::StorageFailure,
                &format!("The save's compiled region {region} is missing"),
            )),
        }
    }
}
/// Reads region rows on a connection of its own, opened on first use.
#[derive(Debug)]
pub(crate) struct RegionReader {
    content: Arc<tor_simulation::creatures::Content>,
    path: PathBuf,
    conn: Option<Connection>,
}
impl RegionReader {
    pub(crate) fn read(
        &mut self,
        id: tor_simulation::RecordId,
    ) -> Result<Option<tor_simulation::RegionRecord>, Failure> {
        if self.conn.is_none() {
            self.conn = Some(read_only_connection(&self.path)?);
        }
        read_region_row(self.conn.as_ref().unwrap(), id, self.content.clone())
    }
}
fn connection(path: &Path) -> Result<Connection, Failure> {
    let conn = Connection::open(path).or_storage()?;
    conn.busy_timeout(Duration::from_secs(2)).or_storage()?;
    conn.execute_batch(
        "PRAGMA trusted_schema=OFF; \
         PRAGMA journal_mode=DELETE; \
         PRAGMA synchronous=EXTRA; \
         PRAGMA temp_store=MEMORY; \
         PRAGMA cache_size=-8192;",
    )
    .or_storage()?;
    Ok(conn)
}
fn read_only_connection(path: &Path) -> Result<Connection, Failure> {
    let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .or_storage()?;
    conn.busy_timeout(Duration::from_secs(2)).or_storage()?;
    conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY;")
        .or_storage()?;
    Ok(conn)
}
/// Whether a record of `record` bytes, copying region files of `copied`
/// bytes, may join a queue already holding `pending`. The record itself must
/// fit. The files it copies may take it over the limit only in an empty
/// queue, which saving then drains at once: otherwise a command whose build
/// copies many large region files could never be saved.
fn fits_queue(pending: usize, record: usize, copied: usize, max: usize) -> bool {
    let with_record = pending.saturating_add(record);
    with_record <= max && (pending == 0 || with_record.saturating_add(copied) <= max)
}
use rusqlite::OptionalExtension;

#[cfg(test)]
fn encode_checkpoint(checkpoint: &DiskCheckpoint) -> Result<Vec<u8>, Failure> {
    if !checkpoint.record_expansion_within_limit().or_storage()? {
        return Err(storage_failure());
    }
    let frame = vec![0; FRAME_HEADER_LEN];
    let (mut frame, raw_len) =
        checkpoint_codec::write_json_classified(checkpoint, frame).or_storage()?;
    codec::seal_checkpoint(
        &mut frame,
        raw_len,
        checkpoint.sequence,
        &checkpoint.save_id,
    );
    Ok(frame)
}

#[derive(Debug)]
struct Pending {
    attachment: Option<AttachmentWrite>,
    regions: Vec<(u64, Vec<u8>)>,
    sequence: u64,
    bytes: Vec<u8>,
    /// Region files the record's command built regions from, not yet in
    /// the save; written in the same transaction as the record.
    sources: Vec<(u64, Arc<str>)>,
    queued: Instant,
}
/// Only an explicit encoder capacity bound defers optional checkpointing.
/// Other serialization, region and commit failures retain the existing retry path.
#[derive(Clone, Copy, Debug)]
enum SaveFailure {
    CheckpointCapacity { sequence: u64 },
    Retryable,
}

#[cfg(test)]
pub(crate) fn uncompact_history_for_test(conn: &Connection) {
    let base_bytes: Vec<u8> = conn
        .query_row("SELECT frame FROM journal WHERE sequence=0", [], |r| {
            r.get(0)
        })
        .unwrap();
    let base: Base = strict(&decode_base(&base_bytes).unwrap()).unwrap();
    let segments: Vec<(i64, i64, Vec<u8>)> = conn
        .prepare("SELECT first_seq, last_seq, payload FROM history ORDER BY first_seq")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    conn.execute_batch("BEGIN;").unwrap();
    for (first, last, payload) in segments {
        let (buf, ranges) =
            decode_history_segment(&payload, first as u64, last as u64, &base.save_id).unwrap();
        for (offset, (kind, range)) in ranges.into_iter().enumerate() {
            let seq = first as u64 + offset as u64;
            let frame = codec::encode_journal_raw(kind, seq, &base.save_id, &buf[range]).unwrap();
            conn.execute(
                "INSERT INTO journal(sequence, frame) VALUES (?1, ?2)",
                params![seq as i64, frame],
            )
            .unwrap();
        }
    }
    conn.execute_batch("DELETE FROM history; DELETE FROM checkpoint; COMMIT;")
        .unwrap();
}

/// The stored checkpoint's sequence and raw JSON, through the production
/// frame decoder bound to the save's identity.
#[cfg(test)]
pub(crate) fn read_checkpoint_json_for_test(conn: &Connection) -> (u64, Vec<u8>) {
    let save_id = read_base(conn).unwrap().save_id;
    let (sequence, payload): (i64, Vec<u8>) = conn
        .query_row(
            "SELECT sequence,payload FROM checkpoint WHERE slot=1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    let sequence = sequence as u64;
    (
        sequence,
        codec::decode_checkpoint(&payload, sequence, &save_id).unwrap(),
    )
}
#[cfg(test)]
pub(crate) fn read_source_for_test(conn: &Connection, region: u64) -> String {
    let bytes: Vec<u8> = conn
        .query_row(
            "SELECT source FROM region_sources WHERE region=?1",
            [region as i64],
            |r| r.get(0),
        )
        .unwrap();
    decode_source(&bytes, region).unwrap()
}

#[cfg(test)]
pub(crate) fn write_source_for_test(conn: &Connection, region: u64, text: &str) {
    let encoded = encode_source(region, text).unwrap();
    conn.execute(
        "UPDATE region_sources SET source=?1 WHERE region=?2",
        params![encoded, region as i64],
    )
    .unwrap();
}

#[cfg(test)]
#[path = "storage_checkpoint_failure_tests.rs"]
mod checkpoint_failure_tests;

#[derive(Debug)]
struct State {
    appended: BTreeSet<tor_simulation::RecordId>,
    pending: VecDeque<Pending>,
    checkpoint: Option<(u64, Checkpoint)>,
    last_checkpoint_requested: u64,
    status: SaveStatus,
    oldest: Option<Instant>,
    last_activity: Instant,
    force: u64,
    closing: bool,
    /// After a checkpoint commits: the records on disk, and the identity
    /// watermark at its capture. Taken by the engine.
    written: Option<(BTreeSet<tor_simulation::RecordId>, tor_simulation::RecordId)>,
}
#[cfg(test)]
type WritePause = (std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>);

#[derive(Debug)]
struct Shared {
    state: Mutex<State>,
    /// This run's entry key, persisted before the first commit that needs it.
    entry_key: Mutex<Option<(u64, [u8; KEY_LEN])>>,
    #[cfg(test)]
    checkpoint_test: checkpoint_failure_tests::CheckpointTest,
    #[cfg(test)]
    write_pause: Mutex<Option<WritePause>>,
    inputs: Arc<Mutex<InputOwnership>>,
    /// Wakes the writer: new work it must schedule, a flush or shutdown.
    wake: Condvar,
    /// Wakes flush waiters after each written or failed batch.
    durable: Condvar,
    /// Writer wake-ups the producer has issued, for tests of wake economy.
    #[cfg(test)]
    wakes: std::sync::atomic::AtomicUsize,
    policy: SavePolicy,
    save_id: String,
}
#[derive(Debug)]
struct Owner {
    content: Arc<tor_simulation::creatures::Content>,
    shared: Arc<Shared>,
    /// Serializes producers without blocking worker progress or status readers.
    admission: Mutex<()>,
    thread: Mutex<Option<JoinHandle<()>>>,
    save_id: String,
    path: PathBuf,
    reader: Mutex<Option<Connection>>,
}
#[derive(Clone, Debug)]
pub(crate) struct Store(Arc<Owner>);
impl Store {
    pub(crate) fn save_id(&self) -> &str {
        &self.0.save_id
    }
    /// Hold the next real batch before SQLite starts its own busy timeout.
    /// The writer is store-local, and dropping the resume sender releases it
    /// with a retryable failure if a test assertion panics.
    #[cfg(test)]
    pub(crate) fn pause_next_write(
        &self,
    ) -> (std::sync::mpsc::Receiver<()>, std::sync::mpsc::Sender<()>) {
        let (entered, entered_rx) = std::sync::mpsc::channel();
        let (resume_tx, resume) = std::sync::mpsc::channel();
        let mut slot = self.0.shared.write_pause.lock().unwrap();
        assert!(slot.is_none(), "write pause already armed");
        *slot = Some((entered, resume));
        (entered_rx, resume_tx)
    }

    /// Open a save, or create it from `initial`: the archive, and the region
    /// files its regions so far were built from. Also returns the regions
    /// whose files the save holds.
    pub(crate) fn open(
        path: &Path,
        initial: impl FnOnce() -> Result<(Archive, Vec<(u64, Arc<str>)>, Vec<(u64, Vec<u8>)>), Failure>,
        policy: SavePolicy,
        lock: Arc<JournalLock>,
    ) -> Result<(Self, Archive, Option<DiskCheckpoint>, BTreeSet<u64>), Failure> {
        policy.validate()?;
        let mut entry_key = None;
        let (conn, archive, save_id, sequence, checkpoint, saved) = if path.exists() {
            let (conn, mut archive, save_id, sequence, checkpoint, saved) = load(path)?;
            // Written before the first commit, so a rejected save is untouched.
            entry_key = Some(archive.entry_keys.rekey(archive.records.len() as u64));
            (conn, archive, save_id, sequence, checkpoint, saved)
        } else {
            let (initial, sources, records) = initial()?;
            attachments::preflight_initial(&initial.records)?;
            // Every creation route, including detached profiling fixtures, pins
            // the same immutable input closure before the database is opened.
            let sources = if let Some(package) = &initial.scenario.package {
                package.initial_region_inputs(sources)?
            } else {
                sources
            };
            let mut conn = connection(path)?;
            // Reclaim pages freed by checkpoint rotation and region GC automatically
            // on commit without running a blocking full-database VACUUM.
            conn.execute_batch("PRAGMA auto_vacuum=FULL;")
                .or_storage()?;
            let save_id = uuid::Uuid::new_v4().to_string();
            let mut base = initial.clone();
            base.records.clear();
            let bytes = encode_base(&BaseRef {
                save_id: &save_id,
                archive: &base,
            })?;
            let tx = conn.transaction().or_storage()?;
            tx.execute_batch(&format!(
                "PRAGMA application_id={APP_ID};
                 PRAGMA user_version={SAVE_FORMAT};
                 CREATE TABLE journal(sequence INTEGER PRIMARY KEY,frame BLOB NOT NULL) STRICT;
                 CREATE TABLE history(
                     first_seq INTEGER PRIMARY KEY,
                     last_seq INTEGER NOT NULL,
                     payload BLOB NOT NULL
                 ) STRICT;
                 CREATE TABLE checkpoint(
                     slot INTEGER PRIMARY KEY CHECK(slot=1),
                     sequence INTEGER NOT NULL,
                     payload BLOB NOT NULL
                 ) STRICT;
                 CREATE TABLE regions(record INTEGER PRIMARY KEY,frame BLOB NOT NULL) STRICT;
                 CREATE TABLE package(
                     slot INTEGER PRIMARY KEY CHECK(slot=1),
                     payload BLOB NOT NULL
                 ) STRICT;
                 CREATE TABLE region_sources(region INTEGER PRIMARY KEY,source BLOB NOT NULL) STRICT;
                 CREATE TABLE attachments(entry TEXT PRIMARY KEY,bytes BLOB NOT NULL) STRICT;
                 CREATE TABLE entry_keys(first_record INTEGER PRIMARY KEY,key BLOB NOT NULL) STRICT;"
            ))
            .or_storage()?;
            {
                let mut insert_journal = tx
                    .prepare_cached("INSERT INTO journal VALUES (?1,?2)")
                    .or_storage()?;
                insert_journal.execute(params![0i64, bytes]).or_storage()?;
                if let Some(package) = &initial.scenario.package {
                    let encoded = encode_package(&schema::scenario::encode_index(&package.index)?)?;
                    tx.prepare_cached("INSERT INTO package VALUES (1,?1)")
                        .and_then(|mut statement| statement.execute([encoded]))
                        .or_storage()?;
                }
                write_entry_keys(&tx, initial.entry_keys.rows())?;
                write_sources(&tx, &sources)?;
                write_region_rows(&tx, &records)?;
                for (index, record) in initial.records.iter().enumerate() {
                    let attachment = attachments::from_record(record)?;
                    attachments::write(&tx, attachment.as_ref())?;
                    let seq = index as u64 + 1;
                    let bytes = crate::entry_ids::with_references(
                        &initial.entry_keys,
                        index as u64,
                        || encode_journal(KIND_RECORD, seq, &save_id, record),
                    )?;
                    insert_journal
                        .execute(params![seq as i64, bytes])
                        .or_storage()?;
                }
            }
            tx.commit().or_storage()?;
            let sequence = initial.records.len() as u64;
            let saved = sources.iter().map(|(region, _)| *region).collect();
            (conn, initial, save_id, sequence, None, saved)
        };
        let checkpoint_sequence = checkpoint.as_ref().map(|c| c.sequence).unwrap_or(0);
        let appended = conn
            .prepare("SELECT record FROM regions ORDER BY record")
            .and_then(|mut statement| {
                statement
                    .query_map([], |row| row.get::<_, i64>(0))?
                    .collect::<Result<Vec<_>, _>>()
            })
            .map_err(saved_row_failure)?
            .into_iter()
            .map(|id| {
                if id > 0 {
                    Ok(tor_simulation::RecordId(id as u64))
                } else {
                    Err(invalid_archive())
                }
            })
            .collect::<Result<_, Failure>>()?;
        let content = archive.scenario.content()?;
        let shared = Arc::new(Shared {
            #[cfg(test)]
            checkpoint_test: checkpoint_failure_tests::CheckpointTest::default(),
            #[cfg(test)]
            write_pause: Mutex::new(None),
            inputs: Arc::new(Mutex::new(InputOwnership {
                known: saved.clone(),
                pending: BTreeMap::new(),
            })),
            save_id: save_id.clone(),
            entry_key: Mutex::new(entry_key),
            policy,
            wake: Condvar::new(),
            durable: Condvar::new(),
            #[cfg(test)]
            wakes: std::sync::atomic::AtomicUsize::new(0),
            state: Mutex::new(State {
                appended,
                pending: VecDeque::new(),
                checkpoint: None,
                last_checkpoint_requested: checkpoint_sequence,
                status: SaveStatus {
                    checkpoint_sequence,
                    accepted_sequence: sequence,
                    durable_sequence: sequence,
                    ..SaveStatus::default()
                },
                oldest: None,
                last_activity: Instant::now(),
                force: sequence,
                closing: false,
                written: None,
            }),
        });
        let worker = shared.clone();
        let owned = path.to_owned();
        let path = path.to_owned();
        let thread = std::thread::Builder::new()
            .name("save-journal".into())
            .spawn(move || {
                let _lock = lock;
                run_worker(worker, conn, path);
            })
            .or_storage()?;
        Ok((
            Self(Arc::new(Owner {
                content,
                shared,
                admission: Mutex::new(()),
                thread: Mutex::new(Some(thread)),
                save_id,
                path: owned,
                reader: Mutex::new(None),
            })),
            archive,
            checkpoint,
            saved,
        ))
    }
    /// `references` are the save's entry keys and this record's position, so
    /// its references to recent entries are stored as offsets.
    pub(crate) fn enqueue_regions(
        &self,
        record: &Record,
        references: (&EntryKeys, u64),
        sources: Vec<(u64, Arc<str>)>,
        made: &[(
            tor_simulation::RecordId,
            tor_world::Shared<tor_simulation::RegionRecord>,
        )],
        admit_checkpoint: bool,
        capture: impl FnOnce() -> Checkpoint,
    ) -> Result<usize, Failure> {
        let rows = made
            .iter()
            .map(|(id, record)| Ok((id.0, region_frame(id.0, record)?)))
            .collect::<Result<Vec<_>, Failure>>()?;
        let attachment = attachments::from_record(record)?;
        let (keys, position) = references;
        self.push_with_history_admission(
            |sequence| {
                crate::entry_ids::with_references(keys, position, || {
                    encode_journal(KIND_RECORD, sequence, &self.0.save_id, record)
                })
            },
            sources,
            rows,
            Some(capture),
            (admit_checkpoint, attachment),
        )
    }
    fn push<T: Serialize>(
        &self,
        kind: u8,
        record: &T,
        sources: Vec<(u64, Arc<str>)>,
        regions: Vec<(u64, Vec<u8>)>,
        capture: Option<impl FnOnce() -> Checkpoint>,
    ) -> Result<usize, Failure> {
        self.push_with_history_admission(
            self.journal_frame(kind, record),
            sources,
            regions,
            capture,
            (false, None),
        )
    }
    /// Encodes `record` (or the wizard marker) as the journal frame for the
    /// sequence admission assigns.
    fn journal_frame<'a, T: Serialize>(
        &'a self,
        kind: u8,
        record: &'a T,
    ) -> impl FnOnce(u64) -> Result<Vec<u8>, Failure> + 'a {
        move |sequence| {
            if kind == KIND_WIZARD_MARKER {
                encode_journal(KIND_WIZARD_MARKER, sequence, &self.0.save_id, &true)
            } else {
                encode_journal(kind, sequence, &self.0.save_id, record)
            }
        }
    }
    /// `encode` produces the journal frame for the assigned sequence.
    fn push_with_history_admission(
        &self,
        encode: impl FnOnce(u64) -> Result<Vec<u8>, Failure>,
        sources: Vec<(u64, Arc<str>)>,
        regions: Vec<(u64, Vec<u8>)>,
        capture: Option<impl FnOnce() -> Checkpoint>,
        admission: (bool, Option<AttachmentWrite>),
    ) -> Result<usize, Failure> {
        let (admit_checkpoint, attachment) = admission;
        let _admission = self.0.admission.lock().unwrap();
        let shared = &self.0.shared;
        let s = shared.state.lock().unwrap();
        if s.status.error.is_some() || s.closing {
            return Err(storage_failure());
        }
        let sequence = s
            .status
            .accepted_sequence
            .checked_add(1)
            .filter(|v| *v <= i64::MAX as u64)
            .ok_or_else(storage_failure)?;
        let needs_checkpoint = shared.policy.checkpoint_interval > 0
            && sequence.saturating_sub(s.last_checkpoint_requested)
                >= shared.policy.checkpoint_interval;
        drop(s);
        // The producer gate preserves sequence and checkpoint ordering while
        // encoding and capture run outside the worker's shared status lock.
        let bytes = encode(sequence)?;
        let copied = sources.iter().map(|(_, text)| text.len()).sum::<usize>()
            + regions.iter().map(|(_, frame)| frame.len()).sum::<usize>();
        let attachment_bytes = attachment.as_ref().map_or(0, |(_, bytes)| bytes.len());
        let mandatory_bytes = bytes
            .len()
            .checked_add(attachment_bytes)
            .ok_or_else(storage_failure)?;
        let len = mandatory_bytes + copied;
        Self::check_admission(
            &mut shared.state.lock().unwrap(),
            shared,
            mandatory_bytes,
            copied,
        )?;
        let checkpoint = if needs_checkpoint || admit_checkpoint {
            capture.map(|capture| capture())
        } else {
            None
        };
        if admit_checkpoint {
            let checkpoint = checkpoint.as_ref().ok_or_else(storage_failure)?;
            // Same exact raw+compressed storage envelope, under the producer
            // gate with the actual sequence, before acceptance/publication.
            admit_history_checkpoint(&checkpoint.encode(&self.0.save_id, sequence))?;
            for record in checkpoint.records.values() {
                admit_region_record(record)?;
            }
        }
        // Admission between scheduled checkpoints must not change checkpoint
        // cadence or enqueue an additional periodic checkpoint.
        let checkpoint = if needs_checkpoint { checkpoint } else { None };
        let mut s = shared.state.lock().unwrap();
        // A worker failure or shutdown during preparation must reject without
        // publishing the prepared record or checkpoint.
        Self::check_admission(&mut s, shared, mandatory_bytes, copied)?;
        debug_assert_eq!(s.status.accepted_sequence.checked_add(1), Some(sequence));
        if let Some(checkpoint) = checkpoint {
            s.checkpoint = Some((sequence, checkpoint));
            s.last_checkpoint_requested = sequence;
        }
        let now = Instant::now();
        // Writer lock order is State then InputOwnership. Readers acquire only
        // InputOwnership, briefly, and never acquire State or perform I/O there.
        shared.inputs.lock().unwrap().admit(sequence, &sources);
        let first = s.pending.is_empty();
        s.pending.push_back(Pending {
            attachment,
            regions,
            sequence,
            bytes,
            sources,
            queued: now,
        });
        s.status.accepted_sequence = sequence;
        s.status.pending_bytes += len;
        let oldest = *s.oldest.get_or_insert(now);
        s.last_activity = now;
        // The writer waits without a deadline only for an empty queue, and
        // otherwise sleeps until its batch falls due. Waking it costs a
        // syscall per record, so wake it only when that schedule changes: for
        // the first pending record, or when this record makes the batch due.
        if first
            || shared.policy.due(
                now.saturating_duration_since(oldest),
                Duration::ZERO,
                s.status.pending_bytes,
                s.force > s.status.durable_sequence,
            )
        {
            Self::wake_writer(shared);
        }
        Ok(len)
    }
    fn wake_writer(shared: &Shared) {
        #[cfg(test)]
        shared
            .wakes
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        shared.wake.notify_one();
    }
    fn check_admission(
        state: &mut State,
        shared: &Shared,
        frame_bytes: usize,
        copied_bytes: usize,
    ) -> Result<(), Failure> {
        if state.status.error.is_some() || state.closing {
            return Err(storage_failure());
        }
        if !fits_queue(
            state.status.pending_bytes,
            frame_bytes,
            copied_bytes,
            shared.policy.max_pending_bytes,
        ) {
            state.force = state.status.accepted_sequence;
            shared.wake.notify_one();
            return Err(Failure::new(
                tor_protocol::ErrorCode::StorageFailure,
                "Save queue is full; wait for saving to finish before retrying",
            ));
        }
        Ok(())
    }
    /// The records on disk after the latest committed checkpoint, once.
    pub(crate) fn take_written(
        &self,
    ) -> Option<(BTreeSet<tor_simulation::RecordId>, tor_simulation::RecordId)> {
        self.0.shared.state.lock().unwrap().written.take()
    }

    pub(crate) fn take_appended(&self) -> BTreeSet<tor_simulation::RecordId> {
        std::mem::take(&mut self.0.shared.state.lock().unwrap().appended)
    }
    /// Read a region record row, on its own connection so the engine never
    /// waits on the worker's lock beyond SQLite's busy timeout.
    pub(crate) fn read_region(
        &self,
        id: tor_simulation::RecordId,
    ) -> Result<Option<tor_simulation::RegionRecord>, Failure> {
        let mut reader = self.0.reader.lock().unwrap();
        if reader.is_none() {
            *reader = Some(read_only_connection(&self.0.path)?);
        }
        read_region_row(reader.as_ref().unwrap(), id, self.0.content.clone())
    }
    /// A reader of the save's region file copies, on a connection of its own.
    pub(crate) fn source_reader(&self) -> SourceReader {
        SourceReader {
            path: self.0.path.clone(),
            conn: None,
            inputs: self.0.shared.inputs.clone(),
        }
    }
    /// Whether both handles are the same open save.
    pub(crate) fn same(&self, other: &Store) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    /// A reader of region rows with its own connection, for another thread.
    pub(crate) fn region_reader(&self) -> RegionReader {
        RegionReader {
            content: self.0.content.clone(),
            path: self.0.path.clone(),
            conn: None,
        }
    }
    pub(crate) fn wizard(&self) -> Result<(), Failure> {
        self.push(2, &(), Vec::new(), Vec::new(), None::<fn() -> Checkpoint>)?;
        Ok(())
    }
    pub(crate) fn status(&self) -> SaveStatus {
        let s = self.0.shared.state.lock().unwrap();
        let mut status = s.status.clone();
        let age = s.oldest.map(|t| t.elapsed()).unwrap_or_default();
        status.unsaved_age_ms = age.as_millis().min(u128::from(u64::MAX)) as u64;
        status.overdue = s.oldest.is_some() && age >= self.0.shared.policy.max_unsaved_age;
        status
    }
    pub(crate) fn request_flush(&self) -> u64 {
        let mut s = self.0.shared.state.lock().unwrap();
        s.force = s.status.accepted_sequence;
        s.status.error = None;
        self.0.shared.wake.notify_one();
        s.force
    }
    pub(crate) fn flush(&self) -> Result<(), Failure> {
        let target = self.request_flush();
        let shared = &self.0.shared;
        let mut s = shared.state.lock().unwrap();
        while s.status.durable_sequence < target {
            if s.status.error.is_some() {
                return Err(storage_failure());
            }
            s = shared.durable.wait(s).unwrap();
        }
        Ok(())
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        {
            let mut s = self.shared.state.lock().unwrap();
            s.closing = true;
            s.force = s.status.accepted_sequence;
            self.shared.wake.notify_one();
        }
        if let Some(thread) = self.thread.lock().unwrap().take() {
            let _ = thread.join();
        }
    }
}
#[cfg(test)]
#[path = "storage_tests.rs"]
mod tests;

#[cfg(test)]
mod writer_wake_tests {
    use super::*;
    use crate::engine::{Engine, Scenario};
    use std::sync::atomic::Ordering::Relaxed;

    fn open(policy: SavePolicy) -> (tempfile::TempDir, Engine) {
        let directory = tempfile::tempdir().unwrap();
        let engine = Engine::open_with_policy(
            directory.path().join("wake.db"),
            Scenario::two_room(42),
            policy,
        )
        .unwrap();
        (directory, engine)
    }

    fn append(store: &Store) {
        store
            .push_with_history_admission(
                store.journal_frame(2, &()),
                vec![],
                vec![],
                None::<fn() -> Checkpoint>,
                (false, None),
            )
            .unwrap();
    }

    fn wakes(store: &Store) -> usize {
        store.0.shared.wakes.load(Relaxed)
    }

    #[test]
    fn appends_wake_the_writer_only_when_its_schedule_changes() {
        // Not due for a minute: only the first pending record needs the writer.
        let (_directory, engine) = open(SavePolicy {
            checkpoint_interval: 0,
            target_interval: Duration::from_secs(60),
            max_unsaved_age: Duration::from_secs(120),
            idle_interval: Duration::from_secs(60),
            ..SavePolicy::default()
        });
        let store = engine.flush_handle().unwrap();
        store.flush().unwrap();
        let before = wakes(&store);
        for _ in 0..3 {
            append(&store);
        }
        assert_eq!(
            wakes(&store) - before,
            1,
            "only the first pending record wakes the writer"
        );
        // A flush still writes the records that never woke it.
        store.flush().unwrap();
        let status = store.status();
        assert_eq!(status.durable_sequence, status.accepted_sequence);
    }

    #[test]
    fn an_append_that_makes_the_batch_due_wakes_the_writer() {
        // Size the budget so one record is below the writer's three-quarter
        // byte threshold and a second reaches it, long before any timed write.
        let frame = {
            let (_directory, engine) = open(SavePolicy::default());
            let store = engine.flush_handle().unwrap();
            let frame = store.journal_frame(2, &())(1).unwrap().len();
            frame
        };
        let budget = frame * 8 / 3;
        assert!(frame < budget * 3 / 4 && 2 * frame >= budget * 3 / 4);
        let (_directory, engine) = open(SavePolicy {
            checkpoint_interval: 0,
            target_interval: Duration::from_secs(60),
            max_unsaved_age: Duration::from_secs(120),
            idle_interval: Duration::from_secs(60),
            max_pending_bytes: budget,
        });
        let store = engine.flush_handle().unwrap();
        store.flush().unwrap();
        let before = wakes(&store);
        append(&store);
        append(&store);
        assert_eq!(
            wakes(&store) - before,
            2,
            "the second record made the batch due"
        );
        let deadline = Instant::now() + Duration::from_secs(10);
        while store.status().durable_sequence < store.status().accepted_sequence {
            assert!(Instant::now() < deadline, "the due batch was never written");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn continuous_play_is_saved_before_its_records_become_overdue() {
        // A record every few milliseconds never leaves the quiet interval, as
        // with a bot or autonomous monsters. The writer must not wait for the
        // maximum age: by then the session already holds play.
        let max = Duration::from_secs(6);
        let (_directory, engine) = open(SavePolicy {
            checkpoint_interval: 0,
            target_interval: Duration::from_millis(100),
            max_unsaved_age: max,
            idle_interval: max,
            ..SavePolicy::default()
        });
        let store = engine.flush_handle().unwrap();
        store.flush().unwrap();
        let saved = store.status().durable_sequence;
        let started = Instant::now();
        append(&store);
        let first = store.status().accepted_sequence;
        while store.status().durable_sequence < first {
            assert!(!store.status().overdue, "continuous records became overdue");
            assert!(started.elapsed() < 2 * max, "the batch was never written");
            append(&store);
            std::thread::sleep(Duration::from_millis(5));
        }
        // A small batch commits within milliseconds, so the overdue window
        // above is easily missed; what matters is when the write ran. A real
        // batch takes long enough to hold play for most of that window.
        let waited = started.elapsed();
        assert!(
            waited < max,
            "continuous records waited {waited:?} for a write; play is held at {max:?}"
        );
        assert!(store.status().durable_sequence > saved);
    }

    #[test]
    fn records_that_did_not_wake_the_writer_still_become_durable_on_schedule() {
        let (_directory, engine) = open(SavePolicy {
            checkpoint_interval: 0,
            target_interval: Duration::from_millis(20),
            max_unsaved_age: Duration::from_millis(200),
            idle_interval: Duration::ZERO,
            ..SavePolicy::default()
        });
        let store = engine.flush_handle().unwrap();
        store.flush().unwrap();
        for _ in 0..3 {
            append(&store);
        }
        let target = store.status().accepted_sequence;
        let deadline = Instant::now() + Duration::from_secs(10);
        // No flush: the writer's own deadline must save every record.
        while store.status().durable_sequence < target {
            assert!(
                Instant::now() < deadline,
                "unwoken records were never written"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[cfg(test)]
mod historical_admission_guard_tests {
    use super::*;
    use crate::engine::{Engine, Scenario};
    #[test]
    fn no_history_change_does_not_capture_or_encode_between_checkpoint_intervals() {
        let directory = tempfile::tempdir().unwrap();
        let engine = Engine::open_with_policy(
            directory.path().join("no-history.db"),
            Scenario::two_room(42),
            SavePolicy {
                checkpoint_interval: 0,
                ..SavePolicy::default()
            },
        )
        .unwrap();
        let store = engine.flush_handle().unwrap();
        HISTORY_ADMISSION_TEST_LIMIT.with(|limit| limit.set(Some(0)));
        let result = store.push_with_history_admission(
            store.journal_frame(2, &()),
            vec![],
            vec![],
            Some(|| -> Checkpoint { panic!("unchanged history must not capture a checkpoint") }),
            (false, None),
        );
        HISTORY_ADMISSION_TEST_LIMIT.with(|limit| limit.set(None));
        assert!(result.is_ok());
        store.flush().unwrap();
    }
    #[test]
    fn changed_history_capacity_failure_does_not_accept_or_publish_between_intervals() {
        let directory = tempfile::tempdir().unwrap();
        let engine = Engine::open_with_policy(
            directory.path().join("history-capacity.db"),
            Scenario::two_room(42),
            SavePolicy {
                checkpoint_interval: 0,
                ..SavePolicy::default()
            },
        )
        .unwrap();
        let store = engine.flush_handle().unwrap();
        let status = store.status();
        let before = engine.state(tor_protocol::ActorId(1)).unwrap();
        let captures = std::cell::Cell::new(0);
        // Deliberate test-only capacity injection through the exact production
        // encoder path; large-lawful-envelope controls are a separate cohort.
        HISTORY_ADMISSION_TEST_LIMIT.with(|limit| limit.set(Some(0)));
        let result = store.push_with_history_admission(
            store.journal_frame(2, &()),
            vec![],
            vec![],
            Some(|| {
                captures.set(captures.get() + 1);
                Checkpoint::capture(&engine)
            }),
            (true, None),
        );
        HISTORY_ADMISSION_TEST_LIMIT.with(|limit| limit.set(None));
        assert_eq!(
            result.unwrap_err().code,
            tor_protocol::ErrorCode::StorageFailure
        );
        assert_eq!(captures.get(), 1);
        let after = store.status();
        assert_eq!(after.accepted_sequence, status.accepted_sequence);
        assert_eq!(after.pending_bytes, status.pending_bytes);
        assert_eq!(after.checkpoint_sequence, status.checkpoint_sequence);
        assert_eq!(engine.state(tor_protocol::ActorId(1)).unwrap(), before);
    }
}
