//! Livery art from `assets/liveries/placement.toml`, projected onto a
//! vehicle.
//!
//! A [`Scheme`] is everything that vehicles share: [`Scheme::image`] paints
//! the art into one image, arranged by the model's [`Sheet`].  Numbers and
//! plates differ between vehicles, so they are separate marks, drawn by
//! [`Scheme::marks`].

use std::collections::{BTreeMap, HashMap};
use std::ops::RangeInclusive;
use std::sync::{LazyLock, Mutex};

use anyhow::{Context, Result};
use glam::{Affine2, Affine3A, Mat2, Vec2, Vec3};
use resvg::usvg::{Options, Resolvers, Tree};
use rtd_core::vehicle::VehicleSpec;
use rtd_render::{Image, MeshData};
use rust_embed::RustEmbed;
use serde::Deserialize;
use tiny_skia::{
    FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, PremultipliedColorU8, Stroke, Transform,
};

use crate::build::{Builder, rim};
use crate::model::{Body, VehicleModel};
use crate::palette::{Mat, Noise};
use crate::region::Region;
use crate::skin::{Chart, Sheet};
use crate::tiles::{Drawing, Tiles};

#[derive(RustEmbed)]
#[folder = "../../assets/liveries"]
#[include = "*.svg"]
struct Files;

/// What a vehicle's numbers and plates say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Identity {
    pub number: u32,
    /// Letter after the number on a contractor's bus, or empty.
    pub garage: String,
}

impl Identity {
    /// The first bus of a series.
    pub fn first(spec: &VehicleSpec) -> Self {
        let range = spec.fleet_numbers.first();
        let number = range.and_then(|r| r.split('-').next()?.parse().ok());
        Self {
            number: number.unwrap_or(0),
            garage: String::new(),
        }
    }

    /// The license plate, when public records list one.
    pub fn plate(&self) -> Option<&'static str> {
        BOOK.plates.get(&self.number).map(String::as_str)
    }

    /// 0 fresh from the wash to 1 long ago.
    pub(crate) fn since_wash(&self) -> f32 {
        (self.number as f32 * 0.618).fract()
    }

    fn fill(&self, text: &str) -> String {
        text.replace("{number}", &self.number.to_string())
            .replace("{suffix}", &self.garage)
            .replace("{last2}", &format!("{:02}", self.number % 100))
            .replace("{plate}", self.plate().unwrap_or_default())
    }
}

#[derive(Deserialize)]
struct Placement {
    ads: HashMap<String, Slot>,
    group: Vec<Entry>,
    livery: Vec<Entry>,
}

#[derive(Deserialize)]
struct Slot {
    files: Vec<String>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    /// Groups have no name.
    #[serde(default)]
    name: String,
    note: Option<String>,
    label: Option<String>,
    #[serde(default)]
    vehicles: Vec<String>,
    #[serde(default)]
    fleet: Vec<String>,
    #[serde(default)]
    default: bool,
    #[serde(default)]
    retired: bool,
    base: Option<String>,
    /// The base is brushed steel without paint.
    #[serde(default)]
    bare: bool,
    #[serde(default)]
    groups: Vec<String>,
    #[serde(default)]
    paint: Vec<Graphic>,
    #[serde(default)]
    graphic: Vec<Graphic>,
}

impl Entry {
    fn wears(&self, vehicle: &str) -> bool {
        self.vehicles.iter().any(|v| v == vehicle)
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum View {
    #[default]
    Street,
    Curb,
    Front,
    Rear,
    Roof,
    /// Drawn by the cabin, not on the body.
    Interior,
    Sides,
}

impl View {
    fn chart(self) -> Option<Chart> {
        Some(match self {
            View::Street => Chart::Left,
            View::Curb => Chart::Right,
            View::Front => Chart::Front,
            View::Rear => Chart::Rear,
            View::Roof => Chart::Roof,
            View::Interior | View::Sides => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum OnGlass {
    #[default]
    Skip,
    Film,
    Only,
}

/// One `graphic` or `paint` entry.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
struct Graphic {
    view: View,
    file: Option<String>,
    text: Option<String>,
    glyphs: Option<String>,
    ad: Option<String>,
    color: Option<String>,
    #[serde(default)]
    region: Vec<Vec2>,
    #[serde(default)]
    anchor: Vec2,
    #[serde(default)]
    size: Vec2,
    #[serde(default)]
    height: f32,
    #[serde(default)]
    spacing: f32,
    #[serde(default)]
    rotation: f32,
    #[serde(default)]
    mirror: bool,
    #[serde(default)]
    layer: i32,
    #[serde(default)]
    glass: OnGlass,
    #[serde(default)]
    wraps: Vec<String>,
    #[serde(default)]
    fleet: Vec<String>,
    #[serde(default)]
    garages: Vec<String>,
}

#[derive(Deserialize)]
struct Plates {
    photo: Vec<PhotoPlate>,
    series: Vec<Series>,
}

#[derive(Deserialize)]
struct PhotoPlate {
    number: u32,
    plate: String,
}

#[derive(Deserialize)]
struct Series {
    plates: BTreeMap<String, String>,
}

struct Book {
    placement: Placement,
    plates: HashMap<u32, String>,
}

impl Book {
    fn load() -> Result<Self> {
        let file: Plates = rtd_core::assets::load("service/fleet_plates.toml")?;
        let listed = file.series.into_iter().flat_map(|s| s.plates);
        let mut plates = HashMap::new();
        for (number, plate) in listed {
            plates.insert(number.parse().context("fleet number")?, plate);
        }
        plates.extend(file.photo.into_iter().map(|p| (p.number, p.plate)));
        Ok(Self {
            placement: rtd_core::assets::load("liveries/placement.toml")?,
            plates,
        })
    }
}

static BOOK: LazyLock<Book> = LazyLock::new(|| Book::load().expect("bundled liveries"));

/// Expands entries such as `6235` and `6229-6231`.
fn numbers(ranges: &[String]) -> impl Iterator<Item = RangeInclusive<u32>> + '_ {
    ranges.iter().filter_map(|r| {
        let (a, b) = r.split_once('-').unwrap_or((r, r));
        Some(a.parse().ok()?..=b.parse().ok()?)
    })
}

fn listed(ranges: &[String], number: u32) -> bool {
    numbers(ranges).any(|r| r.contains(&number))
}

/// A livery which a type of vehicle wears or wore.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Livery {
    pub id: &'static str,
    pub name: &'static str,
    /// What a viewer should know, e.g., that no photo shows the real bus.
    pub note: Option<&'static str>,
    /// What sets the livery apart from today's, e.g., `Retired`.
    pub label: Option<&'static str>,
}

impl Livery {
    /// The liveries of a type, today's before the retired ones.
    pub fn all(vehicle: &str) -> Vec<Self> {
        let entries = BOOK.placement.livery.iter();
        let mut worn: Vec<_> = entries.filter(|e| e.wears(vehicle)).collect();
        worn.sort_by_key(|e| e.retired);
        let livery = |e: &'static Entry| {
            let label = e.label.as_deref().or(e.retired.then_some("Retired"));
            Self {
                id: &e.id,
                name: &e.name,
                note: e.note.as_deref(),
                label: label.filter(|l| *l != e.name),
            }
        };
        worn.into_iter().map(livery).collect()
    }

    /// Fleet numbers of the vehicles which wear or wore the livery.  Empty
    /// where the number does not decide the livery, or is unknown.
    pub fn numbers(&self, spec: &VehicleSpec) -> Vec<u32> {
        let mut entries = BOOK.placement.livery.iter();
        let Some(entry) = entries.find(|e| e.id == self.id && e.wears(&spec.id)) else {
            return Vec::new();
        };
        let fleet = || numbers(&spec.fleet_numbers).flatten();
        if entry.fleet.is_empty() {
            return fleet()
                .filter(|&number| {
                    let who = Identity {
                        number,
                        garage: String::new(),
                    };
                    entry.retired || Scheme::entry(&spec.id, &who).is_some_and(|e| e.id == self.id)
                })
                .collect();
        }
        let own: Vec<u32> = fleet().filter(|&n| listed(&entry.fleet, n)).collect();
        if own.is_empty() {
            // Another operator's buses have numbers of a different series.
            return numbers(&entry.fleet).flatten().collect();
        }
        own
    }
}

fn hex(color: &str) -> u32 {
    u32::from_str_radix(color.trim_start_matches('#'), 16).unwrap_or(0xff00ff)
}

/// Parsed file under `assets/liveries`.
fn art(path: &str) -> &'static Tree {
    static TREES: LazyLock<Mutex<HashMap<String, &'static Tree>>> = LazyLock::new(Default::default);
    let mut trees = TREES.lock().expect("no panics while locked");
    trees.entry(path.to_owned()).or_insert_with(|| {
        let file = Files::get(path).unwrap_or_else(|| panic!("no livery art {path}"));
        let tree = Tree::from_data(&file.data, &Options::default(), &Resolvers::default())
            .unwrap_or_else(|e| panic!("{path}: {e}"));
        Box::leak(Box::new(tree))
    })
}

fn glyph(dir: &str, c: char) -> &'static Tree {
    let name = match c {
        '#' => "hash".to_owned(),
        '-' => "hyphen".to_owned(),
        c => c.to_ascii_lowercase().to_string(),
    };
    art(&format!("{dir}/{name}.svg"))
}

/// Width of a glyph 1 m tall.
fn aspect(t: &Tree) -> f32 {
    t.size().width() / t.size().height()
}

/// Longest text that a mark can hold, as a sample.
fn sample(text: &str, dir: &str) -> usize {
    let plate = if dir.starts_with("plate") { 7 } else { 0 };
    text.replace("{number}", "0000")
        .replace("{suffix}", "X")
        .replace("{last2}", "00")
        .replace("{plate}", "")
        .len()
        + plate
}

/// Colors of the fleet numbers inside.
const TAG_INKS: [&str; 2] = ["#141416", "#e9e9e6"];

/// Livery of one vehicle, without the parts that only that vehicle has.
#[derive(Clone, Debug, PartialEq)]
pub struct Scheme {
    pub id: String,
    pub base: u32,
    bare: bool,
    graphics: Vec<Graphic>,
    marks: Vec<Graphic>,
}

/// Cell of the marks' image.
struct Cell {
    /// Index of the first mark that shows the cell.
    mark: usize,
    min: Vec2,
    /// Pixels.
    size: Vec2,
}

/// Mesh that shows one or more marks.  UVs span the marks' image.
pub struct Marking {
    pub node: usize,
    pub mesh: MeshData,
}

impl Scheme {
    /// Livery that `who` wears, or `None` when no livery lists the vehicle.
    /// Vehicles with equal schemes can share an image.
    pub fn of(vehicle: &str, who: &Identity) -> Option<Self> {
        Self::from_entry(Self::entry(vehicle, who)?, who)
    }

    fn entry(vehicle: &str, who: &Identity) -> Option<&'static Entry> {
        let all = BOOK.placement.livery.iter();
        let fits = || all.clone().filter(|e| !e.retired && e.wears(vehicle));
        fits()
            .find(|e| listed(&e.fleet, who.number))
            .or_else(|| fits().find(|e| e.default))
            .or_else(|| fits().next())
    }

    /// The livery with an id, whatever the fleet number.
    pub fn named(vehicle: &str, id: &str, who: &Identity) -> Option<Self> {
        let mut all = BOOK.placement.livery.iter();
        Self::from_entry(all.find(|e| e.id == id && e.wears(vehicle))?, who)
    }

    fn from_entry(entry: &Entry, who: &Identity) -> Option<Self> {
        let book = &BOOK.placement;
        let groups = entry
            .groups
            .iter()
            .flat_map(|id| book.group.iter().filter(move |g| g.id == *id));
        let mut graphics: Vec<Graphic> = groups
            .chain([entry])
            .flat_map(|e| e.paint.iter().chain(&e.graphic))
            .filter(|g| g.fleet.is_empty() || listed(&g.fleet, who.number))
            .filter(|g| g.garages.is_empty() || g.garages.contains(&who.garage))
            .filter(|g| g.view.chart().is_some())
            .cloned()
            .collect();
        for g in &mut graphics {
            if let Some(slot) = g.ad.take() {
                let files = &book.ads.get(&slot)?.files;
                g.file = Some(files[who.number as usize % files.len()].clone());
            }
        }
        graphics.sort_by_key(|g| g.layer);
        let (mut marks, graphics): (Vec<_>, Vec<_>) =
            graphics.into_iter().partition(|g| g.text.is_some());
        marks.extend(TAG_INKS.map(|ink| Graphic {
            view: View::Interior,
            text: Some("{number}{suffix}".into()),
            color: Some(ink.into()),
            height: 0.10,
            spacing: 0.012,
            ..Default::default()
        }));
        Some(Self {
            id: entry.id.clone(),
            base: entry.base.as_deref().map_or(0xf4f4f0, hex),
            bare: entry.bare,
            graphics,
            marks,
        })
    }

    /// Paints the art, `width` pixels wide.  Alpha is 0 on bare glass, and 1
    /// on paint and on the glass that film covers.
    pub fn image(&self, model: &VehicleModel, width: u32) -> Option<Image> {
        let sheet = model.sheet?;
        let scale = width as f32 / sheet.size().x;
        let height = (sheet.size().y * scale).ceil() as u32;
        let mut image = self.draw(model, sheet, Vec2::ZERO, [width, height], scale)?;
        // The corner that plain painted parts sample.
        let [_, r, g, b] = self.base.to_be_bytes();
        let n = (Sheet::STRIP * 0.9 * scale) as u32;
        for y in height - n.min(height)..height {
            let i = (y * width * 4) as usize;
            for p in image.rgba[i..i + 16 * n as usize].as_chunks_mut::<4>().0 {
                p.copy_from_slice(&[r, g, b, 255]);
            }
        }
        Some(image)
    }

    /// Sharp copies of the parts of [`Scheme::image`] with fine art.
    pub fn tiles(&self, model: &VehicleModel, pages: usize) -> Option<Tiles> {
        let sheet = model.sheet?;
        Some(Tiles::new(sheet, pages, |from, size, density| {
            let n = (size * density).round();
            let image = self
                .draw(model, sheet, from, [n.x as u32, n.y as u32], density)
                .expect("nonzero size");
            Drawing {
                width: image.width,
                rgba: image.rgba,
            }
        }))
    }

    /// Paints a rectangle of the sheet, from the corner `from` in meters.
    fn draw(
        &self,
        model: &VehicleModel,
        sheet: Sheet,
        from: Vec2,
        [width, height]: [u32; 2],
        scale: f32,
    ) -> Option<Image> {
        let mut body = Pixmap::new(width, height)?;
        body.fill(color(self.base));
        let mut c = Canvas {
            sheet,
            from,
            scale,
            body,
            film: Pixmap::new(width, height)?,
        };
        for g in &self.graphics {
            c.draw(g);
        }
        Some(c.finish(model))
    }

    /// Occlusion, roughness, and metallic for an image from [`Scheme::image`],
    /// when paint and vinyl leave parts of a steel body bare.
    pub fn metal(&self, image: &Image) -> Option<Image> {
        if !self.bare {
            return None;
        }
        let [_, base @ ..] = self.base.to_be_bytes();
        let (width, height) = (image.width / 2, image.height / 2);
        let mut noise = Noise::new(7);
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            // The grain runs along the car.
            let grain = 0.32 + 0.07 * noise.unit();
            for x in 0..width {
                let i = ((y * image.width + x) * 8) as usize;
                let away: u32 = (0..3)
                    .map(|k| u32::from(image.rgba[i + k].abs_diff(base[k])))
                    .sum();
                let steel = 1.0 - (away as f32 / 40.0).min(1.0);
                let rough = 0.42 + (grain - 0.42) * steel;
                rgba.extend([255, (rough * 255.0) as u8, (steel * 255.0) as u8, 255]);
            }
        }
        Some(Image {
            width,
            height,
            rgba,
        })
    }

    /// Film over the windows that art covers.  UVs span [`Scheme::image`].
    pub fn film(&self, model: &VehicleModel) -> Vec<Marking> {
        let Some(sheet) = model.sheet else {
            return Vec::new();
        };
        let mut out: Vec<Marking> = Vec::new();
        for a in model.areas.iter().filter(|a| a.glass) {
            let shell = &model.shells[a.shell];
            let (lo, hi) = a.region.bounds();
            let shift = Vec2::new(a.chart.along(shell.offset), 0.0);
            let covers = |g: &&Graphic| {
                let home = g.view.chart().expect("filtered when loaded");
                let to = if home == a.chart {
                    Some((1.0, Vec2::ZERO))
                } else {
                    sheet.wrap(home, a.chart).filter(|_| g.reaches(a.chart))
                };
                g.glass != OnGlass::Skip
                    && to.is_some_and(|(turn, by)| {
                        let c = a.chart.view((lo + hi) * 0.5 + shift);
                        let d = (home.view(g.anchor) * turn + by - c).abs();
                        let reach = (hi - lo + g.size) * 0.5;
                        g.rotation != 0.0 || (d.x < reach.x && d.y < reach.y)
                    })
            };
            if !self.graphics.iter().any(|g| covers(&g)) {
                continue;
            }
            let mut b = Builder::new(0.5);
            b.sheet = Some(sheet);
            b.offset = shell.offset;
            b.set(Mat::Paint, 0xffffff);
            b.within(model.rest(a.node).inverse() * model.rest(shell.node), |b| {
                shell.on(a.chart, |p| b.sheet(p, &a.region, 0.0015, rim(0.0, 0.0)));
            });
            merge(&mut out, a.node, &b.mesh);
        }
        out
    }

    /// Meshes for the numbers and plates.
    pub fn markings(&self, model: &VehicleModel) -> Vec<Marking> {
        let Some(sheet) = model.sheet else {
            return Vec::new();
        };
        let (cells, size) = self.cells();
        let mut out = Vec::new();
        for (i, g) in self.marks.iter().enumerate() {
            let cell = &cells.iter().find(|c| self.shares(c.mark, i)).expect("cell");
            let half = Vec2::new(g.height * cell.size.x / cell.size.y, g.height) * 0.5;
            let Some(home) = g.view.chart() else {
                let white = g.color.as_deref() == Some(TAG_INKS[1]);
                for t in model.tags.iter().filter(|t| t.white == white) {
                    let up = Vec3::Z;
                    let right = up.cross(t.normal).normalize();
                    let half = half * t.height / g.height;
                    let (x, y) = (right * half.x, up * half.y);
                    let o = t.at + t.normal * 0.002;
                    let mut b = Builder::new(0.5);
                    b.set(Mat::Slot, 0xffffff);
                    let uv = [cell.min / size, (cell.min + cell.size) / size];
                    b.picture([o - x - y, o + x - y, o + x + y, o - x + y], uv);
                    merge(&mut out, t.node, &b.mesh);
                }
                continue;
            };
            // From the mark's center to the viewer's coordinates.
            let place =
                Affine2::from_angle_translation(g.rotation.to_radians(), home.view(g.anchor));
            for a in model.areas.iter().filter(|a| !a.glass) {
                let to = if a.chart == home {
                    (1.0, Vec2::ZERO)
                } else if let (true, Some(w)) = (g.reaches(a.chart), sheet.wrap(home, a.chart)) {
                    w
                } else {
                    continue;
                };
                let place = turn(to) * place;
                let shell = &model.shells[a.shell];
                let shift = Vec2::new(a.chart.along(shell.offset), 0.0);
                let corners = [
                    Vec2::new(-half.x, -half.y),
                    Vec2::new(half.x, -half.y),
                    half,
                    Vec2::new(-half.x, half.y),
                ];
                let rect = Region::polygon(
                    corners.map(|q| a.chart.view(place.transform_point2(q)) - shift),
                );
                let region = rect.intersect(&a.region);
                if region.is_empty() {
                    continue;
                }
                let mut b = Builder::new(0.5);
                b.set(Mat::Slot, 0xffffff);
                // A train's roof number lies across the ribs.
                let ribbed = a.chart == Chart::Roof && matches!(shell.body, Body::Rail(_));
                let lift = if ribbed { 0.019 } else { 0.004 };
                shell.on(a.chart, |p| b.sheet(p, &region, lift, rim(0.0, 0.0)));
                let back = place.inverse();
                for uv in &mut b.mesh.uvs {
                    let q = back.transform_point2(a.chart.view(*uv + shift));
                    let t = Vec2::new(0.5 + q.x / (2.0 * half.x), 0.5 - q.y / (2.0 * half.y));
                    *uv = (cell.min + t * cell.size) / size;
                }
                let xf = model.rest(a.node).inverse() * model.rest(shell.node);
                let mut mesh = MeshData::new();
                mesh.append(&b.mesh, xf);
                merge(&mut out, a.node, &mesh);
            }
        }
        out
    }

    /// Whether two marks always show the same picture.
    fn shares(&self, a: usize, b: usize) -> bool {
        let (a, b) = (&self.marks[a], &self.marks[b]);
        let gap = |g: &Graphic| g.spacing / g.height;
        a.text == b.text
            && a.glyphs == b.glyphs
            && a.color == b.color
            && (gap(a) - gap(b)).abs() < 0.01
    }

    /// Cells of the marks' image, and the image's size.
    fn cells(&self) -> (Vec<Cell>, Vec2) {
        let mut cells: Vec<Cell> = Vec::new();
        for (i, g) in self.marks.iter().enumerate() {
            if cells.iter().any(|c| self.shares(c.mark, i)) {
                continue;
            }
            let tallest = (0..self.marks.len())
                .filter(|&k| self.shares(i, k))
                .map(|k| self.marks[k].height)
                .fold(0.0, f32::max);
            let rows = (tallest * 700.0).clamp(48.0, 160.0).round();
            let dir = g.glyphs.as_deref().unwrap_or("lettering/number");
            let prefix = format!("{dir}/");
            let widest = Files::iter()
                .filter(|f| f.starts_with(&prefix))
                .map(|f| aspect(art(&f)))
                .fold(0.0, f32::max);
            let n = sample(g.text.as_deref().unwrap_or_default(), dir) as f32;
            let wide = n * (widest + g.spacing / g.height) * rows;
            cells.push(Cell {
                mark: i,
                min: Vec2::ZERO,
                size: Vec2::new(wide.ceil(), rows),
            });
        }
        // Rows of cells fill the width that the image takes on the card.
        cells.sort_by(|a, b| b.size.y.total_cmp(&a.size.y));
        let widest = cells.iter().map(|c| c.size.x + 4.0).fold(1.0, f32::max);
        let most = (widest as u32).next_power_of_two().max(512) as f32;
        let (mut at, mut size) = (Vec2::ZERO, Vec2::ONE);
        for c in &mut cells {
            if at.x + c.size.x + 4.0 > most {
                at = Vec2::new(0.0, size.y);
            }
            c.min = at + 2.0;
            at.x += c.size.x + 4.0;
            size = size.max(Vec2::new(at.x, at.y + c.size.y + 4.0));
        }
        (cells, size)
    }

    /// Image for [`Scheme::markings`], with alpha.
    pub fn marks(&self, who: &Identity) -> Image {
        let (cells, size) = self.cells();
        let mut map = Pixmap::new(size.x as u32, size.y as u32).expect("nonzero size");
        for c in &cells {
            let g = &self.marks[c.mark];
            let text = who.fill(g.text.as_deref().unwrap_or_default());
            let dir = g.glyphs.as_deref().unwrap_or("lettering/number");
            let glyphs: Vec<&Tree> = text.chars().map(|ch| glyph(dir, ch)).collect();
            let gap = g.spacing / g.height * c.size.y;
            if glyphs.is_empty() {
                // A plate that no record lists stays blank.
                continue;
            }
            let wide: f32 = glyphs
                .iter()
                .map(|t| aspect(t) * c.size.y + gap)
                .sum::<f32>()
                - gap;
            let mut x = c.min.x + (c.size.x - wide) * 0.5;
            for t in glyphs {
                let k = c.size.y / t.size().height();
                resvg::render(
                    t,
                    Transform::from_row(k, 0.0, 0.0, k, x, c.min.y),
                    &mut map.as_mut(),
                );
                x += aspect(t) * c.size.y + gap;
            }
        }
        let mut rgba = vec![0; map.data().len()];
        for c in &cells {
            let ink = self.marks[c.mark].color.as_deref().map(hex);
            // Bare pixels keep the ink's color, so that edges blend cleanly.
            let mut last = ink.map_or([0; 3], |i| [16, 8, 0].map(|shift| (i >> shift) as u8));
            let (from, to) = (c.min - 2.0, c.min + c.size + 2.0);
            for y in from.y as u32..to.y as u32 {
                for x in from.x as u32..to.x as u32 {
                    let p = map.pixel(x, y).expect("inside the image").demultiply();
                    if ink.is_none() && p.alpha() > 0 {
                        last = [p.red(), p.green(), p.blue()];
                    }
                    let at = (y * map.width() + x) as usize * 4;
                    rgba[at..at + 3].copy_from_slice(&last);
                    rgba[at + 3] = p.alpha();
                }
            }
        }
        Image {
            width: map.width(),
            height: map.height(),
            rgba,
        }
    }

    pub fn has_marks(&self) -> bool {
        !self.marks.is_empty()
    }
}

fn merge(out: &mut Vec<Marking>, node: usize, mesh: &MeshData) {
    if mesh.is_empty() {
        return;
    }
    if let Some(m) = out.iter_mut().find(|m| m.node == node) {
        m.mesh.append(mesh, Affine3A::IDENTITY);
    } else {
        out.push(Marking {
            node,
            mesh: mesh.clone(),
        });
    }
}

fn turn((turn, by): (f32, Vec2)) -> Affine2 {
    Affine2::from_mat2_translation(Mat2::from_diagonal(Vec2::splat(turn)), by)
}

fn color(hex: u32) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255)
}

/// Replaces every color with `ink`, and keeps the coverage.
fn recolor(map: &mut Pixmap, ink: Option<u32>, rows: std::ops::Range<u32>) {
    let Some(ink) = ink else { return };
    let w = map.width() as usize;
    for p in &mut map.pixels_mut()[rows.start as usize * w..rows.end as usize * w] {
        let a = p.alpha();
        let c = |shift: u32| ((ink >> shift & 0xff) * u32::from(a) / 255) as u8;
        *p = PremultipliedColorU8::from_rgba(c(16), c(8), c(0), a).expect("premultiplied");
    }
}

impl Graphic {
    fn reaches(&self, chart: Chart) -> bool {
        self.wraps.iter().any(|w| {
            matches!(
                (w.as_str(), self.view, chart),
                ("front-corner", View::Front, Chart::Left | Chart::Right)
                    | ("rear-corner", View::Rear, Chart::Left | Chart::Right)
                    | ("front-corner", View::Street | View::Curb, Chart::Front)
                    | ("rear-corner", View::Street | View::Curb, Chart::Rear)
                    | ("roof-edge", View::Street | View::Curb, Chart::Roof)
            )
        })
    }
}

struct Canvas {
    sheet: Sheet,
    /// Top left, in meters of the sheet.
    from: Vec2,
    /// Pixels per meter.
    scale: f32,
    body: Pixmap,
    film: Pixmap,
}

impl Canvas {
    fn draw(&mut self, g: &Graphic) {
        let home = g.view.chart().expect("filtered when loaded");
        self.on(g, home, Affine2::IDENTITY);
        for to in [
            Chart::Left,
            Chart::Right,
            Chart::Front,
            Chart::Rear,
            Chart::Roof,
        ] {
            if g.reaches(to)
                && let Some(w) = self.sheet.wrap(home, to)
            {
                self.on(g, to, turn(w));
            }
        }
    }

    /// Draws on `chart`, where `wrap` takes the home face's viewer
    /// coordinates to the chart's.
    fn on(&mut self, g: &Graphic, chart: Chart, wrap: Affine2) {
        let home = g.view.chart().expect("filtered when loaded");
        let k = self.scale;
        let (face, _) = self.sheet.face(chart);
        let zero = self.sheet.place(chart, Vec2::ZERO) - self.from;
        let all = Vec2::new(self.body.width() as f32, self.body.height() as f32) / k;
        let [lo, hi] = face.map(|p| (p - self.from).clamp(Vec2::ZERO, all));
        if hi.cmple(lo).any() {
            return;
        }
        // Viewer coordinates to pixels.
        let pixels =
            Affine2::from_mat2_translation(Mat2::from_diagonal(Vec2::new(k, -k)), zero * k) * wrap;
        let paint = |tile: &mut Pixmap, t: Affine2| {
            if let Some(file) = &g.file {
                let tree = art(file);
                let s = Vec2::new(tree.size().width(), tree.size().height());
                let flip = if g.mirror { -1.0 } else { 1.0 };
                let unit = g.size / s * Vec2::new(flip, -1.0);
                let place =
                    Affine2::from_angle_translation(g.rotation.to_radians(), home.view(g.anchor))
                        * Affine2::from_scale(unit)
                        * Affine2::from_translation(-s * 0.5);
                resvg::render(tree, skia(t * place), &mut tile.as_mut());
                let rows = 0..tile.height();
                recolor(tile, g.color.as_deref().map(hex), rows);
            } else {
                let mut p = Paint::default();
                p.set_color(color(g.color.as_deref().map_or(0xff00ff, hex)));
                if g.region.is_empty() {
                    tile.fill(color(g.color.as_deref().map_or(0xff00ff, hex)));
                    return;
                }
                if let Some(path) = outline(g.region.iter().map(|&q| home.view(q))) {
                    tile.fill_path(&path, &p, FillRule::Winding, skia(t), None);
                }
            }
        };
        // Bounds in pixels, inside the face.
        let r = if g.region.is_empty() && g.file.is_none() {
            [lo * k, hi * k]
        } else {
            let pts: Vec<Vec2> = if g.file.is_some() {
                let h = g.size * 0.5;
                let spin =
                    Affine2::from_angle_translation(g.rotation.to_radians(), home.view(g.anchor));
                [-h, Vec2::new(h.x, -h.y), h, Vec2::new(-h.x, h.y)]
                    .map(|q| spin.transform_point2(q))
                    .to_vec()
            } else {
                g.region.iter().map(|&q| home.view(q)).collect()
            };
            pts.iter()
                .map(|&q| pixels.transform_point2(q))
                .fold([hi * k, lo * k], |r, q| [r[0].min(q), r[1].max(q)])
        };
        let a = (r[0] - Vec2::ONE).max(lo * k).floor();
        let b = (r[1] + Vec2::ONE).min(hi * k).ceil();
        if b.x <= a.x || b.y <= a.y {
            return;
        }
        let Some(mut tile) = Pixmap::new((b.x - a.x) as u32, (b.y - a.y) as u32) else {
            return;
        };
        paint(&mut tile, Affine2::from_translation(-a) * pixels);
        let put = |to: &mut Pixmap| {
            to.draw_pixmap(
                a.x as i32,
                a.y as i32,
                tile.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        };
        if g.glass != OnGlass::Only {
            put(&mut self.body);
        }
        if g.glass != OnGlass::Skip {
            put(&mut self.film);
        }
    }

    fn finish(self, model: &VehicleModel) -> Image {
        let (w, h) = (self.body.width(), self.body.height());
        // Windows, with room for filtering at the edge of the glass.
        let mut glass = Pixmap::new(w, h).expect("nonzero size");
        let mut white = Paint::default();
        white.set_color(tiny_skia::Color::WHITE);
        let stroke = Stroke {
            width: 0.03 * self.scale,
            ..Default::default()
        };
        let still = Transform::identity();
        for a in model.areas.iter().filter(|a| a.glass) {
            let shift = Vec2::new(a.chart.along(model.shells[a.shell].offset), 0.0);
            for c in a.region.contours() {
                let pts = c
                    .iter()
                    .map(|&q| self.sheet.place(a.chart, a.chart.view(q + shift)) - self.from)
                    .map(|q| q * self.scale);
                let Some(path) = outline(pts) else { continue };
                glass.stroke_path(&path, &white, &stroke, still, None);
                glass.fill_path(&path, &white, FillRule::Winding, still, None);
            }
        }
        // Tinted glass shows through the holes in the film.
        let through = |c: u8| (u32::from(c) * 8 / 10 + 5) as u8;
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for ((p, f), e) in self
            .body
            .pixels()
            .iter()
            .zip(self.film.pixels())
            .zip(glass.pixels())
        {
            let b = [p.red(), p.green(), p.blue()];
            if e.alpha() < 128 {
                rgba.extend([b[0], b[1], b[2], 255]);
            } else if f.alpha() == 0 {
                rgba.extend([b[0], b[1], b[2], 0]);
            } else {
                let c = f.demultiply();
                let c = [c.red(), c.green(), c.blue()].map(through);
                rgba.extend([c[0], c[1], c[2], f.alpha()]);
            }
        }
        Image {
            width: w,
            height: h,
            rgba,
        }
    }
}

fn skia(t: Affine2) -> Transform {
    let (x, y, o) = (t.matrix2.x_axis, t.matrix2.y_axis, t.translation);
    Transform::from_row(x.x, x.y, y.x, y.y, o.x, o.y)
}

fn outline(points: impl IntoIterator<Item = Vec2>) -> Option<tiny_skia::Path> {
    let mut b = PathBuilder::new();
    for (i, p) in points.into_iter().enumerate() {
        if i == 0 {
            b.move_to(p.x, p.y);
        } else {
            b.line_to(p.x, p.y);
        }
    }
    b.close();
    b.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapped_art_meets_across_edges() {
        let shell = crate::bus::gillig::shell(12.4);
        let sheet = Sheet::new(12.4, &shell, &shell);
        let section = crate::model::Section {
            node: 0,
            body: crate::model::Body::Bus(shell.clone()),
            offset: 0.0,
        };
        let at = |chart: Chart, view: Vec2| {
            let mut out = glam::Vec3::ZERO;
            section.on(chart, |p| out = p.at(chart.view(view)));
            out
        };
        for (from, layout) in [
            (Chart::Left, Vec2::new(0.1, 1.0)),
            (Chart::Right, Vec2::new(0.1, 1.0)),
            (Chart::Left, Vec2::new(12.3, 1.0)),
            (Chart::Right, Vec2::new(12.3, 1.0)),
            (Chart::Front, Vec2::new(1.4, 1.0)),
            (Chart::Rear, Vec2::new(-1.4, 1.0)),
        ] {
            let to = match (from, layout.x) {
                (Chart::Front | Chart::Rear, y) if y > 0.0 => Chart::Left,
                (Chart::Front | Chart::Rear, _) => Chart::Right,
                (_, s) if s < 6.0 => Chart::Front,
                _ => Chart::Rear,
            };
            let view = from.view(layout);
            let next = turn(sheet.wrap(from, to).unwrap()).transform_point2(view);
            assert!(at(from, view).distance(at(to, next)) < 1e-3, "{from:?}");
        }
        for from in [Chart::Left, Chart::Right] {
            let view = from.view(Vec2::new(5.0, shell.rim()));
            let next = turn(sheet.wrap(from, Chart::Roof).unwrap()).transform_point2(view);
            assert!(at(from, view).distance(at(Chart::Roof, next)) < 0.02);
        }
    }

    #[test]
    fn placements_name_bundled_art() {
        let p = &BOOK.placement;
        for e in p.group.iter().chain(&p.livery) {
            // Glyph sets may hold only the digits that their fleet needs.
            let numbers = e.fleet.iter().flat_map(|r| {
                let (a, b) = r.split_once('-').unwrap_or((r, r));
                a.parse::<u32>().unwrap()..=b.parse().unwrap()
            });
            let all = [1023, 4567, 8989];
            let numbers: Vec<u32> = numbers
                .chain(all.into_iter().filter(|_| e.default))
                .collect();
            for g in &e.graphic {
                if let Some(f) = &g.file {
                    art(f);
                }
                if let (Some(text), Some(dir)) = (&g.text, &g.glyphs) {
                    for &number in &numbers {
                        let garage = "X".to_owned();
                        for c in (Identity { number, garage }).fill(text).chars() {
                            glyph(dir, c);
                        }
                    }
                }
            }
        }
        for f in p.ads.values().flat_map(|s| &s.files) {
            art(f);
        }
    }

    #[test]
    fn each_livery_has_the_numbers_which_wore_it() {
        let numbers = |vehicle: &str, id: &str| {
            let specs = rtd_core::assets::vehicle_specs().unwrap();
            let spec = specs.iter().find(|s| s.id == vehicle).unwrap();
            let all = Livery::all(vehicle);
            let livery = all.iter().find(|l| l.id == id).unwrap();
            livery.numbers(spec)
        };
        assert_eq!(
            numbers("gillig-lf40-6000", "new-rtd"),
            [6229, 6230, 6231, 6235]
        );
        // Whatever number no other livery lists.
        let ordinary = numbers("gillig-lf40-6000", "legacy-bus");
        assert!(ordinary.contains(&6216) && !ordinary.contains(&6217));
        // Another operator's numbers.
        assert_eq!(numbers("gillig-lf29-3000", "boulder-hop")[0], 21);
    }
}
