//! One gesture has one outcome. Lifting either finger of a pinch never spends a turn.
use crate::canvas::Rect;

pub(crate) const INSPECT_MS: u64 = 440;

// Cascading a new 125% DPI window can put the action bar behind
// the Windows taskbar. Centre it, leaving room for decorations, or
// let the window manager fit it to the work area on a smaller screen.
#[cfg(not(target_os = "android"))]
pub fn placement((w, h): (u32, u32), (sw, sh): (u32, u32), scale: f64) -> Option<(i32, i32)> {
    let size = winit::dpi::LogicalSize::new(w, h).to_physical::<u32>(scale);
    let margin = winit::dpi::LogicalSize::new(104, 128).to_physical::<u32>(scale);
    let (dx, dy) = (sw.checked_sub(size.width)?, sh.checked_sub(size.height)?);
    (dx >= margin.width && dy >= margin.height).then_some((
        (dx / 2) as i32,
        (dy / 2) as i32 - (44.0 * scale).round() as i32,
    ))
}

#[cfg(all(test, not(target_os = "android")))]
#[test]
fn scaled_startup_keeps_the_bottom_bar_clear_of_the_taskbar() {
    assert_eq!(placement((1200, 740), (1366, 768), 1.), None);
    assert_eq!(placement((1600, 1050), (1920, 1080), 1.25), None);
    assert_eq!(placement((u32::MAX, 980), (3840, 2160), 2.), None);
    for ((w, h), scale) in [((1120, 700), 1.25), ((1200, 740), 1.0), ((960, 580), 1.5)] {
        let (x, y) = placement((w, h), (1920, 1080), scale).unwrap();
        assert!(x > 0 && y >= 0);
        assert!(y + (f64::from(h) * scale) as i32 + (100. * scale) as i32 <= 1080);
    }
}

/// NativeActivity can report the entire buffer while system bars are drawn
/// over it, e.g. on Fire OS. Keep touch controls clear even in that case.
pub fn android_view(w: i32, h: i32, density: f64, content: [i32; 4]) -> Rect {
    let [left, top, right, bottom] = content;
    let valid = left >= 0
        && top >= 0
        && right <= w
        && bottom <= h
        && right - left >= w / 2
        && bottom - top >= h / 2;
    let [left, top, right, bottom] = if valid { content } else { [0, 0, w, h] };
    let inset = |dp: f64| ((dp * density).ceil() as i32).clamp(0, h.max(0) / 5);
    let top = top.max(inset(24.));
    let bottom = bottom.min(h - inset(48.));
    Rect::new(left, top, (right - left).max(1), (bottom - top).max(1))
}
pub fn logical(view: Rect, logical: (i32, i32), physical: (f64, f64)) -> (i32, i32) {
    (
        ((physical.0 - f64::from(view.x)) * f64::from(logical.0) / f64::from(view.w.max(1))).floor()
            as i32,
        ((physical.1 - f64::from(view.y)) * f64::from(logical.1) / f64::from(view.h.max(1))).floor()
            as i32,
    )
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gesture {
    #[default]
    None,
    Press(i32, i32, bool),
    Pan(i32, i32),
    Zoom(i32),
}
#[derive(Default)]
pub struct Touch {
    fingers: Vec<(u64, i32, i32)>,
    start: (i32, i32, u64),
    dragged: bool,
    pinched: bool,
    span: f32,
}
impl Touch {
    pub fn accepts_mouse(&self, last_contact: Option<u64>, now: u64) -> bool {
        self.fingers.is_empty() && last_contact.is_none_or(|t| now.saturating_sub(t) > 540)
    }

    pub fn start(&mut self, id: u64, x: i32, y: i32, now: u64) {
        if self.fingers.is_empty() {
            self.start = (x, y, now);
            self.dragged = false;
            self.pinched = false;
        }
        self.fingers.push((id, x, y));
        if self.fingers.len() > 1 {
            self.pinched = true;
            self.span = self.distance();
        }
    }
    /// The press may light a control, but spending the turn waits for lift.
    pub fn pressed(&self) -> Option<(i32, i32)> {
        (self.fingers.len() == 1 && !self.dragged && !self.pinched)
            .then_some((self.start.0, self.start.1))
    }
    /// Paged sheets scroll once per deliberate stroke, including devices
    /// that deliver a short flick without its intermediate move events.
    pub fn page_swipe(&self, id: u64, x: i32, y: i32) -> Option<i32> {
        if self.pinched || self.fingers.len() != 1 || self.fingers[0].0 != id {
            return None;
        }
        let dx = self.start.0.saturating_sub(x);
        let dy = self.start.1.saturating_sub(y);
        let distance = if dy.unsigned_abs() >= dx.unsigned_abs() {
            dy
        } else {
            dx
        };
        (distance.unsigned_abs() >= 72).then_some(distance.signum())
    }
    fn distance(&self) -> f32 {
        let (_, x, y) = self.fingers[0];
        let (_, a, b) = self.fingers[1];
        (x as f32 - a as f32).hypot(y as f32 - b as f32).max(16.)
    }
    fn far(&self, x: i32, y: i32) -> bool {
        self.start.0.abs_diff(x).max(self.start.1.abs_diff(y)) > 9
    }
    pub fn moved(&mut self, id: u64, x: i32, y: i32) -> Gesture {
        let Some(finger) = self.fingers.iter_mut().find(|f| f.0 == id) else {
            return Gesture::None;
        };
        let (_, a, b) = *finger;
        *finger = (id, x, y);
        if self.pinched {
            if self.fingers.len() == 2 {
                let d = self.distance();
                if d > self.span * 1.18 || d < self.span * 0.84 {
                    let step = if d > self.span { 1 } else { -1 };
                    self.span = d;
                    return Gesture::Zoom(step);
                }
            }
        } else if self.dragged || self.far(x, y) {
            let (a, b) = if self.dragged {
                (a, b)
            } else {
                (self.start.0, self.start.1)
            };
            self.dragged = true;
            return Gesture::Pan(x - a, y - b);
        }
        Gesture::None
    }
    pub fn end(&mut self, id: u64, x: i32, y: i32, now: u64) -> Gesture {
        let Some(index) = self.fingers.iter().position(|f| f.0 == id) else {
            return Gesture::None;
        };
        self.fingers.remove(index);
        if self.pinched || self.dragged || self.far(x, y) {
            return Gesture::None;
        }
        Gesture::Press(
            self.start.0,
            self.start.1,
            now.saturating_sub(self.start.2) >= INSPECT_MS,
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_stationary_hold_or_pinch_does_not_turn_into_a_mouse_click() {
        let mut touch = Touch::default();
        assert!(touch.accepts_mouse(None, 0));
        touch.start(1, 5, 10, 100);
        assert!(!touch.accepts_mouse(Some(100), 2000));
        touch.start(2, 55, 10, 2001);
        assert!(!touch.accepts_mouse(Some(2001), 3000));
        touch.end(1, 5, 10, 3100);
        assert!(!touch.accepts_mouse(Some(3100), 5000));
        touch.end(2, 55, 10, 5001);
        assert!(!touch.accepts_mouse(Some(5001), 5050));
        assert!(touch.accepts_mouse(Some(5001), 6000));
    }

    #[test]
    fn native_activity_leaves_the_playfield_to_the_game() {
        let manifest = include_str!("../Cargo.toml");
        let application = manifest
            .split("[package.metadata.android.application]")
            .nth(1)
            .unwrap()
            .split('[')
            .next()
            .unwrap();
        assert!(
            application.contains("NoActionBar"),
            "the OS title bar obscures the playfield"
        );
    }
    #[test]
    fn fire_status_and_navigation_strips_do_not_overlap_the_game() {
        let safe = Rect::new(0, 36, 1920, 1092);
        for content in [[0, 36, 1920, 1128], [0, 0, 1920, 1200], [0; 4]] {
            assert_eq!(android_view(1920, 1200, 1.5, content), safe);
        }
        assert_eq!(
            android_view(1920, 1200, 1.5, [78, 54, 1830, 1110]),
            Rect::new(78, 54, 1752, 1056)
        );
    }
    #[test]
    fn touch_coordinates_start_in_the_visible_game_rectangle() {
        let r = Rect::new(70, 36, 1760, 1092);
        assert_eq!(logical(r, (880, 546), (70., 36.)), (0, 0));
        assert_eq!(logical(r, (880, 546), (950., 582.)), (440, 273));
        assert_eq!(logical(r, (880, 546), (1829., 1127.)), (879, 545));
        assert!(logical(r, (880, 546), (69.9, 35.9)).1 < 0);
        assert!(logical(r, (880, 546), (180., 1128.)).1 >= 546);
    }
    #[test]
    fn inspection_pan_and_pinch_do_not_trigger_steps() {
        let mut pad = Touch::default();
        pad.start(1, 100, 80, 0);
        assert_eq!(pad.end(1, 102, 81, 35), Gesture::Press(100, 80, false));
        pad.start(1, 100, 80, 100);
        assert_eq!(pad.end(1, 101, 78, 700), Gesture::Press(100, 80, true));
        pad.start(3, 120, 70, 0);
        assert_eq!(pad.moved(3, 145, 71), Gesture::Pan(25, 1));
        assert_eq!(pad.end(3, 145, 71, 120), Gesture::None);
        pad.start(1, 80, 40, 0);
        pad.start(2, 180, 40, 20);
        assert_eq!(pad.moved(2, 225, 40), Gesture::Zoom(1));
        assert_eq!(pad.end(1, 80, 40, 100), Gesture::None);
        assert_eq!(pad.end(2, 225, 40, 110), Gesture::None);
    }
    #[test]
    fn page_swipe_cancels_the_press_and_never_follows_a_pinch() {
        let mut t = Touch::default();
        t.start(1, 380, 540, 0);
        assert_eq!(t.pressed(), Some((380, 540)));
        assert!(t.page_swipe(1, 362, 520).is_none());
        assert!(matches!(t.moved(1, 362, 401), Gesture::Pan(..)));
        assert_eq!(t.pressed(), None);
        assert_eq!(t.page_swipe(1, 352, 310), Some(1));
        assert_eq!(t.end(1, 352, 310, 180), Gesture::None);
        t.start(2, 380, 540, 250);
        assert_eq!(t.page_swipe(2, 610, 550), Some(-1));
        assert_eq!(t.page_swipe(3, 610, 550), None);
        t.start(3, 550, 400, 300);
        assert!(t.pressed().is_none());
        assert_eq!(t.page_swipe(2, 610, 550), None);
        t.end(3, 550, 400, 350);
        assert_eq!(t.page_swipe(2, 610, 550), None);
    }
    #[test]
    fn cancelled_gestures_and_drags_without_move_events_are_safe() {
        let mut pad = Touch::default();
        pad.start(4, 100, 100, 20);
        assert_eq!(pad.end(4, 220, 120, 90), Gesture::None);
        pad.start(15, 20, 40, 0);
        pad = Touch::default();
        assert_eq!(pad.end(15, 20, 40, 110), Gesture::None);
    }
}
