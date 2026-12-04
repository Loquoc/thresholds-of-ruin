//! Bounded, streamed zstd compression for checkpoint JSON and save frames.
//!
//! The checkpoint is serialized straight into a zstd stream, so no second JSON
//! payload is allocated. [`super::codec`] seals the stream into a frame whose
//! header records the decoded length and checksum. Both encoded and decoded
//! sizes keep the 64 MiB cap.
use serde::Serialize;
use std::cell::Cell;
use std::io::{self, Write};
use zstd::stream::raw::{DParameter, Decoder, InBuffer, Operation, OutBuffer};

pub(crate) const LIMIT: usize = tor_simulation::checkpoint::ARCHIVE_BYTE_LIMIT;
/// Background payloads (checkpoints and history segments) are written once
/// and read on every open, so they use a denser level.
pub(super) const DENSE_LEVEL: i32 = 9;
/// Frames encoded on the simulation thread (journal tail, region, package and
/// source rows) favour encoding speed.
pub(super) const FAST_LEVEL: i32 = 3;
/// Largest decoder window: 32 MiB, above any window the levels above produce,
/// so a hostile frame cannot ask for an unbounded window allocation.
const WINDOW_LOG_MAX: u32 = 25;

/// Only the encoder's own size bounds establish a permanent capacity failure.
/// Writer, serialization and resource errors remain unclassified/retryable.
#[derive(Debug)]
pub(crate) enum EncodeError {
    CapacityExceeded,
    Other(io::Error),
}
impl EncodeError {
    fn into_io(self) -> io::Error {
        match self {
            Self::CapacityExceeded => invalid(),
            Self::Other(error) => error,
        }
    }
}

#[derive(Clone, Copy)]
enum EncodeFailure {
    Capacity,
    Other,
}
fn retain_first_failure(failure: &Cell<Option<EncodeFailure>>, kind: EncodeFailure) {
    if failure.get().is_none() {
        failure.set(Some(kind));
    }
}

struct Bounded<'a, W> {
    inner: W,
    bytes: usize,
    limit: usize,
    failure: &'a Cell<Option<EncodeFailure>>,
}
impl<W: Write> Write for Bounded<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > self.limit.saturating_sub(self.bytes) {
            retain_first_failure(self.failure, EncodeFailure::Capacity);
            return Err(invalid());
        }
        let written = self.inner.write(bytes).inspect_err(|error| {
            // write_all retries Interrupted; a recovered interruption must not
            // mask a later real capacity failure.
            if error.kind() != io::ErrorKind::Interrupted {
                retain_first_failure(self.failure, EncodeFailure::Other);
            }
        })?;
        self.bytes += written;
        Ok(written)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush().inspect_err(|_| {
            retain_first_failure(self.failure, EncodeFailure::Other);
        })
    }
}
fn invalid() -> io::Error {
    io::Error::other("invalid or oversized checkpoint payload")
}

/// The counting diagnostic and storage worker use precisely the same encoder.
pub(crate) fn write_json<T: Serialize, W: Write>(value: &T, output: W) -> io::Result<W> {
    write_limited(value, output, LIMIT)
}
fn write_limited<T: Serialize, W: Write>(value: &T, output: W, limit: usize) -> io::Result<W> {
    write_encoding(value, output, limit, DENSE_LEVEL)
}

pub(crate) fn write_json_classified<T: Serialize, W: Write>(
    value: &T,
    output: W,
) -> Result<(W, usize), EncodeError> {
    write_encoding_classified(value, output, LIMIT, DENSE_LEVEL)
}

/// A reduced actual-process fault-injection ceiling. It can never expand the
/// production encoder limit, and does not change decoding or admission limits.
pub(super) fn write_json_classified_with_limit<T: Serialize, W: Write>(
    value: &T,
    output: W,
    limit: usize,
) -> Result<(W, usize), EncodeError> {
    write_encoding_classified(value, output, limit.min(LIMIT), DENSE_LEVEL)
}

fn write_encoding<T: Serialize, W: Write>(
    value: &T,
    output: W,
    limit: usize,
    level: i32,
) -> io::Result<W> {
    write_encoding_classified(value, output, limit, level)
        .map(|(output, _)| output)
        .map_err(EncodeError::into_io)
}

/// Streams `value` as compact JSON into one zstd frame. Returns the output and
/// the JSON byte count; both are bounded by `limit`.
fn write_encoding_classified<T: Serialize, W: Write>(
    value: &T,
    output: W,
    limit: usize,
    level: i32,
) -> Result<(W, usize), EncodeError> {
    let failure = Cell::new(None);
    let result = (|| {
        let output = Bounded {
            inner: output,
            bytes: 0,
            limit,
            failure: &failure,
        };
        let mut encoder = zstd::stream::write::Encoder::new(output, level)?;
        let raw_bytes = write_json_input(value, &mut encoder, limit, &failure)?;
        let output = encoder.finish()?;
        Ok((output.inner, raw_bytes))
    })();
    result.map_err(|error| {
        if matches!(failure.get(), Some(EncodeFailure::Capacity)) {
            EncodeError::CapacityExceeded
        } else {
            EncodeError::Other(error)
        }
    })
}

fn write_json_input<T: Serialize, W: Write>(
    value: &T,
    output: &mut W,
    limit: usize,
    failure: &Cell<Option<EncodeFailure>>,
) -> io::Result<usize> {
    // Serde emits small punctuation/number tokens. Batch compression input
    // in fixed memory rather than making a compression call for every token.
    let mut json = Bounded {
        inner: io::BufWriter::with_capacity(64 * 1024, output),
        bytes: 0,
        limit,
        failure,
    };
    serde_json::to_writer(&mut json, value).map_err(|error| {
        // Record a serialization error before buffered writers are dropped;
        // a later best-effort drain must not relabel the original failure.
        retain_first_failure(failure, EncodeFailure::Other);
        io::Error::other(error)
    })?;
    let bytes = json.bytes;
    // Flush the input buffer without a compressor flush, and propagate failures.
    json.inner
        .into_inner()
        .map_err(|error| error.into_error())?;
    Ok(bytes)
}

/// One zstd frame of `raw`, with its content size recorded.
pub(super) fn compress(raw: &[u8], level: i32) -> io::Result<Vec<u8>> {
    zstd::bulk::compress(raw, level)
}

/// Decodes exactly one zstd frame of at most `limit` bytes, and exactly
/// `declared` bytes when given. Trailing input, a second frame and truncation
/// are rejected. The output grows from the compressed size rather than
/// trusting a declared length, so malformed input cannot force a large
/// up-front allocation.
pub(super) fn decompress_bounded(
    mut input: &[u8],
    declared: Option<usize>,
    limit: usize,
) -> io::Result<Vec<u8>> {
    let ceiling = declared.unwrap_or(limit);
    if ceiling > limit {
        return Err(invalid());
    }
    let mut decoder = Decoder::new()?;
    decoder.set_parameter(DParameter::WindowLogMax(WINDOW_LOG_MAX))?;
    let mut decoded = Vec::new();
    let initial = input
        .len()
        .saturating_mul(4)
        .clamp(4096, 256 * 1024)
        .min(ceiling);
    decoded.try_reserve_exact(initial).map_err(|_| invalid())?;
    loop {
        if decoded.len() == decoded.capacity() {
            if decoded.len() >= ceiling {
                // Probe one more byte: any further output exceeds the bound.
                let mut probe = [0u8; 1];
                let mut source = InBuffer::around(input);
                let mut target = OutBuffer::around(&mut probe[..]);
                let hint = decoder
                    .run(&mut source, &mut target)
                    .map_err(|_| invalid())?;
                if target.pos() > 0 {
                    return Err(invalid());
                }
                input = &input[source.pos()..];
                if hint == 0 {
                    break;
                }
                if source.pos() == 0 {
                    return Err(invalid());
                }
                continue;
            }
            let next = decoded.capacity().max(4096).saturating_mul(2).min(ceiling);
            decoded
                .try_reserve_exact(next - decoded.len())
                .map_err(|_| invalid())?;
        }
        let before_out = decoded.len();
        let mut source = InBuffer::around(input);
        let hint = {
            let position = decoded.len();
            let mut target = OutBuffer::around_pos(&mut decoded, position);
            decoder
                .run(&mut source, &mut target)
                .map_err(|_| invalid())?
        };
        let consumed = source.pos();
        input = &input[consumed..];
        if hint == 0 {
            break;
        }
        if consumed == 0 && decoded.len() == before_out && decoded.len() < decoded.capacity() {
            // No progress with room to write: the input is truncated.
            return Err(invalid());
        }
    }
    if !input.is_empty() || declared.is_some_and(|declared| decoded.len() != declared) {
        return Err(invalid());
    }
    Ok(decoded)
}

/// Decodes a checkpoint body written by [`write_json`].
#[cfg(test)]
pub(crate) fn decode(bytes: &[u8]) -> io::Result<Vec<u8>> {
    if bytes.len() > LIMIT {
        return Err(invalid());
    }
    decompress_bounded(bytes, None, LIMIT)
}

#[cfg(test)]
pub(super) fn write_json_with_test_limit<T: Serialize, W: Write>(
    value: &T,
    output: W,
    limit: usize,
) -> io::Result<W> {
    write_limited(value, output, limit)
}

#[cfg(test)]
pub(super) fn write_json_classified_with_test_limit<T: Serialize, W: Write>(
    value: &T,
    output: W,
    limit: usize,
) -> Result<(W, usize), EncodeError> {
    write_encoding_classified(value, output, limit, DENSE_LEVEL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_limit_preserves_default_encoding_and_classifies_overflow() {
        let value = vec!["checkpoint payload"; 32];
        assert!(matches!(
            write_json_classified_with_limit(&value, Vec::new(), 0),
            Err(EncodeError::CapacityExceeded)
        ));
        assert_eq!(
            write_json_classified_with_limit(&value, Vec::new(), usize::MAX).unwrap(),
            write_json_classified(&value, Vec::new()).unwrap()
        );
    }

    #[test]
    fn classified_capacity_distinguishes_raw_and_encoded_bounds() {
        let value = vec![0_u8; 2_048];
        let raw = serde_json::to_vec(&value).unwrap();
        let (encoded, raw_len) = write_json_classified(&value, Vec::new()).unwrap();
        assert_eq!(raw_len, raw.len());
        assert_eq!(decode(&encoded).unwrap(), raw);
        assert!(encoded.len() < raw.len() - 1);
        assert!(matches!(
            write_json_classified_with_test_limit(&value, Vec::new(), raw.len() - 1),
            Err(EncodeError::CapacityExceeded)
        ));
        let value = "a";
        let raw = serde_json::to_vec(value).unwrap();
        let (encoded, _) = write_json_classified(&value, Vec::new()).unwrap();
        assert!(raw.len() < encoded.len() - 1);
        assert!(matches!(
            write_json_classified_with_test_limit(&value, Vec::new(), encoded.len() - 1),
            Err(EncodeError::CapacityExceeded)
        ));
        assert_eq!(
            write_json_classified_with_test_limit(&value, Vec::new(), encoded.len())
                .unwrap()
                .0,
            encoded
        );
    }

    #[test]
    fn classified_writer_and_serialization_errors_are_not_capacity_failures() {
        struct ResourceFailure;
        impl Write for ResourceFailure {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::Error::new(
                    io::ErrorKind::OutOfMemory,
                    "invalid or oversized checkpoint payload",
                ))
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        match write_json_classified(&"valid", ResourceFailure) {
            Err(EncodeError::Other(error)) => assert_eq!(error.kind(), io::ErrorKind::OutOfMemory),
            _ => panic!("writer/resource failure must remain unclassified"),
        }
        struct InvalidValue;
        impl Serialize for InvalidValue {
            fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
                Err(serde::ser::Error::custom(
                    "invalid or oversized checkpoint payload",
                ))
            }
        }
        assert!(matches!(
            write_json_classified(&InvalidValue, Vec::new()),
            Err(EncodeError::Other(_))
        ));
    }

    #[test]
    fn recovered_writer_interruption_does_not_mask_later_capacity() {
        #[derive(Default)]
        struct InterruptedOnce {
            interrupted: bool,
            bytes: Vec<u8>,
        }
        impl Write for InterruptedOnce {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                if !self.interrupted {
                    self.interrupted = true;
                    return Err(io::Error::from(io::ErrorKind::Interrupted));
                }
                self.bytes.extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let value = vec![0_u8; 2_048];
        let raw = serde_json::to_vec(&value).unwrap();
        let (control, _) = write_json_classified(&value, InterruptedOnce::default()).unwrap();
        assert!(control.interrupted);
        assert_eq!(decode(&control.bytes).unwrap(), raw);
        assert!(matches!(
            write_json_classified_with_test_limit(
                &value,
                InterruptedOnce::default(),
                raw.len() - 1
            ),
            Err(EncodeError::CapacityExceeded)
        ));
    }

    #[test]
    fn serialization_failure_is_not_relabelled_by_buffered_cleanup_capacity() {
        use serde::ser::SerializeSeq;
        struct InvalidAfterData;
        impl Serialize for InvalidAfterData {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let mut sequence = serializer.serialize_seq(Some(2))?;
                sequence.serialize_element("abcdefghij")?;
                Err(serde::ser::Error::custom("fixture serialization failure"))
            }
        }
        let control = vec!["abcdefghij"];
        assert!(serde_json::to_vec(&control).unwrap().len() <= 20);
        assert!(matches!(
            write_encoding_classified(&control, Vec::new(), 20, 1),
            Err(EncodeError::CapacityExceeded)
        ));
        match write_encoding_classified(&InvalidAfterData, Vec::new(), 20, 1) {
            Err(EncodeError::Other(error)) => {
                assert!(error.to_string().contains("fixture serialization failure"))
            }
            _ => panic!("buffer cleanup must not replace the original serialization failure"),
        }
    }

    #[test]
    fn tiny_json_tokens_do_not_make_a_compression_call_per_token() {
        #[derive(Default)]
        struct CompressionInput {
            writes: usize,
            bytes: Vec<u8>,
        }
        impl Write for CompressionInput {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.writes += 1;
                self.bytes.extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let value = vec![[1, 2, 3, 4]; 10_000];
        let mut input = CompressionInput::default();
        let count = write_json_input(&value, &mut input, LIMIT, &Cell::new(None)).unwrap();
        assert_eq!(input.bytes, serde_json::to_vec(&value).unwrap());
        assert_eq!(count, input.bytes.len());
        assert!(input.writes <= 4, "{} compression writes", input.writes);
    }

    #[test]
    fn draining_buffered_json_preserves_bounds_and_reports_write_failure() {
        struct Failing;
        impl Write for Failing {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::Error::new(io::ErrorKind::BrokenPipe, "fixture failure"))
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let value = vec![[1, 2, 3, 4]; 100];
        let expected = serde_json::to_vec(&value).unwrap();
        let mut output = Vec::new();
        assert_eq!(
            write_json_input(&value, &mut output, expected.len(), &Cell::new(None)).unwrap(),
            expected.len()
        );
        assert_eq!(output, expected);
        assert!(write_json_input(
            &value,
            &mut Vec::new(),
            expected.len() - 1,
            &Cell::new(None)
        )
        .is_err());
        assert_eq!(
            write_json_input(&value, &mut Failing, LIMIT, &Cell::new(None))
                .unwrap_err()
                .kind(),
            io::ErrorKind::BrokenPipe
        );
    }

    #[test]
    fn streaming_storage_and_counting_round_trip_identically() {
        struct Counter(usize);
        impl Write for Counter {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.0 += bytes.len();
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let value = serde_json::json!({"navigation": vec![[1,2,3,4]; 10_000], "name": "lit room"});
        let json = serde_json::to_vec(&value).unwrap();
        let encoded = write_json(&value, Vec::new()).unwrap();
        assert_eq!(decode(&encoded).unwrap(), json);
        assert_eq!(write_json(&value, Counter(0)).unwrap().0, encoded.len());
        assert!(encoded.len() * 2 < json.len());
        assert!(write_limited(&value, Vec::new(), 1024).is_err());
        // Output accounting remains correct even for short writes.
        struct Short(Vec<u8>);
        impl Write for Short {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                let n = bytes.len().min(7);
                self.0.extend_from_slice(&bytes[..n]);
                Ok(n)
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        assert_eq!(write_json(&value, Short(Vec::new())).unwrap().0, encoded);
    }

    #[test]
    fn truncated_trailing_repeated_and_foreign_bodies_are_rejected() {
        let encoded = write_json(&vec!["remembered cell"; 10_000], Vec::new()).unwrap();
        let mut malformed = Vec::new();
        for cut in [1, 4, 8, 16] {
            malformed.push(encoded[..encoded.len() - cut].to_vec());
        }
        let mut trailing = encoded.clone();
        trailing.push(0);
        malformed.push(trailing);
        let mut second = encoded.clone();
        second.extend_from_slice(&encoded);
        malformed.push(second);
        let mut magic = encoded.clone();
        magic[0] ^= 0xff;
        malformed.push(magic);
        malformed.push(b"{\"version\":24}".to_vec());
        malformed.push(Vec::new());
        for bytes in malformed {
            assert!(decode(&bytes).is_err());
        }
    }

    #[test]
    fn streaming_decode_grows_across_multiple_chunks_and_rejects_excess_expansion() {
        // Exceeds the 256 KiB initial decode buffer so growth and exact-end checks run.
        let value: Vec<String> = (0..12_000)
            .map(|i| format!("cell-{i:05}-appearance-stone-floor"))
            .collect();
        let raw = serde_json::to_vec(&value).unwrap();
        assert!(raw.len() > 300 * 1024);
        let encoded = write_json(&value, Vec::new()).unwrap();
        assert_eq!(decode(&encoded).unwrap(), raw);
        assert_eq!(
            decompress_bounded(&encoded, Some(raw.len()), LIMIT).unwrap(),
            raw
        );
        // Under-declaring by one byte hits the one-byte probe and fails closed.
        assert!(decompress_bounded(&encoded, Some(raw.len() - 1), LIMIT).is_err());
        // Over-declaring fails closed at the end of the frame.
        assert!(decompress_bounded(&encoded, Some(raw.len() + 1), LIMIT).is_err());
        // Neither the declared size nor the frame may exceed the limit.
        assert!(decompress_bounded(&encoded, None, raw.len() - 1).is_err());
        assert!(decompress_bounded(&encoded, Some(LIMIT + 1), LIMIT).is_err());
        // A bulk frame (with recorded content size) decodes the same way.
        let bulk = compress(&raw, FAST_LEVEL).unwrap();
        assert_eq!(
            decompress_bounded(&bulk, Some(raw.len()), LIMIT).unwrap(),
            raw
        );
        assert!(decompress_bounded(&bulk, Some(raw.len() - 1), LIMIT).is_err());
    }
}
