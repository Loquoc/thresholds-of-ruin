//! Real-time jump previews should not echo each render wait two poses later.
use bevy::prelude::*;
use std::time::Duration;

#[derive(Default)]
pub(super) struct Cadence {
    previous: Option<Time<Virtual>>,
    steps: [Duration; 4],
}

impl Cadence {
    /// Average only bounded presentation steps. Each interval contributes its
    /// full duration over four poses, so a change of frame rate settles quickly.
    pub(super) fn advance(&mut self, clock: &mut Time<Virtual>) {
        let step = clock.delta();
        if step.is_zero() || clock.is_paused() {
            self.previous = None;
            return;
        }
        if let Some(mut previous) = self.previous {
            self.steps.rotate_left(1);
            self.steps[3] = step;
            previous.advance_by(self.steps.iter().sum::<Duration>() / 4);
            *clock = previous;
        } else {
            self.steps.fill(step);
        }
        self.previous = Some(*clock);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alternating_waits_settle_without_losing_time_or_advancing_a_hold() {
        let mut cadence = Cadence::default();
        let mut clock = Time::<Virtual>::default();
        let mut elapsed = Duration::ZERO;
        for ms in [16, 8, 24, 8, 24, 8, 24, 16, 16, 16, 16] {
            let raw = Duration::from_millis(ms);
            elapsed += raw;
            clock.advance_by(raw);
            cadence.advance(&mut clock);
            assert!(clock.delta().abs_diff(Duration::from_millis(16)) <= Duration::from_millis(2));
        }
        assert_eq!(clock.elapsed(), elapsed);
        clock.advance_by(Duration::ZERO);
        cadence.advance(&mut clock);
        assert_eq!(clock.elapsed(), elapsed);
        clock.advance_by(Duration::from_millis(30));
        cadence.advance(&mut clock);
        assert_eq!(clock.delta(), Duration::from_millis(30));
    }

    #[test]
    fn sustained_rate_changes_settle_in_four_steps() {
        let mut cadence = Cadence::default();
        let mut clock = Time::<Virtual>::default();
        for (input, expected) in [(8, 8), (32, 14), (32, 20), (32, 26), (32, 32)] {
            clock.advance_by(Duration::from_millis(input));
            cadence.advance(&mut clock);
            assert_eq!(clock.delta(), Duration::from_millis(expected));
        }
    }
}
