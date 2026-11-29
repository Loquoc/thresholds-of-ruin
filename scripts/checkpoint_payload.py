"""Bounded decoding of save-owned TORC checkpoints and Frame Format 7 rows."""
import copy
import json
import zlib

LIMIT = 64 * 1024 * 1024
HEADER = b"TORC\x01\x00\x00\x00"

FRAME_VERSION = 7
FRAME_HEADER_LEN = 24
ENCODING_RAW = 0
ENCODING_ZLIB = 1

KIND_BASE = 0
KIND_RECORD = 1
KIND_WIZARD_MARKER = 2
KIND_REGION = 3
KIND_HISTORY = 4
KIND_PACKAGE = 5
KIND_SOURCE = 6


def crc32c(payload):
    """Independent Castagnoli checksum for diagnostic and corruption fixtures."""
    crc = 0xffffffff
    for byte in payload:
        crc ^= byte
        for _ in range(8):
            crc = (crc >> 1) ^ (0x82f63b78 if crc & 1 else 0)
    return crc ^ 0xffffffff


def decode_zlib_bounded(payload, declared, *, limit=LIMIT):
    if declared > limit:
        raise ValueError("oversized compressed payload")
    decoder = zlib.decompressobj()
    try:
        decoded = decoder.decompress(payload, declared + 1)
    except zlib.error as error:
        raise ValueError("invalid compressed stream") from error
    if (len(decoded) != declared or not decoder.eof
            or decoder.unused_data or decoder.unconsumed_tail):
        raise ValueError("truncated, trailing or oversized compressed stream")
    return decoded


def decode_checkpoint_payload(payload):
    if not isinstance(payload, bytes) or not 12 <= len(payload) <= LIMIT or payload[:8] != HEADER:
        raise ValueError("invalid checkpoint envelope")
    declared = int.from_bytes(payload[-4:], "little")
    return decode_zlib_bounded(payload[8:-4], declared, limit=LIMIT)


def encode_frame(magic, kind, sequence, raw, *, context=b"", compress=False):
    """Encode one Frame Format 7 blob (`magic[4]|ver:u16|kind:u8|enc:u8|seq:u64|raw_len:u32|crc32c:u32|body`)."""
    if not isinstance(magic, bytes) or len(magic) != 4:
        raise ValueError("frame magic must be 4 bytes")
    if isinstance(raw, str):
        raw = raw.encode("utf-8")
    encoding = ENCODING_RAW
    body = raw
    if compress and len(raw) >= 512:
        compressed = zlib.compress(raw, 4)
        if len(compressed) < len(raw):
            encoding = ENCODING_ZLIB
            body = compressed
    meta = (
        FRAME_VERSION.to_bytes(2, "little")
        + bytes((kind, encoding))
        + sequence.to_bytes(8, "little")
        + len(raw).to_bytes(4, "little")
    )
    checksum = crc32c(context + meta + body)
    return magic + meta + checksum.to_bytes(4, "little") + body


def decode_frame(frame, *, magic=None, kind=None, sequence=None, context=b"", limit=LIMIT):
    """Validate and decode one Frame Format 7 blob into `(magic, kind, encoding, sequence, raw)`."""
    if not isinstance(frame, bytes) or len(frame) < FRAME_HEADER_LEN:
        raise ValueError("truncated save frame")
    frame_magic = frame[:4]
    version = int.from_bytes(frame[4:6], "little")
    frame_kind = frame[6]
    encoding = frame[7]
    frame_seq = int.from_bytes(frame[8:16], "little")
    raw_len = int.from_bytes(frame[16:20], "little")
    stored_crc = int.from_bytes(frame[20:24], "little")
    if version != FRAME_VERSION:
        raise ValueError(f"unsupported frame version {version}")
    if magic is not None and frame_magic != magic:
        raise ValueError(f"unexpected frame magic {frame_magic!r}")
    if kind is not None and frame_kind != kind:
        raise ValueError(f"unexpected frame kind {frame_kind}")
    if sequence is not None and frame_seq != sequence:
        raise ValueError(f"unexpected frame sequence {frame_seq}")
    if raw_len > limit:
        raise ValueError("oversized frame payload")
    body = frame[FRAME_HEADER_LEN:]
    if crc32c(context + frame[4:20] + body) != stored_crc:
        raise ValueError("frame checksum mismatch")
    if encoding == ENCODING_RAW:
        if len(body) != raw_len:
            raise ValueError("raw frame length mismatch")
        raw = body
    elif encoding == ENCODING_ZLIB:
        raw = decode_zlib_bounded(body, raw_len, limit=limit)
    else:
        raise ValueError(f"unsupported frame encoding {encoding}")
    return frame_magic, frame_kind, encoding, frame_seq, raw


def encode_history_segment(entries, first_seq, last_seq, save_id, *, compress=True):
    """Pack `(kind, raw_bytes)` entries for `first_seq..=last_seq` into a `TORH` frame."""
    expected = last_seq - first_seq + 1
    if len(entries) != expected:
        raise ValueError("history segment length mismatch")
    packed = bytearray()
    for kind, raw in entries:
        if isinstance(raw, str):
            raw = raw.encode("utf-8")
        packed.append(kind)
        packed.extend(len(raw).to_bytes(4, "little"))
        packed.extend(raw)
    context = save_id.encode("utf-8") + last_seq.to_bytes(8, "little")
    return encode_frame(b"TORH", KIND_HISTORY, first_seq, bytes(packed), context=context, compress=compress)


def decode_history_segment(payload, first_seq, last_seq, save_id):
    """Decode one `TORH` history segment into `[(sequence, kind, raw_bytes), ...]`."""
    if first_seq < 1 or last_seq < first_seq:
        raise ValueError("invalid history segment range")
    context = save_id.encode("utf-8") + last_seq.to_bytes(8, "little")
    _, _, _, _, packed = decode_frame(
        payload, magic=b"TORH", kind=KIND_HISTORY, sequence=first_seq, context=context
    )
    entries = []
    offset = 0
    for sequence in range(first_seq, last_seq + 1):
        if offset + 5 > len(packed):
            raise ValueError("truncated history segment entry")
        kind = packed[offset]
        length = int.from_bytes(packed[offset + 1:offset + 5], "little")
        offset += 5
        if offset + length > len(packed):
            raise ValueError("truncated history segment payload")
        entries.append((sequence, kind, packed[offset:offset + length]))
        offset += length
    if offset != len(packed):
        raise ValueError("trailing bytes in history segment")
    return entries


def read_base(db):
    """Return `(save_id, archive_dict)` from sequence 0 (`TORB`)."""
    frame = db.execute("SELECT frame FROM journal WHERE sequence=0").fetchone()[0]
    _, _, _, _, raw = decode_frame(frame, magic=b"TORB", kind=KIND_BASE, sequence=0)
    base = json.loads(raw)
    return base["save_id"], base["archive"]


def read_journal_entries(db):
    """Return chronological `[(sequence, kind, decoded_json), ...]` across `history` and `journal`."""
    save_id, _ = read_base(db)
    save_context = save_id.encode("utf-8")
    entries = []
    for first_seq, last_seq, payload in db.execute(
        "SELECT first_seq, last_seq, payload FROM history ORDER BY first_seq"
    ).fetchall():
        for sequence, kind, raw in decode_history_segment(payload, first_seq, last_seq, save_id):
            entries.append((sequence, kind, json.loads(raw)))
    for sequence, frame in db.execute(
        "SELECT sequence, frame FROM journal WHERE sequence>0 ORDER BY sequence"
    ).fetchall():
        _, kind, _, _, raw = decode_frame(
            frame, magic=b"TORJ", sequence=sequence, context=save_context
        )
        if kind not in (KIND_RECORD, KIND_WIZARD_MARKER):
            raise ValueError(f"unexpected journal kind {kind}")
        entries.append((sequence, kind, json.loads(raw)))
    entries.sort(key=lambda item: item[0])
    return entries


def read_records(db):
    """Return chronological `Record` dicts across `history` and `journal` (excluding wizard markers)."""
    return [payload for _, kind, payload in read_journal_entries(db) if kind == KIND_RECORD]


def read_max_sequence(db):
    """Return the highest persisted sequence across `journal` and `history`."""
    journal_max = db.execute("SELECT coalesce(max(sequence), 0) FROM journal").fetchone()[0]
    history_max = db.execute("SELECT coalesce(max(last_seq), 0) FROM history").fetchone()[0]
    return max(journal_max, history_max)


def read_history_count(db):
    """Return the total number of journal records covered by rotated `history` segments."""
    return db.execute("SELECT coalesce(sum(last_seq - first_seq + 1), 0) FROM history").fetchone()[0]


def uncompact_history(db):
    """Unpack `TORH` segments back into `journal` `TORJ` rows and drop `history`/`checkpoint`."""
    save_id, _ = read_base(db)
    save_context = save_id.encode("utf-8")
    segments = db.execute(
        "SELECT first_seq, last_seq, payload FROM history ORDER BY first_seq"
    ).fetchall()
    for first_seq, last_seq, payload in segments:
        for sequence, kind, raw in decode_history_segment(payload, first_seq, last_seq, save_id):
            frame = encode_frame(b"TORJ", kind, sequence, raw, context=save_context)
            db.execute("INSERT INTO journal(sequence, frame) VALUES (?, ?)", (sequence, frame))
    db.execute("DELETE FROM history")
    db.execute("DELETE FROM checkpoint")


def read_package_index(db):
    """Decode the single-row `TORP` package index payload bytes."""
    row = db.execute("SELECT payload FROM package WHERE slot=1").fetchone()
    if row is None:
        return None
    _, _, _, _, raw = decode_frame(row[0], magic=b"TORP", kind=KIND_PACKAGE, sequence=0)
    return raw


def encode_package_index(raw, *, compress=False):
    return encode_frame(b"TORP", KIND_PACKAGE, 0, raw, compress=compress)


def read_region_sources(db):
    """Decode all `TORS` compiled region sources as `[(region_id, json_dict), ...]`."""
    results = []
    for region, payload in db.execute("SELECT region, source FROM region_sources ORDER BY region").fetchall():
        _, _, _, _, raw = decode_frame(payload, magic=b"TORS", kind=KIND_SOURCE, sequence=region)
        results.append((region, json.loads(raw)))
    return results


def encode_region_source(region, raw, *, compress=False):
    return encode_frame(b"TORS", KIND_SOURCE, region, raw, compress=compress)


def decode_region_record(frame, record_id):
    """Decode one `TORR` detached region record frame."""
    _, _, _, _, raw = decode_frame(frame, magic=b"TORR", kind=KIND_REGION, sequence=record_id)
    return json.loads(raw)


def authoritative_floor_activation(reference, shared):
    """Reconstruct the strict boundary clock overlay without discarding state."""
    if reference is None:
        return None
    if set(reference) != {"state", "wandering"}:
        raise ValueError("invalid floor activation checkpoint reference")
    base = copy.deepcopy(shared["floor_activations"][reference["state"]])
    if base["wandering"] is not None:
        raise ValueError("pooled floor activation must have canonical null wandering")
    base["wandering"] = copy.deepcopy(reference["wandering"])
    return base
