//! Grass, shrubs, and weeds beside streets and tracks.

use std::collections::HashSet;

use glam::{IVec2, Quat, Vec2, Vec3};
use rtd_core::world::{AreaKind, Building, BuildingKind, COVER_CELLS, RoadClass};
use rtd_render::{Instance, Transform};
use rtd_world::surface::{Creek, Ground, Hit, Level, Sheet, creeks};

use super::Site;
use crate::buildings::district::{District, district};
use crate::kit::{Rng, contains, ring};
use crate::noise::value;
use crate::trees::undergrowth::{CRACK, Growth, PATCH, SHAPES};

/// How far from streets and tracks shrubs grow, and grass at full density.
const REACH: f32 = 70.0;
/// Squares from a curb within which land is tended.
const TENDED: i32 = 6;
/// Below this share, one shape per kind saves draws.
const VARIED: f32 = 0.3;
/// Plants on dry hills are grayer than beside city streets.
const DUSTY: Vec3 = Vec3::new(0.80, 0.86, 0.94);
/// Tall grass which feeds on the runoff of a mountain road is straw.
const STRAW: Vec3 = Vec3::new(0.93, 0.93, 0.90);

/// What a spot of open land grows.
#[derive(Clone, Copy)]
enum Plot {
    Lawn,
    /// Kept short.
    Verge,
    Wild,
}

fn country(s: &Site) -> bool {
    const TOWN: usize = 25;
    s.input.tile.buildings.len() < TOWN
}

/// Open hills, where lush ground is brush instead of lawn.
fn hills(s: &Site, p: Vec2) -> bool {
    district(p) == District::Foothills && country(s)
}

/// What grass needs to know about the land around a square.
#[derive(Clone, Copy)]
struct Land<'a> {
    creeks: &'a [Creek],
    paved: &'a Paved,
    /// Beside a country road without a curb, where few mow.
    rough: bool,
    /// Beside a freeway, where the state mows a strip and leaves the bank.
    bank: bool,
    /// Next to the pavement of a mountain road.
    edge: bool,
}

/// `wild` land has no lawns, and the survey takes the pale soil of a freeway's
/// `bank` for pavement.
fn plot(ground: Ground, cover: Option<f32>, wild: bool, bank: bool) -> Option<Plot> {
    use AreaKind::*;
    let Ground::Land(kind) = ground else {
        return None;
    };
    if matches!(
        kind,
        Some(Water | Parking | Plaza | Platform | Driveway | Construction)
    ) {
        return None;
    }
    let open = matches!(kind, None | Some(Grass | Scrub | Farmland | Forest));
    Some(match cover {
        Some(0.0) if bank && open => Plot::Wild,
        Some(0.0) => return None,
        _ if wild && open => Plot::Wild,
        // In town, bare soil was mostly a building site at the survey.
        Some(c) if c < 0.1 && !open => return None,
        Some(c) if c > 0.5 => Plot::Lawn,
        None if !open => return None,
        _ if matches!(
            kind,
            Some(Residential | Commercial | Park | Cemetery | Sport)
        ) =>
        {
            Plot::Verge
        }
        _ => Plot::Wild,
    })
}

/// Open land at a spot, unless the ground is steeper than `steep`, the height of
/// the normal, or a creek flows there.
fn look(s: &Site, land: Land, at: Vec2, near: f32, steep: f32) -> Option<(Hit, Plot)> {
    let planned = crate::landmarks::planned(at.as_dvec2()) || super::grounds::covers(at.as_dvec2());
    if planned
        || crate::stations::table_mesa::bare(at)
        || crate::stations::mccaslin::covers(at)
        || crate::stations::mccaslin_lots::bare(at)
        || crate::stations::mccaslin::bed(at.as_dvec2())
    {
        return None;
    }
    let hit = s.input.surface.at(at.as_dvec2(), near.into(), 6.0)?;
    let inside = at.as_dvec2() - s.input.tile.id.origin();
    let cover = s.input.tile.cover_at(inside.x as f32, inside.y as f32);
    let wild = land.rough || land.bank || hills(s, at);
    // The survey's cells reach over the road's edge, but not over a pullout.
    let open = |d: Vec2| {
        let (at, inside) = (at + d, inside.as_vec2() + d);
        let hit = s.input.surface.at(at.as_dvec2(), near.into(), 6.0);
        hit.is_some_and(|h| matches!(h.ground, Ground::Land(_)))
            && s.input.tile.cover_at(inside.x, inside.y) > Some(0.0)
    };
    let sides = [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y];
    let cover = if land.edge && cover == Some(0.0) && sides.iter().any(|&d| open(d * PATCH)) {
        None
    } else {
        cover
    };
    let plot = plot(hit.ground, cover, wild, land.bank)?;
    if hit.normal.z < steep {
        return None;
    }
    // The water overlaps the banks, and shrubs are up to 1 m from the middle to
    // the edge.
    let wet = |c: &Creek| {
        let reach = c.half + 2.0;
        c.p.iter()
            .any(|p| p.distance_squared(inside) < reach * reach)
    };
    (!land.creeks.iter().any(wet)).then_some((hit, plot))
}

/// Whether a building is near, for each square of grass.
fn yards(buildings: &[Building]) -> Vec<bool> {
    const YARD: f32 = 40.0;
    let mut near = vec![false; COVER_CELLS * COVER_CELLS];
    for b in buildings {
        let corners = || b.footprint.outer.iter().map(|&p| Vec2::from(p));
        let low = corners().fold(Vec2::MAX, Vec2::min) - YARD;
        let high = corners().fold(Vec2::MIN, Vec2::max) + YARD;
        let cell = |v: f32| ((v / PATCH).max(0.0) as usize).min(COVER_CELLS);
        for y in cell(low.y)..cell(high.y) {
            near[y * COVER_CELLS..][cell(low.x)..cell(high.x)].fill(true);
        }
    }
    near
}

struct Paved {
    /// Whether the middle of each cell is paved.
    cells: Vec<bool>,
    /// Whether a curb is near, for each square of grass.
    curbs: Vec<bool>,
}

impl Paved {
    /// Cells per meter.
    const FINE: f32 = 2.0;
    const SIDE: usize = COVER_CELLS * (PATCH * Self::FINE) as usize;

    fn new(sheets: &[Sheet]) -> Self {
        let mut cells = vec![false; Self::SIDE * Self::SIDE];
        let mut curbs = vec![false; COVER_CELLS * COVER_CELLS];
        let mut seen = HashSet::new();
        // First cell whose middle lies beyond `v`.
        let cell = |v: f32| ((v + 0.5).max(0.0) as usize).min(Self::SIDE);
        for sheet in sheets.iter().filter(|s| s.level == Level::Base) {
            for t in &sheet.triangles {
                if matches!(t.ground, Ground::Land(_)) {
                    continue;
                }
                if t.ground == Ground::CurbFace {
                    let p = sheet.positions[t.v[0] as usize].truncate();
                    let c = (p / PATCH).floor().as_ivec2();
                    if seen.insert(c) {
                        let end = COVER_CELLS as i32;
                        let low = (c - TENDED).clamp(IVec2::ZERO, IVec2::splat(end));
                        let high = (c + TENDED + 1).clamp(IVec2::ZERO, IVec2::splat(end));
                        for y in low.y..high.y {
                            let row = y as usize * COVER_CELLS;
                            curbs[row + low.x as usize..row + high.x as usize].fill(true);
                        }
                    }
                }
                let p =
                    t.v.map(|v| sheet.positions[v as usize].truncate() * Self::FINE);
                let low = p[0].min(p[1]).min(p[2]).y;
                let high = p[0].max(p[1]).max(p[2]).y;
                for y in cell(low)..cell(high) {
                    let middle = y as f32 + 0.5;
                    let mut span = [f32::MAX, f32::MIN];
                    for (a, b) in [(p[0], p[1]), (p[1], p[2]), (p[2], p[0])] {
                        if (a.y <= middle) != (b.y <= middle) {
                            let x = a.x + (b.x - a.x) * (middle - a.y) / (b.y - a.y);
                            span = [span[0].min(x), span[1].max(x)];
                        }
                    }
                    if span[0] < span[1] {
                        let row = y * Self::SIDE;
                        cells[row + cell(span[0])..row + cell(span[1])].fill(true);
                    }
                }
            }
        }
        Self { cells, curbs }
    }

    /// Whether pavement lies in the square around `p`, meters from the tile's
    /// southwest corner.
    fn within(&self, p: Vec2, side: f32) -> bool {
        let low = ((p - side / 2.0) * Self::FINE + 0.5).as_ivec2();
        let high = low + (side * Self::FINE) as i32;
        let range = |a: i32, b: i32| a.max(0) as usize..(b.max(0) as usize).min(Self::SIDE);
        range(low.y, high.y)
            .any(|y| self.cells[y * Self::SIDE..][range(low.x, high.x)].contains(&true))
    }
}

/// Sets grass on a square with a side of `side` meters, and returns whether the
/// whole square is open land.  `curb` is the distance to the nearest pavement.
fn grass(s: &mut Site, land: Land, at: Vec2, near: f32, side: f32, curb: f32) -> bool {
    let inside = (at.as_dvec2() - s.input.tile.id.origin()).as_vec2();
    // Beside mountain roads, clumps hang over the gravel.
    let [clear, spread] = if land.edge { [0.4, 0.2] } else { [1.0, 0.43] };
    if land.paved.within(inside, side * clear) {
        return false;
    }
    // Rock shows on the banks beside mountain roads.
    let steep = if curb < 24.0 && hills(s, at) {
        0.86
    } else {
        0.7
    };
    let Some((center, plot)) = look(s, land, at, near, steep) else {
        return false;
    };
    let mut r = Rng::at(at.x, at.y);
    let (kind, tall, light) = match plot {
        Plot::Lawn => (Growth::Lawn, r.range(0.8, 1.1), 1.0),
        Plot::Verge => (Growth::Lawn, r.range(1.0, 1.4), 1.0),
        Plot::Wild => {
            // Sparse where the survey shows soil.
            let lush = s.input.tile.cover_at(inside.x, inside.y).unwrap_or(1.0);
            let thick = if hills(s, at) {
                // Runoff from the road feeds the tall grass.
                let thick = (value(at.as_dvec2(), 17.0, 43) * 2.4 - 0.4) * (1.0 - curb / 30.0);
                thick.max(1.2 - curb / 14.0)
            } else {
                // From above, dry grass beside a road looks like soil.
                let least = match value(at.as_dvec2(), 17.0, 43) {
                    _ if land.bank => 1.0,
                    v if land.rough => 0.35 + 0.65 * v,
                    _ => 0.0,
                };
                (lush * 3.0).max(least)
            };
            if !r.chance(thick) {
                return true;
            }
            let ramp = |a: f32, b: f32| ((curb - a) / (b - a)).clamp(0.0, 1.0);
            // Mowers keep to the roadside, but miss the strip between a country
            // road and the field.
            let left = if hills(s, at) {
                1.0
            } else if land.rough {
                0.7 + 1.1 * ramp(1.0, 2.5) * (1.0 - ramp(9.0, 14.0))
            } else if land.bank {
                0.6 + 0.8 * ramp(4.5, 6.5)
            } else {
                1.0 - 0.45 * (1.0 - ramp(2.0, 8.0))
            };
            let tall = 0.45 + 0.75 * value(at.as_dvec2(), 21.0, 41);
            // Short grass shows more of its shaded roots.
            (Growth::Prairie, tall * left, 0.55 + 0.45 * left.min(1.0))
        }
    };
    let n = center.normal;
    let rough = match plot {
        Plot::Wild => 0.25,
        _ => 0.12,
    };
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let d = Vec2::new(x, y) * side * spread;
        let Some((hit, _)) = look(s, land, at + d, near, steep) else {
            return false;
        };
        let plane = center.z as f32 - n.truncate().dot(d) / n.z;
        if (hit.z as f32 - plane).abs() > rough {
            return false;
        }
    }
    let quarter = r.below(4) as f32 * std::f32::consts::FRAC_PI_2;
    // Clumps are round, and lawns are square.
    let any = r.range(0.0, std::f32::consts::TAU);
    let yaw = if kind == Growth::Prairie {
        any
    } else {
        quarter
    };
    let turn = Quat::from_rotation_arc(Vec3::Z, n) * Quat::from_rotation_z(yaw);
    let k = side / PATCH;
    let scale = Vec3::new(k, k, tall);
    let v = light * r.range(0.92, 1.06);
    let tint = match plot {
        Plot::Verge => [v * 1.18, v * 1.02, v],
        Plot::Wild if hills(s, at) => {
            let far = ((curb - 6.0) / 10.0).clamp(0.0, 1.0);
            (STRAW.lerp(DUSTY, far) * v).to_array()
        }
        // Runoff keeps the edge green.
        Plot::Wild if (land.rough || land.bank) && curb < 1.6 => [v * 0.84, v, v * 0.7],
        _ => [v; 3],
    };
    place(s, kind, at.extend(center.z as f32), turn, scale, tint);
    true
}

/// Sets scrub on a square of a hillside.
fn scrub(s: &mut Site, land: Land, at: Vec2, near: f32) {
    let inside = (at.as_dvec2() - s.input.tile.id.origin()).as_vec2();
    if land.paved.within(inside, PATCH) {
        return;
    }
    let Some((middle, Plot::Wild)) = look(s, land, at, near, 0.6) else {
        return;
    };
    let mut r = Rng::at(at.x, at.y);
    let n = middle.normal;
    // Plants hover or sink where the ground bends.
    for d in [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y].map(|d| d * PATCH * 0.45) {
        let Some((hit, _)) = look(s, land, at + d, near, 0.5) else {
            return;
        };
        let plane = middle.z as f32 - n.truncate().dot(d) / n.z;
        if (hit.z as f32 - plane).abs() > 0.4 {
            return;
        }
    }
    let turn = Quat::from_rotation_z(r.range(0.0, std::f32::consts::TAU));
    let turn = Quat::from_rotation_arc(Vec3::Z, n) * turn;
    let scale = Vec3::new(1.0, 1.0, r.range(0.8, 1.2));
    let v = r.range(0.88, 1.08);
    place(
        s,
        Growth::Scrub,
        at.extend(middle.z as f32),
        turn,
        scale,
        [v; 3],
    );
}

fn place(s: &mut Site, kind: Growth, at: Vec3, turn: Quat, scale: Vec3, tint: [f32; 3]) {
    let mut r = Rng::at(at.x, at.y);
    let shapes = if s.lib.undergrowth < VARIED {
        1
    } else {
        SHAPES
    };
    let mesh = s.lib.growth.mesh(kind, r.below(shapes));
    let mut t = Transform::new(at.as_dvec3(), turn);
    t.scale = scale;
    let mut i = Instance::new(mesh, t);
    // The seed changes the brightness, and neighbors in a field match.
    i.seed = match kind {
        Growth::Lawn | Growth::Prairie | Growth::Scrub => 0.0,
        _ => r.unit(),
    };
    i.tint = tint;
    // The core of a hedge casts the shadow.
    i.cast_shadows = !matches!(
        kind,
        Growth::Lawn
            | Growth::Prairie
            | Growth::Weeds
            | Growth::Scrub
            | Growth::Hedge
            | Growth::Privet
    );
    s.out.instances.push(i);
}

/// Sets a plant of a bed.
pub(super) fn sprout(s: &mut Site, kind: Growth, at: Vec3, size: f32) {
    let mut r = Rng::at(at.x, at.y);
    let turn = Quat::from_rotation_z(r.range(0.0, std::f32::consts::TAU));
    let scale = Vec3::splat(size) * r.range(0.85, 1.1);
    let tint = [r.range(0.88, 1.06); 3];
    place(s, kind, at - Vec3::Z * 0.04, turn, scale, tint);
}

fn shrub(s: &mut Site, kind: Growth, at: Vec2, near: f32, size: f32) {
    let mut r = Rng::at(at.x, at.y);
    let z = s.ground(at, near) - 0.04;
    let turn = Quat::from_rotation_z(r.range(0.0, std::f32::consts::TAU));
    let wide = size * r.range(0.8, 1.25);
    let scale = Vec3::new(wide, wide, size * r.range(0.8, 1.15));
    let mut tint = Vec3::splat(r.range(0.85, 1.08));
    if kind == Growth::Brush && hills(s, at) {
        tint *= DUSTY;
    }
    place(s, kind, at.extend(z), turn, scale, tint.to_array());
}

/// Plants a hedge about `high` meters tall along a path in the tile.
pub(super) fn hedge(s: &mut Site, kind: Growth, path: &[Vec3], high: f32) {
    let origin = s.origin.as_vec3();
    for w in path.windows(2) {
        let d = w[1] - w[0];
        let len = d.truncate().length();
        let Some(dir) = d.truncate().try_normalize() else {
            continue;
        };
        let n = len.round().max(1.0);
        for i in 0..n as usize {
            let at = origin + w[0] + d * ((i as f32 + 0.5) / n);
            let mut r = Rng::at(at.x, at.y);
            let tall = high * (0.88 + 0.2 * value(at.truncate().as_dvec2(), 3.0, 104));
            let scale = Vec3::new(
                len / n * 1.04,
                r.range(0.9, 1.1),
                tall * r.range(0.96, 1.04),
            );
            let turn = r.pick(&[0.0, std::f32::consts::PI]) + r.range(-0.06, 0.06);
            let turn = Quat::from_rotation_z(dir.to_angle() + turn);
            let at = at + (dir.perp() * r.range(-0.05, 0.05)).extend(0.0);
            let v = r.range(0.85, 1.1);
            // Some plants have died, and brown spots spread to their neighbors.
            let sick = value(at.truncate().as_dvec2(), 2.5, 105) > 0.74;
            let tint = if kind == Growth::Hedge && sick {
                [2.0 * v, 0.95 * v, 1.1 * v]
            } else {
                [v; 3]
            };
            place(s, kind, at, turn, scale, tint);
        }
    }
    let last = path.len() - 1;
    for (end, next) in [(path[0], path[1]), (path[last], path[last - 1])] {
        let Some(dir) = (next - end).truncate().try_normalize() else {
            continue;
        };
        let at = origin + end + (dir * 0.14).extend(0.0);
        let tall = high * (0.88 + 0.2 * value(at.truncate().as_dvec2(), 3.0, 104));
        let turn = Quat::from_rotation_z(dir.perp().to_angle());
        place(s, kind, at, turn, Vec3::new(0.7, 0.35, tall), [0.95; 3]);
    }
}

pub(super) fn build(s: &mut Site) {
    let share = s.lib.undergrowth;
    if share <= 0.0 || !s.fine {
        return;
    }
    let reach = REACH * share;
    let origin = s.input.tile.id.origin().as_vec2();
    let streams = creeks(s.input.tile, None);
    let paved = Paved::new(&s.input.surface.sheets);
    let yards = yards(&s.input.tile.buildings);
    for i in 0..COVER_CELLS * COVER_CELLS {
        let (x, y) = (i % COVER_CELLS, i / COVER_CELLS);
        let at = origin + (Vec2::new(x as f32, y as f32) + 0.5) * PATCH;
        // The widest streets are 20 m from the middle to the curb.
        let street = s.streets.nearest(at, REACH + 20.0, |_| true);
        let curb = street.as_ref().map_or(REACH, |h| h.curb());
        if curb >= REACH && s.streets.tracks(at, REACH).is_empty() {
            continue;
        }
        let wild = hills(s, at);
        let bank = wild && curb < 24.0;
        // Every spot of this square lies within 4 m of the middle.
        let middle = (at - origin).as_dvec2();
        let wet = |c: &Creek| c.p.iter().any(|p| p.distance(middle) < c.half + 6.0);
        let creeks = if streams.iter().any(wet) {
            &streams[..]
        } else {
            &[]
        };
        let class = street.as_ref().map(|h| h.class);
        let freeway = class == Some(RoadClass::Motorway);
        // Past the edge of town, houses stand back from the main roads.
        let open = country(s) || !yards[i] && class.is_some_and(|c| c < RoadClass::Residential);
        let land = Land {
            creeks,
            paved: &paved,
            rough: !paved.curbs[i] && open && !freeway && curb < 24.0,
            bank: !paved.curbs[i] && !wild && freeway,
            edge: wild && curb < 4.5,
        };
        let sown = wild || curb < reach || !s.streets.tracks(at, reach).is_empty();
        let near = crate::buildings::terrain(s.input.tile, at);
        let mut r = Rng::new(i as u64 ^ (at.x.to_bits() as u64) << 20);
        let spot = at + Vec2::new(r.range(-1.6, 1.6), r.range(-1.6, 1.6));
        // Finding the ground is slow, so roll first.
        if curb >= 3.0 {
            // Weeds come in drifts.
            let drift = value(at.as_dvec2(), 34.0, 42) > 0.6;
            let (chance, size) = match (wild, drift) {
                (true, true) => (0.7, r.range(0.7, 1.6)),
                (true, false) => (0.2, r.range(0.5, 1.2)),
                (false, true) => (0.4, r.range(0.5, 1.1)),
                (false, false) => (0.05, r.range(0.5, 1.1)),
            };
            // Small shrubs alone find a hold on rock.
            let steep = if bank && size > 0.8 { 0.82 } else { 0.5 };
            if r.chance(chance) && matches!(look(s, land, spot, near, steep), Some((_, Plot::Wild)))
            {
                // Junipers and mahogany keep off the shoulder.
                let kind = match wild && curb > 8.0 && r.chance(0.4) {
                    true => Growth::Juniper,
                    false => Growth::Brush,
                };
                shrub(s, kind, spot, near, size);
            }
        }
        if wild && curb >= 2.5 && r.chance(1.1 - 0.4 * curb / REACH) {
            scrub(s, land, at, near);
        }
        // Stones lie up to 3 m from the middle.
        let roll = r.unit();
        if wild
            && curb >= 5.0
            && roll < 0.3
            && let Some((hit, Plot::Wild)) = look(s, land, at, near, if bank { 0.8 } else { 0.5 })
            && (hit.normal.z < 0.85 || roll < 0.1)
        {
            let turn = Quat::from_rotation_arc(Vec3::Z, hit.normal);
            let turn = turn * Quat::from_rotation_z(r.range(0.0, std::f32::consts::TAU));
            let size = Vec3::splat(r.range(0.6, 1.5));
            place(
                s,
                Growth::Stones,
                at.extend(hit.z as f32),
                turn,
                size,
                [1.0; 3],
            );
        }
        if sown && !grass(s, land, at, near, PATCH, curb) {
            for k in 0..4 {
                let d = Vec2::new((k % 2) as f32 - 0.5, (k / 2) as f32 - 0.5) * PATCH / 2.0;
                grass(s, land, at + d, near, PATCH / 2.0, curb);
            }
        }
        if curb < 8.0
            && let Some(hit) = s.input.surface.at(spot.as_dvec2(), near.into(), 6.0)
            && hit.ground == (Ground::Median { planted: true })
        {
            // One kind fills a bed.
            let bed = hit.edge.map_or(0, |e| e.0);
            let (kind, size) = match bed % 2 {
                0 => (Growth::Juniper, 0.65),
                _ => (Growth::Reed, 0.7),
            };
            shrub(s, kind, spot, hit.z as f32, size);
        }
    }
    foundations(s);
    weeds(s);
}

/// Weeds in the joints where walks and roads meet paved lots, and at the foot of
/// walls on lots.
fn weeds(s: &mut Site) {
    let input = s.input;
    let origin = input.tile.id.origin().as_vec2().extend(0.0);
    let paved = |g: Ground| {
        matches!(
            g,
            Ground::Sidewalk | Ground::Road(_) | Ground::Land(Some(AreaKind::Parking))
        )
    };
    // The walls of a hall above cross the platforms below.
    let platforms = (input.tile.areas.iter()).filter(|a| a.kind == AreaKind::Platform);
    let decks: Vec<_> = platforms.map(|a| ring(&a.shape.outer)).collect();
    for sheet in &input.surface.sheets {
        if sheet.level != Level::Base {
            continue;
        }
        // Kinds of ground have separate vertices at the same places.
        let place = |v: u32| (sheet.positions[v as usize] * 100.0).round().as_ivec3();
        let sides = |v: [u32; 3]| [[v[0], v[1]], [v[1], v[2]], [v[2], v[0]]];
        // Most pavement is far from a lot, and skipping those squares is faster
        // than looking up each edge.
        let square = |a: Vec2, b: Vec2| {
            let q = ((a + b) / (2.0 * PATCH)).as_ivec2();
            let q = q.clamp(IVec2::ZERO, IVec2::splat(COVER_CELLS as i32 - 1));
            q.y as usize * COVER_CELLS + q.x as usize
        };
        let mut near = vec![false; COVER_CELLS * COVER_CELLS];
        let mut lots = HashSet::new();
        for t in &sheet.triangles {
            if paved(t.ground) || !matches!(t.ground, Ground::Land(_)) {
                continue;
            }
            for [i, j] in sides(t.v) {
                let [a, b] = [i, j].map(|v| sheet.positions[v as usize].truncate());
                // Triangles run counterclockwise.
                let p = (a + b) / 2.0 + (b - a).perp().normalize_or_zero() * 0.8;
                // Grass covers the joint elsewhere.
                if input.tile.cover_at(p.x, p.y) == Some(0.0) {
                    lots.insert((place(i), place(j)));
                    near[square(a, b)] = true;
                }
            }
        }
        if lots.is_empty() {
            continue;
        }
        for t in sheet.triangles.iter().filter(|t| paved(t.ground)) {
            for [i, j] in sides(t.v) {
                let [a, b] = [i, j].map(|v| sheet.positions[v as usize]);
                if near[square(a.truncate(), b.truncate())] && lots.contains(&(place(j), place(i)))
                {
                    row(s, &decks, a + origin, b + origin, 0.65);
                }
            }
        }
    }
    for b in &input.tile.buildings {
        if matches!(b.kind, BuildingKind::House | BuildingKind::Apartments) {
            continue;
        }
        let p: Vec<Vec2> = b.footprint.outer.iter().map(|&p| p.into()).collect();
        for (i, &a) in p.iter().enumerate() {
            let d = p[(i + 1) % p.len()] - a;
            let out = -d.normalize_or_zero().perp();
            let middle = a + d / 2.0;
            let Some(street) = s.streets.front(middle, 40.0) else {
                continue;
            };
            // Owners sweep the front.
            if out.dot((street.point - middle).normalize_or_zero()) > 0.6 {
                continue;
            }
            let near = crate::buildings::terrain(input.tile, middle);
            let foot = |q: Vec2| {
                let hit = input
                    .surface
                    .at((q + out * 0.1).as_dvec2(), near.into(), 6.0)?;
                matches!(hit.ground, Ground::Land(_)).then(|| (q + out * 0.06).extend(hit.z as f32))
            };
            if let (Some(a), Some(b)) = (foot(a + d * 0.02), foot(a + d * 0.98)) {
                row(s, &decks, a, b, 0.35);
            }
        }
    }
}

/// Weeds along a joint from `a` to `b`, in drifts which cover up to `share` of
/// the length.
fn row(s: &mut Site, decks: &[Vec<Vec2>], a: Vec3, b: Vec3, share: f32) {
    let d = b - a;
    let mut r = Rng::at((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let n = (d.length() / CRACK + r.unit()) as usize;
    // Blades reach through the walls of a bus hall.
    let side = (d.truncate().perp().normalize_or_zero() * 0.3).extend(0.0);
    let hall = |p: Vec3| [p - side, p + side].map(crate::stations::sky) != [None; 2];
    for i in 0..n {
        let at = a + d * (i as f32 + 0.5) / n as f32;
        let thick = (value(at.truncate().as_dvec2(), 11.0, 44) * 2.6 - 1.0).min(share);
        let thick = match district(at.truncate()) {
            District::Downtown | District::LoDo | District::UnionStation => 0.3 * thick,
            _ => thick,
        };
        if !r.chance(thick)
            || s.streets.front(at.truncate(), 40.0).is_none()
            || super::grounds::covers(at.truncate().as_dvec2())
            || hall(at)
            || decks.iter().any(|d| contains(d, at.truncate()))
        {
            continue;
        }
        // The shortest arc to a joint which runs west may roll the weeds over.
        let slope = d.z.atan2(d.truncate().length());
        let along = Quat::from_rotation_z(d.y.atan2(d.x)) * Quat::from_rotation_y(-slope);
        let k = r.range(0.7, 1.3);
        let v = r.range(0.85, 1.08);
        place(s, Growth::Weeds, at, along, Vec3::new(1.0, k, k), [v; 3]);
    }
}

/// Shrubs along the walls of homes near the street.
fn foundations(s: &mut Site) {
    let tile = s.input.tile;
    for b in &tile.buildings {
        if !matches!(b.kind, BuildingKind::House | BuildingKind::Apartments) {
            continue;
        }
        let p: Vec<Vec2> = b.footprint.outer.iter().map(|&p| p.into()).collect();
        let mut r = Rng::at(p[0].x, p[0].y);
        // Some yards have no shrubs.
        let planted = r.range(-0.15, 0.8);
        for (i, &a) in p.iter().enumerate() {
            let d = p[(i + 1) % p.len()] - a;
            let (len, d) = (d.length(), d.normalize_or_zero());
            if len < 3.0 || planted <= 0.0 {
                continue;
            }
            let out = -d.perp();
            let Some(street) = s.streets.nearest(a + d * len / 2.0, 45.0, |_| true) else {
                continue;
            };
            // Doors and porches take the middle of the front.
            let front = out.dot((street.point - a).normalize_or_zero()) > 0.6;
            let n = (len / 1.7) as usize;
            for k in 0..n {
                let u = (k as f32 + 0.5) / n as f32;
                if !r.chance(planted) || front && (u - 0.5).abs() < 0.32 {
                    continue;
                }
                let at = a + d * len * u + out * r.range(0.9, 1.2);
                let near = crate::buildings::terrain(tile, at);
                // The survey counts a yard's edge as part of the roof.
                let open = |q: Vec2| {
                    let hit = s.input.surface.at(q.as_dvec2(), near.into(), 6.0);
                    hit.is_some_and(|h| plot(h.ground, Some(1.0), false, false).is_some())
                };
                if !open(at) || !open(at + out * 0.7) {
                    continue;
                }
                let (kind, size) = match r.below(3) {
                    0 => (Growth::Brush, r.range(0.55, 0.95)),
                    _ => (Growth::Juniper, r.range(0.5, 0.75)),
                };
                shrub(s, kind, at, near, size);
            }
        }
    }
}
