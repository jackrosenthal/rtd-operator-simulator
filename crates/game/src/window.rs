//! The window, and what the system tells the game through the window.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use rtd_render::{Capture, Gpu, NoAdapter, WindowTarget};
use wgpu::DeviceType;
use winit::application::ApplicationHandler;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
#[cfg(target_os = "linux")]
use winit::platform::wayland::WindowAttributesExtWayland;
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use crate::app::Game;
use crate::benchmark::Benchmark;
use crate::config::Config;

struct Open {
    window: Arc<Window>,
    target: WindowTarget,
    egui: egui_winit::State,
    game: Game,
    last: Instant,
    /// When the game last loaded, with a frame or without.
    tended: Instant,
    mouse: glam::Vec2,
    looking: bool,
    grabbed: bool,
    fullscreen: bool,
    vsync: bool,
    /// When to draw the next frame, and whether the system knows.
    due: Instant,
    asked: bool,
    hidden: bool,
    focused: bool,
    benchmark: Option<Benchmark>,
}

struct App {
    config: Option<Config>,
    dir: PathBuf,
    open: Option<Open>,
    failure: Option<anyhow::Error>,
    /// Seconds per scene.
    benchmark: Option<PathBuf>,
}

const NO_VULKAN: &str = "No Vulkan driver was found.  Install the driver of the graphics card, \
and start the game again:
  Arch           vulkan-radeon for AMD, vulkan-intel for Intel, nvidia-utils for NVIDIA
  Debian, Ubuntu mesa-vulkan-drivers for AMD and Intel, nvidia-driver for NVIDIA
  Fedora         mesa-vulkan-drivers for AMD and Intel, akmod-nvidia for NVIDIA
`vulkaninfo --summary` lists the drivers in use.";

/// Runs the game, or the benchmark with its progress in a file, until the
/// player quits.
pub fn run(config: Config, dir: PathBuf, benchmark: Option<PathBuf>) -> Result<()> {
    let events = EventLoop::new().context("opening a connection to the display")?;
    let mut app = App {
        config: Some(config),
        dir,
        open: None,
        failure: None,
        benchmark,
    };
    events.run_app(&mut app)?;
    app.failure.map_or(Ok(()), Err)
}

/// Passes a key on to the game, unless a menu took the key.
pub fn key(game: &mut Game, code: KeyCode, pressed: bool, taken: bool) {
    // Tab moves the focus between widgets only in menus.
    if !taken || game.playing() {
        game.input.key(code, pressed);
    }
}

impl App {
    fn open(&mut self, events: &ActiveEventLoop) -> Result<Open> {
        let mut config = self.config.take().unwrap_or_default();
        let benchmark = self.benchmark.take().map(Benchmark::new).transpose()?;
        if benchmark.is_some() {
            config.graphics.fullscreen = true;
            config.graphics.vsync = false;
            config.graphics.live_menu = false;
        }
        let fullscreen = config.graphics.fullscreen;
        let vsync = config.graphics.vsync;
        let attributes = Window::default_attributes()
            .with_title("RTD Operator Simulator")
            .with_window_icon(crate::ui::logo::icon())
            .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0))
            .with_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
        // Matches the desktop entry, on X11 too.
        #[cfg(target_os = "linux")]
        let attributes = attributes.with_name("rtd-sim", "rtd-sim");
        let window = Arc::new(events.create_window(attributes)?);
        let opened = Gpu::with_window(
            window.clone(),
            config.graphics.adapter.as_deref(),
            &config.flags.gpu,
        );
        let (gpu, surface) = opened.map_err(|e| {
            if cfg!(target_os = "linux") && e.is::<NoAdapter>() {
                e.context(NO_VULKAN)
            } else {
                e
            }
        })?;
        let info = gpu.adapter.get_info();
        config.graphics.tune(&info.name, info.device_type);
        let size = window.inner_size();
        let mut target = WindowTarget::new(&gpu, surface, size.width, size.height, vsync)?;
        if benchmark.is_none()
            && let Some(frame) = target.acquire(&gpu)
        {
            crate::app::splash(&gpu, frame.target(), config.graphics.ui_scale);
            frame.present(&gpu);
        }
        let mut game = Game::new(gpu, config, self.dir.clone());
        if info.device_type == DeviceType::Cpu {
            game.warn("The graphics card has no Vulkan driver, so the processor draws, slowly.");
        }
        let egui = egui_winit::State::new(
            game.ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        Ok(Open {
            window,
            target,
            egui,
            game,
            last: Instant::now(),
            tended: Instant::now(),
            mouse: glam::Vec2::ZERO,
            looking: false,
            grabbed: false,
            fullscreen,
            vsync,
            due: Instant::now(),
            asked: false,
            hidden: false,
            focused: true,
            benchmark,
        })
    }
}

impl Open {
    /// Frames per second to stop at, or 0 without a limit.
    fn rate(&self) -> u32 {
        if self.benchmark.is_some() {
            return 0;
        }
        if !self.focused && !self.game.playing() && !self.game.opening() {
            return 5;
        }
        let limit = self.game.frame_limit();
        // Two clocks for one rate drift apart, and drop frames.
        let screen = self.window.current_monitor();
        let refresh = screen.and_then(|m| m.refresh_rate_millihertz());
        match refresh {
            Some(r) if self.vsync && limit * 1000 + 1000 >= r => 0,
            _ => limit,
        }
    }

    fn draw(&mut self) -> Result<()> {
        let gpu = self.game.gpu();
        self.target.pace(&gpu);
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f64();
        let rate = self.rate();
        self.due = if rate == 0 {
            now
        } else {
            (self.due + Duration::from_secs_f64(1.0 / f64::from(rate))).max(now)
        };
        self.last = now;
        let raw = self.egui.take_egui_input(&self.window);
        let mouse = std::mem::take(&mut self.mouse);
        let Some(frame) = self.target.acquire(&gpu) else {
            return Ok(());
        };
        let output = self.game.frame(dt, raw, mouse, frame.target());
        // On Wayland, the notice holds the next frame until the display is
        // ready.
        if self.vsync {
            self.window.pre_present_notify();
        }
        frame.present(&gpu);
        self.tended = Instant::now();
        self.egui.handle_platform_output(&self.window, output);
        if std::mem::take(&mut self.game.want_screenshot) {
            self.screenshot();
        }
        self.follow_settings(&gpu);
        self.hold_pointer();
        if let Some(b) = &mut self.benchmark {
            let size = self.window.inner_size();
            self.game.quit |= b.update(&mut self.game, dt, (size.width, size.height))?;
        }
        Ok(())
    }

    /// What to do while the system asks for no frame, e.g., since other windows
    /// cover the game.  Loading goes on.
    fn idle(&mut self) -> ControlFlow {
        const EVERY: Duration = Duration::from_millis(50);
        if self.benchmark.is_some() || !self.game.busy() {
            return ControlFlow::Wait;
        }
        let since = self.tended.elapsed();
        if since >= EVERY {
            let size = self.window.inner_size();
            self.game
                .preload(since.as_secs_f64(), size.width, size.height);
            self.tended = Instant::now();
        }
        ControlFlow::WaitUntil(self.tended + EVERY)
    }

    /// Stops the clock and the drawing while nobody can see the window.
    fn hide(&mut self, hidden: bool) {
        self.hidden = hidden;
        if hidden {
            self.game.pause();
        }
    }

    fn screenshot(&mut self) {
        let gpu = self.game.gpu();
        let size = self.window.inner_size();
        let capture = Capture::new(&gpu, size.width, size.height);
        self.game.frame(
            0.0,
            egui::RawInput::default(),
            glam::Vec2::ZERO,
            capture.target(),
        );
        let name = jiff::Timestamp::now()
            .strftime("%Y-%m-%d-%H%M%S")
            .to_string();
        let path = self
            .game
            .config
            .flags
            .folder
            .join("screenshots")
            .join(format!("{name}.png"));
        let saved = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .map_err(anyhow::Error::from)
            .and_then(|()| capture.save_png(&gpu, &path));
        if let Some(p) = self.game.play_mut() {
            p.say(match saved {
                Ok(()) => format!("Saved {}.", path.display()),
                Err(e) => format!("The screenshot failed: {e:#}."),
            });
        }
    }

    fn follow_settings(&mut self, gpu: &Gpu) {
        let g = &self.game.config.graphics;
        if g.fullscreen != self.fullscreen {
            self.fullscreen = g.fullscreen;
            let mode = g.fullscreen.then_some(Fullscreen::Borderless(None));
            self.window.set_fullscreen(mode);
        }
        if g.vsync != self.vsync {
            self.vsync = g.vsync;
            self.target.set_vsync(gpu, g.vsync);
        }
    }

    /// Hides the pointer while the mouse looks around or steers.
    fn hold_pointer(&mut self) {
        let steering = self
            .game
            .play_mut()
            .is_some_and(|p| p.pedals.mouse_steering);
        let want = self.game.grabs_pointer() && (self.looking || steering);
        if want == self.grabbed {
            return;
        }
        self.grabbed = want;
        let mode = if want {
            CursorGrabMode::Locked
        } else {
            CursorGrabMode::None
        };
        if self.window.set_cursor_grab(mode).is_err() && want {
            let _ = self.window.set_cursor_grab(CursorGrabMode::Confined);
        }
        self.window.set_cursor_visible(!want);
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.open.is_some() {
            return;
        }
        match self.open(events) {
            Ok(o) => {
                self.open = Some(o);
            }
            Err(e) => {
                self.failure = Some(e);
                events.exit();
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(o) = &mut self.open else { return };
        let taken = o.egui.on_window_event(&o.window, &event).consumed;
        match event {
            WindowEvent::CloseRequested => {
                o.game.close();
                events.exit();
            }
            WindowEvent::Resized(size) => {
                let gpu = o.game.gpu();
                o.target.resize(&gpu, size.width, size.height);
            }
            WindowEvent::Focused(true) => {
                o.focused = true;
                o.game.idle = false;
            }
            WindowEvent::Focused(false) => {
                o.focused = false;
                o.game.idle = true;
                o.game.input.release_all();
                o.looking = false;
                if o.benchmark.is_none() {
                    o.game.pause();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if !event.repeat => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    key(
                        &mut o.game,
                        code,
                        event.state == ElementState::Pressed,
                        taken,
                    );
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Right,
                ..
            } => o.looking = state == ElementState::Pressed && o.game.grabs_pointer(),
            WindowEvent::MouseWheel { delta, .. } if !taken => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                if o.game.playing() {
                    o.game.view_mut().rig.zoom(notches);
                }
            }
            WindowEvent::RedrawRequested => {
                o.asked = false;
                if let Err(e) = o.draw() {
                    self.failure = Some(e);
                    events.exit();
                } else if o.game.quit {
                    o.game.close();
                    events.exit();
                }
            }
            WindowEvent::Occluded(hidden) if o.benchmark.is_none() => o.hide(hidden),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let Some(o) = &mut self.open else { return };
        let flow = if o.hidden || o.asked {
            o.idle()
        } else if Instant::now() >= o.due {
            o.asked = true;
            o.window.request_redraw();
            o.idle()
        } else {
            ControlFlow::WaitUntil(o.due)
        };
        events.set_control_flow(flow);
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let (Some(o), DeviceEvent::MouseMotion { delta }) = (&mut self.open, event)
            && o.grabbed
        {
            o.mouse += glam::vec2(delta.0 as f32, delta.1 as f32);
        }
    }
}
