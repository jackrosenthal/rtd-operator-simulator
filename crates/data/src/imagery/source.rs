//! Reads windows of public aerial imagery, and caches the blocks behind them
//! under `sources/aerial`.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use flate2::read::ZlibDecoder;
use glam::{DVec2, IVec2};
use image::codecs::jpeg::JpegEncoder;
use image::{GrayImage, RgbaImage};
use lru::LruCache;
use rayon::prelude::*;
use rtd_core::geo;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tiff::decoder::Decoder;
use tiff::tags::Tag;
use tracing::info;

use super::project;
use crate::sources::{agent, retry};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, clap::ValueEnum, Serialize, Deserialize)]
pub enum Source {
    /// 3 in, 2022, Denver region.
    Drapp,
    /// 30 cm, September 2023.
    Naip,
    /// About 50 cm, the newest.
    Esri,
}

pub(super) const BUCKET: &str = "https://colorado-public-imagery.s3.us-west-2.amazonaws.com";
const STAC: &str = "https://planetarycomputer.microsoft.com/api/stac/v1/search";
const ESRI: &str = "https://services.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer";

/// Rows and columns of a DRAPP file.
const DRAPP_SIZE: i32 = 10_560;
const DRAPP_BLOCK: i32 = 1_056;
/// Corner of one DRAPP file, on whose lattice all others lie, in feet.
pub(super) const DRAPP_ORIGIN: DVec2 = DVec2::new(3_141_392.0, 1_747_832.0);
const DRAPP_FEET: f64 = 0.25;
const NAIP_GSD: f64 = 0.3;
const ESRI_ZOOM: u32 = 19;
const ESRI_TILE: i32 = 256;
const CACHE_LIMIT: u64 = 100 << 30;

/// Part of a source's pixel lattice, with infrared in the alpha channel.
struct Piece {
    corner: IVec2,
    image: Arc<RgbaImage>,
}

/// Pieces which cover a window, and how to find a place in them.
pub struct Photo {
    source: Source,
    level: u32,
    pieces: Vec<Piece>,
    pub date: String,
}

impl Source {
    pub fn title(self) -> &'static str {
        match self {
            Self::Drapp => "DRAPP 2022, 3 in",
            Self::Naip => "USDA NAIP, 30 cm",
            Self::Esri => "Esri World Imagery (Vantor), 50 cm",
        }
    }

    /// Meters from a place on our map to the same place in the photos.
    pub fn offset(self) -> DVec2 {
        DVec2::ZERO
    }

    fn dir(self, data: &Path) -> PathBuf {
        data.join("sources/aerial").join(match self {
            Self::Drapp => "drapp-2022",
            Self::Naip => "naip-2023",
            Self::Esri => "esri",
        })
    }

    /// Meters per pixel at a level; each level halves the detail.
    pub fn gsd(self, level: u32) -> f64 {
        let base = match self {
            Self::Drapp => DRAPP_FEET * 0.3048,
            Self::Naip => NAIP_GSD,
            Self::Esri => 40_075_016.7 * 0.769 / f64::from(ESRI_TILE) / (1u64 << ESRI_ZOOM) as f64,
        };
        base * f64::from(1 << level)
    }

    /// Pixel of a place, counted east and south.
    fn pixel(self, level: u32, p: DVec2) -> DVec2 {
        let (lat, lon) = geo::unproject(p);
        let scale = f64::from(1 << level);
        match self {
            Self::Drapp => {
                let q = (project::state_plane(lat, lon) - DRAPP_ORIGIN) / DRAPP_FEET;
                DVec2::new(q.x, -q.y)
            }
            Self::Naip => {
                let q = project::utm(lat, lon) / NAIP_GSD;
                DVec2::new(q.x, -q.y) / scale
            }
            Self::Esri => {
                let tiles = (1u64 << (ESRI_ZOOM - level)) as f64;
                project::mercator(lat, lon) * tiles * f64::from(ESRI_TILE)
            }
        }
    }

    /// Reads what covers the box around `corners` at `gsd` meters or finer.
    pub fn read(self, data: &Path, corners: &[DVec2], gsd: f64) -> Result<Photo> {
        let most = match self {
            Self::Drapp => 0,
            Self::Naip => 5,
            Self::Esri => 6,
        };
        let level = (0..=most)
            .rev()
            .find(|&l| self.gsd(l) <= gsd * 1.01)
            .unwrap_or(0);
        let q: Vec<DVec2> = corners.iter().map(|&p| self.pixel(level, p)).collect();
        let lo = q.iter().copied().reduce(DVec2::min).context("no corners")?;
        let hi = q.iter().copied().reduce(DVec2::max).context("no corners")?;
        let (lo, hi) = (lo.floor().as_ivec2() - 2, hi.ceil().as_ivec2() + 2);
        let middle = corners.iter().sum::<DVec2>() / corners.len() as f64;
        let dir = self.dir(data);
        let (pieces, date) = match self {
            Self::Drapp => {
                let km = (hi - lo).max_element() as f64 * self.gsd(0) / 1000.0;
                ensure!(
                    km < 2.0,
                    "DRAPP has no overviews; view {km:.1} km with NAIP"
                );
                (drapp(&dir, lo, hi)?, "2022".to_owned())
            }
            Self::Naip => naip(&dir, level, lo, hi, middle)?,
            Self::Esri => (esri(&dir, level, lo, hi)?, esri_date(&dir, middle)?),
        };
        Ok(Photo {
            source: self,
            level,
            pieces,
            date,
        })
    }
}

impl Photo {
    pub fn pixel(&self, p: DVec2) -> DVec2 {
        self.source.pixel(self.level, p)
    }

    /// Red, green, blue, and infrared, 0 to 255, at a pixel position.  Esri has
    /// no infrared, and gives 255.
    pub fn sample(&self, q: DVec2) -> Option<[f32; 4]> {
        let q = q - 0.5;
        let base = q.floor();
        let f = (q - base).as_vec2();
        let b = base.as_ivec2();
        let at = |x: i32, y: i32| {
            let p = b + IVec2::new(x, y);
            self.pieces.iter().find_map(|c| {
                let o = p - c.corner;
                let inside = o.min_element() >= 0
                    && o.x < c.image.width() as i32
                    && o.y < c.image.height() as i32;
                inside.then(|| c.image.get_pixel(o.x as u32, o.y as u32).0.map(f32::from))
            })
        };
        let (a, b, c, d) = (at(0, 0)?, at(1, 0)?, at(0, 1)?, at(1, 1)?);
        Some(std::array::from_fn(|i| {
            let top = a[i] + (b[i] - a[i]) * f.x;
            let low = c[i] + (d[i] - c[i]) * f.x;
            top + (low - top) * f.y
        }))
    }
}

/// One agent keeps its connections open between requests.
static AGENT: LazyLock<ureq::Agent> = LazyLock::new(agent);

pub fn get(url: &str, range: Option<(u64, u64)>) -> Result<Vec<u8>> {
    retry(url, || {
        // A stalled connection would hang the survey.
        let limit = Some(Duration::from_secs(120));
        let config = AGENT.get(url).config().timeout_recv_body(limit);
        let mut req = config.build();
        if let Some((start, len)) = range {
            req = req.header("Range", format!("bytes={start}-{}", start + len - 1));
        }
        let resp = req.call()?;
        let partial = resp.status().as_u16() == 206;
        let body = resp
            .into_body()
            .into_with_config()
            .limit(1 << 30)
            .read_to_vec()?;
        if let Some((_, len)) = range {
            ensure!(partial && body.len() as u64 == len, "range not honored");
        }
        Ok(body)
    })
}

/// Writes through a temporary name, since several threads and programs share
/// the cache.
pub fn store(path: &Path, bytes: &[u8]) -> Result<()> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    fs::create_dir_all(path.parent().context("no parent")?)?;
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    let part = path.with_extension(format!("{}-{n}.part", std::process::id()));
    fs::write(&part, bytes)?;
    Ok(fs::rename(part, path)?)
}

fn infrared(path: &Path) -> PathBuf {
    path.with_extension("ir.jpg")
}

fn store_block(path: &Path, image: &RgbaImage) -> Result<()> {
    let encode = |image: image::DynamicImage| -> Result<Vec<u8>> {
        let mut out = Vec::new();
        JpegEncoder::new_with_quality(&mut out, 92).encode_image(&image)?;
        Ok(out)
    };
    let ir = GrayImage::from_fn(image.width(), image.height(), |x, y| {
        image::Luma([image.get_pixel(x, y).0[3]])
    });
    store(&infrared(path), &encode(ir.into())?)?;
    let rgb = image::DynamicImage::from(image.clone()).into_rgb8();
    store(path, &encode(rgb.into())?)
}

fn load(path: &Path) -> Option<RgbaImage> {
    let mut image = image::open(path).ok()?.into_rgba8();
    let ir = image::open(infrared(path)).ok()?.into_luma8();
    for (p, i) in image.pixels_mut().zip(ir.pixels()) {
        p.0[3] = i.0[0];
    }
    Some(image)
}

/// Blocks read last.  A DRAPP block takes 4.5 MB.
static BLOCKS: LazyLock<Mutex<LruCache<PathBuf, Arc<RgbaImage>>>> =
    LazyLock::new(|| Mutex::new(LruCache::new(const { NonZeroUsize::new(128).unwrap() })));

fn recent(path: &Path) -> Option<Arc<RgbaImage>> {
    BLOCKS.lock().expect("a block").get(path).cloned()
}

fn block(path: &Path) -> Option<Arc<RgbaImage>> {
    if let Some(image) = recent(path) {
        return Some(image);
    }
    let image = Arc::new(load(path)?);
    let mut blocks = BLOCKS.lock().expect("a block");
    blocks.put(path.to_owned(), image.clone());
    Some(image)
}

/// Runs downloads side by side.
pub fn pooled<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    static POOL: LazyLock<rayon::ThreadPool> = LazyLock::new(|| {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(32)
            .stack_size(1 << 20);
        pool.build().expect("a thread pool")
    });
    POOL.install(f)
}

/// Name, feet per pixel, and northwest corner of every DRAPP file.
pub(super) fn drapp_index(dir: &Path) -> Result<Vec<(String, f64, DVec2)>> {
    let path = dir.join("index.json");
    if !path.exists() {
        info!("listing DRAPP files");
        let mut keys: Vec<String> = Vec::new();
        loop {
            let after = keys.last().map_or("", String::as_str).to_owned();
            let url = format!("{BUCKET}/?list-type=2&prefix=DRAPP/DRAPP2022/&start-after={after}");
            let page = String::from_utf8(get(&url, None)?)?;
            let n = keys.len();
            keys.extend(
                page.split("<Key>")
                    .skip(1)
                    .filter_map(|s| Some(s.split_once("</Key>")?.0.to_owned())),
            );
            if keys.len() == n {
                break;
            }
        }
        keys.retain(|k| k.ends_with(".tfw"));
        let rows: Vec<(String, Vec<String>)> = pooled(|| {
            keys.par_iter()
                .map(|k| {
                    let text = String::from_utf8(get(&format!("{BUCKET}/{k}"), None)?)?;
                    Ok((
                        k.clone(),
                        text.split_whitespace().map(str::to_owned).collect(),
                    ))
                })
                .collect::<Result<_>>()
        })?;
        store(&path, &serde_json::to_vec(&rows)?)?;
    }
    let rows: Vec<(String, Vec<String>)> = serde_json::from_slice(&fs::read(&path)?)?;
    rows.into_iter()
        .map(|(key, v)| {
            let feet: f64 = v[0].parse()?;
            // World files give the middle of the first pixel.
            let middle = DVec2::new(v[4].parse()?, v[5].parse()?);
            let corner = middle + DVec2::new(-feet, feet) / 2.0;
            Ok((key.trim_end_matches(".tfw").to_owned(), feet, corner))
        })
        .collect()
}

/// Names of the 3 in DRAPP files by column and row of the lattice.
fn drapp_files(dir: &Path) -> Result<&'static HashMap<(i32, i32), String>> {
    static FILES: OnceLock<HashMap<(i32, i32), String>> = OnceLock::new();
    if let Some(files) = FILES.get() {
        return Ok(files);
    }
    let place = |(name, feet, corner): (String, f64, DVec2)| {
        let q = (corner - DRAPP_ORIGIN) / DRAPP_FEET / f64::from(DRAPP_SIZE);
        // Files with 6 in and 1 ft pixels cover more ground than one cell.
        (feet == DRAPP_FEET).then_some(((q.x.round() as i32, (-q.y).round() as i32), name))
    };
    let files = drapp_index(dir)?.into_iter().filter_map(place).collect();
    Ok(FILES.get_or_init(|| files))
}

/// Offset of the first pixel of a DRAPP file, which holds uncompressed rows of
/// red, green, blue, and infrared bytes.
pub(super) fn drapp_start(dir: &Path, name: &str, side: i32) -> Result<u64> {
    let path = dir
        .join("starts")
        .join(name.rsplit('/').next().unwrap_or(name));
    if let Some(v) = fs::read_to_string(&path).ok().and_then(|s| s.parse().ok()) {
        return Ok(v);
    }
    let url = format!("{BUCKET}/{name}.tif");
    let mut d = Decoder::new(Remote::new(&url)?)?;
    ensure!(
        d.dimensions()? == (side as u32, side as u32)
            && d.get_tag_u32(Tag::Compression)? == 1
            && d.get_tag_u32(Tag::SamplesPerPixel)? == 4,
        "{name} has an unexpected layout"
    );
    let rows = d.get_tag_u64_vec(Tag::StripOffsets)?;
    let step = d.get_tag_u64(Tag::RowsPerStrip)? * side as u64 * 4;
    ensure!(
        rows.windows(2).all(|w| w[1] - w[0] == step),
        "{name} has scattered rows"
    );
    store(&path, rows[0].to_string().as_bytes())?;
    Ok(rows[0])
}

fn drapp(dir: &Path, lo: IVec2, hi: IVec2) -> Result<Vec<Piece>> {
    let files = drapp_files(dir)?;
    // Blocks by file and row of blocks.
    let mut rows: BTreeMap<(i32, i32, i32), Vec<i32>> = BTreeMap::new();
    let (a, b) = (
        lo.div_euclid(IVec2::splat(DRAPP_BLOCK)),
        hi.div_euclid(IVec2::splat(DRAPP_BLOCK)),
    );
    let per = DRAPP_SIZE / DRAPP_BLOCK;
    for y in a.y..=b.y {
        for x in a.x..=b.x {
            let key = (x.div_euclid(per), y.div_euclid(per), y.rem_euclid(per));
            rows.entry(key).or_default().push(x.rem_euclid(per));
        }
    }
    let short = |name: &'static str| name.rsplit('/').next().unwrap_or(name);
    let path = |name: &'static str, r: i32, c: i32| {
        let file = format!("{r}-{c}.jpg");
        dir.join("blocks").join(short(name)).join(file)
    };
    let corner =
        |i: i32, j: i32, r: i32, c: i32| IVec2::new(i * per + c, j * per + r) * DRAPP_BLOCK;
    let rows: Vec<_> = rows
        .into_iter()
        .filter_map(|((i, j, r), cols)| Some((files.get(&(i, j))?.as_str(), i, j, r, cols)))
        .collect();
    let ready = rows.iter().flat_map(|(name, i, j, r, cols)| {
        cols.iter().map(move |&c| {
            Some(Piece {
                corner: corner(*i, *j, *r, c),
                image: recent(&path(name, *r, c))?,
            })
        })
    });
    if let Some(pieces) = ready.collect::<Option<Vec<_>>>() {
        return Ok(pieces);
    }
    let pieces: Vec<Vec<Piece>> = pooled(|| {
        rows.into_par_iter()
            .map(|(name, i, j, r, cols)| {
                let short = short(name);
                let path = |c: i32| path(name, r, c);
                let missing: Vec<i32> = cols
                    .iter()
                    .copied()
                    .filter(|&c| !path(c).exists())
                    .collect();
                if let (Some(&first), Some(&last)) = (missing.first(), missing.last()) {
                    let start = drapp_start(dir, name, DRAPP_SIZE)?;
                    let url = format!("{BUCKET}/{name}.tif");
                    let stride = DRAPP_SIZE as u64 * 4;
                    let left = (first * DRAPP_BLOCK) as u64 * 4;
                    let span = ((last - first + 1) * DRAPP_BLOCK) as u64 * 4;
                    let top = (r * DRAPP_BLOCK) as u64;
                    tracing::debug!("{short}: reading blocks {first} to {last} of row {r}");
                    let strip: Vec<Vec<u8>> = if span * 4 > stride {
                        let all = get(
                            &url,
                            Some((start + top * stride, DRAPP_BLOCK as u64 * stride)),
                        )?;
                        all.chunks(stride as usize)
                            .map(|row| row[left as usize..][..span as usize].to_vec())
                            .collect()
                    } else {
                        pooled(|| {
                            (0..DRAPP_BLOCK as u64)
                                .into_par_iter()
                                .map(|y| get(&url, Some((start + (top + y) * stride + left, span))))
                                .collect::<Result<_>>()
                        })?
                    };
                    missing.par_iter().try_for_each(|&c| {
                        let skip = ((c - first) * DRAPP_BLOCK) as usize;
                        let size = DRAPP_BLOCK as u32;
                        let image = RgbaImage::from_fn(size, size, |x, y| {
                            let p = (skip + x as usize) * 4;
                            let row = &strip[y as usize];
                            image::Rgba([row[p], row[p + 1], row[p + 2], row[p + 3]])
                        });
                        store_block(&path(c), &image)
                    })?;
                }
                cols.par_iter()
                    .map(|&c| {
                        let image =
                            block(&path(c)).with_context(|| format!("{short}: bad block"))?;
                        Ok(Piece {
                            corner: corner(i, j, r, c),
                            image,
                        })
                    })
                    .collect()
            })
            .collect::<Result<_>>()
    })?;
    Ok(pieces.into_iter().flatten().collect())
}

/// A file read through range requests, a block at a time.
struct Remote {
    url: String,
    len: u64,
    pos: u64,
    parts: BTreeMap<u64, Vec<u8>>,
}

const REMOTE_BLOCK: u64 = 1 << 16;

impl Remote {
    fn new(url: &str) -> Result<Self> {
        let resp = agent().head(url).call()?;
        let len = resp
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok()?.parse().ok())
            .context("no length")?;
        Ok(Self {
            url: url.to_owned(),
            len,
            pos: 0,
            parts: BTreeMap::new(),
        })
    }
}

impl Read for Remote {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.len || buf.is_empty() {
            return Ok(0);
        }
        let pos = self.pos;
        let held = self.parts.range(..=pos).next_back();
        let start = match held {
            Some((s, v)) if pos < s + v.len() as u64 => *s,
            _ => {
                let start = pos / REMOTE_BLOCK * REMOTE_BLOCK;
                let len = REMOTE_BLOCK.min(self.len - start);
                let v = get(&self.url, Some((start, len))).map_err(std::io::Error::other)?;
                self.parts.insert(start, v);
                start
            }
        };
        let part = &self.parts[&start][(pos - start) as usize..];
        let n = part.len().min(buf.len());
        buf[..n].copy_from_slice(&part[..n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for Remote {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.pos = match to {
            SeekFrom::Start(p) => p,
            SeekFrom::Current(d) => self.pos.saturating_add_signed(d),
            SeekFrom::End(d) => self.len.saturating_add_signed(d),
        };
        Ok(self.pos)
    }
}

#[derive(Serialize, Deserialize)]
struct NaipFile {
    id: String,
    url: String,
    date: String,
    /// West, south, east, north, in degrees.
    bbox: [f64; 4],
}

fn naip_files(dir: &Path) -> Result<Vec<NaipFile>> {
    let path = dir.join("index.json");
    if !path.exists() {
        let ask = serde_json::json!({
            "collections": ["naip"],
            "bbox": [-105.6, 39.3, -104.4, 40.4],
            "datetime": "2023-01-01T00:00:00Z/2023-12-31T00:00:00Z",
            "limit": 1000,
        });
        let body = agent()
            .post(STAC)
            .header("Content-Type", "application/json")
            .send(ask.to_string())?
            .into_body()
            .into_with_config()
            .limit(1 << 28)
            .read_to_string()?;
        let v: Value = serde_json::from_str(&body)?;
        let files: Vec<NaipFile> = v["features"]
            .as_array()
            .context("no features")?
            .iter()
            .filter_map(|f| {
                Some(NaipFile {
                    id: f["id"].as_str()?.to_owned(),
                    url: f["assets"]["image"]["href"].as_str()?.to_owned(),
                    date: f["properties"]["datetime"].as_str()?.get(..10)?.to_owned(),
                    bbox: serde_json::from_value(f["bbox"].clone()).ok()?,
                })
            })
            .collect();
        ensure!(!files.is_empty(), "no NAIP files");
        store(&path, &serde_json::to_vec(&files)?)?;
    }
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn naip(
    dir: &Path,
    level: u32,
    lo: IVec2,
    hi: IVec2,
    middle: DVec2,
) -> Result<(Vec<Piece>, String)> {
    let mut files = naip_files(dir)?;
    // Neighboring files overlap, so prefer the one which holds the middle.
    let (lat, lon) = geo::unproject(middle);
    let edge = |f: &NaipFile| {
        let [w, s, e, n] = f.bbox;
        (lon - w).min(e - lon).min(lat - s).min(n - lat)
    };
    files.sort_by(|a, b| edge(b).total_cmp(&edge(a)));
    let date = files[0].date.clone();
    let scale = f64::from(1 << level);
    let mut pieces = Vec::new();
    for f in files {
        let [w, s, e, n] = f.bbox;
        let corner = |lat, lon| {
            let q = project::utm(lat, lon) / NAIP_GSD / scale;
            DVec2::new(q.x, -q.y)
        };
        // Cheap test with a margin for the slant of the grid.
        let (a, b) = (corner(n, w), corner(s, e));
        let slack = 200.0 / scale;
        if b.x + slack < lo.x as f64
            || a.x - slack > hi.x as f64
            || b.y + slack < lo.y as f64
            || a.y - slack > hi.y as f64
        {
            continue;
        }
        pieces.extend(naip_window(dir, &f, level, lo, hi)?);
    }
    Ok((pieces, date))
}

fn naip_window(dir: &Path, f: &NaipFile, level: u32, lo: IVec2, hi: IVec2) -> Result<Vec<Piece>> {
    const HEAD: u64 = 1 << 16;
    let own = dir.join("blocks").join(&f.id);
    let head_path = own.join("head");
    let head = match fs::read(&head_path) {
        Ok(v) => v,
        Err(_) => {
            let v = get(&f.url, Some((0, HEAD)))?;
            store(&head_path, &v)?;
            v
        }
    };
    let mut first = Decoder::new(Remote {
        url: f.url.clone(),
        len: u64::MAX,
        pos: 0,
        parts: BTreeMap::from([(0, head)]),
    })?;
    first.seek_to_image(level as usize)?;
    ensure!(
        first.get_tag_u32(Tag::Compression)? == 8 && first.get_tag_u32(Tag::Predictor)? == 2,
        "{} has an unexpected layout",
        f.id
    );
    let (w, h) = first.dimensions()?;
    let (tw, th) = first.chunk_dimensions();
    let offsets = first.get_tag_u64_vec(Tag::TileOffsets)?;
    let counts = first.get_tag_u64_vec(Tag::TileByteCounts)?;
    first.seek_to_image(0)?;
    let tie = first.get_tag_f64_vec(Tag::ModelTiepointTag)?;
    let scale = f64::from(1 << level);
    let corner = (DVec2::new(tie[3], -tie[4]) / NAIP_GSD / scale)
        .round()
        .as_ivec2();
    let size = IVec2::new(tw as i32, th as i32);
    let last = IVec2::new(w as i32, h as i32) - 1;
    let a = (lo - corner).clamp(IVec2::ZERO, last) / size;
    let b = (hi - corner).clamp(IVec2::ZERO, last) / size;
    if (hi - corner).min_element() < 0 || (lo - corner).cmpgt(last).any() {
        return Ok(vec![]);
    }
    let across = w.div_ceil(tw);
    let list: Vec<IVec2> = (a.y..=b.y)
        .flat_map(|y| (a.x..=b.x).map(move |x| IVec2::new(x, y)))
        .collect();
    pooled(|| {
        list.par_iter()
            .map(|t| {
                let path = own.join(format!("{level}-{}-{}.jpg", t.x, t.y));
                let corner = corner + *t * size;
                if let Some(image) = block(&path) {
                    return Ok(Piece { corner, image });
                }
                let i = t.y as u32 * across + t.x as u32;
                let raw = get(&f.url, Some((offsets[i as usize], counts[i as usize])))?;
                let mut v = Vec::new();
                ZlibDecoder::new(&raw[..]).read_to_end(&mut v)?;
                // Each row stores differences between neighboring pixels.
                for row in v.chunks_mut(tw as usize * 4) {
                    for k in 4..row.len() {
                        row[k] = row[k].wrapping_add(row[k - 4]);
                    }
                }
                let image = RgbaImage::from_raw(tw, th, v).context("expected four bands")?;
                store_block(&path, &image)?;
                let image = Arc::new(image);
                Ok(Piece { corner, image })
            })
            .collect()
    })
}

fn esri(dir: &Path, level: u32, lo: IVec2, hi: IVec2) -> Result<Vec<Piece>> {
    let (a, b) = (lo / ESRI_TILE, hi / ESRI_TILE);
    let zoom = ESRI_ZOOM - level;
    let list: Vec<IVec2> = (a.y..=b.y)
        .flat_map(|y| (a.x..=b.x).map(move |x| IVec2::new(x, y)))
        .collect();
    pooled(|| {
        list.par_iter()
            .map(|t| {
                let path = dir.join(format!("blocks/{zoom}/{}/{}.jpg", t.y, t.x));
                if !path.exists() {
                    store(
                        &path,
                        &get(&format!("{ESRI}/tile/{zoom}/{}/{}", t.y, t.x), None)?,
                    )?;
                }
                let image = image::load(Cursor::new(fs::read(&path)?), image::ImageFormat::Jpeg)?;
                Ok(Piece {
                    corner: *t * ESRI_TILE,
                    image: Arc::new(image.into_rgba8()),
                })
            })
            .collect()
    })
}

/// Capture date near a place, asked once per kilometer.
fn esri_date(dir: &Path, p: DVec2) -> Result<String> {
    let cell = (p / 1000.0).round();
    let path = dir.join(format!("dates/{}_{}", cell.x, cell.y));
    if let Ok(s) = fs::read_to_string(&path) {
        return Ok(s);
    }
    let (lat, lon) = geo::unproject(p);
    let url = format!(
        "{ESRI}/identify?geometry={lon:.4},{lat:.4}&geometryType=esriGeometryPoint&sr=4326\
         &layers=all:0&tolerance=1&mapExtent={:.4},{:.4},{:.4},{:.4}&imageDisplay=600,600,96\
         &returnGeometry=false&f=json",
        lon - 0.001,
        lat - 0.001,
        lon + 0.001,
        lat + 0.001
    );
    let v: Value = serde_json::from_slice(&get(&url, None)?)?;
    let date = v["results"][0]["attributes"]["DATE (YYYYMMDD)"]
        .as_str()
        .filter(|d| d.len() == 8)
        .map_or("date unknown".to_owned(), |d| {
            format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..])
        });
    store(&path, date.as_bytes())?;
    Ok(date)
}

/// Drops the oldest blocks when the cache outgrows its limit.
pub fn prune(data: &Path) -> Result<()> {
    let mut files = Vec::new();
    let mut dirs = vec![data.join("sources/aerial")];
    while let Some(d) = dirs.pop() {
        for f in fs::read_dir(d).into_iter().flatten().flatten() {
            let m = f.metadata()?;
            if m.is_dir() {
                dirs.push(f.path());
            } else if f.path().extension().is_some_and(|e| e == "jpg") {
                files.push((m.modified()?, m.len(), f.path()));
            }
        }
    }
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total > CACHE_LIMIT {
        files.sort();
        for (_, len, path) in files {
            if total < CACHE_LIMIT / 10 * 9 {
                break;
            }
            // Another program may have dropped the block first.
            let _ = fs::remove_file(path);
            total -= len;
        }
    }
    Ok(())
}
