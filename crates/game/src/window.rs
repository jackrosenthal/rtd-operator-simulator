//! The window, and what the system tells the game through the window.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Context, Result};
use rtd_render::{Capture, Gpu, WindowTarget};
use winit::application::ApplicationHandler;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use crate::app::Game;
use crate::config::Config;
use crate::files;

struct Open {
    window: Arc<Window>,
    target: WindowTarget,
    egui: egui_winit::State,
    game: Game,
    last: Instant,
    mouse: glam::Vec2,
    looking: bool,
    grabbed: bool,
    fullscreen: bool,
    vsync: bool,
}

struct App {
    config: Option<Config>,
    dir: PathBuf,
    open: Option<Open>,
    failure: Option<anyhow::Error>,
}

/// Runs the game until the player quits.
pub fn run(config: Config, dir: PathBuf) -> Result<()> {
    let events = EventLoop::new().context("opening a connection to the display")?;
    let mut app = App {
        config: Some(config),
        dir,
        open: None,
        failure: None,
    };
    events.run_app(&mut app)?;
    app.failure.map_or(Ok(()), Err)
}

impl App {
    fn open(&mut self, events: &ActiveEventLoop) -> Result<Open> {
        let config = self.config.take().unwrap_or_default();
        let fullscreen = config.graphics.fullscreen;
        let vsync = config.graphics.vsync;
        let attributes = Window::default_attributes()
            .with_title("RTD Bus Driver Simulator")
            .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0))
            .with_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
        let window = Arc::new(events.create_window(attributes)?);
        let (gpu, surface) = Gpu::with_window(window.clone())?;
        let size = window.inner_size();
        let target = WindowTarget::new(&gpu, surface, size.width, size.height, vsync)?;
        let game = Game::new(gpu, config, self.dir.clone());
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
            mouse: glam::Vec2::ZERO,
            looking: false,
            grabbed: false,
            fullscreen,
            vsync,
        })
    }
}

impl Open {
    fn draw(&mut self) {
        let gpu = self.game.gpu();
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f64();
        self.last = now;
        let raw = self.egui.take_egui_input(&self.window);
        let mouse = std::mem::take(&mut self.mouse);
        let Some(frame) = self.target.acquire(&gpu) else {
            return;
        };
        let output = self.game.frame(dt, raw, mouse, frame.target());
        self.window.pre_present_notify();
        frame.present(&gpu);
        self.egui.handle_platform_output(&self.window, output);
        if std::mem::take(&mut self.game.want_screenshot) {
            self.screenshot();
        }
        self.follow_settings(&gpu);
        self.hold_pointer();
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
        let path = files::config_dir()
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
                o.window.request_redraw();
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
            WindowEvent::Focused(false) => {
                o.game.input.release_all();
                o.looking = false;
                o.game.pause();
            }
            WindowEvent::KeyboardInput { event, .. } if !event.repeat => {
                // Tab moves the focus between widgets only in menus.
                if let PhysicalKey::Code(code) = event.physical_key
                    && (!taken || o.game.playing())
                {
                    o.game.input.key(code, event.state == ElementState::Pressed);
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
                o.draw();
                if o.game.quit {
                    o.game.close();
                    events.exit();
                } else {
                    o.window.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let (Some(o), DeviceEvent::MouseMotion { delta }) = (&mut self.open, event)
            && o.grabbed
        {
            o.mouse += glam::vec2(delta.0 as f32, delta.1 as f32);
        }
    }
}
