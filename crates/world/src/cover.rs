//! Corrects the survey of what covers open ground.

use glam::{DVec2, Vec2};
use rtd_core::geo::TILE_SIZE;
use rtd_core::world::{Building, COVER_CELLS, Tile};

const N: usize = COVER_CELLS;
const CELL: f32 = TILE_SIZE as f32 / N as f32;
/// Up to this value, the survey shows bare soil.
const BARE: u8 = 25;
/// A lot of soil holds a square with this many cells along each side.
const LOT: usize = 4;
/// Cells in each direction which tell whether a block is built up.
const AROUND: usize = 4;

/// Turns narrow strips of soil beside buildings into pavement.  The survey
/// caught new buildings before their walks were poured.  Vacant lots stay.
pub fn pave_strips(tile: &mut Tile) {
    if tile.cover.iter().any(|v| (1..=BARE).contains(v)) {
        let roofs = roofs(&tile.buildings, tile.id.origin());
        pave(&mut tile.cover, &roofs);
        hide(&mut tile.cover, &roofs);
    }
}

/// Cells whose middles lie under buildings.
fn roofs(buildings: &[Building], origin: DVec2) -> Vec<bool> {
    let mut out = vec![false; N * N];
    for b in buildings.iter().filter(|b| b.min_height < 2.0) {
        let local = |p: &[f32; 2]| (DVec2::from(p.map(f64::from)) - origin).as_vec2() / CELL - 0.5;
        let ring: Vec<Vec2> = b.footprint.outer.iter().map(local).collect();
        let lo = ring.iter().fold(Vec2::INFINITY, |a, p| a.min(*p));
        let hi = ring.iter().fold(Vec2::NEG_INFINITY, |a, p| a.max(*p));
        let cells = |lo: f32, hi: f32| lo.ceil().max(0.0) as usize..(hi + 1.0).max(0.0) as usize;
        for y in cells(lo.y, hi.y).take_while(|y| *y < N) {
            let mut inside: Vec<f32> = (0..ring.len())
                .map(|i| (ring[i], ring[(i + 1) % ring.len()]))
                .filter(|(a, b)| (a.y <= y as f32) != (b.y <= y as f32))
                .map(|(a, b)| a.x + (y as f32 - a.y) / (b.y - a.y) * (b.x - a.x))
                .collect();
            inside.sort_by(f32::total_cmp);
            for span in inside.as_chunks::<2>().0 {
                let xs = cells(span[0], span[1]).take_while(|x| *x < N);
                xs.for_each(|x| out[y * N + x] = true);
            }
        }
    }
    out
}

fn pave(cover: &mut [u8], roofs: &[bool]) {
    let soil = |i: usize| (1..=BARE).contains(&cover[i]) && !roofs[i];
    let mut lot = vec![false; N * N];
    for (y, x) in (0..=N - LOT).flat_map(|y| (0..=N - LOT).map(move |x| (y, x))) {
        if (0..LOT * LOT).all(|k| soil((y + k / LOT) * N + x + k % LOT)) {
            // The ragged edge of a lot belongs to the lot.
            for y in y.saturating_sub(1)..(y + LOT + 1).min(N) {
                lot[y * N + x.saturating_sub(1)..y * N + (x + LOT + 1).min(N)].fill(true);
            }
        }
    }
    let built_up = |i: usize| {
        let near = |c: usize| c.saturating_sub(AROUND)..(c + AROUND + 1).min(N);
        let (mut roof, mut green, mut all) = (0, 0, 0);
        for i in near(i / N).flat_map(|y| near(i % N).map(move |x| y * N + x)) {
            all += 1;
            roof += usize::from(roofs[i]);
            green += usize::from(cover[i] > BARE && !roofs[i]);
        }
        roof * 10 >= all && green * 5 < all
    };
    let strips: Vec<usize> = (0..N * N)
        .filter(|&i| soil(i) && !lot[i] && built_up(i))
        .collect();
    for i in strips {
        cover[i] = 0;
    }
}

/// Continues the pavement around a building below the walls, where the survey
/// guesses.  Ground blends over a cell and a half, so slivers would show.
fn hide(cover: &mut [u8], roofs: &[bool]) {
    let mut roofs = roofs.to_vec();
    for _ in 0..2 {
        let near = |c: usize| c.saturating_sub(1)..(c + 2).min(N);
        let edge: Vec<usize> = (0..N * N)
            .filter(|&i| {
                let cells = near(i / N).flat_map(|y| near(i % N).map(move |x| y * N + x));
                let mut open = cells.filter(|&i| !roofs[i]).peekable();
                roofs[i] && open.peek().is_some() && open.all(|i| cover[i] == 0)
            })
            .collect();
        for i in edge {
            cover[i] = 0;
            roofs[i] = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soil_becomes_pavement_only_in_strips_beside_buildings() {
        let mut cover = vec![0; N * N];
        let mut roofs = vec![false; N * N];
        let mut fill = |x: usize, y: usize, wide: usize, v: u8| {
            for i in (y..y + 10).flat_map(|y| (x..x + wide).map(move |x| y * N + x)) {
                cover[i] = v;
                // The survey continues soil under buildings.
                roofs[i] = v == 9;
            }
        };
        // A strip and a lot beside buildings, a strip in the open, and a
        // strip between a building and a lawn.
        for (x, wide, beside) in [(10, 2, 9), (40, 8, 9), (70, 2, 0), (100, 2, 9)] {
            fill(x, 20, wide, 8);
            fill(x + wide, 20, 6, beside);
        }
        fill(92, 20, 8, 200);
        pave(&mut cover, &roofs);
        let at = |x: usize| cover[25 * N + x];
        assert_eq!([at(10), at(44), at(70), at(100)], [0, 8, 8, 8]);
        hide(&mut cover, &roofs);
        let at = |x: usize| cover[25 * N + x];
        // Two cells below each side of a building, but not beside a lot.
        assert_eq!([12, 13, 14, 16, 48].map(at), [0, 0, 9, 0, 9]);
    }
}
