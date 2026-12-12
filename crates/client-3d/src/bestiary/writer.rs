//! Keep PNG encoding off the lineup clock. The GPU readback still holds
//! the exact requested pose. A bounded FIFO limits retained full-size images.
use bevy::{prelude::*, render::view::screenshot::ScreenshotCaptured};
use std::{
    path::PathBuf,
    sync::mpsc::{sync_channel, SyncSender},
    thread,
};

type Job = (PathBuf, Image);

#[derive(Resource)]
pub(super) struct Writer(SyncSender<Job>);

impl Writer {
    pub(super) fn start(
        app: &mut App,
    ) -> std::io::Result<thread::JoinHandle<Result<(), crate::Error>>> {
        let (send, recv) = sync_channel::<Job>(2);
        let worker = thread::Builder::new()
            .name("lineup-png".into())
            .spawn(move || {
                for (path, image) in recv {
                    let rgb = image
                        .try_into_dynamic()
                        .map_err(|err| format!("Cannot convert {}: {err:?}", path.display()))?
                        .into_rgb8();
                    rgb.save_with_format(&path, image::ImageFormat::Png)
                        .map_err(|err| format!("Cannot save {}: {err}", path.display()))?;
                    info!("Screenshot saved to {}", path.display());
                }
                Ok(())
            })?;
        // App::run drops the world and its only sender on exit, including
        // window close. The caller joins the worker before returning.
        app.insert_resource(Self(send));
        Ok(worker)
    }
}

pub(super) fn save(path: PathBuf) -> impl FnMut(Trigger<ScreenshotCaptured>, Res<Writer>) {
    move |trigger, writer| {
        if writer
            .0
            .send((path.clone(), trigger.event().0.clone()))
            .is_err()
        {
            error!("Lineup writer stopped before {}", path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_write_is_reported_after_shutdown() {
        let mut app = App::new();
        let worker = Writer::start(&mut app).unwrap();
        let path = std::env::current_exe().unwrap().join("frame.png");
        app.world()
            .resource::<Writer>()
            .0
            .send((path.clone(), Image::default()))
            .unwrap();
        drop(app);
        let error = worker.join().unwrap().unwrap_err().to_string();
        assert!(error.contains(&path.display().to_string()), "{error}");
    }
}
