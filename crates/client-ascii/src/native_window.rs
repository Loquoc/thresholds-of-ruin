//! Window lifecycle and physical input, separate from the ASCII game model.
use crate::{Error, HEIGHT, WIDTH};
use std::{
    collections::HashSet,
    num::NonZeroU32,
    sync::Arc,
    time::{Duration, Instant},
};
use tor_client_ascii::render::AspectViewport;
use winit::{
    application::ApplicationHandler,
    dpi::{PhysicalPosition, PhysicalSize},
    event::{ElementState, Ime, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, OwnedDisplayHandle},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

const INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 60);

pub(crate) struct NativeWindow {
    window: Arc<Window>,
    surface: softbuffer::Surface<OwnedDisplayHandle, Arc<Window>>,
    size: PhysicalSize<u32>,
    held: HashSet<KeyCode>,
    pressed: Vec<KeyCode>,
    chars: String,
    pointer: Option<PhysicalPosition<f64>>,
    primary: bool,
    close_requested: bool,
    exposed: bool,
}

impl NativeWindow {
    fn new(loop_: &ActiveEventLoop) -> Result<Self, Error> {
        let window = Arc::new(
            loop_.create_window(
                Window::default_attributes()
                    .with_title("Thresholds of Ruin | ASCII")
                    .with_inner_size(PhysicalSize::new(WIDTH as u32, HEIGHT as u32)),
            )?,
        );
        window.set_ime_allowed(true);
        let context =
            softbuffer::Context::new(loop_.owned_display_handle()).map_err(|e| e.to_string())?;
        let surface =
            softbuffer::Surface::new(&context, window.clone()).map_err(|e| e.to_string())?;
        Ok(Self {
            size: window.inner_size(),
            window,
            surface,
            held: HashSet::new(),
            pressed: Vec::new(),
            chars: String::new(),
            pointer: None,
            primary: false,
            close_requested: false,
            exposed: true,
        })
    }

    fn append_text(&mut self, text: &str) {
        for ch in text.chars().filter(|ch| !ch.is_control()) {
            if self.chars.len() + ch.len_utf8() > 4096 {
                break;
            }
            self.chars.push(ch);
        }
    }

    fn input(&mut self, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.close_requested = true,
            WindowEvent::Resized(size) => {
                self.size = size;
                self.exposed = true;
            }
            WindowEvent::ScaleFactorChanged { .. } => self.exposed = true,
            WindowEvent::Focused(false) => {
                self.held.clear();
                self.primary = false;
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                let down = event.state == ElementState::Pressed;
                if let PhysicalKey::Code(key) = event.physical_key {
                    if !down {
                        self.held.remove(&key);
                    // At most one edge per physical key between turns.
                    } else if !is_synthetic && self.held.insert(key) && !self.pressed.contains(&key)
                    {
                        self.pressed.push(key);
                    }
                }
                if down && !is_synthetic {
                    if let Some(text) = event.text {
                        self.append_text(&text);
                    }
                }
            }
            WindowEvent::Ime(Ime::Commit(text)) => self.append_text(&text),
            WindowEvent::CursorMoved { position, .. } => self.pointer = Some(position),
            WindowEvent::CursorLeft { .. } => self.pointer = None,
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                self.primary = state == ElementState::Pressed;
            }
            _ => {}
        }
    }

    pub(crate) fn take_text(&mut self) -> String {
        std::mem::take(&mut self.chars)
    }
    pub(crate) fn take_close_request(&mut self) -> bool {
        std::mem::take(&mut self.close_requested)
    }
    pub(crate) fn take_pressed(&mut self) -> Vec<KeyCode> {
        std::mem::take(&mut self.pressed)
    }
    pub(crate) fn is_key_down(&self, key: KeyCode) -> bool {
        self.held.contains(&key)
    }
    pub(crate) fn primary_down(&self) -> bool {
        self.primary
    }
    pub(crate) fn logical_pointer(&self) -> Option<(usize, usize)> {
        let position = self.pointer?;
        let size = self.size;
        let view = AspectViewport::fit(size.width as usize, size.height as usize)?;
        view.logical(position.x, position.y)
    }

    fn drawable(&self) -> bool {
        let size = self.size;
        #[cfg(target_os = "windows")]
        if self.window.is_minimized() == Some(true) {
            return false;
        }
        size.width > 0 && size.height > 0
    }

    /// Called only for an OS redraw. Return whether any native presentation
    /// actually occurred, since scripted frame reports refer to that boundary.
    pub(crate) fn present(&mut self, pixels: &[u32], changed: bool) -> Result<bool, Error> {
        if !self.drawable() || (!changed && !self.exposed) {
            return Ok(false);
        }
        let size = self.size;
        if let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        {
            let Some(view) = AspectViewport::fit(size.width as usize, size.height as usize) else {
                return Ok(false);
            };
            self.surface
                .resize(width, height)
                .map_err(|e| e.to_string())?;
            let mut target = self.surface.buffer_mut().map_err(|e| e.to_string())?;
            view.copy_to(pixels, &mut target, size.width as usize);
            self.window.pre_present_notify();
            target.present().map_err(|e| e.to_string())?;
            self.exposed = false;
            return Ok(true);
        }
        Ok(false)
    }
}

struct Session<T> {
    native: Option<NativeWindow>,
    turn: T,
    deadline: Instant,
    redraw_pending: bool,
    result: Result<(), Error>,
}

impl<T: FnMut(&mut NativeWindow, bool) -> Result<bool, Error>> Session<T> {
    fn tick(&mut self, loop_: &ActiveEventLoop, can_present: bool) {
        let Some(native) = &mut self.native else {
            return;
        };
        self.deadline = Instant::now() + INTERVAL;
        match (self.turn)(native, can_present) {
            Ok(true) => {}
            Ok(false) => loop_.exit(),
            Err(error) => {
                self.result = Err(error);
                loop_.exit();
            }
        }
    }
}

impl<T: FnMut(&mut NativeWindow, bool) -> Result<bool, Error>> ApplicationHandler for Session<T> {
    fn resumed(&mut self, loop_: &ActiveEventLoop) {
        if self.native.is_none() {
            match NativeWindow::new(loop_) {
                Ok(native) => self.native = Some(native),
                Err(error) => {
                    self.result = Err(error);
                    loop_.exit();
                }
            }
        }
    }

    fn window_event(&mut self, loop_: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(native) = self
            .native
            .as_mut()
            .filter(|native| native.window.id() == id)
        else {
            return;
        };
        match event {
            WindowEvent::RedrawRequested => {
                native.exposed |= !std::mem::take(&mut self.redraw_pending);
                self.tick(loop_, true);
            }
            WindowEvent::Destroyed => loop_.exit(),
            event => native.input(event),
        }
    }

    fn about_to_wait(&mut self, loop_: &ActiveEventLoop) {
        let Some(native) = &self.native else { return };
        if Instant::now() >= self.deadline {
            if native.drawable() && !self.redraw_pending {
                self.redraw_pending = true;
                native.window.request_redraw();
                self.deadline = Instant::now() + INTERVAL;
            } else {
                // A minimized or occluded window may not receive a redraw.
                // Continue draining the network without polling native size
                // or issuing another paint until the pending request is served.
                self.tick(loop_, false);
            }
        }
        loop_.set_control_flow(ControlFlow::WaitUntil(self.deadline));
    }
}

pub(crate) fn run(
    turn: impl FnMut(&mut NativeWindow, bool) -> Result<bool, Error>,
) -> Result<(), Error> {
    let loop_ = EventLoop::new()?;
    let mut session = Session {
        native: None,
        turn,
        deadline: Instant::now(),
        redraw_pending: false,
        result: Ok(()),
    };
    loop_.run_app(&mut session)?;
    session.result
}
