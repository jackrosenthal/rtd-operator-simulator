//! Pictures of every shot behind the menu, to judge the composition.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use rtd_render::{Capture, Gpu};

use super::Look;
use crate::app::Game;
use crate::config::Config;
use crate::headless::{print_costs, print_memory};

/// Seconds into a shot, or before the end, of the first and last pictures.
const EDGE: f64 = 1.5;
/// Frames in which upscaling gathers detail.
const FRAMES: u32 = 24;

pub fn draw(
    config: Config,
    dir: PathBuf,
    folder: &Path,
    only: &[String],
    (width, height): (u32, u32),
    costs: bool,
    film: Option<u32>,
) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    crate::files::protect();
    let look = Look {
        aspect: f64::from(width) / f64::from(height),
        distance: config.graphics.menu_distance(),
    };
    let mut game = Game::new(Gpu::headless()?, config, dir);
    let gpu = game.gpu();
    let capture = Capture::new(&gpu, width, height);
    game.open("title", "", None)?;
    let mut settings = game.view_mut().renderer.settings().clone();
    let frames = if settings.render_scale < 1.0 {
        FRAMES
    } else {
        6
    };
    let budget = std::mem::take(&mut settings.frame_budget);
    game.view_mut().renderer.set_settings(settings.clone());
    let frame = |game: &mut Game, dt: f64| {
        let raw = egui::RawInput::default();
        game.frame(dt, raw, glam::Vec2::ZERO, capture.target());
    };
    while game
        .show_mut()
        .0
        .as_ref()
        .is_none_or(|s| s.names().is_none())
    {
        frame(&mut game, 0.0);
        std::thread::sleep(Duration::from_millis(20));
        if let Some(s) = game.show_mut().0 {
            s.only.get_or_insert_default();
        }
    }
    let names = game.show_mut().0.as_ref().and_then(|s| s.names());
    let names = names.unwrap_or_default();
    for name in only {
        ensure!(names.contains(name), "{name} does not play today");
    }
    let wanted = names.iter().filter(|n| only.is_empty() || only.contains(n));
    for name in wanted {
        let began = Instant::now();
        let (show, view) = game.show_mut();
        let show = show.as_mut().context("no show")?;
        show.direct(view, name);
        let mut last = None;
        while let Some(part) = show.lacks(view) {
            if last.replace(part) != Some(part) {
                tracing::debug!("{:.1} s: {part}", began.elapsed().as_secs_f64());
            }
            show.update(view, 0.0, look);
            view.renderer.trickle_uploads();
            std::thread::sleep(Duration::from_millis(5));
        }
        show.cut(view);
        let loaded = began.elapsed().as_secs_f64();
        let seconds = show.length();
        println!("{name}: loaded in {loaded:.1} s, {}", show.describe());
        if let Some(film) = film {
            settings.frame_budget = budget;
            game.view_mut().renderer.set_settings(settings.clone());
            // The first frames settle the exposure and the history.
            for i in 0..FRAMES + film {
                let (show, view) = game.show_mut();
                let show = show.as_mut().context("no show")?;
                show.advance(view, EDGE + f64::from(i) / 60.0);
                frame(&mut game, 1.0 / 60.0);
                if let Some(n) = i.checked_sub(FRAMES) {
                    capture.save_png(&gpu, &folder.join(format!("{name}-{n:03}.png")))?;
                }
            }
            continue;
        }
        for (n, at) in [EDGE, seconds / 2.0, seconds - EDGE]
            .into_iter()
            .enumerate()
        {
            let (show, view) = game.show_mut();
            let show = show.as_mut().context("no show")?;
            show.advance(view, at);
            for _ in 0..frames {
                frame(&mut game, 1e-4);
            }
            let path = folder.join(format!("{name}-{}.png", n + 1));
            capture.save_png(&gpu, &path)?;
            println!("{}", path.display());
            if costs && n == 1 {
                let (show, view) = game.show_mut();
                let show = show.as_mut().context("no show")?;
                let mut all = Vec::new();
                view.renderer.set_counting(true);
                for _ in 0..4 {
                    show.render(view, 0.016, capture.target(), |_| {});
                    all.extend(show.costs(view));
                }
                view.renderer.set_counting(false);
                print_costs(&all, 4);
                show.with_view(view, |v| print_memory(v));
            }
        }
    }
    Ok(())
}
