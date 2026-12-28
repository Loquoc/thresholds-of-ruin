//! Write motion evidence away from the event loop. A slow disk must
//! not change which animation phases a player gets to see.
use crate::{canvas::Canvas, Error};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::mpsc::{sync_channel, SyncSender},
    thread::{self, JoinHandle},
};

struct Image {
    path: PathBuf,
    size: (i32, i32),
    pixels: Vec<u32>,
    trace: bool,
}

pub(crate) struct MotionFrames {
    seen: HashSet<PathBuf>,
    trace: Option<u16>,
    queue: SyncSender<Image>,
    writer: JoinHandle<std::io::Result<()>>,
}

impl MotionFrames {
    pub fn new() -> Self {
        // Bound retained frames even when collecting evidence on a large display.
        let (queue, work) = sync_channel::<Image>(4);
        let writer = thread::spawn(move || {
            for page in work {
                Canvas::save_pixels(&page.path, page.size, &page.pixels, page.trace)?;
            }
            Ok(())
        });
        Self {
            seen: HashSet::new(),
            trace: (std::env::var_os("TOR_SPRITE_TRACE_MOTION").as_deref()
                == Some(std::ffi::OsStr::new("1")))
            .then_some(0),
            queue,
            writer,
        }
    }
    // The first copy of a gait phase cannot prove subsequent steps moved.
    // Collect a bounded sequence of consecutive presented field frames only
    // when the native test requests it. Never record the notebook or menus.
    pub fn trace(&mut self, dir: &std::path::Path, c: &Canvas) -> Result<(), Error> {
        let Some(index) = self.trace.filter(|&n| n < 160) else {
            return Ok(());
        };
        self.trace = Some(index + 1);
        self.write(dir.join(format!("trace-{index:04}.png")), c, true)
    }
    pub fn push(&mut self, path: PathBuf, c: &Canvas) -> Result<(), Error> {
        self.write(path, c, false)
    }
    fn write(&mut self, path: PathBuf, c: &Canvas, trace: bool) -> Result<(), Error> {
        if self.seen.insert(path.clone()) && !path.exists() {
            self.queue
                .send(Image {
                    path,
                    size: (c.w, c.h),
                    pixels: c.pixels.clone(),
                    trace,
                })
                .map_err(|_| "The motion capture writer stopped.")?;
        }
        Ok(())
    }
    pub fn finish(self) -> Result<(), Error> {
        drop(self.queue);
        self.writer
            .join()
            .map_err(|_| "The motion capture writer panicked.")??;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn closing_flushes_the_first_presented_pixels_of_each_phase() {
        let root = std::env::temp_dir().join(format!("sprite-capture-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&root).unwrap();
        let mut sink = MotionFrames::new();
        let mut canvas = Canvas::new(2, 1);
        for i in 0..8 {
            canvas.pixels.fill(0x123400 + i);
            sink.push(root.join(format!("walk-{}.png", i % 4)), &canvas)
                .unwrap();
        }
        // Tracing includes repeated poses and stops at its cap.
        sink.trace = Some(158);
        for _ in 0..3 {
            sink.trace(&root, &canvas).unwrap();
        }
        canvas.pixels.fill(0);
        sink.finish().unwrap();
        assert!(!root.join("trace-0160.png").exists());
        for i in [158, 159] {
            let path = root.join(format!("trace-{i:04}.png"));
            assert!(std::fs::metadata(&path).unwrap().len() > 40);
            std::fs::remove_file(path).unwrap();
        }
        for i in 0..4 {
            let path = root.join(format!("walk-{i}.png"));
            let image = std::fs::read(&path).unwrap();
            let mut decoder = png::Decoder::new(std::io::Cursor::new(image))
                .read_info()
                .unwrap();
            let mut bytes = [0u8; 6];
            let frame = decoder.next_frame(&mut bytes).unwrap();
            assert_eq!((frame.width, frame.height), (2, 1));
            assert_eq!(bytes, [0x12, 0x34, i, 0x12, 0x34, i]);
            std::fs::remove_file(path).unwrap();
        }
        std::fs::remove_dir(root).unwrap();
    }
}
