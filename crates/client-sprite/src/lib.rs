//! The sprite client renders only player-facing state. The private host still
//! runs through the same authenticated transport as a separately started game.
#[cfg(any(target_os = "android", test))]
mod android_exit;
pub mod art;
pub mod cast;
pub mod charts;
pub mod controls;
#[cfg(test)]
mod tests;

// Share the graphical session, including its close barrier and ordered outcomes.
// Its Bevy-specific unit tests stay in their owning crate. Our integration tests
// exercise this exact production path through a running client.
#[cfg(not(test))]
#[allow(dead_code)]
#[path = "../../client-3d/src"]
mod shared {
    use crate::charts;
    pub mod embedded;
    pub mod launch;
    pub mod local_host;
    pub mod net;
}
#[cfg(not(test))]
use shared::launch;

pub mod canvas;
mod capture;
pub mod game;
mod last_game;
pub mod touch;

pub mod board;
pub mod icons;
pub mod terrain;
pub mod ui;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
#[cfg(not(test))]
mod native;
// Native-independent session driver, shared by the window and headless review.
#[cfg(not(test))]
pub mod session;

#[cfg(not(any(target_os = "android", test)))]
pub fn desktop() -> Result<(), Error> {
    let options = session::Options::parse()?;
    native::run(winit::event_loop::EventLoop::new()?, options)
}

#[cfg(all(target_os = "android", not(test)))]
#[allow(unsafe_code)] // NativeActivity requires this exported symbol.
#[no_mangle]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;
    let Some(data) = app.internal_data_path() else {
        return;
    };
    let options = session::Options {
        data: data.clone(),
        actor: 1,
        touch: true,
        ..session::Options::default()
    };
    let result = winit::event_loop::EventLoop::builder()
        .with_android_app(app.clone())
        .build()
        .map_err(Error::from)
        .and_then(|el| native::run(el, options, app));
    let code = if let Err(e) = result {
        let _ = std::fs::write(data.join("startup-error.txt"), e.to_string());
        1
    } else {
        0
    };
    // Winit cannot create a second event loop in a retained application
    // process. The network close and private host flush have both completed.
    android_exit::finish(code)
}
