//! Chooses how many refreshes of the display each frame is held.
//!
//! A frame that takes one and a half refreshes is shown for one, then for two,
//! and every walk limps. Holding all frames equally long looks smoother than
//! showing more of them. The graphics chip works on after a frame is handed
//! over, so the time left before the next tick says nothing about spare
//! capacity. The only way to learn whether sixty frames fit is to try.
use super::ScaleGovernor;
use bevy::prelude::Resource;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
pub(crate) enum Pace {
    /// Start each frame as soon as the last allows.
    #[default]
    Free,
    /// Hold frames for one refresh, if need be with a smaller picture, or else
    /// for two.
    Auto,
    Held(u32),
}

#[derive(Resource)]
pub(crate) struct Pacer {
    quick: bool,
    /// Seconds without a miss in the present mode, or since the last trial.
    calm: f64,
    /// Calm seconds before sixty frames, or a larger picture, are tried.
    patience: f64,
    raise_patience: f64,
    /// The quick mode has lasted, so a miss is a change and not a failed trial.
    proven: bool,
    raising: bool,
    missed: bool,
    /// Meshes on screen when sixty frames last did not fit.
    too_much: Option<usize>,
}

impl Default for Pacer {
    fn default() -> Self {
        Self {
            quick: false,
            calm: 0.0,
            patience: Self::RETRY,
            raise_patience: Self::RAISE,
            proven: false,
            raising: false,
            missed: false,
            too_much: None,
        }
    }
}

#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
impl Pacer {
    /// Seconds to settle before a first try, or one in a lighter scene.
    const SETTLE: f64 = 4.0;
    const RETRY: f64 = 60.0;
    const RAISE: f64 = 15.0;
    const LONGEST: f64 = 480.0;
    /// One window in which about one frame in fifty missed its refresh. Rarer
    /// misses are chance; more show as a limp, and a smaller picture cures it.
    const QUICK_MS: f64 = 16.98;
    /// One in ten. With no smaller picture left, that still walks better than
    /// holding every frame twice as long.
    const SMALLEST_MS: f64 = 18.4;
    /// Too far off for the next smaller picture to help.
    const FAR_MS: f64 = 22.0;
    /// The same for frames held twice as long.
    const STEADY_MS: f64 = 33.8;

    pub(crate) fn hold(&self) -> u32 {
        if self.quick {
            1
        } else {
            2
        }
    }

    /// Takes the mean frame time over a window of `seconds` and the meshes on
    /// screen; returns whether the picture's size changed.
    pub(crate) fn observe(
        &mut self,
        governor: &mut ScaleGovernor,
        mean_ms: f64,
        seconds: f64,
        meshes: usize,
    ) -> bool {
        if self.quick {
            self.observe_quick(governor, mean_ms, seconds, meshes)
        } else {
            self.observe_steady(governor, mean_ms, seconds, meshes)
        }
    }

    fn observe_steady(
        &mut self,
        governor: &mut ScaleGovernor,
        mean_ms: f64,
        seconds: f64,
        meshes: usize,
    ) -> bool {
        // Held frames never run faster than the hold. A full pace is all the
        // governor can see of spare capacity; its trials do the rest.
        let kept = mean_ms <= Self::STEADY_MS;
        let pace = if kept { mean_ms.min(32.0) } else { mean_ms };
        let changed = governor.observe(pace, seconds);
        if changed || governor.step > 0 || mean_ms > ScaleGovernor::MISSED_MS {
            self.calm = 0.0;
            return changed;
        }
        self.calm += seconds;
        let lighter = self.too_much.is_none_or(|failed| meshes * 5 < failed * 4);
        let wait = if lighter { Self::SETTLE } else { self.patience };
        if self.calm < wait {
            return false;
        }
        *self = Self {
            quick: true,
            patience: self.patience,
            too_much: self.too_much,
            ..Self::default()
        };
        // Begin with the full picture: a miss soon finds the size that fits.
        true
    }

    fn observe_quick(
        &mut self,
        governor: &mut ScaleGovernor,
        mean_ms: f64,
        seconds: f64,
        meshes: usize,
    ) -> bool {
        let smallest = governor.step == ScaleGovernor::MAX_STEP;
        let limit = if smallest {
            Self::SMALLEST_MS
        } else {
            Self::QUICK_MS
        };
        if mean_ms <= limit {
            self.missed = false;
            self.calm += seconds;
            if self.calm >= 10.0 {
                self.raising = false;
                self.proven = true;
                self.patience = Self::RETRY;
            }
            if self.calm < self.raise_patience || governor.step == 0 {
                return false;
            }
            self.calm = 0.0;
            self.raising = true;
            governor.set_step(governor.step - 1);
            return true;
        }
        self.calm = 0.0;
        // One bad window is a new level loading; two are the way it runs.
        // A trial that is far off needs no second look.
        let trial = self.raising || !self.proven;
        let hopeless = mean_ms > 20.0 && trial;
        if !std::mem::replace(&mut self.missed, true) && !hopeless {
            return false;
        }
        self.missed = false;
        if !smallest {
            if std::mem::take(&mut self.raising) {
                self.raise_patience = (self.raise_patience * 2.0).min(Self::LONGEST);
            }
            let next = if trial && mean_ms > Self::FAR_MS {
                ScaleGovernor::MAX_STEP
            } else {
                governor.step + 1
            };
            governor.set_step(next);
            return true;
        }
        self.quick = false;
        self.too_much = Some(meshes);
        if !std::mem::take(&mut self.proven) {
            self.patience = (self.patience * 2.0).min(Self::LONGEST);
        }
        governor.set_step(0);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tablet scene: the time a frame needs at the full and smallest picture.
    struct Scene {
        full: f64,
        small: f64,
        meshes: usize,
    }

    const ROGUE: Scene = Scene {
        full: 20.6,
        small: 16.4,
        meshes: 51,
    };
    const MENAGERIE: Scene = Scene {
        full: 28.8,
        small: 26.0,
        meshes: 346,
    };

    #[derive(Default)]
    struct Tablet {
        pacer: Pacer,
        governor: ScaleGovernor,
        quick_seconds: f64,
    }

    impl Tablet {
        fn play(&mut self, scene: &Scene, seconds: f64) {
            let mut at = 0.0;
            while at < seconds {
                let part = f64::from(self.governor.step) / f64::from(ScaleGovernor::MAX_STEP);
                let work = scene.full + (scene.small - scene.full) * part;
                let hold = f64::from(self.pacer.hold());
                let mean = work.max(hold * 1000.0 / 60.0);
                self.pacer
                    .observe(&mut self.governor, mean, 2.0, scene.meshes);
                at += 2.0;
                if self.pacer.quick {
                    self.quick_seconds += 2.0;
                }
            }
        }
    }

    #[test]
    fn a_light_scene_settles_at_sixty_and_keeps_it() {
        let mut tablet = Tablet::default();
        tablet.play(&ROGUE, 10.0);
        assert_eq!(tablet.pacer.hold(), 1);
        tablet.quick_seconds = 0.0;
        tablet.play(&ROGUE, 600.0);
        assert_eq!(tablet.quick_seconds, 600.0, "never back to thirty");
        assert!(tablet.governor.step >= 3, "the size that fits");
    }

    #[test]
    fn a_heavy_scene_stays_at_an_even_thirty_with_rare_trials() {
        let mut tablet = Tablet::default();
        tablet.play(&MENAGERIE, 1200.0);
        assert_eq!(tablet.pacer.hold(), 2);
        assert_eq!(tablet.governor.step, 0, "the full picture fits in thirty");
        assert!(tablet.quick_seconds > 0.0);
        assert!(tablet.quick_seconds < 24.0, "{}", tablet.quick_seconds);
    }

    #[test]
    fn leaving_the_crowd_brings_sixty_back_at_once() {
        let mut tablet = Tablet::default();
        tablet.play(&MENAGERIE, 300.0);
        tablet.play(&ROGUE, 8.0);
        assert_eq!(tablet.pacer.hold(), 1);
        tablet.play(&MENAGERIE, 8.0);
        assert_eq!(tablet.pacer.hold(), 2);
    }

    #[test]
    fn a_very_light_scene_earns_its_full_picture_at_sixty() {
        let plain = Scene {
            full: 12.0,
            small: 9.0,
            meshes: 30,
        };
        let mut tablet = Tablet::default();
        tablet.play(&plain, 120.0);
        assert_eq!((tablet.pacer.hold(), tablet.governor.step), (1, 0));
    }

    #[test]
    fn a_scene_that_fits_never_shows_a_smaller_picture() {
        let light = Scene {
            full: 15.0,
            small: 11.0,
            meshes: 51,
        };
        let mut tablet = Tablet::default();
        for _ in 0..60 {
            tablet.play(&light, 2.0);
            assert_eq!(tablet.governor.step, 0);
        }
        assert_eq!(tablet.pacer.hold(), 1);
    }

    #[test]
    fn a_few_misses_at_the_smallest_picture_beat_thirty() {
        let hall = |small| Scene {
            full: 21.0,
            small,
            meshes: 346,
        };
        for (small, hold) in [(18.0, 1), (19.5, 2)] {
            let mut tablet = Tablet::default();
            tablet.play(&hall(small), 50.0);
            assert_eq!(tablet.pacer.hold(), hold, "{small} ms");
        }
    }

    #[test]
    fn one_slow_window_while_a_level_loads_changes_nothing() {
        let mut tablet = Tablet::default();
        tablet.play(&ROGUE, 40.0);
        assert!(tablet.pacer.proven);
        let step = tablet.governor.step;
        tablet
            .pacer
            .observe(&mut tablet.governor, 60.0, 2.0, ROGUE.meshes);
        assert_eq!((tablet.pacer.hold(), tablet.governor.step), (1, step));
    }

    #[test]
    fn a_scene_too_heavy_for_thirty_still_shrinks_the_picture() {
        let crowd = Scene {
            full: 44.0,
            small: 38.0,
            meshes: 700,
        };
        let mut tablet = Tablet::default();
        tablet.play(&crowd, 60.0);
        assert_eq!(tablet.pacer.hold(), 2);
        assert_eq!(tablet.governor.step, ScaleGovernor::MAX_STEP);
        assert_eq!(tablet.quick_seconds, 0.0);
    }
    #[test]
    fn a_picture_shrunk_for_a_crowd_grows_back() {
        let crowd = Scene {
            full: 44.0,
            small: 31.0,
            meshes: 700,
        };
        let mut tablet = Tablet::default();
        tablet.play(&crowd, 60.0);
        assert!(tablet.governor.step > 0);
        tablet.play(&MENAGERIE, 240.0);
        assert_eq!((tablet.pacer.hold(), tablet.governor.step), (2, 0));
        tablet.play(&crowd, 60.0);
        tablet.play(&ROGUE, 120.0);
        assert_eq!(tablet.pacer.hold(), 1);
    }

    #[test]
    fn a_picture_that_often_misses_a_refresh_gives_way_to_a_smaller_one() {
        let run = |mean_ms: f64| {
            let mut pacer = Pacer {
                quick: true,
                proven: true,
                ..Default::default()
            };
            let mut governor = ScaleGovernor::default();
            for _ in 0..3 {
                pacer.observe(&mut governor, mean_ms, 2.0, 118);
            }
            governor.step
        };
        // Every sixtieth frame late, then every thirtieth.
        assert_eq!(run(16.94), 0);
        assert_eq!(run(17.22), 1);
    }
}
