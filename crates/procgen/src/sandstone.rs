//! Lyons sandstone, as the walls of the University of Colorado show the stone:
//! flat pieces of many sizes in courses that never line up.

use glam::{Vec2, Vec3};
use rtd_render::Image;

use crate::kit::Rng;
use crate::texels::{Texel, paint, pick, rough, smooth};

/// Meters per repeat of the image.
pub const REPEAT: f32 = 4.0;
/// Average color.
pub const AVERAGE: u32 = 0xaa8a73;
const COLUMNS: usize = 128;
const COLUMN: f32 = REPEAT / COLUMNS as f32;

/// Colors and how often each comes.
const HUES: [(u32, f32); 8] = [
    (0xbd997e, 0.28),
    (0xb38a75, 0.22),
    (0xa27864, 0.14),
    (0xcbb092, 0.14),
    (0xdac8ac, 0.07),
    (0xa79a8e, 0.08),
    (0xba9565, 0.03),
    (0x84604f, 0.04),
];

struct Stone {
    left: f32,
    len: f32,
    low: f32,
    high: f32,
    color: Vec3,
    /// How far the face stands out, and leans.
    out: f32,
    lean: f32,
}

/// Stones, and those above each other in each column from the bottom up.
struct Wall {
    stones: Vec<Stone>,
    columns: Vec<Vec<usize>>,
}

/// Lays each stone in the lowest gap, as a mason does.
fn lay() -> Wall {
    let mut rng = Rng::new(5);
    let mut tops = [0.0f32; COLUMNS];
    let mut wall = Wall {
        stones: Vec::new(),
        columns: vec![Vec::new(); COLUMNS],
    };
    loop {
        let low = tops.iter().copied().fold(f32::MAX, f32::min);
        if low >= REPEAT {
            return wall;
        }
        let level = |i: usize| tops[i % COLUMNS] == low;
        let start = (0..COLUMNS)
            .find(|&i| level(i) && !level(i + COLUMNS - 1))
            .unwrap_or(0);
        let gap = (0..COLUMNS).take_while(|k| level(start + k)).count();
        let (high, long) = match rng.unit() {
            ..0.5 => (rng.range(0.026, 0.046), rng.range(0.16, 0.66)),
            ..0.93 => (rng.range(0.044, 0.08), rng.range(0.18, 0.56)),
            _ => (rng.range(0.08, 0.13), rng.range(0.28, 0.6)),
        };
        let mut columns = (long / COLUMN) as usize;
        if gap < columns + 4 {
            columns = if gap > 20 { gap / 2 } else { gap };
        }
        let mut top = low + high;
        // Reaches the level of a neighbor where close.
        for beside in [start + COLUMNS - 1, start + gap] {
            let beside = tops[beside % COLUMNS];
            if beside > low && (beside - top).abs() < 0.012 {
                top = beside;
            }
        }
        if REPEAT - top < 0.028 {
            top = REPEAT;
        }
        for k in start..start + columns {
            tops[k % COLUMNS] = top;
            wall.columns[k % COLUMNS].push(wall.stones.len());
        }
        wall.stones.push(Stone {
            left: start as f32 * COLUMN,
            len: columns as f32 * COLUMN,
            low,
            high: top,
            color: pick(&HUES, rng.unit()) * rng.range(0.84, 1.12),
            out: rng.range(0.4, 1.0),
            lean: rng.range(-0.3, 0.3),
        });
    }
}

/// Color and normals.
pub fn courses() -> [Image; 2] {
    let wall = lay();
    let mortar = Vec3::new(0.37, 0.295, 0.245);
    paint(1024, REPEAT, |uv| {
        let stray = Vec2::new(rough(uv, 40, 3, 9) - 0.5, rough(uv, 20, 4, 1) - 0.5);
        let p = (uv * REPEAT + stray * Vec2::new(0.06, 0.05)).rem_euclid(Vec2::splat(REPEAT));
        let column = &wall.columns[(p.x / COLUMN) as usize % COLUMNS];
        let k = column.partition_point(|&s| wall.stones[s].high <= p.y);
        let s = &wall.stones[column[k.min(column.len() - 1)]];
        let along = (p.x - s.left).rem_euclid(REPEAT);
        let edge = along.min(s.len - along).min(p.y - s.low).min(s.high - p.y);
        let (grain, crag, bed) = (
            rough(uv, 128, 2, 20) - 0.5,
            rough(uv, 32, 4, 40) - 0.5,
            rough(uv, 16, 2, 50) - 0.5,
        );
        let face = smooth(-0.004, 0.007, edge + crag * 0.012);
        let tilt = ((p.y - s.low) / (s.high - s.low) - 0.5) * s.lean;
        let shade = 1.0 + grain * 0.35 + crag * 0.45 + bed * 0.15;
        Texel {
            color: mortar.lerp(s.color * shade, face),
            height: 0.035 * face * (s.out + tilt + crag),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stones_fill_the_wall_without_gaps() {
        let wall = lay();
        for column in &wall.columns {
            let mut top = 0.0;
            for &s in column {
                assert_eq!(wall.stones[s].low, top);
                top = wall.stones[s].high;
            }
            assert_eq!(top, REPEAT);
        }
    }
}
