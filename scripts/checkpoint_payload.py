"""Bounded decoding and encoding of Frame Format 8 save rows, checkpoints included."""
import bisect
import copy
import hashlib
import hmac
import json
import uuid

LIMIT = 64 * 1024 * 1024

FRAME_VERSION = 8
FRAME_HEADER_LEN = 24
ENCODING_RAW = 0
ENCODING_ZSTD = 1
# Largest zstd window a save frame may ask the decoder for (32 MiB).
ZSTD_WINDOW_LOG_MAX = 25
FAST_LEVEL = 3
DENSE_LEVEL = 9

KIND_BASE = 0
KIND_RECORD = 1
KIND_WIZARD_MARKER = 2
KIND_REGION = 3
KIND_HISTORY = 4
KIND_PACKAGE = 5
KIND_SOURCE = 6
KIND_CHECKPOINT = 7


def crc32c(payload):
    """Independent Castagnoli checksum for diagnostic and corruption fixtures."""
    crc = 0xffffffff
    for byte in payload:
        crc ^= byte
        for _ in range(8):
            crc = (crc >> 1) ^ (0x82f63b78 if crc & 1 else 0)
    return crc ^ 0xffffffff


def _zstd_backend():
    """Return `(compress, decompress)` from the standard library (Python 3.14+)
    or the hash-pinned `zstandard` package in .github/requirements-save-tools.txt."""
    try:
        from compression import zstd
    except ImportError:
        zstd = None
    if zstd is not None:
        def compress(raw, level):
            return zstd.compress(raw, level=level)

        def decompress(body, declared):
            decoder = zstd.ZstdDecompressor(
                options={zstd.DecompressionParameter.window_log_max: ZSTD_WINDOW_LOG_MAX})
            try:
                decoded = decoder.decompress(body, declared + 1)
            except zstd.ZstdError as error:
                raise ValueError("invalid compressed stream") from error
            if not decoder.eof or decoder.unused_data:
                raise ValueError("truncated, trailing or oversized compressed stream")
            return decoded
        return compress, decompress
    try:
        import zstandard
    except ImportError as error:
        raise ValueError("Decoding zstd save frames needs Python 3.14+ or "
                         ".github/requirements-save-tools.txt") from error

    def compress(raw, level):
        return zstandard.ZstdCompressor(level=level).compress(raw)

    def decompress(body, declared):
        decoder = zstandard.ZstdDecompressor(max_window_size=1 << ZSTD_WINDOW_LOG_MAX)
        try:
            content_size = zstandard.frame_content_size(body)
            if content_size > declared:
                raise ValueError("oversized compressed payload")
            return decoder.decompress(body, max_output_size=declared, allow_extra_data=False)
        except zstandard.ZstdError as error:
            raise ValueError("invalid, truncated or trailing compressed stream") from error
    return compress, decompress


def compress_zstd(raw, level=FAST_LEVEL):
    return _zstd_backend()[0](raw, level)


def decode_zstd_bounded(body, declared, *, limit=LIMIT):
    """Decode exactly one zstd frame of exactly `declared` bytes."""
    if declared > limit:
        raise ValueError("oversized compressed payload")
    decoded = _zstd_backend()[1](body, declared)
    if len(decoded) != declared:
        raise ValueError("compressed stream length mismatch")
    return decoded


def encode_frame(magic, kind, sequence, raw, *, context=b"", compress=False, level=FAST_LEVEL):
    """Encode one Frame Format 8 blob (`magic[4]|ver:u16|kind:u8|enc:u8|seq:u64|raw_len:u32|crc32c:u32|body`)."""
    if not isinstance(magic, bytes) or len(magic) != 4:
        raise ValueError("frame magic must be 4 bytes")
    if isinstance(raw, str):
        raw = raw.encode("utf-8")
    encoding = ENCODING_RAW
    body = raw
    if compress and len(raw) >= 512:
        compressed = compress_zstd(raw, level)
        if len(compressed) < len(raw):
            encoding = ENCODING_ZSTD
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
    """Validate and decode one Frame Format 8 blob into `(magic, kind, encoding, sequence, raw)`."""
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
    elif encoding == ENCODING_ZSTD:
        raw = decode_zstd_bounded(body, raw_len, limit=limit)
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
    return encode_frame(b"TORH", KIND_HISTORY, first_seq, bytes(packed), context=context,
                        compress=compress, level=DENSE_LEVEL)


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


def encode_checkpoint_payload(raw, sequence, save_id, *, compress=True):
    """Encode checkpoint JSON as the `TORC` frame bound to `save_id` and `sequence`."""
    return encode_frame(b"TORC", KIND_CHECKPOINT, sequence, raw, context=save_id.encode("utf-8"),
                        compress=compress, level=DENSE_LEVEL)


def decode_checkpoint_payload(payload, *, sequence=None, save_id=None):
    """Decode a stored `TORC` checkpoint frame to its JSON bytes.

    With `save_id`, the checksum (which binds the save identity) is verified,
    as is `sequence` when given. Without it, only the frame structure and the
    bounded payload are checked; use `read_checkpoint` for full verification.
    """
    if not isinstance(payload, bytes) or len(payload) < FRAME_HEADER_LEN:
        raise ValueError("invalid checkpoint frame")
    if save_id is not None:
        return decode_frame(payload, magic=b"TORC", kind=KIND_CHECKPOINT, sequence=sequence,
                            context=save_id.encode("utf-8"))[4]
    if (payload[:4] != b"TORC" or int.from_bytes(payload[4:6], "little") != FRAME_VERSION
            or payload[6] != KIND_CHECKPOINT):
        raise ValueError("invalid checkpoint frame")
    if sequence is not None and int.from_bytes(payload[8:16], "little") != sequence:
        raise ValueError("unexpected checkpoint sequence")
    raw_len = int.from_bytes(payload[16:20], "little")
    body = payload[FRAME_HEADER_LEN:]
    if payload[7] == ENCODING_RAW:
        if len(body) != raw_len:
            raise ValueError("raw frame length mismatch")
        return body
    if payload[7] != ENCODING_ZSTD:
        raise ValueError(f"unsupported frame encoding {payload[7]}")
    return decode_zstd_bounded(body, raw_len)


def read_checkpoint(db):
    """Return the verified `(sequence, checkpoint_json_bytes)`, or None without one."""
    row = db.execute("SELECT sequence, payload FROM checkpoint WHERE slot=1").fetchone()
    if row is None:
        return None
    save_id, _ = read_base(db)
    return row[0], decode_checkpoint_payload(row[1], sequence=row[0], save_id=save_id)


def write_checkpoint(db, raw):
    """Replace the stored checkpoint JSON in place with valid framing, keeping
    its sequence, so logical corruption reaches the server's own validation."""
    sequence = db.execute("SELECT sequence FROM checkpoint WHERE slot=1").fetchone()[0]
    save_id, _ = read_base(db)
    db.execute("UPDATE checkpoint SET payload=? WHERE slot=1",
               (encode_checkpoint_payload(raw, sequence, save_id),))


def read_base(db):
    """Return `(save_id, archive_dict)` from sequence 0 (`TORB`)."""
    frame = db.execute("SELECT frame FROM journal WHERE sequence=0").fetchone()[0]
    _, _, _, _, raw = decode_frame(frame, magic=b"TORB", kind=KIND_BASE, sequence=0)
    base = json.loads(raw)
    return base["save_id"], base["archive"]


ENTRY_ID_DOMAIN = b"tor-journal-entry-id-v1\0"
ENTRY_KEY_LEN = 16


def read_entry_keys(db):
    """Return the save's `[(first_record_position, key), ...]` entry keys."""
    rows = db.execute("SELECT first_record, key FROM entry_keys ORDER BY first_record").fetchall()
    if (not rows or rows[0][0] != 0
            or any(not isinstance(key, bytes) or len(key) != ENTRY_KEY_LEN for _, key in rows)):
        raise ValueError("invalid entry keys")
    return rows


def entry_id(keys, position):
    """The ID of the record at `position`: a version 8 UUID from the first
    122 bits of HMAC-SHA256(key, domain || position) for the covering key."""
    index = bisect.bisect_right([first for first, _ in keys], position) - 1
    digest = bytearray(hmac.new(keys[index][1], ENTRY_ID_DOMAIN + position.to_bytes(8, "little"),
                                hashlib.sha256).digest()[:16])
    digest[6] = (digest[6] & 0x0f) | 0x80
    digest[8] = (digest[8] & 0x3f) | 0x80
    return str(uuid.UUID(bytes=bytes(digest)))


# Stored references to an entry up to this many records back are written as
# "^N" (N records before the referring record) rather than the full ID. An AI
# turn is its own admission and refers to itself as "^0".
ENTRY_REFERENCE_WINDOW = 64
ENTRY_REFERENCE_FIELDS = frozenset({"admission", "journey", "boundary", "id", "target"})


def expand_entry_references(value, keys, position):
    """Replace stored `"^N"` entry references in one record with full IDs."""
    if isinstance(value, dict):
        for key, child in value.items():
            if (key in ENTRY_REFERENCE_FIELDS and isinstance(child, str) and child.startswith("^")
                    and child[1:].isdigit()
                    and (child[1:] == "0" or not child[1:].startswith("0"))):
                offset = int(child[1:])
                if offset > min(position, ENTRY_REFERENCE_WINDOW):
                    raise ValueError("entry reference outside its window")
                value[key] = entry_id(keys, position - offset)
            else:
                expand_entry_references(child, keys, position)
    elif isinstance(value, list):
        for child in value:
            expand_entry_references(child, keys, position)


def read_journal_entries(db):
    """Return chronological `[(sequence, kind, decoded_json), ...]` across `history` and `journal`.

    Records carry their derived `entry.id`, which the save does not store."""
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
    keys = read_entry_keys(db)
    position = 0
    for _, kind, payload in entries:
        if kind == KIND_RECORD:
            if "id" in payload["entry"]:
                raise ValueError("stored records must not carry an entry id")
            expand_entry_references(payload, keys, position)
            payload["entry"]["id"] = entry_id(keys, position)
            position += 1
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
