//! The display's own clock, so that frames start on a refresh.
use std::{
    ffi::{c_int, c_long, c_void},
    sync::{Condvar, Mutex},
    time::Duration,
};

type Callback = extern "C" fn(c_long, *mut c_void);

#[link(name = "android")]
extern "C" {
    fn ALooper_prepare(options: c_int) -> *mut c_void;
    fn ALooper_pollOnce(
        timeout_ms: c_int,
        fd: *mut c_int,
        events: *mut c_int,
        data: *mut *mut c_void,
    ) -> c_int;
    fn AChoreographer_getInstance() -> *mut c_void;
    fn AChoreographer_postFrameCallback(
        choreographer: *mut c_void,
        callback: Callback,
        data: *mut c_void,
    );
}

struct Ticks {
    count: u64,
    /// When the last one came, in nanoseconds of the monotonic clock.
    at: u64,
    period: u64,
    /// The tick the last frame counts as started on.
    started: u64,
}

static TICKS: Mutex<Ticks> = Mutex::new(Ticks {
    count: 0,
    at: 0,
    period: 1_000_000_000 / 60,
    started: 0,
});
static TICKED: Condvar = Condvar::new();

extern "C" fn tick(time: c_long, _data: *mut c_void) {
    if let Ok(mut ticks) = TICKS.lock() {
        let at = time as u64;
        let passed = at.saturating_sub(ticks.at);
        // Displays refresh 30 to 250 times a second. Anything else is a pause.
        if (4_000_000..34_000_000).contains(&passed) {
            ticks.period = (ticks.period * 7 + passed) / 8;
        }
        ticks.at = at;
        ticks.count += 1;
    }
    TICKED.notify_all();
    request();
}

fn request() {
    // SAFETY: called only on the thread that prepared its looper, where the
    // choreographer lives for as long as the thread does. The callback takes
    // no data.
    unsafe {
        let choreographer = AChoreographer_getInstance();
        if !choreographer.is_null() {
            AChoreographer_postFrameCallback(choreographer, tick, std::ptr::null_mut());
        }
    }
}

pub fn start() {
    let _ = std::thread::Builder::new()
        .name("Refresh clock".into())
        .spawn(|| {
            // SAFETY: a looper may be prepared on any thread, and polling
            // accepts null for the outputs this thread does not need.
            unsafe { ALooper_prepare(0) };
            request();
            loop {
                unsafe {
                    ALooper_pollOnce(
                        -1,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    )
                };
            }
        });
}

pub fn wait(refreshes: u32) -> Option<u64> {
    let ticks = TICKS.lock().ok()?;
    let hold = u64::from(refreshes);
    let due = ticks.started + hold;
    // A display that is off stops ticking, and the game still has to run.
    let (mut ticks, waited) = TICKED
        .wait_timeout_while(ticks, Duration::from_millis(100), |t| t.count < due)
        .ok()?;
    ticks.started = tor_client_3d::next_start(ticks.count, due, hold);
    let late = ticks.count.saturating_sub(ticks.started);
    (!waited.timed_out()).then(|| ticks.at.saturating_sub(late * ticks.period))
}

pub fn period() -> u64 {
    TICKS
        .lock()
        .map_or(1_000_000_000 / 60, |ticks| ticks.period)
}
