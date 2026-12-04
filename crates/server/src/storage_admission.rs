//! Pre-publication size checks: a checkpoint or region record admitted
//! between captures must fit the same encoder bounds the writer applies.
use super::*;

#[cfg(test)]
thread_local! {
    pub(super) static HISTORY_ADMISSION_TEST_LIMIT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    pub(super) static HISTORY_ADMISSION_TEST_SIZE: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}
/// Test-only scoped fault on the actual checkpoint encoder, not an alternate
/// storage path. Thread affinity and Drop preserve nested/parallel test isolation.
#[cfg(test)]
pub(crate) struct HistoryAdmissionTestLimit {
    previous: Option<usize>,
    previous_size: Option<usize>,
    _thread: std::marker::PhantomData<std::rc::Rc<()>>,
}
#[cfg(test)]
impl HistoryAdmissionTestLimit {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            previous: HISTORY_ADMISSION_TEST_LIMIT.with(|value| value.replace(Some(limit))),
            previous_size: HISTORY_ADMISSION_TEST_SIZE.with(|value| value.replace(None)),
            _thread: std::marker::PhantomData,
        }
    }
    pub(crate) fn required_bytes(&self) -> Option<usize> {
        HISTORY_ADMISSION_TEST_SIZE.with(std::cell::Cell::get)
    }
}
#[cfg(test)]
impl Drop for HistoryAdmissionTestLimit {
    fn drop(&mut self) {
        HISTORY_ADMISSION_TEST_LIMIT.with(|value| value.set(self.previous));
        HISTORY_ADMISSION_TEST_SIZE.with(|value| value.set(self.previous_size));
    }
}
/// Counts the encoder's compressed output without retaining it.
#[cfg(test)]
#[derive(Default)]
pub(super) struct HistoryAdmissionCounter {
    bytes: usize,
}
#[cfg(test)]
impl std::io::Write for HistoryAdmissionCounter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.bytes = self
            .bytes
            .checked_add(bytes.len())
            .ok_or_else(|| std::io::Error::other("test size overflow"))?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub(super) fn admit_history_checkpoint(checkpoint: &DiskCheckpoint) -> Result<(), Failure> {
    if !checkpoint.record_expansion_within_limit().or_storage()? {
        return Err(storage_failure());
    }
    #[cfg(test)]
    if let Some(limit) = HISTORY_ADMISSION_TEST_LIMIT.with(std::cell::Cell::get) {
        // The exact ceiling is the larger of the raw and compressed sizes.
        let (counted, raw_len) =
            checkpoint_codec::write_json_classified(checkpoint, HistoryAdmissionCounter::default())
                .map_err(|_| storage_failure())?;
        let required = counted.bytes.max(raw_len);
        HISTORY_ADMISSION_TEST_SIZE.with(|value| value.set(Some(required)));
        return checkpoint_codec::write_json_with_test_limit(checkpoint, std::io::sink(), limit)
            .map(|_| ())
            .or_storage();
    }
    checkpoint_codec::write_json(checkpoint, std::io::sink())
        .map(|_| ())
        .or_storage()
}
#[cfg(test)]
thread_local! {
    pub(super) static REGION_ADMISSION_TEST_LIMIT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    pub(super) static REGION_ADMISSION_TEST_MEASUREMENTS: std::cell::Cell<(usize,usize)> = const { std::cell::Cell::new((0,0)) };
}
#[cfg(test)]
pub(crate) struct RegionAdmissionTestLimit {
    previous: Option<usize>,
    measurements: (usize, usize),
    _thread: std::marker::PhantomData<std::rc::Rc<()>>,
}
#[cfg(test)]
impl RegionAdmissionTestLimit {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            previous: REGION_ADMISSION_TEST_LIMIT.with(|v| v.replace(Some(limit))),
            measurements: REGION_ADMISSION_TEST_MEASUREMENTS.with(|v| v.replace((0, 0))),
            _thread: std::marker::PhantomData,
        }
    }
    pub(crate) fn measurements(&self) -> (usize, usize) {
        REGION_ADMISSION_TEST_MEASUREMENTS.with(std::cell::Cell::get)
    }
}
#[cfg(test)]
impl Drop for RegionAdmissionTestLimit {
    fn drop(&mut self) {
        REGION_ADMISSION_TEST_LIMIT.with(|v| v.set(self.previous));
        REGION_ADMISSION_TEST_MEASUREMENTS.with(|v| v.set(self.measurements));
    }
}
/// Actual detached-row JSON ceiling, without allocating a payload copy.
pub(super) fn admit_region_record(record: &tor_simulation::RegionRecord) -> Result<(), Failure> {
    struct Counter {
        bytes: usize,
        limit: usize,
    }
    impl std::io::Write for Counter {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if bytes.len() > self.limit.saturating_sub(self.bytes) {
                return Err(std::io::Error::other("region record exceeds capacity"));
            }
            self.bytes += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    #[cfg(test)]
    if let Some(limit) = REGION_ADMISSION_TEST_LIMIT.with(std::cell::Cell::get) {
        let mut measured = Counter {
            bytes: 0,
            limit: codec::MAX_REGION,
        };
        serde_json::to_writer(&mut measured, record).or_storage()?;
        REGION_ADMISSION_TEST_MEASUREMENTS.with(|v| {
            let (count, max) = v.get();
            v.set((count + 1, max.max(measured.bytes)));
        });
        return serde_json::to_writer(&mut Counter { bytes: 0, limit }, record).or_storage();
    }
    serde_json::to_writer(
        &mut Counter {
            bytes: 0,
            limit: codec::MAX_REGION,
        },
        record,
    )
    .or_storage()
}
