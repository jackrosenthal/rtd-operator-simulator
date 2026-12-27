//! Measured heights and land cover of Boulder and the mountains behind, and
//! the land cover of the high country and of the metro area.
//!
//! `scripts/front-range.py` writes `assets/front`.  Each file is zstd over the
//! number of columns and rows, the southwest corner, and the cell, all in 4
//! bytes, and then the cells, row by row from the south.  Heights are the
//! differences from the plane through the three neighbors to the south and west,
//! folded to positive numbers: all low bytes, then all high bytes, and last the
//! step in centimeters.  Land cover takes 2 bits per cell, and 4 bits in the
//! metro area.

use std::sync::LazyLock;

use glam::{DVec2, Vec2, Vec3};
use rayon::prelude::*;
use rtd_core::geo::{TILE_SIZE, TileId};

/// What covers the ground; 0 is grass.
pub const FOREST: u8 = 1;
pub const ROCK: u8 = 2;
pub const BUILT: u8 = 3;

/// What covers the ground in the metro area; 0 is prairie.
pub mod metro {
    pub const TURF: u8 = 1;
    pub const TREES: u8 = 2;
    pub const SOIL: u8 = 3;
    pub const WATER: u8 = 4;
    pub const CROPS: u8 = 5;
    pub const BRUSH: u8 = 6;
    pub const ASPHALT: u8 = 7;
    pub const CONCRETE: u8 = 8;
    pub const DARK_ROOF: u8 = 9;
    pub const ROOF: u8 = 10;
    pub const PALE_ROOF: u8 = 11;
    pub const KINDS: usize = 12;
}

/// Regular samples from the southwest corner, row by row.
pub struct Grid<T> {
    pub corner: DVec2,
    pub cell: f64,
    pub width: usize,
    pub height: usize,
    pub values: Vec<T>,
}

impl<T: Copy> Grid<T> {
    /// The nearest sample at column and row, held at the edges.
    pub fn at(&self, i: i64, j: i64) -> T {
        let i = i.clamp(0, self.width as i64 - 1) as usize;
        let j = j.clamp(0, self.height as i64 - 1) as usize;
        self.values[j * self.width + i]
    }
}

/// Heights at the corners of cells, and cover of cells, over whole tiles.
pub struct Sheet {
    pub heights: Grid<f32>,
    pub cover: Grid<u8>,
    /// Columns and rows of tiles.
    pub tiles: [usize; 2],
}

pub struct Front {
    /// The tiles with rock faces, sampled finely.  Heights are 0 elsewhere.
    pub slabs: Sheet,
    pub front: Sheet,
    /// From the foothills east to Davidson Mesa.
    pub valley: Sheet,
    /// The high country, in the cells of the pack's horizon.
    pub range: Grid<u8>,
}

pub static FRONT: LazyLock<Front> = LazyLock::new(|| Front {
    slabs: Sheet::new(
        include_bytes!("../../../assets/front/slabs-height.zst"),
        include_bytes!("../../../assets/front/slabs-cover.zst"),
    ),
    front: Sheet::new(
        include_bytes!("../../../assets/front/front-height.zst"),
        include_bytes!("../../../assets/front/front-cover.zst"),
    ),
    valley: Sheet::new(
        include_bytes!("../../../assets/front/valley-height.zst"),
        include_bytes!("../../../assets/front/valley-cover.zst"),
    ),
    range: cover(include_bytes!("../../../assets/front/range-cover.zst")),
});

/// Squares of the metro area.  Each call reads them again.
pub fn metro() -> Vec<Grid<u8>> {
    let files: [&[u8]; 12] = [
        include_bytes!("../../../assets/front/metro-40-56.zst"),
        include_bytes!("../../../assets/front/metro-8-56.zst"),
        include_bytes!("../../../assets/front/metro+24-56.zst"),
        include_bytes!("../../../assets/front/metro-40-24.zst"),
        include_bytes!("../../../assets/front/metro-8-24.zst"),
        include_bytes!("../../../assets/front/metro+24-24.zst"),
        include_bytes!("../../../assets/front/metro-40+8.zst"),
        include_bytes!("../../../assets/front/metro-8+8.zst"),
        include_bytes!("../../../assets/front/metro+24+8.zst"),
        include_bytes!("../../../assets/front/metro-32+40.zst"),
        include_bytes!("../../../assets/front/metro+0+40.zst"),
        include_bytes!("../../../assets/front/metro-32+72.zst"),
    ];
    let square = |file: &&[u8]| {
        let (head, body) = open(file);
        Grid {
            values: body.iter().flat_map(|b| [b & 15, b >> 4]).collect(),
            corner: head.corner,
            cell: head.cell,
            width: head.width * 2,
            height: head.height,
        }
    };
    files.par_iter().map(square).collect()
}

fn open(file: &[u8]) -> (Grid<()>, Vec<u8>) {
    let mut raw = zstd::decode_all(file).expect("assets/front");
    let body = raw.split_off(20);
    let word = |i: usize| <[u8; 4]>::try_from(&raw[i * 4..][..4]).expect("four bytes");
    let head = Grid {
        width: u32::from_le_bytes(word(0)) as usize,
        height: u32::from_le_bytes(word(1)) as usize,
        corner: DVec2::new(
            i32::from_le_bytes(word(2)).into(),
            i32::from_le_bytes(word(3)).into(),
        ),
        cell: f32::from_le_bytes(word(4)).into(),
        values: Vec::new(),
    };
    (head, body)
}

fn heights(file: &[u8]) -> Grid<f32> {
    let (head, body) = open(file);
    let (w, count) = (head.width, head.width * head.height);
    let step = f32::from(body[2 * count]) / 100.0;
    let mut row = vec![0i32; w];
    let mut values = Vec::with_capacity(count);
    for j in 0..head.height {
        // The sample to the southwest, and that to the west.
        let (mut corner, mut west) = (0, 0);
        for (i, south) in row.iter_mut().enumerate() {
            let k = j * w + i;
            let e = i32::from(u16::from_le_bytes([body[k], body[count + k]]));
            let d = if e & 1 == 1 { -(e + 1) / 2 } else { e / 2 };
            let z = d + west + *south - corner;
            (corner, west) = (*south, z);
            *south = z;
            values.push(z as f32 * step);
        }
    }
    Grid {
        values,
        corner: head.corner,
        cell: head.cell,
        width: w,
        height: head.height,
    }
}

fn cover(file: &[u8]) -> Grid<u8> {
    let (head, body) = open(file);
    Grid {
        values: body
            .iter()
            .flat_map(|b| [b & 3, b >> 2 & 3, b >> 4 & 3, b >> 6])
            .collect(),
        corner: head.corner,
        cell: head.cell,
        width: head.width * 4,
        height: head.height,
    }
}

impl Sheet {
    fn new(z: &[u8], c: &[u8]) -> Self {
        let (heights, cover) = (heights(z), cover(c));
        let tiles =
            [cover.width, cover.height].map(|n| (n as f64 * cover.cell / TILE_SIZE) as usize);
        Self {
            heights,
            cover,
            tiles,
        }
    }

    /// The southwest tile.
    pub fn first(&self) -> TileId {
        TileId::containing(self.heights.corner + 1.0)
    }

    /// All tiles, with and without heights.
    pub fn ids(&self) -> impl Iterator<Item = TileId> + use<> {
        let (o, [w, h]) = (self.first(), self.tiles.map(|n| n as i32));
        (0..w * h).map(move |k| TileId {
            x: o.x + k % w,
            y: o.y + k / w,
        })
    }

    /// Column and row of a tile, when the sheet has heights there.
    pub fn find(&self, id: TileId) -> Option<[usize; 2]> {
        let o = self.first();
        let at = [id.x - o.x, id.y - o.y].map(|k| usize::try_from(k).ok());
        let [Some(i), Some(j)] = at else { return None };
        let n = self.per_tile();
        (i < self.tiles[0]
            && j < self.tiles[1]
            && self.heights.values[(j * n + n / 2) * self.heights.width + i * n + n / 2] > 0.0)
            .then_some([i, j])
    }

    /// Cells of the heights along a tile.
    pub fn per_tile(&self) -> usize {
        (TILE_SIZE / self.heights.cell) as usize
    }

    /// Upward normal at the center of a cell of the cover.
    pub fn normal(&self, i: usize, j: usize) -> Vec3 {
        let h = &self.heights;
        let k = h.cell / self.cover.cell;
        let (x, y) = ((i as f64 / k) as i64, (j as f64 / k) as i64);
        let z = [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)].map(|(a, b)| h.at(a, b));
        if z.contains(&0.0) {
            return Vec3::Z;
        }
        let two = 2.0 * h.cell as f32;
        let slope = Vec2::new(z[1] + z[3] - z[0] - z[2], z[2] + z[3] - z[0] - z[1]) / two;
        (-slope).extend(1.0).normalize()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn green_mountain_and_the_first_flatiron_stand_where_surveyed() {
        let z = |s: &Sheet, x: f64, y: f64| {
            let q = (DVec2::new(x, y) - s.heights.corner) / s.heights.cell;
            s.heights.at(q.x as i64, q.y as i64)
        };
        let green = z(&FRONT.front, -25753.0, 25503.0);
        assert!((green - 2482.0).abs() < 12.0, "{green}");
        // Both sheets agree on the First Flatiron.
        let (a, b) = (
            z(&FRONT.slabs, -25100.0, 26150.0),
            z(&FRONT.front, -25100.0, 26150.0),
        );
        assert!((a - b).abs() < 15.0, "{a} {b}");
    }
}
