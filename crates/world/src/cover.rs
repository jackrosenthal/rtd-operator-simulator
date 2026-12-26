//! Corrects the survey of buildings and of what covers open ground.

use glam::{DVec2, Vec2};
use rtd_core::geo::TILE_SIZE;
use rtd_core::world::{Building, BuildingKind, COVER_CELLS, Tile};

const N: usize = COVER_CELLS;
const CELL: f32 = TILE_SIZE as f32 / N as f32;
/// Up to this value, the survey shows bare soil.
const BARE: u8 = 25;
/// A lot of soil holds a square with this many cells along each side.
const LOT: usize = 4;
/// Cells in each direction which tell whether a block is built up.
const AROUND: usize = 4;
/// Where a crown hides the ground.
const CROWN: u8 = 136;
/// Cells from the wall of a shop or an office to the curb, at most.
const WALK: usize = 4;
/// Cells in each direction which tell what lies below a crown.
const GREENERY: usize = 6;

/// Corrects a tile from the packs.
pub fn correct(tile: &mut Tile) {
    drop_awnings(&mut tile.buildings);
    pave_strips(tile);
}

/// Outlines traced from above include the awnings which lead from the curb to
/// the door of low shops.
fn drop_awnings(buildings: &mut [Building]) {
    use BuildingKind::*;
    let shop = |b: &&mut Building| {
        b.height < 7.0 && matches!(b.kind, House | Retail | Office | Apartments | Other)
    };
    for b in buildings.iter_mut().filter(shop) {
        let ring = &mut b.footprint.outer;
        while let Some(k) = awning(ring) {
            let n = ring.len();
            let (b, c) = ((k + 1) % n, (k + 2) % n);
            ring.remove(b.max(c));
            ring.remove(b.min(c));
        }
    }
}

/// Index of the corner before a narrow arm of a counterclockwise ring.
fn awning(ring: &[[f32; 2]]) -> Option<usize> {
    let n = ring.len();
    (0..n).filter(|_| n > 6).find(|k| {
        let [a, b, c, d] = [0, 1, 2, 3].map(|i| Vec2::from(ring[(k + i) % n]));
        let (out, back) = (b - a, c - d);
        let away = -(c - b).normalize_or_zero().perp();
        (1.0..2.2).contains(&b.distance(c))
            && (3.0..8.0).contains(&out.length())
            && out.distance(back) < 0.4
            && out.normalize().dot(away) > 0.95
    })
}

/// Turns narrow strips of soil beside buildings, and the ground below crowns
/// on shopping streets, into pavement.  The survey caught new buildings before
/// their walks were poured, and cannot see below crowns.  Vacant lots stay.
fn pave_strips(tile: &mut Tile) {
    let open = |v: &u8| (1..=BARE).contains(v) || *v == CROWN;
    if tile.cover.iter().any(open) {
        let origin = tile.id.origin();
        let all = roofs(&tile.buildings, origin, |_| true);
        let shops = roofs(&tile.buildings, origin, |k| {
            use BuildingKind::*;
            matches!(k, Retail | Office | Hotel | Apartments | Parking | Other)
        });
        pave(&mut tile.cover, &all);
        pave_below_crowns(&mut tile.cover, &all, &shops);
        hide(&mut tile.cover, &all);
    }
}

/// Cells whose middles lie under buildings of some kinds.
fn roofs(buildings: &[Building], origin: DVec2, kinds: fn(BuildingKind) -> bool) -> Vec<bool> {
    let mut out = vec![false; N * N];
    let low = |b: &&Building| b.min_height < 2.0 && kinds(b.kind);
    for b in buildings.iter().filter(low) {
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
        let (mut roof, mut green, mut all) = (0, 0, 0);
        for i in around(i, AROUND) {
            all += 1;
            roof += usize::from(roofs[i]);
            green += usize::from(cover[i] > BARE && !roofs[i]);
        }
        roof * 10 >= all && green * 5 < all
    };
    let strip: Vec<bool> = (0..N * N)
        .map(|i| soil(i) && !lot[i] && built_up(i))
        .collect();
    let mut seen = vec![false; N * N];
    let mut paved = Vec::new();
    for start in 0..N * N {
        if !soil(start) || std::mem::replace(&mut seen[start], true) {
            continue;
        }
        let mut patch = vec![start];
        let mut next = 0;
        while let Some(&i) = patch.get(next) {
            next += 1;
            for i in around(i, 1) {
                if soil(i) && !std::mem::replace(&mut seen[i], true) {
                    patch.push(i);
                }
            }
        }
        // Few roofs stand around a crossing, where strips meet.
        let strips = patch.iter().filter(|i| strip[**i]).count();
        let mostly = strips * 3 >= patch.len() * 2;
        paved.extend(patch.into_iter().filter(|&i| strip[i] || mostly && !lot[i]));
    }
    for i in paved {
        cover[i] = 0;
    }
}

/// Cells up to `reach` away, and the cell.
fn around(i: usize, reach: usize) -> impl Iterator<Item = usize> {
    let near = move |c: usize| c.saturating_sub(reach)..(c + reach + 1).min(N);
    near(i / N).flat_map(move |y| near(i % N).map(move |x| y * N + x))
}

/// Paves below crowns near shops, unless other ground around grows something.
fn pave_below_crowns(cover: &mut [u8], roofs: &[bool], shops: &[bool]) {
    let paved = |i: usize| {
        if cover[i] != CROWN || roofs[i] || !around(i, WALK).any(|i| shops[i]) {
            return false;
        }
        let known = || around(i, GREENERY).filter(|&i| !roofs[i] && cover[i] != CROWN);
        known().filter(|&i| cover[i] > 0).count() * 8 < known().count()
    };
    let paved: Vec<usize> = (0..N * N).filter(|&i| paved(i)).collect();
    for i in paved {
        cover[i] = 0;
    }
}

/// Continues the pavement around a building below the walls, where the survey
/// guesses.  Ground blends over a cell and a half, so slivers would show.
fn hide(cover: &mut [u8], roofs: &[bool]) {
    let mut roofs = roofs.to_vec();
    for _ in 0..2 {
        let edge: Vec<usize> = (0..N * N)
            .filter(|&i| {
                let mut open = around(i, 1).filter(|&i| !roofs[i]).peekable();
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
    fn arms_toward_the_curb_are_awnings_and_wings_are_not() {
        let shop = |wide: f32, deep: f32| {
            let (u, v) = (4.0 + wide, 10.0 + deep);
            [
                [0.0, 0.0],
                [20.0, 0.0],
                [20.0, 10.0],
                [u, 10.0],
                [u, v],
                [4.0, v],
                [4.0, 10.0],
                [0.0, 10.0],
            ]
        };
        assert_eq!(awning(&shop(1.5, 4.0)), Some(3));
        assert_eq!(awning(&shop(5.0, 4.0)), None);
        assert_eq!(awning(&shop(1.5, 1.0)), None);
        // A light well is as narrow, but turns inward.
        assert_eq!(awning(&shop(1.5, -4.0)), None);
    }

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

    #[test]
    fn strips_continue_past_the_last_building_but_not_into_a_lot() {
        let mut cover = vec![0; N * N];
        let mut roofs = vec![false; N * N];
        for y in 5..115 {
            cover[y * N + 10..][..2].fill(8);
            roofs[y * N + 12..][..6].fill(y < 105);
        }
        for y in 40..45 {
            cover[y * N + 5..][..5].fill(8);
        }
        pave(&mut cover, &roofs);
        let at = |x: usize, y: usize| cover[y * N + x];
        assert_eq!([at(11, 30), at(11, 114), at(7, 42)], [0, 0, 8]);
    }

    #[test]
    fn crowns_hide_pavement_beside_shops_and_lawn_beside_lawns() {
        let mut cover = vec![0; N * N];
        let mut roofs = vec![false; N * N];
        for y in 20..30 {
            for left in [10, 60] {
                cover[y * N + left..][..2].fill(CROWN);
                roofs[y * N + left + 2..][..6].fill(true);
            }
            cover[y * N + 56..][..4].fill(200);
        }
        cover[25 * N + 100] = CROWN;
        let shops = roofs.clone();
        pave_below_crowns(&mut cover, &roofs, &shops);
        assert_eq!([10, 60, 100].map(|x| cover[25 * N + x]), [0, CROWN, CROWN]);
    }
}
