//! Typed, size-bounded reads of saved SQLite values.
use super::*;

#[cfg(test)]
thread_local! {
    pub(super) static SAVED_BYTES_COPIED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) fn copy_saved_blob(
    row: &rusqlite::Row<'_>,
    column: usize,
    limit: usize,
) -> rusqlite::Result<Vec<u8>> {
    let bytes = saved_blob(row, column, limit)?.to_vec();
    #[cfg(test)]
    SAVED_BYTES_COPIED.with(|count| count.set(count.get() + bytes.len()));
    Ok(bytes)
}

pub(super) fn saved_blob<'row>(
    row: &'row rusqlite::Row<'_>,
    column: usize,
    limit: usize,
) -> rusqlite::Result<&'row [u8]> {
    saved_bytes(row, column, limit, rusqlite::types::Type::Blob)
}

pub(super) fn saved_bytes<'row>(
    row: &'row rusqlite::Row<'_>,
    column: usize,
    limit: usize,
    kind: rusqlite::types::Type,
) -> rusqlite::Result<&'row [u8]> {
    let value = row.get_ref(column)?;
    let bytes = match (value, kind) {
        (rusqlite::types::ValueRef::Blob(bytes), rusqlite::types::Type::Blob)
        | (rusqlite::types::ValueRef::Text(bytes), rusqlite::types::Type::Text) => bytes,
        _ => {
            return Err(rusqlite::Error::InvalidColumnType(
                column,
                "saved bytes".into(),
                value.data_type(),
            ))
        }
    };
    if bytes.len() > limit {
        return Err(rusqlite::Error::FromSqlConversionFailure(
            column,
            kind,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "saved value exceeds its byte limit",
            )),
        ));
    }
    Ok(bytes)
}

pub(super) fn saved_text<'row>(
    row: &'row rusqlite::Row<'_>,
    column: usize,
) -> rusqlite::Result<&'row str> {
    let bytes = saved_bytes(
        row,
        column,
        crate::scenario_package::MAX_REGION_BYTES as usize,
        rusqlite::types::Type::Text,
    )?;
    std::str::from_utf8(bytes).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            column,
            rusqlite::types::Type::Text,
            Box::new(error),
        )
    })
}

pub(super) fn saved_row_failure(error: rusqlite::Error) -> Failure {
    match error {
        rusqlite::Error::FromSqlConversionFailure(..) | rusqlite::Error::InvalidColumnType(..) => {
            invalid_archive()
        }
        _ => storage_failure(),
    }
}

/// Maps any lower-level error onto the save failure storage reports for it.
pub(super) trait OrFailure<T> {
    /// The operation itself failed: an I/O, SQLite or encoder fault.
    fn or_storage(self) -> Result<T, Failure>;
    /// The stored bytes do not form a valid archive.
    fn or_invalid(self) -> Result<T, Failure>;
}

impl<T, E> OrFailure<T> for Result<T, E> {
    fn or_storage(self) -> Result<T, Failure> {
        self.map_err(|_| storage_failure())
    }

    fn or_invalid(self) -> Result<T, Failure> {
        self.map_err(|_| invalid_archive())
    }
}

/// SQL reading blob `$column` as NULL unless it is a blob no longer than the
/// bound parameter `$limit`, so SQLite never copies an oversized row out.
macro_rules! bounded_blob {
    ($column:literal, $limit:literal) => {
        concat!(
            "CASE WHEN typeof(",
            $column,
            ")='blob' AND octet_length(",
            $column,
            ")<=",
            $limit,
            " THEN ",
            $column,
            " END"
        )
    };
}
pub(super) use bounded_blob;

/// A table of immutable keyed blobs. Each row is written once; a retry after
/// an uncertain commit must find exactly the row it would have written.
pub(super) struct ImmutableRows<'c> {
    insert: rusqlite::CachedStatement<'c>,
    existing: rusqlite::CachedStatement<'c>,
    max_len: usize,
}

impl<'c> ImmutableRows<'c> {
    pub(super) fn new(
        conn: &'c Connection,
        table: &str,
        key: &str,
        column: &str,
        max_len: usize,
    ) -> Result<Self, Failure> {
        let insert = conn
            .prepare_cached(&format!(
                "INSERT OR IGNORE INTO {table}({key},{column}) VALUES (?1,?2)"
            ))
            .or_storage()?;
        let existing = conn
            .prepare_cached(&format!(
                "SELECT CASE WHEN typeof({column})='blob' AND octet_length({column})<=?2 \
                 THEN {column} END FROM {table} WHERE {key}=?1"
            ))
            .or_storage()?;
        Ok(Self {
            insert,
            existing,
            max_len,
        })
    }

    /// Writes `bytes`, or accepts an existing row only when `same` holds.
    pub(super) fn put_matching(
        &mut self,
        key: impl rusqlite::ToSql,
        bytes: &[u8],
        same: impl FnOnce(&[u8]) -> bool,
    ) -> Result<(), Failure> {
        if self.insert.execute(params![&key, bytes]).or_storage()? == 1 {
            return Ok(());
        }
        let max_len = self.max_len;
        let matches = self
            .existing
            .query_row(params![&key, max_len as i64], |row| {
                Ok(same(saved_blob(row, 0, max_len)?))
            })
            .map_err(saved_row_failure)?;
        if matches {
            Ok(())
        } else {
            Err(invalid_archive())
        }
    }

    /// Writes `bytes`, or accepts an existing row only when it is identical.
    pub(super) fn put(&mut self, key: impl rusqlite::ToSql, bytes: &[u8]) -> Result<(), Failure> {
        self.put_matching(key, bytes, |stored| stored == bytes)
    }
}

/// Reads the bounded blob selected by `sql` (key `?1`, length bound `?2`) and
/// decodes it; `None` when no row has the key.
pub(super) fn read_blob<T>(
    conn: &Connection,
    sql: &str,
    key: i64,
    max_len: usize,
    decode: impl FnOnce(&[u8]) -> Result<T, Failure>,
) -> Result<Option<T>, Failure> {
    conn.prepare_cached(sql)
        .and_then(|mut statement| {
            statement
                .query_row(params![key, max_len as i64], |row| {
                    Ok(decode(saved_blob(row, 0, max_len)?))
                })
                .optional()
        })
        .map_err(saved_row_failure)?
        .transpose()
}
