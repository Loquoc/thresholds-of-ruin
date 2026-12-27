//! End the standalone NativeActivity only after closing the game and host.

#[allow(unsafe_code)]
pub(crate) fn finish(status: i32) -> ! {
    // SAFETY: _exit takes only a status. This standalone APK has one activity
    // and no services. As in the 3D client, skip process-wide exit handlers
    // that can stall on live Android graphics threads. All save and error
    // writes must already be complete.
    unsafe { libc::_exit(status) }
}

#[test]
fn quit_bypasses_process_cleanup() {
    use std::{io::Write, process::Command};

    // Exercise real process termination in an isolated child. A short line
    // without a newline stays buffered until normal exit cleanup flushes it.
    // This lets the test detect that path without hanging a graphics thread.
    const CHILD: &str = "TOR_SPRITE_TEST_EXIT_CODE";
    const MARKER: &str = "sprite-exit-handler-ran";
    if let Ok(status) = std::env::var(CHILD) {
        std::io::stdout().write_all(MARKER.as_bytes()).unwrap();
        finish(status.parse().unwrap());
    }
    for code in [0, 1] {
        let out = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "android_exit::quit_bypasses_process_cleanup"])
            .env(CHILD, code.to_string())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code));
        assert!(!String::from_utf8_lossy(&out.stdout).contains(MARKER));
    }
}
