//! Presents frames at a chosen refresh.
//!
//! The graphics chip needs a little more time for one frame than for the next.
//! A picture done close to a refresh is then shown early or late by chance, and
//! frames that started evenly limp across the screen. Android can be told the
//! moment to show each one, but the engine keeps its surface to itself. The
//! engine makes a surface only for windows with a handle, so this takes the
//! handle away and supplies the window's pictures instead.
//!
//! Handing a picture over also waits several milliseconds for the compositor's
//! reply, a quarter of a frame, so a thread of its own does that.
use bevy::{
    platform::cell::SyncCell,
    prelude::*,
    render::{
        render_resource::{SurfaceTexture, TextureView},
        renderer::{
            RenderAdapter, RenderDevice, RenderGraph, RenderGraphSystems, RenderInstance,
            RenderQueue,
        },
        view::{
            window::{create_surfaces, prepare_windows},
            ExtractedWindow,
        },
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems,
    },
    window::RawHandleWrapper,
};
use std::sync::{
    mpsc::{sync_channel, Receiver, SyncSender},
    Arc,
};
use tor_client_3d::FrameStart;

/// Refreshes from a frame's start until it is shown, besides those the graphics
/// chip may take: the game, the renderer and the compositor.
const OVERHEAD: u64 = 3;

type Surface = Arc<wgpu::Surface<'static>>;

#[derive(Component)]
struct Presenter {
    surface: Surface,
    configuration: wgpu::SurfaceConfiguration,
    timed: bool,
    /// A finished picture, until the frame's last submission is over.
    finished: Option<SurfaceTexture>,
    finish: SyncSender<Finished>,
    next: SyncCell<Receiver<wgpu::CurrentSurfaceTexture>>,
    /// The thread owes a picture.
    busy: bool,
}

struct Finished {
    texture: SurfaceTexture,
    surface: Surface,
    queue: RenderQueue,
}

impl Presenter {
    fn new(surface: Surface, configuration: wgpu::SurfaceConfiguration, timed: bool) -> Self {
        let (finish, finished) = sync_channel::<Finished>(1);
        let (supply, next) = sync_channel(1);
        let _ = std::thread::Builder::new()
            .name("Presenter".into())
            .spawn(move || {
                for Finished {
                    texture,
                    surface,
                    queue,
                } in finished
                {
                    texture.present(&queue);
                    if supply.send(surface.get_current_texture()).is_err() {
                        return;
                    }
                }
            });
        Self {
            surface,
            configuration,
            timed,
            finished: None,
            finish,
            next: SyncCell::new(next),
            busy: false,
        }
    }

    /// The picture the thread fetched, or one fetched here.
    fn next(&mut self) -> wgpu::CurrentSurfaceTexture {
        if std::mem::take(&mut self.busy) {
            if let Ok(texture) = self.next.get().recv() {
                return texture;
            }
        }
        self.surface.get_current_texture()
    }
}

impl Drop for Presenter {
    fn drop(&mut self) {
        // Android destroys the window next, so nothing may still use it.
        self.finished = None;
        if self.busy {
            let _ = self.next.get().recv();
        }
    }
}

pub fn build(app: &mut App, held: bool) {
    let Some(render) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render
        .insert_resource(Held(held))
        .init_resource::<FrameStart>()
        .add_systems(RenderGraph, collect.in_set(RenderGraphSystems::Finish))
        .add_systems(Render, hand_over.in_set(RenderSystems::Cleanup))
        .add_systems(ExtractSchedule, extract_start)
        .add_systems(Render, (release, adopt).chain().before(create_surfaces))
        .add_systems(
            Render,
            acquire
                .in_set(RenderSystems::PrepareViews)
                .after(create_surfaces)
                .before(prepare_windows),
        );
}

/// Whether frames are held for whole refreshes.
#[derive(Resource)]
struct Held(bool);

/// Takes the picture before the engine presents it, which would wait.
fn collect(mut windows: Query<(&mut ExtractedWindow, &mut Presenter)>) {
    for (mut window, mut presenter) in &mut windows {
        presenter.finished = window.swap_chain_texture.take();
    }
}

/// The engine makes one more submission after its render graph. Presenting
/// locks the queue, so this waits until that is over.
fn hand_over(mut presenters: Query<&mut Presenter>, queue: Res<RenderQueue>) {
    for mut presenter in &mut presenters {
        let presenter = &mut *presenter;
        let Some(texture) = presenter.finished.take() else {
            continue;
        };
        presenter.busy = presenter
            .finish
            .send(Finished {
                texture,
                surface: presenter.surface.clone(),
                queue: queue.clone(),
            })
            .is_ok();
    }
}

fn extract_start(start: Extract<Res<FrameStart>>, mut extracted: ResMut<FrameStart>) {
    *extracted = **start;
}

/// Android takes the window away while the app is out of sight. The engine
/// then drops its record of it, and the surface has to go at once.
fn release(
    mut commands: Commands,
    gone: Query<Entity, (With<Presenter>, Without<ExtractedWindow>)>,
) {
    for window in &gone {
        commands.entity(window).remove::<Presenter>();
    }
}

fn adopt(
    mut commands: Commands,
    windows: Query<(Entity, &ExtractedWindow, &RawHandleWrapper)>,
    instance: Res<RenderInstance>,
    adapter: Res<RenderAdapter>,
    device: Res<RenderDevice>,
    held: Res<Held>,
) {
    for (entity, window, handle) in &windows {
        let target = wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: Some(handle.get_display_handle()),
            raw_window_handle: handle.get_window_handle(),
        };
        // SAFETY: the window outlives its extracted record, and `release` drops
        // the surface on the frame that record goes.
        let surface = match unsafe { instance.create_surface_unsafe(target) } {
            Ok(surface) => surface,
            // The engine then presents this window as usual.
            Err(error) => {
                error!("Could not take over presentation: {error}");
                continue;
            }
        };
        let formats = surface.get_capabilities(&adapter).formats;
        let Some(&first) = formats.first() else {
            continue;
        };
        let format = formats
            .iter()
            .copied()
            .find(|format| {
                matches!(
                    format,
                    wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Bgra8UnormSrgb
                )
            })
            .unwrap_or(first);
        let configuration = wgpu::SurfaceConfiguration {
            format,
            width: window.physical_width,
            height: window.physical_height,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            // Every held frame has its own refresh, so none may replace another.
            present_mode: if held.0 {
                wgpu::PresentMode::Fifo
            } else {
                wgpu::PresentMode::Mailbox
            },
            // Frames wait for their refresh, so more are under way at once.
            desired_maximum_frame_latency: 3,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: if format.is_srgb() {
                vec![]
            } else {
                vec![format.add_srgb_suffix()]
            },
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        device.configure_surface(&surface, &configuration);
        let timed = device
            .features()
            .contains(wgpu::Features::VULKAN_GOOGLE_DISPLAY_TIMING);
        info!("Presenting frames directly, timed: {timed}");
        commands
            .entity(entity)
            .remove::<RawHandleWrapper>()
            .insert(Presenter::new(Arc::new(surface), configuration, timed));
    }
}

fn acquire(
    mut windows: Query<(&mut ExtractedWindow, &mut Presenter)>,
    device: Res<RenderDevice>,
    start: Res<FrameStart>,
    mut number: Local<u32>,
) {
    for (mut window, mut presenter) in &mut windows {
        if window.size_changed || window.swap_chain_texture.is_none() {
            window.swap_chain_texture_view = None;
            window.swap_chain_texture = None;
        } else {
            continue;
        }
        if window.size_changed {
            if presenter.busy {
                drop(presenter.next());
            }
            presenter.configuration.width = window.physical_width;
            presenter.configuration.height = window.physical_height;
            device.configure_surface(&presenter.surface, &presenter.configuration);
        }
        use wgpu::CurrentSurfaceTexture::{Outdated, Suboptimal, Success};
        let mut texture = presenter.next();
        if matches!(texture, Outdated) {
            device.configure_surface(&presenter.surface, &presenter.configuration);
            texture = presenter.surface.get_current_texture();
        }
        let (Success(texture) | Suboptimal(texture)) = texture else {
            continue;
        };
        let format = presenter.configuration.format;
        let view = texture.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(format.add_srgb_suffix()),
            ..default()
        });
        window.swap_chain_texture_format = Some(format);
        window.swap_chain_texture_view_format = Some(format.add_srgb_suffix());
        window.swap_chain_texture_view = Some(TextureView::from(view));
        window.swap_chain_texture = Some(SurfaceTexture::from(texture));
        if let (true, Some((start, held))) = (presenter.timed, start.0) {
            let period = crate::refresh::period();
            *number = number.wrapping_add(1);
            // SAFETY: the surface is configured, the device has the extension,
            // and the guard is dropped before the surface is used again.
            if let Some(surface) = unsafe { presenter.surface.as_hal::<wgpu::hal::vulkan::Api>() } {
                surface.set_next_present_time(ash::vk::PresentTimeGOOGLE {
                    present_id: *number,
                    // Half a refresh early, so that rounding cannot miss it.
                    desired_present_time: start + (u64::from(held) + OVERHEAD) * period
                        - period / 2,
                });
            }
        }
    }
}
