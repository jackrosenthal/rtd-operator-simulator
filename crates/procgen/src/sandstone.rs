//! Lyons sandstone, as the walls of the University of Colorado show the stone:
//! long, thin pieces in courses that never line up.

use glam::{Vec2, Vec3};
use rtd_render::Image;

use crate::kit::{Color, Rng, rgb};
use crate::texels::{Texel, paint, rough, smooth};

/// Meters per repeat of the image.
pub const REPEAT: f32 = 4.0;
/// Average color.
pub const AVERAGE: Color = rgb(0x97705c);
const COLUMNS: usize = 128;
const COLUMN: f32 = REPEAT / COLUMNS as f32;

/// Colors and how often each comes.
const HUES: [(u32, f32); 7] = [
    (0xb07c64, 0.24),
    (0xa06a55, 0.17),
    (0xc29878, 0.13),
    (0xb88a72, 0.2),
    (0x8c6657, 0.08),
    (0xcba888, 0.06),
    (0xa8745c, 0.12),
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

fn color(rng: &mut Rng) -> Vec3 {
    let mut pick = rng.unit();
    let hue = HUES.iter().find(|h| {
        pick -= h.1;
        pick <= 0.0
    });
    let [r, g, b, _] = rgb(hue.unwrap_or(&HUES[0]).0);
    Vec3::new(r.into(), g.into(), b.into()) / 255.0 * rng.range(0.74, 1.16)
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
        let thin = rng.chance(0.5);
        let (mut high, mut long) = if thin {
            (rng.range(0.028, 0.05), rng.range(0.3, 0.95))
        } else {
            (rng.range(0.048, 0.095), rng.range(0.22, 0.8))
        };
        if rng.chance(0.03) {
            high = rng.range(0.1, 0.15);
        }
        long /= COLUMN;
        let mut columns = (long as usize).max(4);
        if gap < columns + 6 {
            columns = if gap > 34 { gap / 2 } else { gap };
        }
        let mut top = low + high;
        // Reaches the level of a neighbor where close.
        for beside in [start + COLUMNS - 1, start + gap] {
            let beside = tops[beside % COLUMNS];
            if beside > low && (beside - top).abs() < 0.02 {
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
            color: color(&mut rng),
            out: rng.range(0.45, 1.0),
            lean: rng.range(-0.25, 0.25),
        });
    }
}

/// Color and normals.
pub fn courses() -> [Image; 2] {
    let wall = lay();
    let mortar = Vec3::new(0.375, 0.326, 0.282);
    paint(1024, REPEAT, |uv| {
        let stray = Vec2::new(rough(uv, 40, 3, 9) - 0.5, rough(uv, 24, 4, 1) - 0.5);
        let p = (uv * REPEAT + stray * Vec2::new(0.05, 0.03)).rem_euclid(Vec2::splat(REPEAT));
        let column = &wall.columns[(p.x / COLUMN) as usize % COLUMNS];
        let k = column.partition_point(|&s| wall.stones[s].high <= p.y);
        let s = &wall.stones[column[k.min(column.len() - 1)]];
        let along = (p.x - s.left).rem_euclid(REPEAT);
        let edge = along.min(s.len - along).min(p.y - s.low).min(s.high - p.y);
        let face = smooth(0.0005, 0.0085, edge);
        let (grain, crag, bed) = (
            rough(uv, 128, 2, 20) - 0.5,
            rough(uv, 32, 4, 40) - 0.5,
            rough(uv, 16, 2, 50) - 0.5,
        );
        let tilt = ((p.y - s.low) / (s.high - s.low) - 0.5) * s.lean;
        let shade = 1.0 + grain * 0.35 + crag * 0.5 + bed * 0.25;
        Texel {
            color: mortar.lerp(s.color * shade, face),
            height: 0.03 * face * (s.out + tilt + crag * 1.1),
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
