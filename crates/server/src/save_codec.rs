//! Save framing (Frame Format 8) and strict canonical JSON validation.
//!
//! All framed SQLite rows share one 24-byte little-endian header:
//! `magic[4] | version:u16=8 | kind:u8 | encoding:u8 | sequence:u64 | raw_len:u32 | crc32c:u32`
//! followed by raw bytes (`encoding=0`) or one bounded zstd frame (`encoding=1`).
//! CRC32C binds journal rows, history segments and the checkpoint to the save
//! identity without repeating outer JSON wrappers per row.
use super::checkpoint_codec::{compress, decompress_bounded, DENSE_LEVEL, FAST_LEVEL};
use crate::{
    engine::{invalid_archive, storage_failure},
    Failure,
};
#[cfg(test)]
use serde::Deserialize;
use serde::{
    de::{DeserializeOwned, DeserializeSeed},
    Serialize,
};
use std::borrow::Cow;
use std::io;
use std::ops::Range;

pub const MAX_PAYLOAD: usize = 1024 * 1024;
/// A region record row may be larger than a journal record.
pub(super) const MAX_REGION: usize = 16 * MAX_PAYLOAD;
/// Maximum uncompressed byte size of one rotated `TORH` history segment.
pub(super) const MAX_HISTORY_SEGMENT: usize = super::checkpoint_codec::LIMIT;

pub(crate) const FRAME_HEADER_LEN: usize = 24;
const FRAME_FORMAT_VERSION: u16 = 8;
const ENCODING_RAW: u8 = 0;
const ENCODING_ZSTD: u8 = 1;
/// When and how densely a frame body is compressed. A body is stored
/// compressed only when that makes it smaller.
#[derive(Clone, Copy)]
struct Compression {
    threshold: usize,
    level: i32,
}
/// Region, package and source rows are encoded once, on the simulation thread.
const BULK: Compression = Compression {
    threshold: 512,
    level: FAST_LEVEL,
};
/// Active `TORJ` tail rows are encoded synchronously on the command hot path
/// and later batch-compressed into `TORH` segments on checkpoint rotation, so
/// only unusually large tail records pay per-row compression.
const JOURNAL_TAIL: Compression = Compression {
    threshold: 4096,
    level: FAST_LEVEL,
};
/// History segments are packed once by the background writer.
const HISTORY: Compression = Compression {
    threshold: 512,
    level: DENSE_LEVEL,
};

pub(super) const KIND_BASE: u8 = 0;
pub(super) const KIND_RECORD: u8 = 1;
pub(super) const KIND_WIZARD_MARKER: u8 = 2;
const KIND_REGION: u8 = 3;
const KIND_HISTORY: u8 = 4;
const KIND_PACKAGE: u8 = 5;
const KIND_SOURCE: u8 = 6;
const KIND_CHECKPOINT: u8 = 7;

const CRC32C_POLY: u32 = 0x82f6_3b78;

/// Compile-time slicing-by-8 lookup tables for Castagnoli CRC32C (RFC 3720).
const CRC32C_TABLES: [[u32; 256]; 8] = build_crc32c_tables();

const fn build_crc32c_tables() -> [[u32; 256]; 8] {
    let mut tables = [[0u32; 256]; 8];
    let mut byte = 0usize;
    while byte < 256 {
        let mut crc = byte as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = (crc >> 1) ^ (CRC32C_POLY & 0u32.wrapping_sub(crc & 1));
            bit += 1;
        }
        tables[0][byte] = crc;
        byte += 1;
    }
    let mut slice = 1usize;
    while slice < 8 {
        let mut index = 0usize;
        while index < 256 {
            let prev = tables[slice - 1][index];
            tables[slice][index] = (prev >> 8) ^ tables[0][(prev & 0xff) as usize];
            index += 1;
        }
        slice += 1;
    }
    tables
}

fn crc32c_update(mut crc: u32, bytes: &[u8]) -> u32 {
    let t = &CRC32C_TABLES;
    let (chunks, remainder) = bytes.as_chunks::<8>();
    for chunk in chunks {
        let lo = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) ^ crc;
        let hi = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
        crc = t[7][(lo & 0xff) as usize]
            ^ t[6][((lo >> 8) & 0xff) as usize]
            ^ t[5][((lo >> 16) & 0xff) as usize]
            ^ t[4][(lo >> 24) as usize]
            ^ t[3][(hi & 0xff) as usize]
            ^ t[2][((hi >> 8) & 0xff) as usize]
            ^ t[1][((hi >> 16) & 0xff) as usize]
            ^ t[0][(hi >> 24) as usize];
    }
    for &byte in remainder {
        crc = (crc >> 8) ^ t[0][((crc ^ u32::from(byte)) & 0xff) as usize];
    }
    crc
}

#[cfg(test)]
pub(super) fn crc32c_slices(slices: &[&[u8]]) -> u32 {
    let mut crc = !0u32;
    for slice in slices {
        crc = crc32c_update(crc, slice);
    }
    !crc
}

#[cfg(test)]
pub(super) fn crc32c(bytes: &[u8]) -> u32 {
    crc32c_slices(&[bytes])
}

/// Streams a framed JSON payload directly into its final buffer while enforcing
/// the payload byte cap during serialization, avoiding a second buffer copy.
struct BoundedFrameWriter<'a> {
    buffer: &'a mut Vec<u8>,
    max_len: usize,
}

impl io::Write for BoundedFrameWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > self.max_len.saturating_sub(self.buffer.len()) {
            return Err(io::Error::other("frame payload exceeds byte limit"));
        }
        self.buffer.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn finalize_frame(
    bytes: &mut Vec<u8>,
    magic: &[u8; 4],
    kind: u8,
    sequence: u64,
    context: &[&[u8]],
    compression: Compression,
) -> Result<(), Failure> {
    let raw_len = bytes.len() - FRAME_HEADER_LEN;
    let mut encoding = ENCODING_RAW;
    if raw_len >= compression.threshold {
        let compressed = compress(&bytes[FRAME_HEADER_LEN..], compression.level)
            .map_err(|_| storage_failure())?;
        if compressed.len() < raw_len {
            bytes.truncate(FRAME_HEADER_LEN);
            bytes.extend_from_slice(&compressed);
            encoding = ENCODING_ZSTD;
        }
    }
    seal_frame(bytes, magic, kind, encoding, sequence, raw_len, context);
    Ok(())
}

/// Writes the header of a frame whose body follows it in `bytes`.
fn seal_frame(
    bytes: &mut [u8],
    magic: &[u8; 4],
    kind: u8,
    encoding: u8,
    sequence: u64,
    raw_len: usize,
    context: &[&[u8]],
) {
    bytes[0..4].copy_from_slice(magic);
    bytes[4..6].copy_from_slice(&FRAME_FORMAT_VERSION.to_le_bytes());
    bytes[6] = kind;
    bytes[7] = encoding;
    bytes[8..16].copy_from_slice(&sequence.to_le_bytes());
    bytes[16..20].copy_from_slice(&(raw_len as u32).to_le_bytes());
    let mut crc = !0u32;
    for part in context {
        crc = crc32c_update(crc, part);
    }
    crc = crc32c_update(crc, &bytes[4..20]);
    crc = crc32c_update(crc, &bytes[FRAME_HEADER_LEN..]);
    bytes[20..24].copy_from_slice(&(!crc).to_le_bytes());
}

fn encode_json_frame<T: Serialize>(
    magic: &[u8; 4],
    kind: u8,
    sequence: u64,
    max_payload: usize,
    context: &[&[u8]],
    compression: Compression,
    value: &T,
) -> Result<Vec<u8>, Failure> {
    let mut bytes = Vec::with_capacity(FRAME_HEADER_LEN + 256);
    bytes.resize(FRAME_HEADER_LEN, 0);
    let mut writer = BoundedFrameWriter {
        buffer: &mut bytes,
        max_len: FRAME_HEADER_LEN + max_payload,
    };
    serde_json::to_writer(&mut writer, value).map_err(|_| storage_failure())?;
    finalize_frame(&mut bytes, magic, kind, sequence, context, compression)?;
    Ok(bytes)
}

fn encode_raw_frame(
    magic: &[u8; 4],
    kind: u8,
    sequence: u64,
    max_payload: usize,
    context: &[&[u8]],
    compression: Compression,
    raw: &[u8],
) -> Result<Vec<u8>, Failure> {
    if raw.len() > max_payload {
        return Err(storage_failure());
    }
    let mut bytes = Vec::with_capacity(FRAME_HEADER_LEN + raw.len());
    bytes.resize(FRAME_HEADER_LEN, 0);
    bytes.extend_from_slice(raw);
    finalize_frame(&mut bytes, magic, kind, sequence, context, compression)?;
    Ok(bytes)
}

fn decode_frame<'a>(
    bytes: &'a [u8],
    expected_magic: &[u8; 4],
    expected_sequence: u64,
    max_payload: usize,
    context: &[&[u8]],
) -> Result<(u8, Cow<'a, [u8]>), Failure> {
    if bytes.len() < FRAME_HEADER_LEN || bytes.len() > max_payload + FRAME_HEADER_LEN {
        return Err(invalid_archive());
    }
    let version = u16::from_le_bytes(bytes[4..6].try_into().unwrap());
    let kind = bytes[6];
    let encoding = bytes[7];
    let sequence = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
    let raw_len = u32::from_le_bytes(bytes[16..20].try_into().unwrap()) as usize;
    let stored_crc = u32::from_le_bytes(bytes[20..24].try_into().unwrap());
    let body = &bytes[FRAME_HEADER_LEN..];
    if &bytes[..4] != expected_magic
        || version != FRAME_FORMAT_VERSION
        || sequence != expected_sequence
        || raw_len > max_payload
    {
        return Err(invalid_archive());
    }
    let mut crc = !0u32;
    for part in context {
        crc = crc32c_update(crc, part);
    }
    crc = crc32c_update(crc, &bytes[4..20]);
    crc = crc32c_update(crc, body);
    if !crc != stored_crc {
        return Err(invalid_archive());
    }
    let payload = match encoding {
        ENCODING_RAW => {
            if body.len() != raw_len {
                return Err(invalid_archive());
            }
            Cow::Borrowed(body)
        }
        ENCODING_ZSTD => {
            let decoded = decompress_bounded(body, Some(raw_len), max_payload)
                .map_err(|_| invalid_archive())?;
            Cow::Owned(decoded)
        }
        _ => return Err(invalid_archive()),
    };
    Ok((kind, payload))
}

pub(crate) fn encode_base<T: Serialize>(value: &T) -> Result<Vec<u8>, Failure> {
    encode_json_frame(b"TORB", KIND_BASE, 0, MAX_PAYLOAD, &[], BULK, value)
}

pub(crate) fn encode_journal<T: Serialize>(
    kind: u8,
    sequence: u64,
    save_id: &str,
    value: &T,
) -> Result<Vec<u8>, Failure> {
    if sequence == 0 || !matches!(kind, KIND_RECORD | KIND_WIZARD_MARKER) {
        return Err(storage_failure());
    }
    encode_json_frame(
        b"TORJ",
        kind,
        sequence,
        MAX_PAYLOAD,
        &[save_id.as_bytes()],
        JOURNAL_TAIL,
        value,
    )
}

#[cfg(test)]
pub(super) fn encode_journal_raw(
    kind: u8,
    sequence: u64,
    save_id: &str,
    raw: &[u8],
) -> Result<Vec<u8>, Failure> {
    encode_raw_frame(
        b"TORJ",
        kind,
        sequence,
        MAX_PAYLOAD,
        &[save_id.as_bytes()],
        JOURNAL_TAIL,
        raw,
    )
}

pub(super) fn decode_base(bytes: &[u8]) -> Result<Cow<'_, [u8]>, Failure> {
    let (kind, payload) = decode_frame(bytes, b"TORB", 0, MAX_PAYLOAD, &[])?;
    if kind != KIND_BASE {
        return Err(invalid_archive());
    }
    Ok(payload)
}

pub(super) fn decode_journal<'a>(
    bytes: &'a [u8],
    sequence: u64,
    save_id: &str,
) -> Result<(u8, Cow<'a, [u8]>), Failure> {
    if sequence == 0 {
        return Err(invalid_archive());
    }
    let (kind, payload) =
        decode_frame(bytes, b"TORJ", sequence, MAX_PAYLOAD, &[save_id.as_bytes()])?;
    if !matches!(kind, KIND_RECORD | KIND_WIZARD_MARKER) {
        return Err(invalid_archive());
    }
    Ok((kind, payload))
}

/// A region record row: unified Frame Format 8 with magic `TORR`, kind 3
/// and the record identity in the sequence field.
/// Seal a checkpoint body that [`super::checkpoint_codec`] streamed into
/// `bytes` after a [`FRAME_HEADER_LEN`]-byte placeholder.
pub(super) fn seal_checkpoint(bytes: &mut [u8], raw_len: usize, sequence: u64, save_id: &str) {
    seal_frame(
        bytes,
        b"TORC",
        KIND_CHECKPOINT,
        ENCODING_ZSTD,
        sequence,
        raw_len,
        &[save_id.as_bytes()],
    );
}

/// An uncompressed checkpoint frame, for tests that need large stored pages.
#[cfg(test)]
pub(crate) fn encode_checkpoint_raw(
    raw: &[u8],
    sequence: u64,
    save_id: &str,
) -> Result<Vec<u8>, Failure> {
    encode_raw_frame(
        b"TORC",
        KIND_CHECKPOINT,
        sequence,
        super::checkpoint_codec::LIMIT,
        &[save_id.as_bytes()],
        Compression {
            threshold: usize::MAX,
            level: 0,
        },
        raw,
    )
}

/// The checkpoint JSON of a `TORC` frame bound to `save_id` and `sequence`.
pub(crate) fn decode_checkpoint(
    bytes: &[u8],
    sequence: u64,
    save_id: &str,
) -> Result<Vec<u8>, Failure> {
    let (kind, payload) = decode_frame(
        bytes,
        b"TORC",
        sequence,
        super::checkpoint_codec::LIMIT,
        &[save_id.as_bytes()],
    )?;
    if kind != KIND_CHECKPOINT {
        return Err(invalid_archive());
    }
    Ok(payload.into_owned())
}

pub(super) fn region_frame(
    id: u64,
    record: &tor_simulation::RegionRecord,
) -> Result<Vec<u8>, Failure> {
    encode_json_frame(b"TORR", KIND_REGION, id, MAX_REGION, &[], BULK, record)
}

pub(super) fn decode_region(
    bytes: &[u8],
    id: u64,
    content: std::sync::Arc<tor_simulation::creatures::Content>,
) -> Result<tor_simulation::RegionRecord, Failure> {
    let (kind, payload) = decode_frame(bytes, b"TORR", id, MAX_REGION, &[])?;
    if kind != KIND_REGION {
        return Err(invalid_archive());
    }
    strict::<tor_simulation::RegionRecordData>(&payload)?
        .restore(content)
        .map_err(|error| Failure::new(tor_protocol::ErrorCode::InvalidArchive, &error.to_string()))
}

/// Pack a contiguous range of rotated journal payloads (`first_seq..=last_seq`)
/// into one compressed `TORH` history segment bound to `save_id` and `last_seq`.
pub(super) fn encode_history_segment(
    first_seq: u64,
    last_seq: u64,
    save_id: &str,
    entries: &[(u8, &[u8])],
) -> Result<Vec<u8>, Failure> {
    let expected = last_seq
        .checked_sub(first_seq)
        .and_then(|d| d.checked_add(1))
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(storage_failure)?;
    if first_seq == 0 || entries.len() != expected {
        return Err(storage_failure());
    }
    let raw_len = entries
        .iter()
        .try_fold(0usize, |acc, (_, payload)| {
            if payload.len() > MAX_PAYLOAD {
                return None;
            }
            acc.checked_add(5)?.checked_add(payload.len())
        })
        .filter(|&len| len <= MAX_HISTORY_SEGMENT)
        .ok_or_else(storage_failure)?;
    let mut bytes = Vec::with_capacity(FRAME_HEADER_LEN + raw_len);
    bytes.resize(FRAME_HEADER_LEN, 0);
    for &(kind, payload) in entries {
        if !matches!(kind, KIND_RECORD | KIND_WIZARD_MARKER) {
            return Err(storage_failure());
        }
        bytes.push(kind);
        bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        bytes.extend_from_slice(payload);
    }
    let last_bytes = last_seq.to_le_bytes();
    finalize_frame(
        &mut bytes,
        b"TORH",
        KIND_HISTORY,
        first_seq,
        &[save_id.as_bytes(), &last_bytes],
        HISTORY,
    )?;
    Ok(bytes)
}

pub(super) type DecodedHistorySegment = (Vec<u8>, Vec<(u8, Range<usize>)>);

/// Decode one `TORH` history segment into a single backing buffer plus slice ranges
/// for each contiguous sequence in `first_seq..=last_seq` (zero per-entry Vec copies).
pub(super) fn decode_history_segment(
    bytes: &[u8],
    first_seq: u64,
    last_seq: u64,
    save_id: &str,
) -> Result<DecodedHistorySegment, Failure> {
    let expected = last_seq
        .checked_sub(first_seq)
        .and_then(|d| d.checked_add(1))
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(invalid_archive)?;
    if first_seq == 0 || expected == 0 {
        return Err(invalid_archive());
    }
    let last_bytes = last_seq.to_le_bytes();
    let (kind, payload) = decode_frame(
        bytes,
        b"TORH",
        first_seq,
        MAX_HISTORY_SEGMENT,
        &[save_id.as_bytes(), &last_bytes],
    )?;
    if kind != KIND_HISTORY {
        return Err(invalid_archive());
    }
    let buffer = payload.into_owned();
    let mut ranges = Vec::with_capacity(expected);
    let mut offset = 0usize;
    while offset < buffer.len() {
        if offset + 5 > buffer.len() {
            return Err(invalid_archive());
        }
        let entry_kind = buffer[offset];
        let len = u32::from_le_bytes(buffer[offset + 1..offset + 5].try_into().unwrap()) as usize;
        offset += 5;
        let end = offset.checked_add(len).ok_or_else(invalid_archive)?;
        if !matches!(entry_kind, KIND_RECORD | KIND_WIZARD_MARKER)
            || len > MAX_PAYLOAD
            || end > buffer.len()
        {
            return Err(invalid_archive());
        }
        ranges.push((entry_kind, offset..end));
        offset = end;
    }
    if ranges.len() != expected {
        return Err(invalid_archive());
    }
    Ok((buffer, ranges))
}

pub(super) fn encode_package(raw: &[u8]) -> Result<Vec<u8>, Failure> {
    if raw.is_empty() {
        return Err(storage_failure());
    }
    encode_raw_frame(
        b"TORP",
        KIND_PACKAGE,
        0,
        crate::scenario_package::MAX_INDEX_BYTES as usize,
        &[],
        BULK,
        raw,
    )
}

pub(super) fn decode_package(bytes: &[u8]) -> Result<Cow<'_, [u8]>, Failure> {
    let (kind, payload) = decode_frame(
        bytes,
        b"TORP",
        0,
        crate::scenario_package::MAX_INDEX_BYTES as usize,
        &[],
    )?;
    if kind != KIND_PACKAGE || payload.is_empty() {
        return Err(invalid_archive());
    }
    Ok(payload)
}

pub(super) fn encode_source(region: u64, text: &str) -> Result<Vec<u8>, Failure> {
    encode_raw_frame(
        b"TORS",
        KIND_SOURCE,
        region,
        crate::scenario_package::MAX_REGION_BYTES as usize,
        &[],
        BULK,
        text.as_bytes(),
    )
}

pub(super) fn decode_source(bytes: &[u8], region: u64) -> Result<String, Failure> {
    let (kind, payload) = decode_frame(
        bytes,
        b"TORS",
        region,
        crate::scenario_package::MAX_REGION_BYTES as usize,
        &[],
    )?;
    if kind != KIND_SOURCE {
        return Err(invalid_archive());
    }
    match payload {
        Cow::Borrowed(slice) => std::str::from_utf8(slice)
            .map(str::to_owned)
            .map_err(|_| invalid_archive()),
        Cow::Owned(vec) => String::from_utf8(vec).map_err(|_| invalid_archive()),
    }
}

/// Streaming zero-allocation comparator for compact canonical JSON.
/// Aborts on the first byte mismatch so non-compact or invalid inputs fall
/// through to semantic canonical checking without wasting work.
struct ByteMatcher<'a> {
    expected: &'a [u8],
    offset: usize,
}

impl io::Write for ByteMatcher<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let end = self.offset + bytes.len();
        if self.expected.get(self.offset..end) != Some(bytes) {
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        }
        self.offset = end;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn matches_canonical_bytes<T: Serialize>(value: &T, expected: &[u8]) -> bool {
    let mut matcher = ByteMatcher {
        expected,
        offset: 0,
    };
    serde_json::to_writer(&mut matcher, value).is_ok() && matcher.offset == expected.len()
}

pub(crate) fn strict<T: DeserializeOwned + Serialize>(bytes: &[u8]) -> Result<T, Failure> {
    let value: T = serde_json::from_slice(bytes).map_err(|_| invalid_archive())?;
    // Fast path for saves produced by compact canonical serialization: exact
    // byte equality proves no duplicate/missing/extra/aliased fields or
    // noncanonical numbers/keys without allocating a JSON Value tree.
    if matches_canonical_bytes(&value, bytes) {
        return Ok(value);
    }
    // Slow path preserves acceptance of semantically canonical JSON with
    // whitespace, reordered object keys, or valid Unicode escapes while
    // rejecting every noncanonical shape and duplicate key identically.
    let canonical = serde_json::to_value(&value).map_err(|_| invalid_archive())?;
    let mut input = serde_json::Deserializer::from_slice(bytes);
    SameJson(&canonical)
        .deserialize(&mut input)
        .map_err(|_| invalid_archive())?;
    input.end().map_err(|_| invalid_archive())?;
    Ok(value)
}

/// Validate decoded keys and values against the canonical shape. Each object
/// borrows seen keys from `canonical` without allocating per-key Strings.
struct SameJson<'a>(&'a serde_json::Value);

impl SameJson<'_> {
    fn scalar<E: serde::de::Error>(self, value: serde_json::Value) -> Result<(), E> {
        if self.0 == &value {
            Ok(())
        } else {
            Err(E::custom("noncanonical JSON value"))
        }
    }
}

impl<'de> DeserializeSeed<'de> for SameJson<'_> {
    type Value = ();
    fn deserialize<D: serde::Deserializer<'de>>(self, input: D) -> Result<(), D::Error> {
        input.deserialize_any(self)
    }
}

impl<'de> serde::de::Visitor<'de> for SameJson<'_> {
    type Value = ();
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("the canonical JSON shape without duplicate keys")
    }
    fn visit_bool<E: serde::de::Error>(self, value: bool) -> Result<(), E> {
        self.scalar(value.into())
    }
    fn visit_i64<E: serde::de::Error>(self, value: i64) -> Result<(), E> {
        self.scalar(value.into())
    }
    fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<(), E> {
        self.scalar(value.into())
    }
    fn visit_f64<E: serde::de::Error>(self, value: f64) -> Result<(), E> {
        self.scalar(value.into())
    }
    fn visit_unit<E: serde::de::Error>(self) -> Result<(), E> {
        self.scalar(serde_json::Value::Null)
    }
    fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<(), E> {
        if self.0.as_str() == Some(value) {
            Ok(())
        } else {
            Err(E::custom("noncanonical JSON string"))
        }
    }
    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut input: A) -> Result<(), A::Error> {
        let values = self
            .0
            .as_array()
            .ok_or_else(|| serde::de::Error::custom("noncanonical JSON array"))?;
        for value in values {
            if input.next_element_seed(SameJson(value))?.is_none() {
                return Err(serde::de::Error::custom("missing JSON array element"));
            }
        }
        if input.next_element::<serde::de::IgnoredAny>()?.is_some() {
            return Err(serde::de::Error::custom("extra JSON array element"));
        }
        Ok(())
    }
    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut input: A) -> Result<(), A::Error> {
        let values = self
            .0
            .as_object()
            .ok_or_else(|| serde::de::Error::custom("noncanonical JSON object"))?;
        let mut seen = std::collections::BTreeSet::<&str>::new();
        while let Some(key) = input.next_key::<Cow<'de, str>>()? {
            let (canonical_key, value) = values
                .get_key_value(key.as_ref())
                .ok_or_else(|| serde::de::Error::custom("noncanonical JSON key"))?;
            if !seen.insert(canonical_key.as_str()) {
                return Err(serde::de::Error::custom("duplicate JSON key"));
            }
            input.next_value_seed(SameJson(value))?;
        }
        if seen.len() != values.len() {
            return Err(serde::de::Error::custom("missing JSON key"));
        }
        Ok(())
    }
}

// Typed maps otherwise silently retain the last duplicate key.
#[cfg(test)]
struct UniqueJson(serde_json::Value);
#[cfg(test)]
impl<'de> Deserialize<'de> for UniqueJson {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = UniqueJson;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("JSON without duplicate keys")
            }
            fn visit_bool<E: serde::de::Error>(self, v: bool) -> Result<UniqueJson, E> {
                Ok(UniqueJson(v.into()))
            }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<UniqueJson, E> {
                Ok(UniqueJson(v.into()))
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<UniqueJson, E> {
                Ok(UniqueJson(v.into()))
            }
            fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<UniqueJson, E> {
                Ok(UniqueJson(v.into()))
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<UniqueJson, E> {
                Ok(UniqueJson(v.into()))
            }
            fn visit_unit<E: serde::de::Error>(self) -> Result<UniqueJson, E> {
                Ok(UniqueJson(serde_json::Value::Null))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut a: A,
            ) -> Result<UniqueJson, A::Error> {
                let mut values = Vec::new();
                while let Some(v) = a.next_element::<UniqueJson>()? {
                    values.push(v.0);
                }
                Ok(UniqueJson(values.into()))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut a: A,
            ) -> Result<UniqueJson, A::Error> {
                let mut values = serde_json::Map::new();
                while let Some(key) = a.next_key::<String>()? {
                    if values.contains_key(&key) {
                        return Err(serde::de::Error::custom("duplicate key"));
                    }
                    values.insert(key, a.next_value::<UniqueJson>()?.0);
                }
                Ok(UniqueJson(values.into()))
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_json_rejects_nested_duplicate_keys() {
        #[derive(Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Small {
            id: String,
            flag: bool,
        }
        assert!(strict::<serde_json::Value>(br#"{"map":{"a":1,"a":1}}"#).is_err());
        assert!(strict::<Small>(br#"{"id":"x"}"#).is_err());
    }

    #[test]
    fn strict_json_keeps_aliases_defaults_and_skipped_fields_canonical() {
        #[derive(Debug, PartialEq, Serialize, Deserialize)]
        struct Fixture {
            #[serde(alias = "old_name")]
            name: String,
            #[serde(default)]
            count: u64,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            note: Option<String>,
            #[serde(skip)]
            transient: bool,
        }
        for (input, accepted) in [
            (r#"{"name":"snow \u2603","count":0}"#, true),
            (
                r#"{"count":18446744073709551615,"name":"snow ☃","note":""}"#,
                true,
            ),
            (r#"{"old_name":"snow ☃","count":0}"#, false),
            (r#"{"name":"snow ☃"}"#, false),
            (r#"{"name":"snow ☃","count":0,"note":null}"#, false),
            (r#"{"name":"snow ☃","count":0,"transient":false}"#, false),
            (r#"{"name":"snow ☃","count":0,"extra":{}}"#, false),
            (r#"{"name":"snow ☃","count":0,"co\u0075nt":0}"#, false),
        ] {
            assert_eq!(
                strict::<Fixture>(input.as_bytes()).is_ok(),
                accepted,
                "{input}"
            );
        }
    }

    #[test]
    fn strict_json_matches_legacy_validation_for_nested_scalar_collections() {
        #[derive(Debug, PartialEq, Serialize, Deserialize)]
        struct Fixture {
            signed: i64,
            unsigned: u64,
            fraction: f64,
            strings: Vec<Option<String>>,
            flags: std::collections::BTreeMap<String, Vec<bool>>,
        }
        for size in [0, 1, 32, 256] {
            let fixture = Fixture {
                signed: i64::MIN,
                unsigned: u64::MAX,
                fraction: -0.125,
                strings: (0..size)
                    .map(|n| (n % 2 == 0).then(|| format!("{n}\n\"☃")))
                    .collect(),
                flags: (0..size)
                    .map(|n| (format!("key-{n}"), vec![true, false]))
                    .collect(),
            };
            let canonical = serde_json::to_value(&fixture).unwrap();
            let mut variants = vec![canonical.clone()];
            for name in ["signed", "unsigned", "fraction", "strings", "flags"] {
                let mut omitted = canonical.clone();
                omitted.as_object_mut().unwrap().remove(name);
                variants.push(omitted);
                let mut wrong = canonical.clone();
                wrong[name] = serde_json::json!({"wrong": []});
                variants.push(wrong);
            }
            let mut unknown = canonical.clone();
            unknown["unknown"] = serde_json::json!([null, 0, {}]);
            variants.push(unknown);
            let mut extra = canonical.clone();
            extra["strings"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!("extra"));
            variants.push(extra);
            for input in variants {
                let bytes = serde_json::to_vec(&input).unwrap();
                let legacy = serde_json::from_slice::<Fixture>(&bytes)
                    .ok()
                    .and_then(|typed| {
                        let original = serde_json::from_slice::<UniqueJson>(&bytes).ok()?.0;
                        (serde_json::to_value(&typed).ok()? == original).then_some(typed)
                    });
                assert_eq!(strict::<Fixture>(&bytes).ok(), legacy);
            }
        }
    }

    #[test]
    fn strict_json_round_trips_canonical_maps_at_each_size() {
        for size in [16, 256, 4096] {
            let expected: std::collections::BTreeMap<u64, String> = (0..size)
                .map(|id| (id, format!("value-{id}-{}", "x".repeat(80))))
                .collect();
            let bytes = serde_json::to_vec(&expected).unwrap();
            let actual = strict::<std::collections::BTreeMap<u64, String>>(&bytes).unwrap();
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn strict_json_preserves_canonical_shapes_and_rejections() {
        #[derive(Debug, PartialEq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fixture {
            entries: std::collections::BTreeMap<u64, Vec<String>>,
            #[serde(default)]
            enabled: bool,
        }

        fn reference<T: DeserializeOwned + Serialize>(bytes: &[u8]) -> Option<T> {
            let typed: T = serde_json::from_slice(bytes).ok()?;
            let original = serde_json::from_slice::<UniqueJson>(bytes).ok()?.0;
            (serde_json::to_value(&typed).ok()? == original).then_some(typed)
        }

        for (text, valid) in [
            (r#"{"entries":{},"enabled":false}"#, true),
            (
                r#" { "enabled": true, "entries": {"18446744073709551615": ["escaped\"", "\u2603"], "0": []} } "#,
                true,
            ),
            (r#"{"entries":{},"enabled":false,"entries":{}}"#, false),
            (r#"{"entries":{},"enabled":false,"entr\u0069es":{}}"#, false),
            (r#"{"entries":{"1":[],"1":[]},"enabled":false}"#, false),
            (r#"{"entries":{"01":[]},"enabled":false}"#, false),
            (r#"{"entries":{"1":[],"01":[]},"enabled":false}"#, false),
            (
                r#"{"entries":{"18446744073709551616":[]},"enabled":false}"#,
                false,
            ),
            (r#"{"entries":{"-1":[]},"enabled":false}"#, false),
            (r#"{"entries":{},"enabled":false,"unknown":0}"#, false),
            (r#"{"entries":{}}"#, false),
            (r#"{"entries":{},"enabled":"false"}"#, false),
            (r#"{"entries":{"0":null},"enabled":false}"#, false),
            (r#"{"entries":{},"enabled":false} null"#, false),
        ] {
            let expected = reference::<Fixture>(text.as_bytes());
            assert_eq!(expected.is_some(), valid, "reference: {text}");
            assert_eq!(strict::<Fixture>(text.as_bytes()).ok(), expected, "{text}");
        }

        for depth in [16, 96, 160] {
            let text = format!("{}0{}", "[".repeat(depth), "]".repeat(depth));
            let expected = reference::<serde_json::Value>(text.as_bytes());
            assert_eq!(expected.is_some(), depth < 128);
            assert_eq!(strict::<serde_json::Value>(text.as_bytes()).ok(), expected);
        }
    }

    #[test]
    fn slicing_by_8_crc32c_matches_bit_by_bit_reference_across_splits_and_lengths() {
        fn bit_by_bit(bytes: &[u8]) -> u32 {
            let mut crc = !0u32;
            for &byte in bytes {
                crc ^= u32::from(byte);
                for _ in 0..8 {
                    crc = (crc >> 1) ^ (CRC32C_POLY & 0u32.wrapping_sub(crc & 1));
                }
            }
            !crc
        }
        assert_eq!(crc32c(b""), bit_by_bit(b""));
        assert_eq!(crc32c(b"123456789"), 0xe3069283);
        let data: Vec<u8> = (0..1027).map(|i| ((i * 131 + 17) & 0xff) as u8).collect();
        for len in (0..=64).chain([127, 128, 129, 511, 512, 1027]) {
            let slice = &data[..len];
            let expected = bit_by_bit(slice);
            assert_eq!(crc32c(slice), expected, "len {len}");
            for split in [0, 1, 3, 7, 8, 9, len / 2, len] {
                if split <= len {
                    assert_eq!(
                        crc32c_slices(&[&slice[..split], &slice[split..]]),
                        expected,
                        "len {len}, split {split}"
                    );
                }
            }
        }
    }

    #[test]
    fn single_buffer_encode_frame_enforces_exact_payload_limit() {
        let exact = "a".repeat(14); // JSON string "\"aaaa...\"" is 16 bytes
        let encoded = encode_json_frame(
            b"TORJ",
            KIND_RECORD,
            7,
            16,
            &[b"save-1"],
            JOURNAL_TAIL,
            &exact,
        )
        .unwrap();
        let (kind, payload) = decode_frame(&encoded, b"TORJ", 7, 16, &[b"save-1"]).unwrap();
        assert_eq!(kind, KIND_RECORD);
        assert_eq!(payload.as_ref(), serde_json::to_vec(&exact).unwrap());
        assert!(encode_json_frame(
            b"TORJ",
            KIND_RECORD,
            7,
            15,
            &[b"save-1"],
            JOURNAL_TAIL,
            &exact,
        )
        .is_err());
        // Different save_id context fails CRC32C immediately.
        assert!(decode_frame(&encoded, b"TORJ", 7, 16, &[b"save-2"]).is_err());
    }

    #[test]
    fn frame_format_8_compresses_large_frames_and_packs_history_segments() {
        // Ordinary ~1 KiB TORJ tail rows stay raw on the synchronous command hot path.
        let ordinary = "dungeon-turn-".repeat(80);
        let raw_frame = encode_journal(KIND_RECORD, 1, "save-a", &ordinary).unwrap();
        assert_eq!(raw_frame[7], ENCODING_RAW);
        assert_eq!(
            strict::<String>(&decode_journal(&raw_frame, 1, "save-a").unwrap().1).unwrap(),
            ordinary
        );

        // Multi-KiB TORJ rows (>= 4 KiB) still compress cleanly.
        let big = "dungeon-floor-".repeat(400);
        let frame = encode_journal(KIND_RECORD, 1, "save-a", &big).unwrap();
        assert_eq!(frame[7], ENCODING_ZSTD);
        assert!(frame.len() * 4 < big.len());
        let (kind, decoded) = decode_journal(&frame, 1, "save-a").unwrap();
        assert_eq!(kind, KIND_RECORD);
        assert_eq!(strict::<String>(&decoded).unwrap(), big);
        assert!(decode_journal(&frame, 1, "save-b").is_err());

        let payloads: Vec<Vec<u8>> = (1..=32)
            .map(|n| format!(r#"{{"turn":{n},"action":"wait","actor":1}}"#).into_bytes())
            .collect();
        let refs: Vec<(u8, &[u8])> = payloads
            .iter()
            .map(|p| (KIND_RECORD, p.as_slice()))
            .collect();
        let segment = encode_history_segment(1, 32, "save-a", &refs).unwrap();
        assert_eq!(&segment[..4], b"TORH");
        assert_eq!(segment[7], ENCODING_ZSTD);
        let (buf, ranges) = decode_history_segment(&segment, 1, 32, "save-a").unwrap();
        assert_eq!(ranges.len(), 32);
        for ((k, r), expected) in ranges.into_iter().zip(&payloads) {
            assert_eq!(k, KIND_RECORD);
            assert_eq!(&buf[r], expected.as_slice());
        }
        assert!(decode_history_segment(&segment, 1, 33, "save-a").is_err());
        assert!(decode_history_segment(&segment, 1, 32, "save-b").is_err());

        let pkg = encode_package(&vec![b'x'; 4096]).unwrap();
        assert_eq!(pkg[7], ENCODING_ZSTD);
        assert_eq!(decode_package(&pkg).unwrap().len(), 4096);

        let src = encode_source(7, &big).unwrap();
        assert_eq!(src[7], ENCODING_ZSTD);
        assert_eq!(decode_source(&src, 7).unwrap(), big);
        assert!(decode_source(&src, 8).is_err());
    }
}
