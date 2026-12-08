//! Arithmetic addresses for contiguous procedural-region families.
use crate::RegionId;
use serde::{Deserialize, Serialize};

/// Invert a procedural region ID to its one-based floor and zero-based room.
pub fn procedural_address(
    region: RegionId,
    first: RegionId,
    rooms_per_floor: u64,
    floor_limit: u32,
) -> Option<(u32, usize)> {
    if first.0 == 0 || rooms_per_floor == 0 {
        return None;
    }
    let offset = region.0.checked_sub(first.0)?;
    let floor = offset / rooms_per_floor + 1;
    if floor > u64::from(floor_limit) {
        return None;
    }
    Some((
        floor as u32,
        usize::try_from(offset % rooms_per_floor).ok()?,
    ))
}

/// A validated inclusive region interval for one finite or seed-bounded
/// procedural family. This is geometry, not a claim that any room was visited.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawSpan", deny_unknown_fields)]
pub struct ProceduralRegionSpan {
    first: RegionId,
    rooms_per_floor: u64,
    floor_limit: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSpan {
    first: RegionId,
    rooms_per_floor: u64,
    floor_limit: u32,
}
impl TryFrom<RawSpan> for ProceduralRegionSpan {
    type Error = &'static str;
    fn try_from(value: RawSpan) -> Result<Self, Self::Error> {
        Self::new(value.first, value.rooms_per_floor, value.floor_limit)
            .ok_or("invalid procedural region interval")
    }
}

impl ProceduralRegionSpan {
    pub fn new(first: RegionId, rooms_per_floor: u64, floor_limit: u32) -> Option<Self> {
        let last = rooms_per_floor
            .checked_mul(u64::from(floor_limit))?
            .checked_sub(1)?
            .checked_add(first.0)?;
        if first.0 == 0 || last == u64::MAX {
            return None;
        }
        Some(Self {
            first,
            rooms_per_floor,
            floor_limit,
        })
    }

    pub fn regions(self) -> std::ops::RangeInclusive<RegionId> {
        // Construction and deserialization both certify the interval.
        let last = self.first.0 + (self.rooms_per_floor * u64::from(self.floor_limit) - 1);
        self.first..=RegionId(last)
    }

    pub fn floor_at(self, region: RegionId) -> Option<u32> {
        procedural_address(region, self.first, self.rooms_per_floor, self.floor_limit)
            .map(|(floor, _)| floor)
    }

    pub fn floor_limit(self) -> u32 {
        self.floor_limit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn procedural_region_span_treats_rooms_as_slots_within_floors() {
        let span = ProceduralRegionSpan::new(RegionId(10), 2, 3).unwrap();
        assert_eq!(span.regions(), RegionId(10)..=RegionId(15));
        assert_eq!(span.floor_at(RegionId(9)), None);
        assert_eq!(span.floor_at(RegionId(10)), Some(1));
        assert_eq!(span.floor_at(RegionId(11)), Some(1));
        assert_eq!(span.floor_at(RegionId(12)), Some(2));
        assert_eq!(span.floor_at(RegionId(15)), Some(3));
        assert_eq!(span.floor_at(RegionId(16)), None);
        let mut encoded = serde_json::to_value(span).unwrap();
        assert_eq!(
            serde_json::from_value::<ProceduralRegionSpan>(encoded.clone()).unwrap(),
            span
        );
        encoded["rooms_per_floor"] = serde_json::json!(0);
        assert!(serde_json::from_value::<ProceduralRegionSpan>(encoded).is_err());
        for (first, rooms, max) in [
            (0, 2, 3),
            (1, 0, 3),
            (1, 2, 0),
            (u64::MAX - 1, 2, 2),
            (1, u64::MAX, 2),
        ] {
            assert!(ProceduralRegionSpan::new(RegionId(first), rooms, max).is_none());
        }
    }
}
