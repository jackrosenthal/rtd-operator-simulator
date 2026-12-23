//! Tree cover of the hills, mapped by the U.S. Forest Service.

use std::fs;
use std::io::Cursor;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use glam::{DVec2, FloatExt};
use rtd_core::geo;
use tiff::decoder::Decoder;
use tiff::tags::Tag;

const LAYER: &str = "nlcd_tcc_conus_2021_v2021-4";
const SOUTH_WEST: (f64, f64) = (38.7, -106.4);
const NORTH_EAST: (f64, f64) = (40.77, -104.24);
/// Close to the source's 30 m.  The server widens the box a little.
const SIZE: (usize, usize) = (5400, 6900);

pub const FILE: &str = "canopy/tree-canopy-2021.tif";

pub fn url() -> String {
    let ((s, w), (n, e)) = (SOUTH_WEST, NORTH_EAST);
    let (wide, high) = SIZE;
    format!(
        "https://www.mrlc.gov/geoserver/mrlc_download/{LAYER}/wcs?service=WCS&version=1.0.0\
         &request=GetCoverage&coverage={LAYER}&crs=EPSG:4326&bbox={w},{s},{e},{n}\
         &width={wide}&height={high}&format=GeoTIFF"
    )
}

pub struct Canopy {
    /// Longitude and latitude of the northwest corner.
    corner: DVec2,
    /// Degrees per cell, east and north.
    step: DVec2,
    size: (usize, usize),
    /// Percent under trees, in rows from the north.
    percent: Vec<u8>,
}

impl Canopy {
    pub fn open(sources: &Path) -> Result<Self> {
        let path = sources.join(FILE);
        Self::read(&path).with_context(|| format!("reading {}", path.display()))
    }

    fn read(path: &Path) -> Result<Self> {
        let raw = fs::read(path)?;
        let mut d = Decoder::new(Cursor::new(&raw))?;
        let (w, h) = d.dimensions()?;
        let (w, h) = (w as usize, h as usize);
        let (wide, high) = d.chunk_dimensions();
        let (wide, high) = (wide as usize, high as usize);
        let grid = d.get_tag_f64_vec(Tag::ModelTransformationTag)?;
        // The decoder refuses images with a palette, but the server writes
        // plain bytes.
        let packed = d.find_tag_unsigned::<u16>(Tag::Compression)?;
        ensure!(packed.is_none_or(|c| c == 1), "compressed image");
        let starts = d.get_tag_u64_vec(Tag::TileOffsets)?;
        let mut percent = vec![0; w * h];
        for (i, at) in starts.into_iter().enumerate() {
            let across = w.div_ceil(wide);
            let (x, y) = (i % across * wide, i / across * high);
            let n = wide.min(w - x);
            for k in 0..high.min(h - y) {
                let from = at as usize + k * wide;
                let row = raw.get(from..from + n).context("truncated")?;
                percent[(y + k) * w + x..][..n].copy_from_slice(row);
            }
        }
        Ok(Self {
            corner: DVec2::new(grid[3], grid[7]),
            step: DVec2::new(grid[0], grid[5]),
            size: (w, h),
            percent,
        })
    }

    /// Share of the ground under trees, 0..1.
    pub fn at(&self, p: DVec2) -> f64 {
        let (lat, lon) = geo::unproject(p);
        let q = (DVec2::new(lon, lat) - self.corner) / self.step - 0.5;
        let (w, h) = self.size;
        let inside = DVec2::new(w as f64 - 1.0, h as f64 - 1.0);
        if q.cmplt(DVec2::ZERO).any() || q.cmpge(inside).any() {
            return 0.0;
        }
        let (i, j, f) = (q.x as usize, q.y as usize, q.fract());
        let v = |i: usize, j: usize| match self.percent[j * w + i] {
            // Outside the survey.
            v if v > 100 => 0.0,
            v => v as f64 / 100.0,
        };
        let north = v(i, j).lerp(v(i + 1, j), f.x);
        let south = v(i, j + 1).lerp(v(i + 1, j + 1), f.x);
        north.lerp(south, f.y)
    }
}
