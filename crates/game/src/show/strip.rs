//! Pictures of every shot behind the menu, to judge the composition.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use rtd_render::{Capture, Gpu};

use super::Look;
use crate::app::Game;
use crate::config::Config;
use crate::headless::{print_costs, print_memory};
use crate::ui::poster;

/// Seconds into a shot, or before the end, of the first and last pictures.
const EDGE: f64 = 1.5;
/// Frames in which upscaling gathers detail.
const FRAMES: u32 = 24;

/// What to draw of each shot.
#[derive(Clone, Copy, PartialEq)]
pub enum Takes {
    /// The start, the middle, and the end.
    Three,
    Middle,
    /// So many frames in a row, 60 to the second.
    Film(u32),
}

/// Pictures of `only` these shots, or of all.
pub fn draw(
    config: Config,
    dir: PathBuf,
    folder: &Path,
    only: &[String],
    size: (u32, u32),
    costs: bool,
    takes: Takes,
) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    let mut studio = Studio::open(config, dir, size)?;
    let frames = if studio.scale < 1.0 { FRAMES } else { 6 };
    for name in only {
        ensure!(studio.names.contains(name), "{name} does not play today");
    }
    let mut wanted = studio.names.clone();
    wanted.retain(|n| only.is_empty() || only.contains(n));
    for name in &wanted {
        studio.raise(name)?;
        let Studio {
            game,
            gpu,
            capture,
            budget,
            ..
        } = &mut studio;
        let seconds = show(game)?.0.length();
        if let Takes::Film(film) = takes {
            let mut settings = game.view_mut().renderer.settings().clone();
            settings.frame_budget = *budget;
            game.view_mut().renderer.set_settings(settings);
            // The first frames settle the exposure and the history.
            for i in 0..FRAMES + film {
                let (show, view) = self::show(game)?;
                show.advance(view, EDGE + f64::from(i) / 60.0);
                frame(game, capture, 1.0 / 60.0);
                if let Some(n) = i.checked_sub(FRAMES) {
                    capture.save_png(gpu, &folder.join(format!("{name}-{n:03}.png")))?;
                }
            }
            continue;
        }
        for (n, at) in [EDGE, seconds / 2.0, seconds - EDGE]
            .into_iter()
            .enumerate()
            .filter(|&(n, _)| takes == Takes::Three || n == 1)
        {
            let (show, view) = show(game)?;
            show.advance(view, at);
            for _ in 0..frames {
                frame(game, capture, 1e-4);
            }
            let path = folder.join(format!("{name}-{}.png", n + 1));
            capture.save_png(gpu, &path)?;
            println!("{}", path.display());
            if costs && n == 1 {
                let (show, view) = self::show(game)?;
                let mut all = Vec::new();
                view.renderer.set_counting(true);
                for _ in 0..8 {
                    show.render(view, 0.016, capture.target(), |_| {});
                    all.extend(show.costs(view));
                }
                view.renderer.set_counting(false);
                print_costs(&all, 8);
                show.with_view(view, |v| print_memory(v));
            }
        }
    }
    Ok(())
}

/// Draws the [`poster`] of the first scene, without the menu.
pub fn draw_poster(config: Config, dir: PathBuf, path: &Path) -> Result<()> {
    let mut studio = Studio::open(config, dir, poster::SIZE)?;
    let name = studio.names.first().context("no shots")?.clone();
    studio.raise(&name)?;
    let (show, view) = show(&mut studio.game)?;
    show.advance(view, 0.0);
    let camera = show.camera(poster::NARROW.into()).context("no camera")?;
    for _ in 0..FRAMES {
        let target = studio.capture.target();
        show.with_view(view, |v| v.render(&camera, 1e-4, target, |_| {}));
    }
    let picture = studio.capture.read(&studio.gpu)?;
    let picture = image::RgbaImage::from_raw(picture.width, picture.height, picture.rgba)
        .context("the picture has another size")?;
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    image::codecs::jpeg::JpegEncoder::new_with_quality(file, 85)
        .encode_image(&image::DynamicImage::from(picture).into_rgb8())?;
    println!("{}", path.display());
    Ok(())
}

/// The menu without a window.
struct Studio {
    game: Game,
    gpu: Gpu,
    capture: Capture,
    look: Look,
    /// Size of the drawing, as a share of the picture's.
    scale: f32,
    /// Milliseconds for a frame, to restore for a film.
    budget: f32,
    /// The shots of today.
    names: Vec<String>,
}

impl Studio {
    fn open(config: Config, dir: PathBuf, (width, height): (u32, u32)) -> Result<Self> {
        crate::files::protect();
        let look = Look {
            aspect: f64::from(width) / f64::from(height),
            distance: config.graphics.menu_distance(),
        };
        let mut game = Game::new(Gpu::headless(&config.flags.gpu)?, config, dir);
        let gpu = game.gpu();
        let capture = Capture::new(&gpu, width, height);
        game.open("title", "", None)?;
        let mut settings = game.view_mut().renderer.settings().clone();
        let budget = std::mem::take(&mut settings.frame_budget);
        let scale = settings.render_scale;
        game.view_mut().renderer.set_settings(settings);
        let names = loop {
            frame(&mut game, &capture, 0.0);
            if let Some(s) = game.show_mut().0 {
                s.only.get_or_insert_default();
                if let Some(names) = s.names() {
                    break names;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        Ok(Self {
            game,
            gpu,
            capture,
            look,
            scale,
            budget,
            names,
        })
    }

    /// Loads a shot.
    fn raise(&mut self, name: &str) -> Result<()> {
        let began = Instant::now();
        let (show, view) = show(&mut self.game)?;
        show.direct(view, name);
        let mut last = None;
        while let Some(part) = show.lacks(view) {
            if last.replace(part) != Some(part) {
                tracing::debug!("{:.1} s: {part}", began.elapsed().as_secs_f64());
            }
            show.update(view, 0.0, self.look);
            view.renderer.trickle_uploads();
            std::thread::sleep(Duration::from_millis(5));
        }
        show.cut(view);
        let loaded = began.elapsed().as_secs_f64();
        println!("{name}: loaded in {loaded:.1} s, {}", show.describe());
        Ok(())
    }
}

fn show(game: &mut Game) -> Result<(&mut super::Show, &mut crate::view::View)> {
    let (show, view) = game.show_mut();
    Ok((show.as_mut().context("no show")?, view))
}

fn frame(game: &mut Game, capture: &Capture, dt: f64) {
    let raw = egui::RawInput::default();
    game.frame(dt, raw, glam::Vec2::ZERO, capture.target());
}
