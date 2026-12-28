//! Native surface and lifecycle. Resize and suspension change the projection
//! only. They never advance game time or synthesize a player action.
use crate::{
    canvas::{Canvas, Picture, Rect},
    game::*,
    session::{Options, Session},
    touch::{Gesture, Touch},
    ui::Frame,
    Error,
};
use softbuffer::{Context, Surface};
use std::{
    num::NonZeroU32,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition},
    event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, KeyCode, NamedKey, PhysicalKey},
    window::{Window, WindowId},
};

struct Native {
    session: Session,
    game: Game,
    canvas: Canvas,
    frame: Frame,
    art: Picture,
    window: Option<Arc<Window>>,
    surface: Option<Surface<Arc<Window>, Arc<Window>>>,
    buffer_size: Option<(NonZeroU32, NonZeroU32)>,
    viewport: Rect,
    #[cfg(target_os = "android")]
    activity: winit::platform::android::activity::AndroidApp,
    size: (u32, u32),
    start: Instant,
    last_draw: u64,
    dirty: bool,
    current: bool,
    touch: Touch,
    pointer: (i32, i32),
    down: Option<(MouseButton, i32, i32)>,
    pressed_action: Option<Action>,
    drag: bool,
    pan_allowed: bool,
    last_touch: Option<u64>,
    probe: Option<PathBuf>,
    motion: Option<crate::capture::MotionFrames>,
    snapshot: bool,
    serial: u64,
    last_report: String,
    failure: Option<String>,
}
impl Native {
    fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }
    fn clear_gestures(&mut self) {
        self.touch = Touch::default();
        self.frame.pressed = None;
        self.down = None;
        self.pressed_action = None;
        self.drag = false;
        self.pan_allowed = false;
    }
    fn invalidate(&mut self) {
        self.dirty = true;
        self.current = false;
        self.frame.refresh_focus();
        self.clear_gestures()
    }
    fn choose(&mut self, action: Action) {
        let now = self.now();
        let effect = self.game.act(action, now);
        self.session.apply(&mut self.game, effect, now);
        self.frame.clear_focus();
        self.invalidate();
    }
    fn logical(&self, p: PhysicalPosition<f64>) -> (i32, i32) {
        crate::touch::logical(self.viewport, (self.canvas.w, self.canvas.h), (p.x, p.y))
    }
    fn can_pan(&self, at: (i32, i32)) -> bool {
        matches!(self.game.page, Page::Field | Page::Map) && self.frame.on_board(at)
    }
    fn pan(&mut self, dx: i32, dy: i32) {
        if !self.pan_allowed {
            return;
        }
        self.game.cursor = None;
        if self.game.page == Page::Map {
            self.game.map_camera.pan_by(dx, dy);
            self.dirty = true;
            return;
        }
        // Drag from the camera the player sees, including any cursor follow.
        self.game.pan = self.game.field_pan();
        self.game.cursor_pan = (0, 0);
        let (x, y) = &mut self.game.pan;
        *x = (*x + dx).clamp(-20000, 20000);
        *y = (*y + dy).clamp(-20000, 20000);
        self.dirty = true
    }
    fn press(&mut self, x: i32, y: i32, inspect: bool) {
        if !self.current {
            return;
        }
        if let Some(a) = self
            .frame
            .release(&self.game, (x, y), self.pressed_action.take(), inspect)
        {
            if !inspect || matches!(a, Action::Cell(..)) {
                self.choose(a)
            }
        }
    }
    fn touch(&mut self, event: winit::event::Touch) {
        self.last_touch = Some(self.now());
        self.frame.mouse = None;
        self.down = None;
        let now = self.now();
        let (x, y) = self.logical(event.location);
        match event.phase {
            TouchPhase::Started => {
                if !self.current || !Rect::new(0, 0, self.canvas.w, self.canvas.h).has((x, y)) {
                    return;
                }
                self.pan_allowed = self.can_pan((x, y));
                self.pressed_action = self.frame.touch_down(&self.game, x, y, now);
                self.touch.start(event.id, x, y, now);
            }
            TouchPhase::Moved => match self.touch.moved(event.id, x, y) {
                Gesture::Zoom(step) if matches!(self.game.page, Page::Field | Page::Map) => {
                    self.game.act(Action::Zoom(step), now);
                    self.dirty = true
                }
                Gesture::Pan(dx, dy) => self.pan(dx, dy),
                _ => {}
            },
            TouchPhase::Ended => {
                let swipe = self.touch.page_swipe(event.id, x, y);
                let outcome = self.touch.end(event.id, x, y, now);
                if let Gesture::Press(x, y, inspect) = outcome {
                    self.press(x, y, inspect)
                } else if self.current && !matches!(self.game.page, Page::Field | Page::Map) {
                    if let Some(action) = swipe.and_then(|step| self.frame.scroll(&self.game, step))
                    {
                        self.choose(action)
                    }
                }
            }
            TouchPhase::Cancelled => self.clear_gestures(),
        }
        self.frame.pressed = self.touch.pressed();
        self.dirty = true;
    }
    fn input(&mut self, event: WindowEvent) {
        let mouse = self.touch.accepts_mouse(self.last_touch, self.now());
        if self.game.rest.is_some() {
            let stop = match &event {
                WindowEvent::Focused(false) => true,
                WindowEvent::Touch(t) if t.phase == TouchPhase::Started => {
                    self.last_touch = Some(self.now());
                    true
                }
                WindowEvent::KeyboardInput { event, .. } => {
                    event.state == ElementState::Pressed && !event.repeat
                }
                WindowEvent::MouseInput {
                    state: ElementState::Pressed,
                    ..
                } => mouse,
                _ => false,
            };
            if stop {
                self.choose(Action::StopRest);
                return;
            }
        }
        match event {
            // Text events can arrive faster than redraws. No frame hit targets
            // or gameplay bindings are involved while the editor is open.
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && self.game.page == Page::Writing =>
            {
                let key = match (event.physical_key, event.logical_key) {
                    (_, Key::Named(NamedKey::GoBack | NamedKey::BrowserBack)) => {
                        Some(KeyCode::Escape)
                    }
                    (PhysicalKey::Code(k), _) => Some(k),
                    _ => None,
                };
                let action = key
                    .and_then(|k| self.frame.key(&mut self.game, k))
                    .or_else(|| {
                        event
                            .text
                            .map(|s| Action::Editing(Edit::Insert(s.to_string())))
                    });
                if let Some(a) = action {
                    self.choose(a);
                }
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                let key = match (event.physical_key, event.logical_key) {
                    (_, Key::Named(NamedKey::GoBack | NamedKey::BrowserBack)) => {
                        KeyCode::BrowserBack
                    }
                    (PhysicalKey::Code(k), _) => k,
                    _ => return,
                };
                if key == KeyCode::F12 && self.probe.is_some() {
                    self.snapshot = true;
                    self.dirty = true;
                    return;
                }
                if !self.current && !self.frame.can_type_ahead(&self.game, key) {
                    return;
                }
                if let Some(a) = self.frame.key(&mut self.game, key) {
                    self.choose(a)
                }
                self.dirty = true;
            }
            WindowEvent::Touch(t) => self.touch(t),
            WindowEvent::CursorMoved { position, .. } => {
                // After touch Windows can send synthetic mouse input. Keep
                // the location of a real mouse that moved during this gap,
                // without starting hover, a click or a pan.
                let (x, y) = self.logical(position);
                self.pointer = (x, y);
                if !mouse {
                    return;
                }
                if let Some((button, ox, oy)) = self.down {
                    if self.drag || x.abs_diff(ox) > 6 || y.abs_diff(oy) > 6 {
                        self.pan(x - ox, y - oy);
                        self.down = Some((button, x, y));
                        self.drag = true;
                    }
                }
                self.frame.mouse = Some((x, y));
                // Pointer motion cannot change what Enter will confirm. A
                // click uses its own hit test and pan() clears the cursor.
                self.dirty = true;
            }
            WindowEvent::CursorLeft { .. } | WindowEvent::Focused(false) => {
                self.clear_gestures();
                self.frame.mouse = None;
                self.dirty = true;
            }
            WindowEvent::MouseWheel { delta, .. } if mouse => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if dy != 0. {
                    if let Some(a) = self.frame.scroll(&self.game, if dy < 0. { 1 } else { -1 }) {
                        self.choose(a)
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } if mouse && self.current => {
                let (x, y) = self.pointer;
                if state == ElementState::Pressed {
                    self.down = Some((button, x, y));
                    self.pressed_action = self.frame.hit(&self.game, x, y, false);
                    self.drag = false;
                    self.pan_allowed = self.can_pan((x, y))
                } else if let Some((b, ox, oy)) = self.down.take() {
                    if b == button
                        && !self.drag
                        && matches!(b, MouseButton::Left | MouseButton::Right)
                    {
                        self.press(ox, oy, b == MouseButton::Right)
                    }
                }
            }
            _ => {}
        }
    }
    fn setup(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Error> {
        let window = match self.window.clone() {
            Some(w) => w,
            None => {
                let ico = crate::cast::sprite(tor_client_3d_model::CreatureModel::Human, true, 0);
                let rgba = ico
                    .0
                    .iter()
                    .flat_map(|&p| {
                        [
                            (p >> 16) as u8,
                            (p >> 8) as u8,
                            p as u8,
                            if p == 0 { 0 } else { 255 },
                        ]
                    })
                    .collect();
                let attrs = Window::default_attributes()
                    .with_title("Thresholds of Ruin | Sprites")
                    .with_window_icon(Some(winit::window::Icon::from_rgba(rgba, 32, 32)?))
                    .with_inner_size(LogicalSize::new(self.size.0, self.size.1))
                    .with_min_inner_size(LogicalSize::new(800, 480));
                #[cfg(not(target_os = "android"))]
                let attrs = if let Some(monitor) = event_loop.primary_monitor() {
                    let bounds = monitor.size();
                    let scale = monitor.scale_factor();
                    let origin = monitor.position();
                    let attrs = attrs.with_min_inner_size(winit::dpi::PhysicalSize::new(
                        800.min(bounds.width.saturating_sub(100).max(1)),
                        480.min(bounds.height.saturating_sub(140).max(1)),
                    ));
                    match crate::touch::placement(self.size, (bounds.width, bounds.height), scale) {
                        Some((x, y)) => {
                            attrs.with_position(PhysicalPosition::new(origin.x + x, origin.y + y))
                        }
                        None => attrs
                            .with_position(PhysicalPosition::new(origin.x + 20, origin.y + 20))
                            .with_inner_size(winit::dpi::PhysicalSize::new(
                                bounds.width.saturating_sub(160).max(1),
                                bounds.height.saturating_sub(180).max(1),
                            ))
                            .with_maximized(true),
                    }
                } else {
                    attrs
                };
                Arc::new(event_loop.create_window(attrs)?)
            }
        };
        let context = Context::new(window.clone()).map_err(|e| e.to_string())?;
        self.surface = Some(Surface::new(&context, window.clone()).map_err(|e| e.to_string())?);
        self.buffer_size = None;
        self.window = Some(window);
        self.invalidate();
        Ok(())
    }
    fn redraw(&mut self) -> Result<(), Error> {
        let now = self.now();
        let Some(ref win) = self.window else {
            return Ok(());
        };
        let size = win.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return Ok(());
        };
        let Some(surface) = &mut self.surface else {
            return Ok(());
        };
        #[cfg(target_os = "android")]
        let view = {
            let r = self.activity.content_rect();
            crate::touch::android_view(
                size.width as i32,
                size.height as i32,
                win.scale_factor(),
                [r.left, r.top, r.right, r.bottom],
            )
        };
        #[cfg(not(target_os = "android"))]
        let view = Rect::new(0, 0, size.width as i32, size.height as i32);
        let (width, height) = crate::ui::dimensions(
            view.w as u32,
            view.h as u32,
            win.scale_factor(),
            self.game.touch,
        );
        self.canvas.size(width, height);
        let finishing = matches!(self.game.page, Page::Finale(_));
        self.frame
            .draw(&mut self.game, &mut self.canvas, &self.art, now);
        // On Android a resize reconfigures the native buffer queue. It is
        // needed once per surface or size, never once per animation frame.
        if self.buffer_size != Some((w, h)) {
            surface.resize(w, h).map_err(|e| e.to_string())?;
            self.buffer_size = Some((w, h));
        }
        let mut buffer = surface.buffer_mut().map_err(|e| e.to_string())?;
        let (ww, hh) = (w.get() as usize, h.get() as usize);
        if buffer.len() != ww * hh {
            self.buffer_size = None;
            self.dirty = true;
            return Ok(());
        }
        self.canvas.blit(&mut buffer, ww, view);
        win.pre_present_notify();
        buffer.present().map_err(|e| e.to_string())?;
        if finishing && self.game.page == Page::End {
            // A finger held during the transition did not press a summary button.
            self.clear_gestures();
            self.frame.clear_focus();
        }
        self.viewport = view;
        self.last_draw = now;
        self.dirty = false;
        self.current = true;
        if self.probe.is_some() {
            self.report(ww, hh)?
        }
        Ok(())
    }
    /// Opt-in test evidence, emitted after presentation. No save paths,
    /// credentials, protocol payloads or opaque selection tokens.
    fn report(&mut self, w: usize, h: usize) -> Result<(), Error> {
        use serde_json::json;
        let g = &self.game;
        let canvas = &self.canvas;
        let buttons: Vec<_> = self
            .frame
            .buttons
            .iter()
            .map(|b| {
                let (x, y) = b.rect.center();
                json!([
                    b.label,
                    x as usize * w / canvas.w as usize,
                    y as usize * h / canvas.h as usize
                ])
            })
            .collect();
        let v = g.view.as_deref();
        let page = format!("{:?}", g.page);
        let sample = v.map(|v| g.board.sample(v)).unwrap_or_default();
        let preview = match g.page {
            Page::Bestiary(p) => Some((p.name(), p.cycle.label(), p.phase(self.last_draw))),
            _ => None,
        };
        let title = preview.map_or(g.title.as_str(), |(name, _, _)| name);
        // The optional long-walk trace samples pixels already on the screen.
        // Track a known stair across observer-frame changes without recording
        // map keys, coordinates in the save, or hundreds of full-size PNGs.
        let trail = if g.page == Page::Field
            && std::env::var_os("TOR_SPRITE_TRACE_PATH").as_deref()
                == Some(std::ffi::OsStr::new("1"))
        {
            v.zip(self.frame.lens).map(|(v, (_, lens))| {
                let stair = g.board.stairs().next().map(|(at, _, _)| lens.pixel(at));
                let hero = g.board.hero_pixel(v, lens, self.last_draw);
                let radius = lens.size / 6;
                let mut samples = Vec::new();
                for t in v.terrain().filter(|t| t.position.z == v.feet.z) {
                    let (x, y) = lens.pixel(t.position);
                    if x < radius || y < radius || x + radius >= canvas.w || y + radius >= canvas.h
                    {
                        continue;
                    }
                    let mut light = 0_u64;
                    for row in y - radius..=y + radius {
                        let mid = (row * canvas.w + x) as usize;
                        for &px in &canvas.pixels[mid - radius as usize..=mid + radius as usize] {
                            light += u64::from(
                                3 * ((px >> 16) & 255) + 6 * ((px >> 8) & 255) + (px & 255),
                            );
                        }
                    }
                    samples.push((x, y, t.seen, light / (10 * (2 * radius as u64 + 1).pow(2))));
                }
                json!({"stair":stair,"hero":hero,"size":lens.size,"samples":samples})
            })
        } else {
            None
        };
        let report = json!({
            "trail": trail,
            "pose":sample.pose,"phase":sample.phase,"impact":sample.impact,"effect":sample.effect,
            "page":page.split('(').next(),"index":g.page_index,"buttons":buttons,
            "preview":preview,
            "role":if matches!(g.page,Page::Seed(i) if crate::game::Adventurer::available(&g.scenarios[i])){Some(g.adventurer.name())}else{None},
            "characters":g.editor.as_ref().map(|e|e.text.chars().count()),
            "guidance":self.frame.guidance,
            "glance":self.frame.glance.map(|(kind,r)|(kind,r.x,r.y,r.w,r.h)),
            "window":[w,h],"size":[canvas.w,canvas.h],"ready":g.ready,"title":title,
            // Non-visual actions advance the stream even if the server can
            // reuse the scene. The last picture's timestamp can lag behind.
            "time":v.map(|v|v.shown.cursor.tick),"control":v.map(|v|v.has_control),"zoom":g.zoom,
            "actors":v.map(|v|v.actors.iter().map(|a|a.id).collect::<std::collections::BTreeSet<_>>().len()),
            "pack":v.map(|v|v.inventory.len()),
            "health_change":self.frame.health_change,
            "cells":v.map(|v|v.visible.len()),"touch":g.touch,"aiming":g.aim.is_some(),
            "hero":v.and_then(|v|self.frame.lens.map(|(_,l)|{let (x,y)=g.board.hero_pixel(v,l,self.last_draw);
                [x*w as i32/canvas.w,y*h as i32/canvas.h,l.size*w as i32/canvas.w]})),
            "notice":g.banner(self.now()),"seed":g.seed,
            "signs":g.reading.as_ref().map(|r|r.count),"pages":self.frame.page_count,
        })
        .to_string();
        if g.page == Page::Field {
            if let (Some(writer), Some(dir)) = (self.motion.as_mut(), self.probe.as_deref()) {
                writer.trace(dir, canvas)?;
            }
        }
        if report != self.last_report || self.snapshot {
            self.serial += 1;
            if g.page == Page::Field && sample.pose != "idle" {
                let capture = self
                    .probe
                    .as_ref()
                    .unwrap()
                    .join(format!("motion-{}-{}.png", sample.pose, sample.phase));
                if let Some(writer) = self.motion.as_mut() {
                    writer.push(capture, canvas)?;
                }
            }
            if self.snapshot {
                canvas.save(
                    &self
                        .probe
                        .as_ref()
                        .unwrap()
                        .join(format!("frame-{}.png", self.serial)),
                )?;
            }
            println!(
                "{}",
                json!({"presented":self.serial,"capture":self.snapshot,"frame":serde_json::from_str::<serde_json::Value>(&report)?})
            );
            self.snapshot = false;
            self.last_report = report;
        }
        Ok(())
    }
}
impl ApplicationHandler for Native {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let Err(e) = self.setup(event_loop) {
            self.failure = Some(e.to_string());
            event_loop.exit()
        }
    }
    fn suspended(&mut self, _: &ActiveEventLoop) {
        // Android revokes the native surface until the next resume.
        self.game.board.suspend();
        self.game.rest = None;
        self.surface = None;
        self.invalidate();
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested | WindowEvent::Destroyed => event_loop.exit(),
            WindowEvent::RedrawRequested => {
                if let Err(error) = self.redraw() {
                    self.failure = Some(error.to_string());
                    event_loop.exit()
                }
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => self.invalidate(),
            _ if self.surface.is_some() => self.input(event),
            _ => {}
        }
    }
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = self.now();
        let page = self.game.page;
        if self.session.poll(&mut self.game, now) {
            if self.current && self.frame.keeps_board_controls(&self.game) {
                self.dirty = true;
            } else {
                if self.game.page != page {
                    self.frame.clear_focus();
                }
                self.invalidate()
            }
        }
        if self.session.quit {
            event_loop.exit();
            return;
        }
        if self.surface.is_none() {
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        }
        if self.current {
            if let Some(wait) = self.game.next_rest(now) {
                self.session.apply(&mut self.game, wait, now);
                self.invalidate();
            }
        }
        if self
            .game
            .notice
            .as_ref()
            .is_some_and(|(_, end)| now >= *end)
        {
            self.game.notice = None;
            self.dirty = true
        }
        let animated = matches!(self.game.page, Page::Finale(_))
            || self.game.page == Page::Field
                && (self.game.board.animated(now)
                    || self.frame.pressed.is_some()
                        && now.saturating_sub(self.frame.hold_since)
                            <= crate::touch::INSPECT_MS + 32);
        let cadence = match self.game.page {
            Page::Title => 100,
            Page::Bestiary(p) if p.cycle == crate::cast::Cycle::Idle => 140,
            Page::Bestiary(_) => 45,
            Page::Saving | Page::Opening => 120,
            Page::Field | Page::Finale(_) if animated => 16,
            Page::Field => 230,
            _ => 1000,
        };
        if self.dirty || now - self.last_draw >= cadence {
            if let Some(window) = &self.window {
                window.request_redraw()
            }
        }
        let delay = if animated {
            // Include the cost of drawing in the frame interval.
            cadence.saturating_sub(now - self.last_draw).clamp(1, 16)
        } else if self.game.view.is_some() && !self.game.ready {
            12
        } else {
            cadence.min(60)
        };
        event_loop.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(delay),
        ));
    }
}

pub fn run(
    event_loop: EventLoop<()>,
    opts: Options,
    #[cfg(target_os = "android")] activity: winit::platform::android::activity::AndroidApp,
) -> Result<(), Error> {
    let (session, game) = Session::launch(&opts)?;
    if let Some(dir) = &opts.probe {
        std::fs::create_dir_all(dir)?
    }
    let mut app = Native {
        session,
        game,
        canvas: Canvas::new(1, 1),
        frame: Frame::default(),
        art: Picture::title(),
        window: None,
        surface: None,
        buffer_size: None,
        viewport: Rect::default(),
        #[cfg(target_os = "android")]
        activity,
        size: opts.size.unwrap_or((1200, 740)),
        start: Instant::now(),
        last_draw: 0,
        dirty: true,
        current: false,
        touch: Touch::default(),
        pointer: (0, 0),
        down: None,
        pressed_action: None,
        drag: false,
        pan_allowed: false,
        last_touch: None,
        motion: opts
            .probe
            .as_ref()
            .map(|_| crate::capture::MotionFrames::new()),
        probe: opts.probe,
        snapshot: false,
        serial: 0,
        last_report: String::new(),
        failure: None,
    };
    let result = event_loop.run_app(&mut app);
    let shutdown = app.session.shutdown();
    if let Some(writer) = app.motion {
        writer.finish()?;
    }
    shutdown?;
    result?;
    if let Some(reason) = app.failure {
        return Err(reason.into());
    }
    Ok(())
}
