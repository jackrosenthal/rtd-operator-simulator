//! Small detail in blocks, so that each block fades out by distance instead of
//! the whole tile at once.

use glam::{DVec2, Vec2};
use rtd_core::geo::TILE_SIZE;
use rtd_render::{Lod, MeshData};

use crate::Placed;
use crate::facades::Detail;
use crate::ground::merged;
use crate::paint::GroundMaterials;

/// Blocks per side of a tile.
const BLOCKS: usize = 4;
const BLOCK: f32 = TILE_SIZE as f32 / BLOCKS as f32;
/// Levels of detail, finest first.
pub const LEVELS: usize = 3;

pub struct Chunks {
    blocks: Vec<[MeshData; LEVELS]>,
    /// The finest level to draw.
    first: usize,
}

impl Chunks {
    pub fn new(finest: Detail) -> Self {
        Self {
            blocks: vec![Default::default(); BLOCKS * BLOCKS],
            first: finest as usize,
        }
    }

    fn block(&mut self, p: Vec2) -> &mut [MeshData; LEVELS] {
        let c = (p / BLOCK).clamp(Vec2::ZERO, Vec2::splat(BLOCKS as f32 - 1.0));
        &mut self.blocks[c.y as usize * BLOCKS + c.x as usize]
    }

    /// Draws something at `p` in every level.
    pub fn all(&mut self, p: Vec2, mut f: impl FnMut(&mut MeshData, usize)) {
        let first = self.first;
        for (i, m) in self.block(p).iter_mut().enumerate().skip(first) {
            f(m, i);
        }
    }

    /// Like `all`, leaving out the farthest level.
    pub fn near(&mut self, p: Vec2, mut f: impl FnMut(&mut MeshData, usize)) {
        let first = self.first;
        let levels = self.block(p).iter_mut().enumerate();
        for (i, m) in levels.take(LEVELS - 1).skip(first) {
            f(m, i);
        }
    }

    /// `reach` holds the meters at which each level gives way to the next, for
    /// a 60 degree view.
    pub fn finish(
        self,
        origin: DVec2,
        cast_shadows: bool,
        reach: [f32; LEVELS],
        m: &GroundMaterials,
    ) -> Vec<Placed> {
        let mut out = Vec::new();
        for levels in self.blocks {
            if levels.iter().all(|m| m.is_empty()) {
                continue;
            }
            let radius = levels
                .iter()
                .filter(|m| !m.is_empty())
                .map(|m| m.bounds().radius())
                .fold(1.0, f32::max);
            let lods = levels
                .into_iter()
                .zip(reach)
                .skip(self.first)
                .map(|(mesh, reach)| Lod {
                    mesh: merged(mesh, m),
                    // Distances run from the block's center.
                    screen_size: radius * 1.7 / (reach + radius),
                })
                .collect();
            out.push(Placed {
                lods,
                origin: origin.extend(0.0),
                cast_shadows,
            });
        }
        out
    }
}
