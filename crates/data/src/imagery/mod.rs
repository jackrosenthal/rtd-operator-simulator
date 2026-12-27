//! Draws our map over public aerial imagery, to check the one against the
//! other.  The imagery is for looking and measuring, and never enters a pack.

mod align;
pub mod arrows;
mod draw;
pub mod leafless;
pub mod project;
pub mod source;
pub mod stripes;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use clap::{Args, ValueEnum};
use glam::DVec2;
use rayon::prelude::*;
use rtd_core::geo;
use tiny_skia::{Pixmap, PixmapPaint, Transform};
use tracing::info;

use crate::{geom, inspect, pavement};
pub use align::local_shift;
use align::{Scores, Texture};
use draw::{Map, Pavement, Sheet, View};
pub use source::Source;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Overlay {
    Lanes,
    Tracks,
    Buildings,
    Trees,
    Stops,
    /// The ways that vehicles drive.
    Paths,
    /// DRCOG's pavement outlines, with medians in orange.
    Pavement,
    /// Edge numbers of `lanes`, as in the pack.
    Ids,
}

#[derive(Args)]
pub struct Imagery {
    /// Center, as `lat,lon` or a stop ID.  Repeat to stack several places.
    #[arg(long, allow_hyphen_values = true)]
    at: Vec<String>,
    /// Walk a route instead, by public name, and write numbered sheets.
    #[arg(long, conflicts_with = "at")]
    route: Option<String>,
    /// Walk the route's other direction.
    #[arg(long)]
    back: bool,
    /// Part of the route to walk, in kilometers.
    #[arg(long, num_args = 2, value_names = ["FROM", "TO"])]
    km: Option<Vec<f64>>,
    /// Lay the route flat, in strips of `--size` meters which run left to
    /// right, instead of north up.
    #[arg(long)]
    strips: bool,
    /// Meters across.
    #[arg(long, default_value_t = 150.0)]
    size: f64,
    /// Meters from top to bottom of each strip or place, when not square.
    #[arg(long)]
    tall: Option<f64>,
    /// Pixels across.
    #[arg(long, default_value_t = 1400)]
    pixels: u32,
    #[arg(long, value_enum, default_value = "drapp")]
    source: Source,
    #[arg(long, value_enum, value_delimiter = ',', default_value = "lanes")]
    overlay: Vec<Overlay>,
    /// Put the bare photo beside each view.
    #[arg(long)]
    bare: bool,
    /// Measure the offset of every source at `--at`, instead of drawing.
    #[arg(long)]
    align: bool,
    /// PNG file.  A walk adds a number to the name.
    #[arg(long, default_value = "imagery.png")]
    out: PathBuf,
}

impl Imagery {
    fn view(&self, center: DVec2, angle: f64) -> View {
        let across = if self.bare && !self.strips { 2 } else { 1 };
        View {
            center,
            size: DVec2::new(self.size, self.tall.unwrap_or(self.size)),
            scale: f64::from(self.pixels / across) / self.size,
            angle,
        }
    }

    fn draw(&self, data: &Path, map: &Map, view: View, caption: &str) -> Result<Vec<Pixmap>> {
        let photo = self.source.read(data, &view.corners(), 1.0 / view.scale)?;
        let shift = align::local_shift(self.source, data, view.center)?;
        let (lat, lon) = geo::unproject(view.center);
        let caption = format!(
            "{} {}   {lat:.5},{lon:.5}   {caption}",
            self.source.title(),
            photo.date
        );
        let mut out = Vec::new();
        if self.bare {
            let mut s = Sheet::new(view, &photo, shift)?;
            s.finish(&caption);
            out.push(s.map);
        }
        let mut s = Sheet::new(view, &photo, shift)?;
        s.overlay(map, &self.overlay);
        s.finish(&caption);
        out.push(s.map);
        Ok(out)
    }
}

/// Joins pictures into one, side by side or from top to bottom.
fn join(maps: &[Pixmap], down: bool) -> Result<Pixmap> {
    const GAP: u32 = 4;
    let along = |m: &Pixmap| if down { m.height() } else { m.width() };
    let across = |m: &Pixmap| if down { m.width() } else { m.height() };
    let long = maps.iter().map(|m| along(m) + GAP).sum::<u32>() - GAP;
    let wide = maps.iter().map(across).max().unwrap_or(0);
    let (w, h) = if down { (wide, long) } else { (long, wide) };
    let mut out = Pixmap::new(w, h).context("no pictures")?;
    let mut pen = 0;
    for m in maps {
        let (x, y) = if down { (0, pen) } else { (pen, 0) };
        out.draw_pixmap(
            x as i32,
            y as i32,
            m.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        pen += along(m) + GAP;
    }
    Ok(out)
}

/// The longest way that a route takes in one direction.
fn walk(map: &Map, route: &str, back: bool) -> Result<Vec<DVec2>> {
    let line = |p: &rtd_core::network::Pattern| -> Vec<DVec2> {
        map.net.shapes[p.shape.ix()]
            .path
            .iter()
            .map(|p| DVec2::new(p[0].into(), p[1].into()))
            .collect()
    };
    let mut ways: Vec<Vec<DVec2>> = map
        .net
        .patterns
        .iter()
        .filter(|p| map.net.routes[p.route.ix()].short_name == route)
        .map(line)
        .collect();
    ways.sort_by(|a, b| geom::length(b).total_cmp(&geom::length(a)));
    let first = ways.first().with_context(|| format!("no route {route}"))?;
    let run = |w: &[DVec2]| (w[w.len() - 1] - w[0]).normalize_or_zero();
    let way = if back {
        ways.iter()
            .find(|w| run(w).dot(run(first)) < -0.5)
            .context("the route runs one way")?
    } else {
        first
    };
    Ok(way.clone())
}

pub fn run(data: &Path, o: &Imagery) -> Result<()> {
    ensure!(
        !o.at.is_empty() || o.route.is_some(),
        "give --at or --route"
    );
    let mut map = Map::load(data)?;
    if o.overlay.contains(&Overlay::Pavement) || o.align {
        map.pavement = Pavement::new(pavement::load(data)?);
    }
    let places: Vec<DVec2> =
        o.at.iter()
            .map(|a| inspect::center(&map.net, a))
            .collect::<Result<_>>()?;
    if o.align {
        return measure(data, &map, &places);
    }
    let Some(route) = &o.route else {
        let rows: Vec<Pixmap> = places
            .iter()
            .map(|&p| join(&o.draw(data, &map, o.view(p, 0.0), "")?, false))
            .collect::<Result<_>>()?;
        join(&rows, true)?.save_png(&o.out)?;
        return source::prune(data);
    };
    let way = walk(&map, route, o.back)?;
    let cum = geom::cumulative(&way);
    let total = cum[cum.len() - 1];
    let (from, to) = o.km.as_ref().map_or((0.0, total), |k| {
        (k[0] * 1000.0, (k[1] * 1000.0).min(total))
    });
    let rows = if o.strips { 5 } else { 1 };
    // Sheets overlap a little.
    let step = o.size * 0.95;
    let views: Vec<(f64, View)> = (0..)
        .map(|k| from + (k as f64 + 0.5) * step)
        .take_while(|s| s - step / 2.0 < to)
        .map(|s| {
            let at = |s| geom::point_at(&way, &cum, s).0;
            let run = at((s + o.size / 2.0).min(total)) - at((s - o.size / 2.0).max(0.0));
            let angle = if o.strips { run.to_angle() } else { 0.0 };
            (s, o.view(at(s), angle))
        })
        .collect();
    let stem = o.out.with_extension("");
    for (n, group) in views.chunks(rows).enumerate() {
        let maps: Vec<Pixmap> = group
            .iter()
            .map(|(s, v)| {
                let caption = format!("route {route}, {:.2} km", s / 1000.0);
                join(&o.draw(data, &map, *v, &caption)?, o.strips)
            })
            .collect::<Result<_>>()?;
        let path = PathBuf::from(format!("{}-{n:03}.png", stem.display()));
        join(&maps, true)?.save_png(&path)?;
        info!("{}", path.display());
    }
    source::prune(data)
}

/// Prints how far each source lies from DRCOG's outlines, and from the other
/// sources, in meters east and north, with the strength of the match.
fn measure(data: &Path, map: &Map, places: &[DVec2]) -> Result<()> {
    println!("place\tdrapp-drcog\tnaip-drcog\tesri-drcog\tnaip-drapp\tesri-drapp\tesri-naip");
    let row = |scores: &[Scores]| {
        let cells: Vec<String> = scores
            .iter()
            .map(|s| {
                let (d, sure) = s.best();
                format!("{:+.1},{:+.1} ({sure:.0})", d.x, d.y)
            })
            .collect();
        cells.join("\t")
    };
    let mut all: Vec<Scores> = Vec::new();
    for &p in places {
        let traced = Texture::outlines(&map.pavement, p);
        let photos: Vec<Texture> = [Source::Drapp, Source::Naip, Source::Esri]
            .into_par_iter()
            .map(|s| align::read(s, data, p))
            .collect::<Result<_>>()?;
        let ground: Vec<Texture> = photos[..2]
            .iter()
            .map(|t| t.clone().at_curbs(&map.pavement, p))
            .collect();
        let scores = [
            (&traced, &photos[0]),
            (&traced, &photos[1]),
            (&traced, &photos[2]),
            (&ground[0], &photos[1]),
            (&ground[0], &photos[2]),
            (&ground[1], &photos[2]),
        ]
        .map(|(a, b)| a.compare(b));
        let (lat, lon) = geo::unproject(p);
        println!("{lat:.5},{lon:.5}\t{}", row(&scores));
        if all.is_empty() {
            all.extend(scores);
        } else {
            all.iter_mut().zip(&scores).for_each(|(a, b)| a.add(b));
        }
    }
    println!("together\t{}", row(&all));
    Ok(())
}
