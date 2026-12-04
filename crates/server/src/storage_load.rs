//! Opening a save: integrity checks, the selected checkpoint and the
//! retained journal records.
use super::*;

pub(super) fn read_checkpoint(
    conn: &Connection,
    save_id: &str,
) -> Result<Option<DiskCheckpoint>, Failure> {
    let count: i64 = conn
        .query_row("SELECT count(*) FROM checkpoint", [], |r| r.get(0))
        .or_invalid()?;
    if count == 0 {
        return Ok(None);
    }
    if count != 1 {
        return Err(invalid_archive());
    }
    let (sequence, decoded): (i64, Result<Vec<u8>, Failure>) = conn
        .query_row(
            "SELECT sequence,CASE WHEN typeof(payload)='blob' AND octet_length(payload)<=?1 THEN payload END \
             FROM checkpoint WHERE slot=1",
            [(MAX_CHECKPOINT + FRAME_HEADER_LEN) as i64],
            |r| {
                let sequence: i64 = r.get(0)?;
                let bytes = saved_blob(r, 1, MAX_CHECKPOINT + FRAME_HEADER_LEN)?;
                let decoded = match u64::try_from(sequence) {
                    Ok(sequence) if sequence > 0 => {
                        codec::decode_checkpoint(bytes, sequence, save_id)
                    }
                    _ => Err(invalid_archive()),
                };
                Ok((sequence, decoded))
            },
        )
        .or_invalid()?;
    let decoded = decoded?;
    let checkpoint: DiskCheckpoint = strict(&decoded)?;
    if checkpoint.sequence != sequence as u64 {
        return Err(invalid_archive());
    }
    Ok(Some(checkpoint))
}

/// Read the current-format save's archive as JSON for trusted offline diagnostics.
///
/// This checks the storage frames and selected checkpoint while loading retained
/// records. It does not run the engine's deterministic replay or eagerly read
/// every detached region. Use [`Engine::open`](crate::Engine::open) for gameplay
/// recovery. The physical frame version is independent of the logical save format.
pub fn inspect_save(path: impl AsRef<Path>) -> Result<serde_json::Value, Failure> {
    let (_, archive, _, _, _, _) = load(path.as_ref())?;
    serde_json::to_value(archive).or_invalid()
}
pub(super) type Loaded = (
    Connection,
    Archive,
    String,
    u64,
    Option<DiskCheckpoint>,
    BTreeSet<u64>,
);
pub(super) fn validate_sqlite_header(path: &Path) -> Result<(std::fs::File, u64), Failure> {
    // Refuse JSON and other formats without letting SQLite change the input.
    let mut file = std::fs::File::open(path).or_storage()?;
    let mut header = [0u8; 18];
    std::io::Read::read_exact(&mut file, &mut header).or_invalid()?;
    if &header[..16] != b"SQLite format 3\0" {
        return Err(invalid_archive());
    }
    let page_size = match u16::from_be_bytes([header[16], header[17]]) {
        1 => 65536u64,
        size => u64::from(size),
    };
    if !(512..=65536).contains(&page_size) || !page_size.is_power_of_two() {
        return Err(invalid_archive());
    }
    Ok((file, page_size))
}

pub(super) fn verify_database_integrity(
    conn: &Connection,
    file: &std::fs::File,
    page_size: u64,
) -> Result<(), Failure> {
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .or_invalid()?;
    let app: i64 = conn
        .query_row("PRAGMA application_id", [], |r| r.get(0))
        .or_invalid()?;
    if app == APP_ID && version != SAVE_FORMAT {
        return Err(Failure::new(
            tor_protocol::ErrorCode::InvalidArchive,
            &format!(
                "Unsupported or inconsistent game journal: save format {version}; this build requires save format {SAVE_FORMAT}."
            ),
        ));
    }
    // Region record rows aren't checked here, so opening a save doesn't read
    // the whole world; each row's checksum is checked when it's read.
    for table in [
        "journal",
        "history",
        "checkpoint",
        "package",
        "region_sources",
        "attachments",
        "entry_keys",
    ] {
        let result: String = conn
            .query_row(&format!("PRAGMA quick_check({table})"), [], |r| r.get(0))
            .or_invalid()?;
        if result != "ok" {
            return Err(invalid_archive());
        }
    }
    // SQLite must get the first opportunity to recover a hot rollback journal,
    // including a partially extended database page from an interrupted write.
    if app != APP_ID || file.metadata().or_storage()?.len() % page_size != 0 {
        return Err(invalid_archive());
    }
    Ok(())
}

pub(super) fn apply_journal_entry(
    conn: &Connection,
    archive: &mut Archive,
    kind: u8,
    payload: &[u8],
    attachment_bytes: &mut usize,
) -> Result<(), Failure> {
    match kind {
        KIND_RECORD => {
            let position = archive.records.len() as u64;
            let mut record: Record =
                crate::entry_ids::with_references(&archive.entry_keys, position, || {
                    strict(payload)
                })?;
            record.entry.id = archive.entry_keys.id(position);
            attachments::account_declared(&record, attachment_bytes)?;
            attachments::hydrate(conn, &mut record)?;
            if matches!(
                record.entry.content,
                crate::journal::JournalContent::Wizard { .. }
            ) && !archive.wizard_game
            {
                return Err(invalid_archive());
            }
            archive.records.push(record);
            Ok(())
        }
        KIND_WIZARD_MARKER => {
            if !strict::<bool>(payload)? {
                return Err(invalid_archive());
            }
            archive.wizard_game = true;
            Ok(())
        }
        _ => Err(invalid_archive()),
    }
}

/// The keys that derive each record's entry ID, in position order.
pub(super) fn read_entry_keys(conn: &Connection) -> Result<EntryKeys, Failure> {
    let mut statement = conn
        .prepare(concat!(
            "SELECT first_record,",
            bounded_blob!("key", "?1"),
            " FROM entry_keys ORDER BY first_record"
        ))
        .or_invalid()?;
    let rows = statement
        .query_map([KEY_LEN as i64], |row| {
            let first: i64 = row.get(0)?;
            let key = saved_blob(row, 1, KEY_LEN)?;
            Ok((first, <[u8; KEY_LEN]>::try_from(key).ok()))
        })
        .map_err(saved_row_failure)?
        .map(|row| match row.map_err(saved_row_failure)? {
            (first, Some(key)) => Ok((u64::try_from(first).or_invalid()?, key)),
            (_, None) => Err(invalid_archive()),
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    EntryKeys::from_rows(rows).ok_or_else(invalid_archive)
}

/// Sequence 0 (`TORB`) holds the save identity and initial archive base.
pub(super) fn read_base(conn: &Connection) -> Result<Base, Failure> {
    let max_frame = (MAX_PAYLOAD + FRAME_HEADER_LEN) as i64;
    let base: Base = conn
        .query_row(
            "SELECT CASE WHEN typeof(frame)='blob' AND octet_length(frame)<=?1 THEN frame END \
             FROM journal WHERE sequence=0",
            [max_frame],
            |row| {
                let bytes = saved_blob(row, 0, max_frame as usize)?;
                Ok(decode_base(bytes).and_then(|payload| strict::<Base>(&payload)))
            },
        )
        .or_invalid()??;
    if uuid::Uuid::parse_str(&base.save_id).is_err() || !base.archive.records.is_empty() {
        return Err(invalid_archive());
    }
    Ok(base)
}

pub(super) fn load_journal_records(
    conn: &Connection,
    base: Base,
    checkpoint_sequence: u64,
) -> Result<(Archive, String, u64, usize), Failure> {
    let max_frame = (MAX_PAYLOAD + FRAME_HEADER_LEN) as i64;
    let save_id = base.save_id;
    let mut archive = base.archive;
    archive.entry_keys = read_entry_keys(conn)?;
    let mut next = 1u64;
    let mut checkpoint_records = 0usize;
    let mut attachment_bytes = 0usize;

    // Stream compressed `TORH` history segments covering `1..=checkpoint_sequence`.
    let max_seg = (MAX_HISTORY_SEGMENT + FRAME_HEADER_LEN) as i64;
    {
        let mut statement = conn
            .prepare(
                "SELECT first_seq,last_seq,\
                 CASE WHEN typeof(payload)='blob' AND octet_length(payload)<=?1 THEN payload END \
                 FROM history ORDER BY first_seq",
            )
            .or_invalid()?;
        let mut rows = statement.query([max_seg]).or_invalid()?;
        while let Some(row) = rows.next().or_invalid()? {
            let first = u64::try_from(row.get::<_, i64>(0).or_invalid()?).or_invalid()?;
            let last = u64::try_from(row.get::<_, i64>(1).or_invalid()?).or_invalid()?;
            if first != next || last < first || last > checkpoint_sequence {
                return Err(invalid_archive());
            }
            let payload = saved_blob(row, 2, max_seg as usize).or_invalid()?;
            let (buffer, ranges) = decode_history_segment(payload, first, last, &save_id)?;
            for (kind, range) in ranges {
                apply_journal_entry(
                    conn,
                    &mut archive,
                    kind,
                    &buffer[range],
                    &mut attachment_bytes,
                )?;
                if kind == KIND_RECORD {
                    checkpoint_records += 1;
                }
                next = next.checked_add(1).ok_or_else(invalid_archive)?;
            }
        }
    }
    if next - 1 != checkpoint_sequence {
        return Err(invalid_archive());
    }

    // Stream remaining active journal rows (`sequence > checkpoint_sequence`).
    {
        let mut statement = conn
            .prepare(
                "SELECT sequence,octet_length(frame),\
                 CASE WHEN typeof(frame)='blob' AND octet_length(frame)<=?1 THEN frame END \
                 FROM journal WHERE sequence!=0 ORDER BY sequence",
            )
            .or_invalid()?;
        let mut rows = statement.query([max_frame]).or_invalid()?;
        while let Some(row) = rows.next().or_invalid()? {
            let sequence = u64::try_from(row.get::<_, i64>(0).or_invalid()?).or_invalid()?;
            let size = usize::try_from(row.get::<_, i64>(1).or_invalid()?).or_invalid()?;
            if sequence != next
                || !(FRAME_HEADER_LEN..=MAX_PAYLOAD + FRAME_HEADER_LEN).contains(&size)
            {
                return Err(invalid_archive());
            }
            let bytes = saved_blob(row, 2, max_frame as usize).or_invalid()?;
            let (kind, payload) = decode_journal(bytes, sequence, &save_id)?;
            apply_journal_entry(conn, &mut archive, kind, &payload, &mut attachment_bytes)?;
            next = next.checked_add(1).ok_or_else(invalid_archive)?;
        }
    }
    Ok((archive, save_id, next, checkpoint_records))
}

pub(super) fn load(path: &Path) -> Result<Loaded, Failure> {
    let (file, page_size) = validate_sqlite_header(path)?;
    let conn = connection(path).or_invalid()?;
    verify_database_integrity(&conn, &file, page_size)?;
    attachments::preflight_saved_size(&conn)?;
    let base = read_base(&conn)?;
    let checkpoint = read_checkpoint(&conn, &base.save_id)?;
    let checkpoint_sequence = checkpoint.as_ref().map(|c| c.sequence).unwrap_or(0);
    let (mut archive, save_id, next, checkpoint_records) =
        load_journal_records(&conn, base, checkpoint_sequence)?;
    if checkpoint.as_ref().is_some_and(|c| {
        c.save_id != save_id
            || c.sequence >= next
            || c.sequence == 0
            || c.record_count != checkpoint_records
    }) {
        return Err(invalid_archive());
    }
    attachments::validate_inventory(&conn, &archive.records)?;
    let saved = attach_package(&conn, &mut archive)?;
    Ok((conn, archive, save_id, next - 1, checkpoint, saved))
}

/// Read the optional single-row compressed `TORP` compiled package index.
pub(super) fn read_package_index(conn: &Connection) -> Result<Option<Vec<u8>>, Failure> {
    let count: i64 = conn
        .query_row("SELECT count(*) FROM package", [], |r| r.get(0))
        .or_invalid()?;
    if count == 0 {
        return Ok(None);
    }
    if count != 1 {
        return Err(invalid_archive());
    }
    let max_pkg = (crate::scenario_package::MAX_INDEX_BYTES as usize + FRAME_HEADER_LEN) as i64;
    let decoded: Result<Vec<u8>, Failure> = conn
        .query_row(
            "SELECT CASE WHEN typeof(payload)='blob' AND octet_length(payload)<=?1 THEN payload END \
             FROM package WHERE slot=1",
            [max_pkg],
            |row| {
                let bytes = saved_blob(row, 0, max_pkg as usize)?;
                #[cfg(test)]
                SAVED_BYTES_COPIED.with(|copied| copied.set(copied.get() + bytes.len()));
                Ok(decode_package(bytes).map(|cow| cow.into_owned()))
            },
        )
        .or_invalid()?;
    decoded.map(Some)
}

pub(super) fn attach_package(
    conn: &Connection,
    archive: &mut Archive,
) -> Result<BTreeSet<u64>, Failure> {
    let package_bytes = read_package_index(conn)?;
    let Some(package) = &mut archive.scenario.package else {
        let has_sources: bool = conn
            .query_row("SELECT EXISTS(SELECT 1 FROM region_sources)", [], |row| {
                row.get(0)
            })
            .or_invalid()?;
        return if package_bytes.is_none() && !has_sources {
            Ok(BTreeSet::new())
        } else {
            Err(invalid_archive())
        };
    };
    let bytes = package_bytes.ok_or_else(invalid_archive)?;
    let index = schema::scenario::decode_index(&bytes)?;
    // Only identities are read here; source text stays lazy. Validate each
    // identity before inserting rather than collecting an unbounded list.
    let mut sources = BTreeSet::new();
    let mut statement = conn
        .prepare("SELECT region FROM region_sources ORDER BY region LIMIT ?1")
        .or_invalid()?;
    let mut rows = statement
        .query([(crate::scenario_package::MAX_REGIONS + 1) as i64])
        .or_invalid()?;
    while let Some(row) = rows.next().or_invalid()? {
        let region = u64::try_from(row.get::<_, i64>(0).or_invalid()?).or_invalid()?;
        if sources.len() >= crate::scenario_package::MAX_REGIONS
            || index.region(region).is_none()
            || !sources.insert(region)
        {
            return Err(invalid_archive());
        }
    }
    let package = Arc::make_mut(package);
    package.index = Arc::new(index);
    package.sources = Default::default();
    Ok(sources)
}
