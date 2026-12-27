//! Finished surfaces in the pack, since laying out a dense tile takes too long
//! while driving.

use std::path::{Path, PathBuf};
use std::sync::Once;

use anyhow::{Result, ensure};
use rtd_core::files;
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_core::world::Tile;

use super::build::{self, MARGIN};
use super::halls::BOULDER_JUNCTION;
use super::{Relief, SurfaceBuilder, TileSurface, code, cut};

/// Bump when [`build`] or [`code`] changes what a tile's surface looks like.
const VERSION: u32 = 37;
const MAGIC: &[u8; 4] = b"RTDG";
/// The same for land shaped by a survey.
const SURVEYED: &[u8; 4] = b"RTDL";

fn path(data_dir: &Path, id: TileId) -> PathBuf {
    data_dir.join(format!("pack/ground/{}_{}.bin", id.x, id.y))
}

/// FNV-1a over what `postcard` writes, eight bytes at a time.
struct Hasher {
    sum: u64,
    word: u64,
    filled: u32,
}

impl Hasher {
    fn new() -> Self {
        Self {
            sum: 0xcbf2_9ce4_8422_2325,
            word: 0,
            filled: 0,
        }
    }

    fn finish(self) -> u64 {
        let sum = (self.sum ^ self.word).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        sum ^ sum >> 29
    }
}

impl Extend<u8> for Hasher {
    fn extend<T: IntoIterator<Item = u8>>(&mut self, bytes: T) {
        for b in bytes {
            self.word |= u64::from(b) << (8 * self.filled);
            self.filled += 1;
            if self.filled == 8 {
                self.sum = (self.sum ^ self.word).wrapping_mul(0x0000_0100_0000_01b3);
                self.sum ^= self.sum >> 32;
                (self.word, self.filled) = (0, 0);
            }
        }
    }
}

impl SurfaceBuilder {
    /// Takes surfaces from the pack under `data_dir` where they are up to date.
    pub fn with_stored(self, data_dir: &Path) -> Self {
        Self {
            stored: Some(data_dir.to_owned()),
            ..self
        }
    }

    /// Lays out one tile, and writes the surface into the pack.  Leaves files
    /// that are up to date alone.  Returns the size of the file.  `relief`
    /// refines the terrain.
    pub fn store(&self, tile: &Tile, relief: Option<&Relief>, data_dir: &Path) -> Result<u64> {
        let path = path(data_dir, tile.id);
        let print = self.fingerprint(tile)?;
        // The header does not tell which survey shaped the land.
        if relief.is_none()
            && let Ok(old) = std::fs::read(&path)
            && check(&old, print).is_ok()
        {
            return Ok(old.len() as u64);
        }
        let (full, coarse) = build::sheets(self, tile, relief);
        let mut out = if relief.is_some() { SURVEYED } else { MAGIC }.to_vec();
        out.extend(print.to_le_bytes());
        out.extend(code::encode(&full, &coarse, &tile.terrain)?);
        rtd_core::pack::replace(&path, &out)?;
        Ok(out.len() as u64)
    }

    pub(super) fn stored(&self, tile: &Tile) -> Option<TileSurface> {
        let path = path(self.stored.as_ref()?, tile.id);
        let raw = files::read(&path).ok()?;
        let read = || {
            let body = check(&raw, self.fingerprint(tile)?)?;
            code::decode(body, &tile.terrain)
        };
        match read() {
            Ok((full, coarse)) => Some(TileSurface {
                surveyed: raw[..4] == *SURVEYED,
                ..TileSurface::new(tile.id, full, coarse)
            }),
            Err(e) => {
                static ONCE: Once = Once::new();
                ONCE.call_once(|| {
                    tracing::warn!("{}: {e}; run `rtd-data ground`", path.display());
                });
                None
            }
        }
    }

    /// Changes with everything nearby that the surface depends on.
    fn fingerprint(&self, tile: &Tile) -> Result<u64> {
        let (roads, rails) = (&*self.roads, &*self.rails);
        let size = (
            VERSION,
            roads.nodes.len(),
            roads.edges.len(),
            roads.junctions.len(),
            rails.edges.len(),
        );
        let mut h = postcard::to_extend(&size, Hasher::new())?;
        let origin = tile.id.origin();
        let (lo, hi) = (origin - MARGIN, origin + TILE_SIZE + MARGIN);
        for i in self.road_index.within(lo, hi) {
            let e = &roads.edges[i as usize];
            let ends = [e.from, e.to].map(|n| &roads.nodes[n.ix()]);
            h = postcard::to_extend(&(i, e, ends), h)?;
        }
        for i in self.rail_index.within(lo, hi) {
            h = postcard::to_extend(&(i, &rails.edges[i as usize]), h)?;
        }
        let land = (&tile.terrain, &tile.holes, &tile.areas);
        h = postcard::to_extend(&land, h)?;
        h = postcard::to_extend(&tile.lines, h)?;
        for c in super::curbs_near(origin) {
            let line: Vec<[f64; 2]> = c.line.iter().map(|p| p.to_array()).collect();
            h = postcard::to_extend(&(line, c.road, c.walk, c.surface), h)?;
        }
        for s in super::slabs_near(origin) {
            let ring: Vec<[f64; 2]> = s.ring.iter().map(|p| p.to_array()).collect();
            h = postcard::to_extend(&(ring, s.surface), h)?;
        }
        for u in cut::near(origin) {
            for c in &u.courts {
                let ring: Vec<[f64; 2]> = c.ring.iter().map(|p| p.to_array()).collect();
                h = postcard::to_extend(&(ring, &c.z, c.walled, c.paved), h)?;
                if let Some(cover) = c.cover {
                    h = postcard::to_extend(&cover, h)?;
                }
            }
            for s in &u.steps {
                let ends = s.ends.map(|p| p.to_array());
                h = postcard::to_extend(&(ends, s.z, s.width), h)?;
            }
        }
        let station = BOULDER_JUNCTION.outline();
        if super::reaches(origin, &station) {
            let ring: Vec<[f64; 2]> = station.iter().map(|p| p.to_array()).collect();
            h = postcard::to_extend(&ring, h)?;
        }
        Ok(h.finish())
    }
}

/// The part of a file after the header.
fn check(raw: &[u8], print: u64) -> Result<&[u8]> {
    let known = |m: &[u8; 4]| raw.len() > 12 && raw[..4] == *m;
    ensure!(known(MAGIC) || known(SURVEYED), "not a stored surface");
    ensure!(raw[4..12] == print.to_le_bytes(), "out of date");
    Ok(&raw[12..])
}
