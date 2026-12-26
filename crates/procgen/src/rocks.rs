//! Rock cuts beside mountain roads, and beds of creeks and drains.

use glam::{Affine3A, DVec2, Quat, Vec2, Vec3, Vec4};
use rtd_core::geo::{TILE_SIZE, project, unproject};
use rtd_core::world::{EdgeIx, Tile};
use rtd_render::MeshData;
use rtd_world::surface::ribbon::{self, Ribbon, street};
use rtd_world::surface::{CREEK_DEPTH, Creek, Ground, SurfaceBuilder, Triangle, creeks};

use crate::chunks::{Chunks, LEVELS};
use crate::cliffs::{Cliffs, smear};
use crate::drape::{Corner, Drape};
use crate::facades::Detail;
use crate::kit::{Builder, Color, Skin, rgb};
use crate::noise::{Dice, hash, unit, value};
use crate::paint::GroundMaterials;
use crate::props::canyon;
use crate::{Placed, TileInput, fracture};

pub const REACH: [f32; LEVELS] = [90.0, 300.0, 1600.0];
/// From the pavement to the foot of a cut, and to the slope above.
const FOOT: f64 = 1.9;
const SLOPE: f64 = 8.0;
/// Beyond this, slopes keep the terrain's shape.
const FAR: f64 = 9.0;
/// Along the road, at the finest level.
const STEP: f64 = 0.8;
const TALLEST: f32 = 13.0;
/// Longitude of the foothills' edge.  Roads farther east cut through soil.
const FOOTHILLS: f64 = -105.24;

/// Boulders worn by water.
const GRANITE: [Color; 4] = [rgb(0xb4afa9), rgb(0xa19e9b), rgb(0xb8a89c), rgb(0x8b8a8a)];
/// Tints of broken pieces on the cliffs' texture.
const FRESH: [[u8; 3]; 4] = [
    [240, 237, 232],
    [222, 221, 220],
    [242, 226, 204],
    [204, 203, 200],
];

pub fn build(
    input: &TileInput,
    b: &SurfaceBuilder,
    ground: &Drape,
    cliffs: Option<&Cliffs>,
    m: &GroundMaterials,
    finest: Detail,
) -> Vec<Placed> {
    let origin = input.tile.id.origin();
    let mut chunks = Chunks::new(finest);
    let mountain = unproject(origin).1 < FOOTHILLS;
    let rocky = mountain && !input.surface.surveyed;
    for e in b.edges_within(origin - 8.0, origin + 520.0) {
        if !rocky {
            break;
        }
        let edge = &b.roads.edges[e.ix()];
        if b.part(e) != 0 || !street(edge.class) {
            continue;
        }
        let drift = b.drift(e);
        if drift.curbed {
            continue;
        }
        let r = Ribbon::new(&b.roads, e, origin, &drift, |_| false);
        for side in [1.0, -1.0] {
            cut(&mut chunks, b, &r, side, ground, m);
        }
    }
    for foot in canyon::WALLS {
        wall(&mut chunks, foot, origin, ground, m);
    }
    if rocky || cliffs.is_some() {
        crags(&mut chunks, origin, cliffs, ground, m);
    }
    if let Some(cliffs) = cliffs {
        let boulders = Boulders::new(m);
        fallen(&mut chunks, origin, cliffs, ground, &boulders);
        talus(&mut chunks, origin, cliffs, ground, &boulders);
    }
    for (i, c) in streams(input, ground).iter().enumerate() {
        let seed = hash(origin.x as i64, origin.y as i64, i as u64);
        if mountain {
            creek(&mut chunks, c, seed, ground, m);
        } else if !c.dry {
            rill(&mut chunks, c, m);
        }
    }
    chunks.finish(origin, true, REACH, m)
}

fn streams(input: &TileInput, ground: &Drape) -> Vec<Creek> {
    // Surveyed land holds the bed, which lies below the water.
    let bed = |p: DVec2| land(ground, p).map_or(f64::MAX, |z| f64::from(z) + CREEK_DEPTH);
    let height: Option<&dyn Fn(DVec2) -> f64> = input.surface.surveyed.then_some(&bed);
    creeks(input.tile, height)
}

/// Shelves of snowy ice along the banks of mountain creeks, which close over the
/// slow stretches.
pub fn ice(chunks: &mut Chunks, input: &TileInput, ground: &Drape, m: &GroundMaterials) {
    if !input.surface.surveyed {
        return;
    }
    let origin = input.tile.id.origin();
    for c in streams(input, ground) {
        let half = c.half as f32;
        // The bank, the edge above the water, and the edge below.
        let rows = |i: usize, side: f32| {
            let at = origin + c.p[i];
            let slow = 0.6 * value(at, 38.0, 91) + 0.4 * value(at, 7.0, 92 + (side > 0.0) as u64);
            let open = (0.95 - 1.5 * (slow - 0.28)).clamp(0.0, 0.92);
            [(1.35, 0.10), (open, 0.05), (open, -0.14)].map(|(o, up)| {
                let p = c.p[i].as_vec2() + c.n[i].as_vec2() * (side * o * half);
                p.extend(c.z[i] as f32 - 0.12 + up)
            })
        };
        for (i, &p) in c.p.iter().enumerate().take(c.p.len() - 1) {
            if !inside(p) {
                continue;
            }
            chunks.all(p.as_vec2(), |out, _| {
                for side in [1.0, -1.0] {
                    let (a, b) = (rows(i, side), rows(i + 1, side));
                    for (k, tint) in [(0, [240, 244, 250, 255]), (1, [150, 178, 192, 255])] {
                        let q = [a[k], b[k], b[k + 1], a[k + 1]];
                        // Rows run toward the water.
                        let q = if side < 0.0 {
                            q
                        } else {
                            [q[1], q[0], q[3], q[2]]
                        };
                        let n = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or(Vec3::Z);
                        let v = q.map(|p| {
                            let v = out.vertex(p, n, p.truncate());
                            out.colors[v as usize] = tint;
                            v
                        });
                        out.triangles(m.bank, &[v[0], v[1], v[2], v[0], v[2], v[3]]);
                    }
                }
            });
        }
    }
}

fn inside(p: DVec2) -> bool {
    p.cmpge(DVec2::ZERO).all() && p.cmplt(DVec2::splat(512.0)).all()
}

/// Height of open land; `None` on anything built.
fn land(ground: &Drape, p: DVec2) -> Option<f32> {
    let q = p.as_vec2().clamp(Vec2::ZERO, Vec2::splat(511.99));
    ground
        .ground(q)
        .and_then(|(z, g)| matches!(g, Ground::Land(_)).then_some(z))
}

/// Section of a cut at one point along the road.
struct Column {
    foot: Vec3,
    /// Away from the road.
    out: Vec2,
    height: f32,
    /// Where the slope above meets the top of the rock.
    back: Vec3,
}

impl Column {
    /// Rock `height` meters tall at a foot on land at `z`.
    fn new(foot: DVec2, z: f32, out: DVec2, height: f32, ground: &Drape) -> Self {
        let top = z + height;
        let behind = SLOPE + 6.0;
        let mut back = foot + out * SLOPE;
        let mut o = 0.8;
        while o < behind {
            if land(ground, foot + out * o).is_some_and(|z| z > top - 0.15) {
                back = foot + out * (o + 0.4);
                break;
            }
            o += 0.7;
        }
        Self {
            foot: foot.as_vec2().extend(z - 0.25),
            out: out.as_vec2(),
            height,
            back: back.as_vec2().extend(top - 0.35),
        }
    }
}

/// Columns of rock along one side of a line.
struct Line {
    columns: Vec<Option<Column>>,
    /// Meters between columns.
    pitch: f64,
    /// 1 where the rock stands on the left, and -1 on the right.
    side: f64,
    /// Whether other rock carries on at the start and at the end.
    joins: [bool; 2],
    /// Meters which the steepest rock leans back per meter of height.
    lean: f32,
    salt: u64,
}

fn column(r: &Ribbon, s: f64, side: f64, ground: &Drape) -> Option<Column> {
    let i = r.s.partition_point(|&x| x <= s).clamp(1, r.s.len() - 1);
    let t = (s - r.s[i - 1]) / (r.s[i] - r.s[i - 1]).max(1e-6);
    let p = r.p[i - 1].lerp(r.p[i], t);
    if !inside(p) {
        return None;
    }
    let n = r.n[i - 1].lerp(r.n[i], t).normalize_or(r.n[i]) * side;
    let half = r.half[i - 1] + (r.half[i] - r.half[i - 1]) * t;
    let at = |o: f64| p + n * (half + o);
    let road = land(ground, at(FOOT))?;
    // Terrain data rounds cliffs off, so start the rock before the slope.
    let mut toe = FOOT;
    while land(ground, at(toe + 4.5))? < road + 2.4 {
        toe += 0.5;
        if toe > FAR {
            return None;
        }
    }
    let foot = land(ground, at(toe))?;
    let rise = land(ground, at(toe + SLOPE - FOOT))? - foot;
    let step = |t: f32| t.clamp(0.0, 1.0).powi(2) * (3.0 - 2.0 * t.clamp(0.0, 1.0));
    // Earth slopes break up the rock.
    let world = p + n * 40.0;
    let bare = step((value(world, 55.0, 31) - 0.22) / 0.2 + (rise - 5.0).max(0.0) / 3.0);
    let rough = 0.7 + 0.6 * value(world, 7.0, 32);
    // Rock above the slope behind would cast a shadow uphill.
    let height = rise * step((rise - 1.6) / 2.2) * bare * rough.min(1.0);
    let height = height.min(TALLEST);
    Some(Column::new(at(toe), foot, n, height, ground))
}

/// Columns every [`STEP`] along a line, and the exact distance between them.
fn steps(len: f64) -> (usize, f64) {
    let count = (len / STEP).round().max(1.0) as usize;
    (count, len / count as f64)
}

/// A wall of blasted rock on the right of a line of surveyed feet.
fn wall(
    chunks: &mut Chunks,
    foot: &[(f64, f64, f32)],
    origin: DVec2,
    ground: &Drape,
    m: &GroundMaterials,
) {
    let feet: Vec<(DVec2, f32)> = foot
        .iter()
        .map(|&(lat, lon, height)| (project(lat, lon) - origin, height))
        .collect();
    if !feet.iter().any(|f| inside(f.0)) {
        return;
    }
    let mut s = vec![0.0];
    for w in feet.windows(2) {
        s.push(s[s.len() - 1] + w[0].0.distance(w[1].0));
    }
    let last = feet.len() - 1;
    let out = |i: usize| {
        let d = feet[(i + 1).min(last)].0 - feet[i.saturating_sub(1)].0;
        -d.normalize_or_zero().perp()
    };
    let (count, pitch) = steps(s[last]);
    let at = |i: usize| {
        let along = i as f64 * pitch;
        let k = s.partition_point(|&x| x <= along).clamp(1, last);
        (k, (along - s[k - 1]) / (s[k] - s[k - 1]))
    };
    let place = |i: usize| {
        let (k, t) = at(i);
        feet[k - 1].0.lerp(feet[k].0, t)
    };
    let columns = (0..=count)
        .map(|i| {
            let (k, t) = at(i);
            let p = place(i);
            let n = out(k - 1).lerp(out(k), t).normalize_or(out(k));
            let height = feet[k - 1].1 + (feet[k].1 - feet[k - 1].1) * t as f32;
            let z = inside(p).then(|| land(ground, p)).flatten()?;
            Some(Column::new(p, z, n, height, ground))
        })
        .collect();
    let line = Line {
        columns,
        pitch,
        side: -1.0,
        joins: [false; 2],
        lean: 0.5,
        salt: hash(foot.len() as i64, count as i64, 119),
    };
    line.build(chunks, place, ground, m);
}

/// Face of blasted rock along one side of a road.
fn cut(
    chunks: &mut Chunks,
    b: &SurfaceBuilder,
    r: &Ribbon,
    side: f64,
    ground: &Drape,
    m: &GroundMaterials,
) {
    let (count, pitch) = steps(r.len());
    let columns = (0..=count)
        .map(|i| column(r, i as f64 * pitch, side, ground))
        .collect();
    // At a node, the next edge carries on.
    let next = |node| {
        ribbon::continuation(&b.roads, EdgeIx(r.edge), node).is_some_and(|e| !b.drift(e).curbed)
    };
    let edge = &b.roads.edges[r.edge as usize];
    let joins = [next(edge.from), next(edge.to)];
    let place = |i: usize| {
        let s = i as f64 * pitch;
        let k = r.s.partition_point(|&x| x <= s).clamp(1, r.s.len() - 1);
        r.p[k - 1].lerp(
            r.p[k],
            ((s - r.s[k - 1]) / (r.s[k] - r.s[k - 1]).max(1e-6)).min(1.0),
        )
    };
    let line = Line {
        columns,
        pitch,
        side,
        joins,
        lean: 0.16,
        salt: r.edge as u64 * 2 + u64::from(side > 0.0),
    };
    line.build(chunks, place, ground, m);
}

impl Line {
    /// Builds the face of the rock.  `place` is where each column stands.
    fn build(
        self,
        chunks: &mut Chunks,
        place: impl Fn(usize) -> DVec2,
        ground: &Drape,
        m: &GroundMaterials,
    ) {
        let Self {
            mut columns,
            pitch,
            side,
            joins,
            lean,
            salt,
        } = self;
        let count = columns.len() - 1;
        let high = |c: &Option<Column>| c.as_ref().map_or(0.0, |c| c.height);
        // Faces rise and end gradually.
        let rise = |columns: &mut [Option<Column>], i: usize, last: usize| {
            let open = columns[last].is_some() || !inside(place(last));
            let most = if open {
                high(&columns[last]) + 0.9
            } else {
                0.0
            };
            if let Some(c) = &mut columns[i] {
                c.height = c.height.min(most);
                c.back.z = c.back.z.min(c.foot.z + c.height + 0.2);
            }
        };
        for (i, join) in [(0, joins[0]), (count, joins[1])] {
            if let Some(c) = columns[i].as_mut().filter(|_| !join) {
                c.height = 0.0;
            }
        }
        for i in 1..=count {
            rise(&mut columns, i, i - 1);
        }
        for i in (0..count).rev() {
            rise(&mut columns, i, i + 1);
        }
        // Soften the line where the rock meets the slope above.
        let depth: Vec<f32> = columns
            .iter()
            .map(|c| {
                c.as_ref()
                    .map_or(0.0, |c| (c.back - c.foot).truncate().dot(c.out).max(0.0))
            })
            .collect();
        for (i, c) in columns.iter_mut().enumerate() {
            let near = &depth[i.saturating_sub(4)..(i + 5).min(depth.len())];
            if let Some(c) = c {
                let mean = near.iter().sum::<f32>() / near.len() as f32;
                let at = c.foot.truncate() + c.out * mean;
                // Where the slope stays lower than the rock, the top falls away.
                let z = land(ground, at.as_dvec2()).map_or(c.back.z, |z| c.back.z.min(z - 0.1));
                c.back = at.extend(z);
            }
        }
        let points: Vec<Option<Vec<Rock>>> = columns
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let c = c.as_ref().filter(|c| c.height > 0.3)?;
                let s = (i as f64 * pitch) as f32;
                let lean = lean + 0.42 * value(DVec2::new(s as f64, 7.0), 19.0, salt);
                let mut deepest = f32::MIN;
                Some(
                    (0..=ROWS)
                        .map(|v| {
                            let v = v as f32 / ROWS as f32;
                            let z = v * c.height;
                            let (push, tint) = granite(Vec2::new(s, z), salt, 1.0);
                            let give = (c.height / 2.5).min(1.0) * (0.35 + v.min(0.65));
                            // Little stands out over the rock below.
                            let o = (push * give + lean * z).max(-0.35).max(deepest - 0.3);
                            deepest = deepest.max(o);
                            Rock {
                                p: c.foot + (c.out * o).extend(z),
                                tint,
                            }
                        })
                        .collect(),
                )
            })
            .collect();
        let normal = |a: usize, v: usize| {
            let near = |a: usize, v: usize| points[a].as_ref().map(|c| c[v].p);
            let here = near(a, v).unwrap_or_default();
            let left = near(a.saturating_sub(1), v).unwrap_or(here);
            let right = near((a + 1).min(count), v).unwrap_or(here);
            let low = near(a, v.saturating_sub(1)).unwrap_or(here);
            let high = near(a, (v + 1).min(ROWS)).unwrap_or(here);
            ((right - left).cross(high - low) * side as f32).normalize_or_zero()
        };
        let mut i = 0;
        while i < count {
            // Blocks of four columns share a level's grid.
            let j = (i + 4).min(count);
            let tall = columns[i..=j].iter().map(high).fold(0.0, f32::max);
            let Some(first) = columns[i..=j]
                .iter()
                .flatten()
                .next()
                .filter(|_| tall > 0.4)
            else {
                i = j;
                continue;
            };
            let mid = first.foot.truncate();
            let toward = -first.out;
            chunks.all(mid, |out, level| {
                let step = 1 << level;
                let mut b = Builder::new();
                let mut a = i;
                while a < j {
                    let c = (a + step).min(j);
                    if let (Some(p), Some(q)) = (&points[a], &points[c]) {
                        for v in (0..ROWS).step_by(step) {
                            let w = v + step;
                            let quad = [(p, a, v), (q, c, v), (q, c, w), (p, a, w)]
                                .map(|(col, a, v)| (col[v].p, normal(a, v), col[v].tint));
                            face(&mut b, quad, side, Some(toward), m);
                        }
                        let (Some(near), Some(far)) = (&columns[a], &columns[c]) else {
                            unreachable!()
                        };
                        shelf(&mut b, [p[ROWS].p, q[ROWS].p, far.back, near.back], side, m);
                    }
                    a = c;
                }
                // The next edge may lack a cut, so close both ends of this one.
                for (k, flip) in [(0, -side), (count, side)] {
                    let (Some(p), Some(c)) = (&points[k], &columns[k]) else {
                        continue;
                    };
                    if k != i && k != j {
                        continue;
                    }
                    let heel = c.back.truncate().extend(c.foot.z);
                    let mut tri = |low: Vec3, high: Vec3, c: Color| {
                        let t = if flip > 0.0 {
                            [low, heel, high]
                        } else {
                            [heel, low, high]
                        };
                        b.tri(Skin::new(m.rock, c), t);
                    };
                    for v in (0..ROWS).step_by(step) {
                        tri(p[v].p, p[v + step].p, p[v].tint);
                    }
                    tri(p[ROWS].p, c.back, p[ROWS].tint);
                }
                out.append(&b.finish(), Affine3A::IDENTITY);
            });
            i = j;
        }
    }
}

/// Points up a cut, at the finest level.
const ROWS: usize = 24;

struct Rock {
    p: Vec3,
    tint: Color,
}

/// Nearest of the irregular blocks which joints cut from the rock: a number for
/// the block, the way from the block's middle, and the distance to its edge.
fn joint(q: Vec2, size: f32, salt: u64) -> (u64, Vec2, f32) {
    let g = q / size;
    let cell = g.floor();
    let mut best = (f32::MAX, 0, Vec2::ZERO);
    let mut second = f32::MAX;
    for y in -1..=1 {
        for x in -1..=1 {
            let c = cell + Vec2::new(x as f32, y as f32);
            let h = hash(c.x as i64, c.y as i64, salt);
            let at = c
                + Vec2::new((h & 0xFFFF) as f32, (h >> 16 & 0xFFFF) as f32) / 65535.0 * 0.9
                + 0.05;
            let d = g.distance(at);
            if d < best.0 {
                second = best.0;
                best = (d, h, (g - at) * size);
            } else {
                second = second.min(d);
            }
        }
    }
    (best.1, best.2, (second - best.0) * size)
}

/// A surveyed cliff at a spot relative to `origin`: how far the rock stands
/// out along the normal, in meters, and the color on the rock's texture.
pub fn stone(origin: DVec2, p: Vec3, n: Vec3) -> (f32, Color) {
    // Seen from the nearest of eight sides, so that the blocks keep their shape
    // on a face in any direction.
    let side = (n.truncate().to_angle() / std::f32::consts::FRAC_PI_4).round();
    let along = DVec2::from_angle(f64::from(side) * std::f64::consts::FRAC_PI_4).perp();
    let at = origin + p.truncate().as_dvec2();
    let q = Vec2::new(at.dot(along).rem_euclid(4096.0) as f32, p.z);
    // The surveyed land has too few corners for small blocks, which would turn
    // into spikes.
    let (push, _) = granite(q, 77, 0.35);
    // Fresh breaks are orange with iron.  Cuts near Nederland are weathered,
    // and turn to orange soil.
    let high = ((p.z - 2380.0) / 120.0).clamp(0.0, 1.0);
    let up = DVec2::new(0.0, f64::from(p.z));
    let iron = 0.65 * value(at + up * 0.7, 23.0, 78) + 0.35 * value(at - up, 4.0, 79);
    let iron = ((iron - 0.62 + 0.5 * high) * 2.6).clamp(0.0, 0.35 + 0.65 * high);
    // Boulder Creek granite runs from gray to a pale tan.
    let pink = ((value(at - up * 0.5, 31.0, 98) - 0.3) * 2.2).clamp(0.0, 1.0);
    let pale = Vec3::new(0.86, 0.85, 0.86).lerp(Vec3::new(0.95, 0.87, 0.78), pink);
    let rust = Vec3::new(0.97, 0.80, 0.60).lerp(Vec3::new(1.0, 0.80, 0.56), high);
    // Lichen and water darken whole faces.
    let stain = 0.6 * value(at + up * 0.8, 13.0, 85) + 0.4 * value(at - up, 5.0, 86);
    let stain = ((stain - 0.52) * 3.4).clamp(0.0, 1.0);
    let c = pale.lerp(rust, iron) * (0.84 + 0.16 * value(at + up, 9.0, 84));
    let c = c.lerp(Vec3::new(0.46, 0.47, 0.43), (0.5 - 0.25 * high) * stain);
    let c = c * 255.0;
    let push = (0.8 * push - 0.2).clamp(-1.3, 0.9);
    (push, [c.x as u8, c.y as u8, c.z as u8, 255])
}

/// How far fractured granite stands out at a spot on a face, in meters, and the
/// color.  Joints dip, and each block has a face at an angle of its own.  `fine`
/// is the share of the relief from small blocks and cracks.
fn granite(q: Vec2, salt: u64, fine: f32) -> (f32, Color) {
    let wide = |size: f64, k: u64| value(q.as_dvec2() + DVec2::new(0.0, 90.0), size, salt ^ k);
    let part = |h: u64, k: u32| (h >> k & 0xFF) as f32 / 255.0 - 0.5;
    let dip = Vec2::new(q.x + 0.45 * q.y, (q.y - 0.22 * q.x) * 0.72);
    let (h, to, edge) = joint(dip, 3.3, salt ^ 11);
    // Blocks seldom overhang.
    let big = part(h, 32) * 1.1 + to.x * part(h, 40) * 1.1 + to.y * (part(h, 48) + 0.25) * 0.4;
    let (h2, to, edge2) = joint(Vec2::new(dip.x * 0.8, dip.y * 1.1), 1.25, salt ^ 12);
    let small = part(h2, 32) * 0.3 + to.x * part(h2, 40) * 0.6 + to.y * (part(h2, 48) + 0.2) * 0.5;
    let crack = 1.0 - (edge / 0.3).min(1.0);
    let push = (wide(8.0, 13) - 0.5) * 1.4 + big + fine * (small - 0.3 * crack);

    let gray = Vec3::new(0.90, 0.88, 0.85);
    let tan = Vec3::new(1.0, 0.91, 0.78);
    let rose = Vec3::new(0.97, 0.85, 0.80);
    let warm = ((wide(7.0, 14) - 0.4) * 2.6 + part(h, 24) * 0.8).clamp(0.0, 1.0);
    let c = gray.lerp(if h >> 60 < 5 { rose } else { tan }, warm);
    // Water leaves dark streaks, and lichen dark spots.
    let streak = value(
        DVec2::new(q.x as f64, q.y as f64 * 0.09 + 40.0),
        0.8,
        salt ^ 15,
    );
    let stain = ((streak - 0.58) * 3.5).clamp(0.0, 1.0) * wide(11.0, 16)
        + ((wide(1.4, 17) - 0.7) * 2.0).clamp(0.0, 0.4);
    let k = (0.9 + 0.2 * part(h2, 24) + 0.12 * small)
        * (1.0 - 0.42 * crack)
        * (1.0 - 0.25 * (1.0 - (edge2 / 0.16).min(1.0)))
        * (1.0 - 0.5 * stain);
    let c = (c * k).clamp(Vec3::ZERO, Vec3::ONE) * 255.0;
    (push, [c.x as u8, c.y as u8, c.z as u8, 255])
}

/// Two triangles that face the road, split along the shorter diagonal.  Corners
/// hold a position, the rounded normal or zero, and a color.  Where the rock as
/// a whole looks `toward` a direction, the image goes on from face to face.
fn face(
    b: &mut Builder,
    q: [(Vec3, Vec3, Color); 4],
    side: f64,
    toward: Option<Vec2>,
    m: &GroundMaterials,
) {
    let q = if side > 0.0 {
        q
    } else {
        [q[1], q[0], q[3], q[2]]
    };
    let split = if q[0].0.distance_squared(q[2].0) < q[1].0.distance_squared(q[3].0) {
        [[0, 1, 2], [0, 2, 3]]
    } else {
        [[0, 1, 3], [1, 2, 3]]
    };
    for t in split {
        let t = t.map(|i| q[i]);
        let flat = (t[1].0 - t[0].0).cross(t[2].0 - t[0].0);
        if flat.length_squared() < 1e-8 {
            continue;
        }
        let flat = flat.normalize();
        let along = flat.truncate().perp().extend(0.0).normalize_or(Vec3::X);
        let along = along.extend(1.0);
        let p = t.map(|c| c.0);
        let image = |n: Vec3| {
            let side = fracture::Side::new(DVec2::ZERO, n);
            p.map(|p| side.uv(p))
        };
        let uv = toward
            .map(|d| image(d.extend(0.0)))
            .filter(|&uv| smear(p, uv) <= 2.0)
            .unwrap_or_else(|| image(flat));
        let i = [0, 1, 2].map(|k| {
            let (p, n, c) = t[k];
            // Between faceted and rounded.
            let n = if n.dot(flat) > 0.2 { flat + n } else { flat };
            b.vertex(p, n.normalize(), along, uv[k], c)
        });
        b.indices(m.cliff, &i);
    }
}

/// Soil and dry grass on top of a cut.
fn shelf(b: &mut Builder, q: [Vec3; 4], side: f64, m: &GroundMaterials) {
    let i = q.map(|p| {
        let grass = value(p.truncate().as_dvec2(), 3.0, 120);
        let color = [206, 198, 170, (60.0 + 150.0 * grass) as u8];
        b.vertex(
            p,
            Vec3::Z,
            Vec4::new(1.0, 0.0, 0.0, 1.0),
            p.truncate(),
            color,
        )
    });
    let [i, j, k, l] = if side > 0.0 {
        i
    } else {
        [i[1], i[0], i[3], i[2]]
    };
    b.indices(m.scree, &[i, j, k, i, k, l]);
}

/// Rocks which broke off the cliffs beside the road.
fn fallen(
    chunks: &mut Chunks,
    origin: DVec2,
    cliffs: &Cliffs,
    ground: &Drape,
    boulders: &Boulders,
) {
    const CELL: f64 = 2.6;
    const LEAST: [f32; LEVELS] = [0.0, 0.3, 0.6];
    let least = LEAST[chunks.finest()];
    const AROUND: [DVec2; 4] = [DVec2::X, DVec2::Y, DVec2::NEG_X, DVec2::NEG_Y];
    let salt = hash(origin.x as i64, origin.y as i64, 90);
    let n = (512.0 / CELL) as i64;
    for (i, j) in (0..n).flat_map(|i| (0..n).map(move |j| (i, j))) {
        let r = |k| unit(i, j, salt ^ k);
        let p = DVec2::new(i as f64 + r(1) as f64, j as f64 + r(2) as f64) * CELL;
        let size = 0.12 + 0.65 * r(4).powi(3);
        if r(3) > 0.6 || size <= least || cliffs.road(p.as_vec2()) > 30.0 {
            continue;
        }
        let Some(z) = land(ground, p) else { continue };
        let rise = |d: f64| {
            AROUND
                .iter()
                .map(|a| land(ground, p + *a * d).map(|h| h - z))
                .collect::<Option<Vec<f32>>>()
                .map(|h| h.into_iter().fold(0.0, f32::max))
        };
        // On the flat at the foot of a face, and clear of the pavement.
        let (Some(near), Some(far)) = (rise(1.6), rise(4.0)) else {
            continue;
        };
        if near > 1.6 || far < 1.9 {
            continue;
        }
        chunks.all(p.as_vec2(), |out, level| {
            if size > LEAST[level] {
                let c = p.as_vec2().extend(z + size * 0.2);
                boulders.set(out, c, size, r(5), (r(6) * 4.0) as usize, level);
            }
        });
    }
}

/// Whether broken rock from a cliff above comes to rest at a place, by the
/// distance to the nearest road and the height of open land at an offset, both
/// in meters.
pub(crate) fn apron(road: f32, land: impl Fn(DVec2) -> Option<f32>) -> bool {
    if !(9.0..75.0).contains(&road) {
        return false;
    }
    let (Some(here), Some(east), Some(north)) = (
        land(DVec2::ZERO),
        land(DVec2::X * 4.0),
        land(DVec2::Y * 4.0),
    ) else {
        return false;
    };
    let up = DVec2::new((east - here).into(), (north - here).into()) / 4.0;
    if !(0.35..1.0).contains(&up.length()) {
        return false;
    }
    let up = up.normalize();
    // Not on a ledge of the cliff itself.
    if land(up * -5.0).is_none_or(|z| here - z > 5.5) {
        return false;
    }
    let above = [4.0, 12.0, 20.0, 28.0, 36.0, 44.0, 52.0].map(|d| land(up * d));
    let cliff = |w: &[Option<f32>]| w[0].zip(w[1]).is_some_and(|(a, b)| b - a > 10.0);
    above.windows(2).any(cliff)
}

/// Aprons of broken rock on the slopes below cliffs.
fn talus(chunks: &mut Chunks, origin: DVec2, cliffs: &Cliffs, ground: &Drape, boulders: &Boulders) {
    const CELL: f64 = 1.7;
    /// Stones per side of a patch, which lies on an apron or not as a whole.
    const PATCH: i64 = 3;
    const LEAST: [f32; LEVELS] = [0.0, 0.55, 0.95];
    let least = LEAST[chunks.finest()];
    let salt = hash(origin.x as i64, origin.y as i64, 91);
    let n = (TILE_SIZE / CELL) as i64 / PATCH;
    for (i, j) in (0..n).flat_map(|i| (0..n).map(move |j| (i, j))) {
        let middle = (DVec2::new(i as f64, j as f64) + 0.5) * CELL * PATCH as f64;
        if !apron(cliffs.road(middle.as_vec2()), |d| land(ground, middle + d)) {
            continue;
        }
        for k in 0..PATCH * PATCH {
            let (i, j) = (i * PATCH + k / PATCH, j * PATCH + k % PATCH);
            let r = |k| unit(i, j, salt ^ k);
            let size = 0.35 + r(4).powf(2.5);
            let p = DVec2::new(i as f64 + r(1) as f64, j as f64 + r(2) as f64) * CELL;
            if size <= least || cliffs.road(p.as_vec2()) < 9.0 {
                continue;
            }
            let Some(here) = land(ground, p) else {
                continue;
            };
            chunks.all(p.as_vec2(), |out, level| {
                if size > LEAST[level] {
                    let c = p.as_vec2().extend(here + size * 0.15);
                    boulders.set(out, c, size, r(5), (r(6) * 4.0) as usize, level);
                }
            });
        }
    }
}

/// Outcrops on the slopes away from the road.
fn crags(
    chunks: &mut Chunks,
    origin: DVec2,
    cliffs: Option<&Cliffs>,
    ground: &Drape,
    m: &GroundMaterials,
) {
    const CELL: f64 = 11.0;
    let n = (512.0 / CELL) as i64;
    for j in 0..n {
        for i in 0..n {
            let r = |k| unit(i, j, hash(origin.x as i64, origin.y as i64, k));
            let p = DVec2::new(i as f64 + r(1) as f64, j as f64 + r(2) as f64) * CELL;
            if cliffs.is_some_and(|c| r(3) > 0.7 || !(14.0..130.0).contains(&c.road(p.as_vec2()))) {
                continue;
            }
            let at = origin + p;
            // Rock breaks through along ribs.
            let rib = 0.6 * value(at, 90.0, 41) + 0.4 * value(at, 27.0, 42);
            let z = |x: f64, y: f64| land(ground, p + DVec2::new(x, y));
            let (Some(c), Some(e), Some(w), Some(no), Some(so)) = (
                z(0.0, 0.0),
                z(3.0, 0.0),
                z(-3.0, 0.0),
                z(0.0, 3.0),
                z(0.0, -3.0),
            ) else {
                continue;
            };
            let up = Vec2::new(e - w, no - so) / 6.0;
            let steep = up.length();
            let share = match cliffs {
                // Where the slope is nearly bare, or the rock ends.
                Some(cliffs) => {
                    let q = p.as_vec2();
                    let upright = 1.0 / (1.0 + steep * steep).sqrt();
                    let bare = cliffs.bare(origin, q, upright, 0.0);
                    f32::from((-0.05..0.03).contains(&bare)) * 0.7
                }
                None => (rib - 0.5) * 3.0 + (steep - 0.6).min(0.6),
            };
            if steep < 0.3 || r(3) > share {
                continue;
            }
            let size = 0.9 + 2.6 * r(4) * r(5) + 1.2 * (rib - 0.5).max(0.0);
            // Keep pieces away from the road.
            let clear = size as f64 * 1.6;
            if [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)]
                .iter()
                .any(|(x, y)| z(x * clear, y * clear).is_none())
            {
                continue;
            }
            let salt = hash(i, j, hash(origin.x as i64, origin.y as i64, 6));
            let foot = p.as_vec2().extend(c);
            let build = |detail| {
                let mut b = Builder::new();
                crag(&mut b, foot, up, size, salt, detail, m);
                b.finish()
            };
            let mut plain = None;
            chunks.all(foot.truncate(), |out, level| match level {
                0 => out.append(&build(2), Affine3A::IDENTITY),
                1 => out.append(plain.insert(build(1)), Affine3A::IDENTITY),
                _ if size > 1.4 => {
                    let plain = plain.get_or_insert_with(|| build(1));
                    out.append(plain, Affine3A::IDENTITY);
                }
                _ => {}
            });
        }
    }
}

/// Block of granite with a steep face downhill.
fn crag(
    b: &mut Builder,
    foot: Vec3,
    up: Vec2,
    size: f32,
    salt: u64,
    detail: usize,
    m: &GroundMaterials,
) {
    let (around, rings) = (7 * detail, 2 * detail);
    let back = up.normalize_or(Vec2::X);
    let steep = up.length().min(1.2);
    let mut grid = Vec::new();
    for j in 0..=rings {
        // From the skirt below the ground to the top.
        let v = j as f32 / rings as f32;
        for i in 0..=around {
            let a = (i % around) as f32 / around as f32 * std::f32::consts::TAU;
            let d = Vec2::from_angle(a);
            let q = Vec2::new(a * size, v * size * 1.3);
            let (push, tint) = granite(q + Vec2::new((salt % 997) as f32, 0.0), salt, 1.0);
            let wide = size * (1.15 - 0.95 * v * v) * (1.0 + 0.22 * push);
            // Uphill the block runs into the slope.
            let along = d.dot(back);
            let flat = d * wide * if along > 0.0 { 1.3 } else { 0.85 };
            let ground = flat.dot(back) * steep;
            let z = ground * (1.0 - 0.45 * v) - 0.5 * size * (1.0 - v)
                + v * size * (0.75 + 0.12 * push);
            grid.push((foot + flat.extend(z), Vec3::ZERO, tint));
        }
    }
    let w = around + 1;
    for j in 0..rings {
        for i in 0..around {
            let k = j * w + i;
            face(
                b,
                [grid[k], grid[k + 1], grid[k + w + 1], grid[k + w]],
                1.0,
                Some(-back),
                m,
            );
        }
    }
    let top = foot + (back * steep * 0.2 * size).extend(size * 0.85);
    for i in 0..around {
        let k = rings * w + i;
        let tip = (top, Vec3::ZERO, grid[k].2);
        face(b, [grid[k], grid[k + 1], tip, tip], 1.0, Some(-back), m);
    }
}

/// A creek on the plains: shallow, narrow, and winding.
fn rill(chunks: &mut Chunks, c: &Creek, m: &GroundMaterials) {
    const HALF: f64 = 0.55;
    let at = |i: usize, side: f64| {
        let stray = f64::from(value(c.p[i], 17.0, 41) - 0.5) * c.half;
        let o = stray + side * HALF;
        (c.p[i] + c.n[i] * o).as_vec2().extend(c.z[i] as f32 - 0.46)
    };
    for (i, &p) in c.p.iter().enumerate().take(c.p.len() - 1) {
        if !inside(p) {
            continue;
        }
        chunks.all(p.as_vec2(), |out, _| {
            out.quad(
                m.water,
                [at(i, -1.0), at(i + 1, -1.0), at(i + 1, 1.0), at(i, 1.0)],
            );
        });
    }
}

/// Bare soil which floods wash out along drains and creeks on the plains.
pub fn gullies(out: &mut MeshData, tile: &Tile, drape: &Drape, m: &GroundMaterials) {
    const WASHED: [f32; 3] = [0.50, 0.40, 0.31];
    let origin = tile.id.origin();
    if unproject(origin).1 < FOOTHILLS {
        return;
    }
    for c in creeks(tile, None) {
        // Soil shows at the edges of the grass, thicker in some places.
        let row = |i: usize| {
            let k = value(c.p[i] + origin, 23.0, 42);
            let reach = 0.7 + 1.5 * f64::from(value(c.p[i] + origin, 9.0, 43));
            let end = (i.min(c.p.len() - 1 - i) as f32 / 3.0).min(1.0);
            let alpha = (0.25 + 0.75 * k) * end;
            [-1.0, -0.4, 0.4, 1.0].map(|side: f64| {
                let p = (c.p[i] + c.n[i] * (reach * side)).as_vec2();
                let [r, g, b] = WASHED;
                let a = if side.abs() < 1.0 { alpha } else { 0.0 };
                Corner::new(p, p, [r, g, b, a])
            })
        };
        for i in 1..c.p.len() {
            let (a, b) = (row(i - 1), row(i));
            for k in 0..3 {
                let on = |t: &Triangle| matches!(t.ground, Ground::Land(_));
                drape.polygon(out, m.seam, &[a[k], b[k], b[k + 1], a[k + 1]], 0.004, on);
            }
        }
    }
}

/// Water among boulders.
fn creek(chunks: &mut Chunks, c: &Creek, seed: u64, ground: &Drape, m: &GroundMaterials) {
    let half = c.half as f32;
    let at = |i: usize, o: f32| {
        // Overlap the banks.
        let o = o * (half + 0.9);
        (c.p[i].as_vec2() + c.n[i].as_vec2() * o).extend(c.z[i] as f32 - 0.12)
    };
    for i in 0..c.p.len() - 1 {
        let mid = c.p[i].as_vec2();
        if !inside(c.p[i]) {
            continue;
        }
        chunks.all(mid, |out, _| {
            out.quad(
                m.water,
                [at(i, -1.0), at(i + 1, -1.0), at(i + 1, 1.0), at(i, 1.0)],
            );
        });
        if half < 1.5 {
            continue;
        }
        let mut dice = Dice::new(seed.wrapping_add(i as u64 * 97));
        for k in 0..9 {
            let across = c.n[i].as_vec2();
            let o = dice.range(-1.45, 1.45) * half;
            let along = dice.range(0.0, 4.0);
            let size = 0.2 + 1.0 * dice.roll().powi(3);
            let q = mid + across * o - across.perp() * along;
            let Some((g, Ground::Land(_))) = ground.ground(q) else {
                continue;
            };
            let salt = dice.roll();
            chunks.all(q, |out, level| {
                if level == 0 || size > [0.0, 0.45, 0.8][level] {
                    let mut b = Builder::new();
                    let water = c.z[i] as f32 - 0.12;
                    cobble(
                        &mut b,
                        q.extend(g + size * 0.15),
                        size,
                        salt,
                        k,
                        level,
                        water,
                        m,
                    );
                    out.append(&b.finish(), Affine3A::IDENTITY);
                }
            });
        }
    }
}

/// Boulder which the creek wore round, dark where water wets the foot.
#[allow(clippy::too_many_arguments)]
fn cobble(
    b: &mut Builder,
    c: Vec3,
    size: f32,
    salt: f32,
    k: usize,
    level: usize,
    water: f32,
    m: &GroundMaterials,
) {
    let sides = if level == 0 { 7 } else { 4 };
    let seed = (salt * 1e6) as i64;
    let mut vertex = |d: Vec3| {
        let p = c + d * size;
        let dry = ((p.z - water - 0.04) / 0.16).clamp(0.0, 1.0);
        let shade = (0.8 + 0.15 * salt) * (0.42 + 0.58 * dry);
        let mut color = GRANITE[k % 4].map(|v| (f32::from(v) * shade) as u8);
        color[3] = 255;
        let n = (d * Vec3::new(1.0, 1.0, 1.5)).normalize();
        b.vertex(p, n, Vec4::X + Vec4::W, Vec2::ZERO, color)
    };
    let rings = [(-0.35, 0.95), (0.3, 0.80)].map(|(h, w)| {
        (0..sides)
            .map(|i| {
                let a = i as f32 / sides as f32 * std::f32::consts::TAU;
                let r = 0.86 + 0.28 * unit(seed + i as i64, 0, 5);
                vertex(Vec3::new(a.cos() * w, a.sin() * w * (0.75 + 0.25 * salt), h) * r)
            })
            .collect::<Vec<_>>()
    });
    let top = vertex(Vec3::new(0.05, 0.03, 0.66));
    for i in 0..sides {
        let j = (i + 1) % sides;
        let [low, high] = &rings;
        b.indices(
            m.rock,
            &[
                low[i], low[j], high[i], low[j], high[j], high[i], high[i], high[j], top,
            ],
        );
    }
}

/// Boulders of 1 m, to set at any size and turn.
struct Boulders(Vec<MeshData>);

impl Boulders {
    const SHAPES: usize = 8;

    fn new(m: &GroundMaterials) -> Self {
        let kinds = (0..2).flat_map(|level| (0..Self::SHAPES).map(move |shape| (level, shape)));
        let kinds =
            kinds.flat_map(|(level, shape)| (0..FRESH.len()).map(move |k| (level, shape, k)));
        let build = |(level, shape, k): (usize, usize, usize)| {
            let mut b = Builder::new();
            boulder(&mut b, shape as f32 / Self::SHAPES as f32, k, level, m);
            b.finish()
        };
        Self(kinds.map(build).collect())
    }

    /// `salt` from 0 to 1 picks the shape and the turn, and `k` the color.
    fn set(&self, out: &mut MeshData, c: Vec3, size: f32, salt: f32, k: usize, level: usize) {
        let part = salt * Self::SHAPES as f32;
        let shape = level.min(1) * Self::SHAPES + (part as usize).min(Self::SHAPES - 1);
        let turn = Quat::from_rotation_z(part.fract() * std::f32::consts::TAU);
        let first = out.positions.len();
        out.append(
            &self.0[shape * FRESH.len() + k % FRESH.len()],
            Affine3A::from_scale_rotation_translation(Vec3::splat(size), turn, c),
        );
        // Every size shows another part of the image, at the same scale.
        for uv in &mut out.uvs[first..] {
            *uv = *uv * size + Vec2::new(salt * 7.0, size * 5.0).fract();
        }
    }
}

fn boulder(b: &mut Builder, salt: f32, k: usize, level: usize, m: &GroundMaterials) {
    let sides = if level == 0 { 6 } else { 4 };
    let seed = (salt * 1e6) as i64;
    let r = |i: usize, j: usize| 0.75 + 0.5 * unit(seed + i as i64, j as i64, 5);
    let ring = |j: usize, i: usize| {
        let i = i % sides;
        let a = (i as f32 + 0.5 * j as f32) / sides as f32 * std::f32::consts::TAU;
        let (h, w) = [(-0.35, 0.9), (0.35, 0.72)][j];
        Vec3::new(a.cos() * w, a.sin() * w, h) * r(i, j)
    };
    let top = Vec3::new(0.1, 0.05, 0.72);
    for i in 0..sides {
        let shade = |v: u8| (f32::from(v) * (0.82 + 0.18 * salt)) as u8;
        let color = FRESH[(k + i / 3) % 4].map(shade);
        let at = |p: Vec3| (p, Vec3::ZERO, [color[0], color[1], color[2], 255]);
        let (a, d) = (ring(0, i), ring(0, i + 1));
        let (e, f) = (ring(1, i), ring(1, i + 1));
        face(b, [at(a), at(d), at(f), at(e)], 1.0, None, m);
        face(b, [at(e), at(f), at(top), at(top)], 1.0, None, m);
    }
}
