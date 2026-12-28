//! Moves the world by even steps while frames arrive unevenly.
//!
//! The display shows queued frames at a fixed rate, but the queue takes them
//! in bursts: two quick frames, then one that waits. Moving everything by the
//! time since the last frame draws that burst into every walk and swing. The
//! game's clock instead advances by the recent average and works off any
//! difference slowly. Real time stays exact for measurements and watchdogs.
use bevy::{prelude::*, time::TimeSystems};
use std::{collections::VecDeque, time::Duration};

pub(crate) struct EvenTimePlugin;

impl Plugin for EvenTimePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(First, even_out.after(TimeSystems));
    }
}

const FRAMES: usize = 16;
/// The part of the difference from real time made up in one frame.
const CATCH_UP: f64 = 0.08;
/// A longer frame was a visible stop. The world resumes at the true time.
const STOP_SECS: f64 = 0.1;

#[derive(Default)]
struct Evener {
    recent: VecDeque<f64>,
    /// Seconds the game's clock is behind real time; negative when ahead.
    behind: f64,
}

impl Evener {
    fn step(&mut self, real: f64) -> f64 {
        self.behind += real;
        if real <= 0.0 || real > STOP_SECS {
            self.recent.clear();
            return std::mem::take(&mut self.behind).max(0.0);
        }
        if self.recent.len() == FRAMES {
            self.recent.pop_front();
        }
        self.recent.push_back(real);
        let average = self.recent.iter().sum::<f64>() / self.recent.len() as f64;
        // Never still or backwards, however far ahead a faster rate left us.
        let step = (average + CATCH_UP * (self.behind - average)).max(0.5 * average);
        self.behind -= step;
        step
    }
}

fn even_out(
    mut virtual_time: ResMut<Time<Virtual>>,
    mut time: ResMut<Time>,
    mut evener: Local<Evener>,
    mut before: Local<Time<Virtual>>,
) {
    // Bevy's own step already honors pauses, speed and its longest delta.
    let step = evener.step(virtual_time.delta_secs_f64());
    let mut even = *virtual_time;
    if before.elapsed() > Duration::ZERO {
        // Rewind the raw step, keeping any pause or speed set since.
        even = Time::new_with(*virtual_time.context());
        even.advance_to(before.elapsed());
        even.advance_by(Duration::from_secs_f64(step));
    }
    *virtual_time = even;
    *before = even;
    *time = even.as_generic();
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;

    fn steps(app: &mut App, frames: &[u64]) -> Vec<f32> {
        frames
            .iter()
            .map(|&ms| {
                app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                    ms,
                )));
                app.update();
                app.world().resource::<Time>().delta_secs() * 1000.0
            })
            .collect()
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, EvenTimePlugin));
        app
    }

    fn elapsed(app: &App) -> (f32, f32) {
        let world = app.world();
        (
            world.resource::<Time<Real>>().elapsed_secs() * 1000.0,
            world.resource::<Time>().elapsed_secs() * 1000.0,
        )
    }

    #[test]
    fn bursts_of_frames_move_the_world_evenly_and_keep_real_time() {
        let mut app = app();
        // Two quick frames and a wait, as a full queue at 60 Hz paces them.
        let burst = [12, 12, 26].repeat(40);
        let moved = steps(&mut app, &burst);
        for step in &moved[30..] {
            assert!((step - 16.7).abs() < 2.0, "a step of {step} ms");
        }
        let (real, shown) = elapsed(&app);
        assert!((real - shown).abs() < 20.0, "{real} against {shown}");
        // Measurements still see the true frame.
        assert_eq!(app.world().resource::<Time<Real>>().delta_secs(), 0.026);
    }

    #[test]
    fn a_new_frame_rate_and_a_stop_both_end_at_the_true_time() {
        let mut app = app();
        steps(&mut app, &[36; 40]);
        for step in steps(&mut app, &[16; 200]) {
            assert!(step > 7.9, "time never stands still: {step} ms");
        }
        let (real, shown) = elapsed(&app);
        assert!((real - shown).abs() < 2.0, "{real} against {shown}");

        steps(&mut app, &[200]);
        let (real, shown) = elapsed(&app);
        assert!((real - shown).abs() < 0.1, "{real} against {shown}");
    }

    #[test]
    fn a_paused_world_stands_still() {
        let mut app = app();
        steps(&mut app, &[16; 5]);
        app.world_mut().resource_mut::<Time<Virtual>>().pause();
        let still = steps(&mut app, &[16; 5]);
        assert_eq!(still[1..], [0.0; 4]);
        app.world_mut().resource_mut::<Time<Virtual>>().unpause();
        let moving = steps(&mut app, &[16; 5]);
        assert!(moving[1..].iter().all(|&step| step > 8.0), "{moving:?}");
    }
}
