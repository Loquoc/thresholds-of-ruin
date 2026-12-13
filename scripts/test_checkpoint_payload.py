"""The diagnostic decoder preserves the production frame's resource bounds."""
import unittest
from unittest import mock

from checkpoint_payload import (
    ENCODING_RAW, ENCODING_ZSTD, FRAME_HEADER_LEN, KIND_BASE, KIND_RECORD, KIND_WIZARD_MARKER,
    LIMIT, compress_zstd, crc32c, decode_checkpoint_payload, decode_frame, decode_history_segment,
    encode_checkpoint_payload, encode_frame, encode_history_segment, entry_id,
    expand_entry_references,
)

SAVE_ID = "00000000-0000-4000-8000-000000000001"


def reseal(frame, *, raw_len=None, body=None, save_id=SAVE_ID):
    """Rebuild a checkpoint frame with a valid checksum around altered fields."""
    header = bytearray(frame[:FRAME_HEADER_LEN])
    if raw_len is not None:
        header[16:20] = raw_len.to_bytes(4, "little")
    body = frame[FRAME_HEADER_LEN:] if body is None else body
    header[20:24] = crc32c(save_id.encode() + bytes(header[4:20]) + body).to_bytes(4, "little")
    return bytes(header) + body


class CheckpointPayload(unittest.TestCase):
    def test_crc32c_matches_independent_standard_vectors(self):
        for data, expected in [(b"", 0), (b"123456789", 0xe3069283), (b"abc", 0x364b3fb7)]:
            with self.subTest(data=data):
                self.assertEqual(crc32c(data), expected)

    def test_valid_empty_and_large_checkpoints_round_trip(self):
        for raw in (b"", b'{}', b'"remembered cell"' * 10000):
            for compress in (False, True):
                with self.subTest(length=len(raw), compress=compress):
                    frame = encode_checkpoint_payload(raw, 7, SAVE_ID, compress=compress)
                    self.assertEqual(frame[:4], b"TORC")
                    self.assertEqual(decode_checkpoint_payload(frame), raw)
                    self.assertEqual(
                        decode_checkpoint_payload(frame, sequence=7, save_id=SAVE_ID), raw)
        large = encode_checkpoint_payload(b'"remembered cell"' * 10000, 7, SAVE_ID)
        self.assertEqual(large[7], ENCODING_ZSTD)
        self.assertEqual(encode_checkpoint_payload(b"{}", 7, SAVE_ID)[7], ENCODING_RAW)

    def test_checkpoint_checksum_binds_save_identity_and_sequence(self):
        frame = encode_checkpoint_payload(b'{"game":{}}' * 100, 7, SAVE_ID)
        for sequence, save_id in [(8, SAVE_ID), (7, "00000000-0000-4000-8000-000000000002")]:
            with self.subTest(sequence=sequence, save_id=save_id), self.assertRaises(ValueError):
                decode_checkpoint_payload(frame, sequence=sequence, save_id=save_id)

    def test_corrupt_truncated_and_trailing_streams_fail(self):
        raw = b'{"game":{},"shared":{"cells":"' + b"floor," * 400 + b'"}}'
        valid = encode_checkpoint_payload(raw, 7, SAVE_ID)
        self.assertEqual(valid[7], ENCODING_ZSTD)
        body = valid[FRAME_HEADER_LEN:]
        second = compress_zstd(b"{}")
        structural = [
            b'{"version":24}', valid[:FRAME_HEADER_LEN - 1],
            reseal(valid, body=body[:-1]),
            reseal(valid, body=body + b"x"),
            reseal(valid, body=body + second),
            reseal(valid, raw_len=len(raw) - 1),
            reseal(valid, raw_len=len(raw) + 1),
        ]
        for index in (0, 4, 6, 7):
            damaged = bytearray(valid)
            damaged[index] ^= 0xff
            structural.append(bytes(damaged))
        for payload in structural:
            with self.subTest(length=len(payload)), self.assertRaises(ValueError):
                decode_checkpoint_payload(payload)
        for index in (8, 16, 20, FRAME_HEADER_LEN, len(valid) - 1):
            damaged = bytearray(valid)
            damaged[index] ^= 1
            with self.subTest(index=index), self.assertRaises(ValueError):
                decode_checkpoint_payload(bytes(damaged), sequence=7, save_id=SAVE_ID)

    def test_oversized_declaration_is_rejected_before_decompression(self):
        frame = reseal(encode_checkpoint_payload(b'{}' * 1000, 7, SAVE_ID), raw_len=LIMIT + 1)
        with mock.patch('checkpoint_payload._zstd_backend',
                        side_effect=AssertionError('must reject first')):
            with self.assertRaises(ValueError):
                decode_checkpoint_payload(frame)

    def test_compression_bomb_is_limited_by_the_declared_size(self):
        frame = encode_checkpoint_payload(b'A' * (1024 * 1024), 7, SAVE_ID)
        with self.assertRaises(ValueError):
            decode_checkpoint_payload(reseal(frame, raw_len=1))

    def test_frame_format_8_and_history_segments_round_trip_and_reject_tampering(self):
        raw = b'{"repeated":"payload"}' * 40
        compressed = encode_frame(b"TORB", KIND_BASE, 0, raw, compress=True)
        self.assertEqual(int.from_bytes(compressed[4:6], "little"), 8)
        self.assertEqual(compressed[7], ENCODING_ZSTD)
        self.assertLess(len(compressed), len(raw))
        self.assertEqual(decode_frame(compressed, magic=b"TORB", kind=KIND_BASE, sequence=0)[4], raw)
        with self.assertRaises(ValueError):
            decode_frame(compressed[:-1] + bytes([compressed[-1] ^ 1]), magic=b"TORB")
        segment = encode_history_segment(
            [(KIND_RECORD, b'{"entry":1}'), (KIND_WIZARD_MARKER, b"true")],
            1, 2, SAVE_ID,
        )
        self.assertEqual(
            decode_history_segment(segment, 1, 2, SAVE_ID),
            [(1, KIND_RECORD, b'{"entry":1}'), (2, KIND_WIZARD_MARKER, b"true")],
        )
        with self.assertRaises(ValueError):
            decode_history_segment(segment, 1, 2, "00000000-0000-4000-8000-000000000002")


    def test_entry_ids_match_the_server_derivation(self):
        # Same vector as the server's entry_ids unit test (key [1; 16], position 0).
        keys = [(0, bytes([1] * 16))]
        self.assertEqual(entry_id(keys, 0), "419f3760-136f-8505-b950-a46561e7444b")
        self.assertNotEqual(entry_id(keys, 1), entry_id(keys, 0))
        rekeyed = keys + [(5, bytes([2] * 16))]
        self.assertEqual(entry_id(rekeyed, 4), entry_id(keys, 4))
        self.assertEqual(entry_id(rekeyed, 5), entry_id([(0, bytes([2] * 16))], 5))


    def test_stored_entry_references_expand_relative_to_the_record(self):
        keys = [(0, bytes([1] * 16))]
        record = {"entry": {"content": {"type": "intention_started", "admission": "^1",
                                        "intention": 4}},
                  "receipt": {"command": {"type": "rewind", "target": "^3"}},
                  "text": "^2", "other": {"admission": "kept-full-id"}}
        expand_entry_references(record, keys, 5)
        self.assertEqual(record["entry"]["content"]["admission"], entry_id(keys, 4))
        self.assertEqual(record["receipt"]["command"]["target"], entry_id(keys, 2))
        self.assertEqual(record["text"], "^2", "only reference fields expand")
        self.assertEqual(record["other"]["admission"], "kept-full-id")
        turn = {"content": {"type": "intention_started", "admission": "^0"}}
        expand_entry_references(turn, keys, 5)
        self.assertEqual(turn["content"]["admission"], entry_id(keys, 5),
                         "an AI turn names itself")
        for bad in ("^6", "^65"):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                expand_entry_references({"admission": bad}, keys, 5)


if __name__ == '__main__':
    unittest.main()
