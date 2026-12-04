//! The single SQLite transaction that appends journal rows, installs a
//! checkpoint, packs covered rows into history and collects region rows.
use super::*;

/// Copy compiled region inputs into the save as compressed `TORS` frames.
/// Each is written once; a retry must match its exact decoded content.
pub(super) fn write_sources(tx: &Connection, sources: &[(u64, Arc<str>)]) -> Result<(), Failure> {
    if sources.is_empty() {
        return Ok(());
    }
    let max_source = crate::scenario_package::MAX_REGION_BYTES as usize + FRAME_HEADER_LEN;
    let mut rows = ImmutableRows::new(tx, "region_sources", "region", "source", max_source)?;
    for (region, text) in sources {
        let encoded = encode_source(*region, text)?;
        rows.put_matching(*region as i64, &encoded, |stored| {
            decode_source(stored, *region).is_ok_and(|decoded| decoded == text.as_ref())
        })?;
    }
    Ok(())
}
/// Persists the key this run derives new entry IDs from, replacing any key
/// at or after its position that no stored record used. Idempotent, so a
/// retry after an uncertain commit writes the same row again.
pub(super) fn write_pending_entry_key(
    conn: &mut Connection,
    (first, key): (u64, [u8; KEY_LEN]),
) -> Result<(), Failure> {
    let tx = conn.transaction().or_storage()?;
    tx.execute(
        "DELETE FROM entry_keys WHERE first_record>=?1",
        [first as i64],
    )
    .or_storage()?;
    write_entry_keys(&tx, &[(first, key)])?;
    tx.commit().or_storage()
}

/// Entry keys are only ever added; an existing row is never rewritten.
pub(super) fn write_entry_keys(
    tx: &Connection,
    rows: &[(u64, [u8; KEY_LEN])],
) -> Result<(), Failure> {
    let mut insert = tx
        .prepare_cached("INSERT INTO entry_keys(first_record,key) VALUES (?1,?2)")
        .or_storage()?;
    for (first, key) in rows {
        insert
            .execute(params![*first as i64, key.as_slice()])
            .or_storage()?;
    }
    Ok(())
}

pub(super) fn history_entry_matches(
    tx: &Connection,
    sequence: u64,
    expected_frame: &[u8],
    save_id: &str,
) -> Result<Option<bool>, Failure> {
    let max_seg = (MAX_HISTORY_SEGMENT + FRAME_HEADER_LEN) as i64;
    let row: Option<(i64, i64, Result<bool, Failure>)> = tx
        .prepare_cached(concat!(
            "SELECT first_seq,last_seq,",
            bounded_blob!("payload", "?2"),
            " FROM history WHERE first_seq<=?1 AND last_seq>=?1"
        ))
        .and_then(|mut statement| {
            statement
                .query_row(params![sequence as i64, max_seg], |r| {
                    let first: i64 = r.get(0)?;
                    let last: i64 = r.get(1)?;
                    let payload = saved_blob(r, 2, max_seg as usize)?;
                    let check = (|| {
                        let (exp_kind, exp_raw) =
                            decode_journal(expected_frame, sequence, save_id)?;
                        let (buf, ranges) =
                            decode_history_segment(payload, first as u64, last as u64, save_id)?;
                        let index = (sequence - first as u64) as usize;
                        let (kind, range) = ranges.get(index).ok_or_else(invalid_archive)?;
                        Ok(*kind == exp_kind && &buf[range.clone()] == exp_raw.as_ref())
                    })();
                    Ok((first, last, check))
                })
                .optional()
        })
        .map_err(saved_row_failure)?;
    match row {
        Some((_, _, res)) => res.map(Some),
        None => Ok(None),
    }
}
pub(super) fn append_journal_entries(
    tx: &Connection,
    entries: &[Pending],
    save_id: &str,
) -> Result<(), Failure> {
    if entries.is_empty() {
        return Ok(());
    }
    let max_history: i64 = tx
        .prepare_cached("SELECT coalesce(max(last_seq), 0) FROM history")
        .and_then(|mut statement| statement.query_row([], |row| row.get(0)))
        .or_storage()?;
    let mut journal = ImmutableRows::new(
        tx,
        "journal",
        "sequence",
        "frame",
        MAX_PAYLOAD + FRAME_HEADER_LEN,
    )?;
    for entry in entries {
        // A sequence at or below the newest history segment can only be an
        // uncertain-commit retry of a row already packed into `history`.
        if entry.sequence as i64 <= max_history {
            match history_entry_matches(tx, entry.sequence, &entry.bytes, save_id)? {
                Some(true) => continue,
                Some(false) => return Err(invalid_archive()),
                None => {}
            }
        }
        journal.put(entry.sequence as i64, &entry.bytes)?;
    }
    Ok(())
}
/// Pack all active journal rows `1..=sequence` into one compressed `TORH`
/// history segment, chunking cleanly if a single rotation would exceed the
/// segment byte ceiling.
pub(super) fn rotate_history(tx: &Connection, sequence: u64, save_id: &str) -> Result<(), Failure> {
    let max_frame = (MAX_PAYLOAD + FRAME_HEADER_LEN) as i64;
    let rows: Vec<(u64, u8, Vec<u8>)> = {
        let mut statement = tx
            .prepare_cached(concat!(
                "SELECT sequence,",
                bounded_blob!("frame", "?2"),
                " FROM journal WHERE sequence>0 AND sequence<=?1 ORDER BY sequence"
            ))
            .or_storage()?;
        let mapped = statement
            .query_map(params![sequence as i64, max_frame], |r| {
                let seq: i64 = r.get(0)?;
                let bytes = saved_blob(r, 1, max_frame as usize)?;
                Ok((seq, bytes.to_vec()))
            })
            .map_err(saved_row_failure)?;
        let mut out = Vec::new();
        for row in mapped {
            let (seq, frame) = row.map_err(saved_row_failure)?;
            let seq = u64::try_from(seq).or_invalid()?;
            let (kind, raw) = decode_journal(&frame, seq, save_id)?;
            out.push((seq, kind, raw.into_owned()));
        }
        out
    };
    if rows.is_empty() {
        return Ok(());
    }
    let max_history: u64 = u64::try_from(
        tx.prepare_cached("SELECT coalesce(max(last_seq), 0) FROM history")
            .and_then(|mut s| s.query_row([], |r| r.get::<_, i64>(0)))
            .or_storage()?,
    )
    .or_invalid()?;
    let mut insert = tx
        .prepare_cached("INSERT INTO history(first_seq,last_seq,payload) VALUES (?1,?2,?3)")
        .or_storage()?;
    let mut expected = max_history.checked_add(1).ok_or_else(invalid_archive)?;
    let mut flush = |chunk: &[(u64, u8, Vec<u8>)]| -> Result<(), Failure> {
        let (first, last) = (chunk[0].0, chunk[chunk.len() - 1].0);
        let refs: Vec<(u8, &[u8])> = chunk
            .iter()
            .map(|(_, kind, raw)| (*kind, raw.as_slice()))
            .collect();
        let segment = encode_history_segment(first, last, save_id, &refs)?;
        insert
            .execute(params![first as i64, last as i64, segment])
            .or_storage()?;
        Ok(())
    };
    let mut chunk_start = 0usize;
    let mut chunk_bytes = 0usize;
    for (index, (seq, _, payload)) in rows.iter().enumerate() {
        if *seq != expected {
            return Err(invalid_archive());
        }
        expected = expected.checked_add(1).ok_or_else(invalid_archive)?;
        let entry_bytes = 5 + payload.len();
        if chunk_bytes > 0 && chunk_bytes + entry_bytes > MAX_HISTORY_SEGMENT {
            flush(&rows[chunk_start..index])?;
            chunk_start = index;
            chunk_bytes = 0;
        }
        chunk_bytes += entry_bytes;
    }
    flush(&rows[chunk_start..])
}
pub(super) fn collect_unreferenced_regions(
    tx: &Connection,
    entries: &[Pending],
    keep: Option<&BTreeSet<u64>>,
) -> Result<(), Failure> {
    let mut entry_regions = BTreeSet::new();
    for entry in entries {
        for &(record, _) in &entry.regions {
            entry_regions.insert(record);
        }
    }
    let stored: Vec<i64> = tx
        .prepare_cached("SELECT record FROM regions")
        .and_then(|mut statement| {
            statement
                .query_map([], |r| r.get(0))?
                .collect::<Result<_, _>>()
        })
        .or_storage()?;
    let mut delete = tx
        .prepare_cached("DELETE FROM regions WHERE record=?1")
        .or_storage()?;
    for id in stored {
        let record = id as u64;
        if !keep.is_some_and(|keep| keep.contains(&record)) && !entry_regions.contains(&record) {
            delete.execute([id]).or_storage()?;
        }
    }
    Ok(())
}
pub(super) fn commit_batch(
    conn: &mut Connection,
    save_id: &str,
    entries: &[Pending],
    checkpoint: Option<(u64, &[u8])>,
    regions: Option<&RegionWrite>,
    mut fault: impl FnMut(&Connection, &str) -> Result<(), Failure>,
) -> Result<(), Failure> {
    let tx = conn.transaction().or_storage()?;
    for entry in entries {
        attachments::write(&tx, entry.attachment.as_ref())?;
        write_sources(&tx, &entry.sources)?;
        write_region_rows(&tx, &entry.regions)?;
    }
    if entries.iter().any(|entry| !entry.regions.is_empty()) {
        fault(&tx, "after_generated_regions")?;
    }
    if entries.iter().any(|e| !e.sources.is_empty()) {
        fault(&tx, "after_sources")?;
    }
    append_journal_entries(&tx, entries, save_id)?;
    fault(&tx, "after_append")?;
    if let Some((sequence, bytes)) = checkpoint {
        // Rows are written before the checkpoint naming them, in the same
        // transaction. A row is never rewritten: a retry must match it exactly.
        write_region_rows(&tx, regions.map(|r| r.rows.as_slice()).unwrap_or_default())?;
        fault(&tx, "after_regions")?;
        // Only a retry of the same sequence reads the stored payload back.
        let current: Option<(i64, bool)> = tx
            .prepare_cached(concat!(
                "SELECT sequence,CASE WHEN sequence=?2 THEN ",
                bounded_blob!("payload", "?1"),
                " END FROM checkpoint WHERE slot=1"
            ))
            .and_then(|mut statement| {
                statement
                    .query_row(
                        params![(MAX_CHECKPOINT + FRAME_HEADER_LEN) as i64, sequence as i64],
                        |r| {
                            let stored: i64 = r.get(0)?;
                            let same = stored == sequence as i64
                                && saved_blob(r, 1, MAX_CHECKPOINT + FRAME_HEADER_LEN)? == bytes;
                            Ok((stored, same))
                        },
                    )
                    .optional()
            })
            .map_err(saved_row_failure)?;
        if current
            .as_ref()
            .is_some_and(|(seq, same)| *seq > sequence as i64 || (*seq == sequence as i64 && !same))
        {
            return Err(invalid_archive());
        }
        tx.prepare_cached("INSERT OR REPLACE INTO checkpoint VALUES (1,?1,?2)")
            .and_then(|mut statement| statement.execute(params![sequence as i64, bytes]))
            .or_storage()?;
        fault(&tx, "after_checkpoint")?;
        rotate_history(&tx, sequence, save_id)?;
        fault(&tx, "after_history")?;
        tx.prepare_cached("DELETE FROM journal WHERE sequence>0 AND sequence<=?1")
            .and_then(|mut statement| statement.execute([sequence as i64]))
            .or_storage()?;
        fault(&tx, "after_rotation")?;
        // Delete rows the new checkpoint doesn't refer to. Record identities
        // are never reused, so nothing will refer to them again.
        collect_unreferenced_regions(&tx, entries, regions.map(|r| &r.keep))?;
        fault(&tx, "after_gc")?;
    }
    fault(&tx, "before_commit")?;
    tx.commit().or_storage()?;
    fault(conn, "after_commit")
}

/// Immutable rows use exact retry reconciliation, including journal-only
/// transactions that publish a generated batch before the next checkpoint.
pub(super) fn write_region_rows(conn: &Connection, rows: &[(u64, Vec<u8>)]) -> Result<(), Failure> {
    if rows.is_empty() {
        return Ok(());
    }
    let mut regions = ImmutableRows::new(
        conn,
        "regions",
        "record",
        "frame",
        codec::MAX_REGION + FRAME_HEADER_LEN,
    )?;
    for (id, frame) in rows {
        if *id == 0 || *id > i64::MAX as u64 {
            return Err(invalid_archive());
        }
        regions.put(*id as i64, frame)?;
    }
    Ok(())
}
