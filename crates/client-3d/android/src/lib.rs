//! Experimental Android entry point for the 3D client; see the README beside
//! this crate.
//!
//! By default it plays alone: the shipped scenarios are installed into the
//! app's private storage and the client opens its menu, which hosts each game
//! in this process. Arguments in `args.txt` in the app's files directory
//! (whitespace separated) replace that, for example for profiling. A startup
//! error is written to `error.txt` beside it, since Android discards stderr.
#![cfg(target_os = "android")]

mod present;
mod refresh;

use bevy::android::android_activity::AndroidApp;

/// Restricts the calling thread to the given cores, if any, and asks for their
/// full speed while it runs.
fn pin(cores: &[usize]) {
    hurry();
    if cores.is_empty() {
        return;
    }
    // SAFETY: `set` is a plain bit set that is fully initialized by zeroing,
    // and thread 0 names the calling thread.
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        for core in cores {
            libc::CPU_SET(*core, &mut set);
        }
        libc::sched_setaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &set);
    }
}

/// The kernel's `sched_attr`.
#[repr(C)]
#[derive(Default)]
struct Scheduling {
    size: u32,
    policy: u32,
    flags: u64,
    nice: i32,
    priority: u32,
    runtime: u64,
    deadline: u64,
    period: u64,
    least_use: u32,
    most_use: u32,
}

/// Has the scheduler treat the calling thread as one that needs a whole core.
///
/// Both frame threads sleep through part of each frame, so the processor looks
/// idle and Android lowers its clock. That slows the memory which the graphics
/// chip shares, and scenes that fit in a refresh stop fitting. Kernels without
/// this hint refuse it, which does no harm.
fn hurry() {
    const KEEP_POLICY: u64 = 0x08;
    const KEEP_PARAMETERS: u64 = 0x10;
    const SET_LEAST_USE: u64 = 0x20;
    let scheduling = Scheduling {
        size: std::mem::size_of::<Scheduling>() as u32,
        flags: KEEP_POLICY | KEEP_PARAMETERS | SET_LEAST_USE,
        least_use: 1024,
        most_use: 1024,
        ..Default::default()
    };
    // SAFETY: the kernel only reads `size` bytes of the structure, which
    // outlives the call, and thread 0 names the calling thread.
    let result = unsafe { libc::syscall(libc::SYS_sched_setattr, 0, &scheduling, 0) };
    if result != 0 {
        let error = std::io::Error::last_os_error();
        bevy::log::info!("No speed hint for this thread: {error}");
    }
}

#[no_mangle]
fn android_main(app: AndroidApp) {
    // The private directory is writable through `adb shell run-as`.
    let directories = [app.internal_data_path(), app.external_data_path()];
    let text = directories
        .iter()
        .flatten()
        .find_map(|directory| std::fs::read_to_string(directory.join("args.txt")).ok());
    let mut arguments = Vec::new();
    for word in text.as_deref().unwrap_or("").split_whitespace() {
        // `TOR_NAME=value` words set the environment the client reads.
        match word.split_once('=') {
            Some((name, value)) if name.starts_with("TOR_") => std::env::set_var(name, value),
            _ => arguments.push(word.to_owned()),
        }
    }
    let private = app.internal_data_path();
    let _ = bevy::android::ANDROID_APP.set(app);
    let _ = tor_client_3d::THREAD_PINNER.set(pin);
    refresh::start();
    let _ = tor_client_3d::ANDROID_HOST.set(tor_client_3d::AndroidHost {
        wait: refresh::wait,
        present: present::build,
    });
    let result = match (arguments.is_empty(), private) {
        (true, Some(private)) => standalone(&private),
        (true, None) => Err("Android gave the app no private storage".into()),
        (false, _) => tor_client_3d::run_with(arguments),
    };
    if let Err(error) = result {
        if let Some(directory) = directories.iter().flatten().next() {
            let _ = std::fs::write(directory.join("error.txt"), error.to_string());
        }
    }
    // Android keeps the process after the activity finishes and starts the
    // next launch in it, where the window library refuses a second event
    // loop. The client has already saved and stopped its private server
    // before returning, so the process ends here and each launch is fresh.
    bevy::log::info!("Client returned; ending the process");
    // SAFETY: `_exit` takes no pointers. It skips exit-time handlers, which
    // can wait on graphics threads that are still running.
    unsafe { libc::_exit(0) }
}

/// Plays alone: scenarios and saves live in the app's private storage.
fn standalone(private: &std::path::Path) -> Result<(), tor_client_3d::Error> {
    let scenarios = private.join("scenarios");
    tor_client_3d::install_scenarios(&scenarios)?;
    tor_client_3d::run_with(vec![
        "--menu".into(),
        "--scenario-root".into(),
        scenarios.display().to_string(),
        "--save-root".into(),
        private.join("saves").display().to_string(),
    ])
}
