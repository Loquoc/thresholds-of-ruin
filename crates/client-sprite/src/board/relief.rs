//! Compress a vertical stack without turning a known gap or a lintel into floor.
use super::*;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) enum Relief {
    #[default]
    Level,
    Drop,
    Ledge,
    LowCeiling,
    UpperDoor(bool),
}

impl Relief {
    pub(crate) fn between(
        wall: bool,
        above: Option<(bool, Option<bool>)>,
        below: Option<bool>,
    ) -> Self {
        match (wall, above, below) {
            (_, Some((_, Some(open))), _) => Self::UpperDoor(open),
            (true, Some((false, None)), _) => Self::Ledge,
            (false, Some((true, None)), _) => Self::LowCeiling,
            (false, _, Some(false)) => Self::Drop,
            _ => Self::Level,
        }
    }
    pub(crate) fn cover(self) -> bool {
        matches!(self, Self::LowCeiling | Self::UpperDoor(false) | Self::Drop)
    }
    pub(super) fn note(self) -> Option<&'static str> {
        Some(match self {
            Self::Level => return None,
            Self::Drop => "The ground drops away here.",
            Self::Ledge => "There is a low ledge here.",
            Self::LowCeiling => "A low ceiling blocks the way.",
            Self::UpperDoor(false) => "A closed door blocks the way overhead.",
            Self::UpperDoor(true) => "The doorway above is open.",
        })
    }
    pub(super) fn draw(self, c: &mut Canvas, r: Rect, shade: u32) {
        let unit = (r.w / 16).max(1);
        let mut brick = |x, y, w, h, color| {
            c.fill(
                Rect::new(r.x + x * unit, r.y + y * unit, w * unit, h * unit),
                mix(color, INK, shade),
            );
        };
        match self {
            Self::Level => {}
            Self::Drop => {
                // Stepped rim around an irregular, recessed opening.
                brick(3, 2, 9, 12, 0x817561);
                brick(1, 4, 14, 8, 0x817561);
                brick(3, 3, 9, 10, 0x343444);
                brick(2, 5, 12, 7, 0x252839);
                brick(3, 7, 10, 5, 0x090c19);
                brick(5, 5, 6, 8, 0x090c19);
                brick(4, 13, 5, 1, 0xccad76);
                brick(1, 9, 1, 3, 0xab875c);
            }
            Self::Ledge | Self::LowCeiling => {
                let offset = if self == Self::Ledge { 10 } else { 0 };
                brick(0, offset, 16, 6, 0x1f2332);
                for x in [0, 6, 12] {
                    let w = (16 - x).min(5);
                    brick(x, offset, w, 4, 0x56596b);
                    brick(x, offset, w, 1, 0xafa48b)
                }
                // A bracket under the overhead stone.
                if self == Self::LowCeiling {
                    brick(1, 6, 2, 3, 0x252739);
                    brick(12, 6, 3, 2, 0x252739);
                }
            }
            Self::UpperDoor(open) => c.paint(&terrain::door(open), r, INK, shade),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visible_gaps_are_not_inferred_from_missing_heights() {
        assert_eq!(Relief::between(false, None, None), Relief::Level);
        assert_eq!(Relief::between(false, None, Some(true)), Relief::Level);
        assert_eq!(Relief::between(false, None, Some(false)), Relief::Drop);
        assert_eq!(
            Relief::between(true, Some((false, None)), None),
            Relief::Ledge
        );
        assert!(Relief::between(false, Some((false, Some(false))), None).cover());
        assert!(!Relief::between(false, Some((false, Some(true))), None).cover());
    }
}
