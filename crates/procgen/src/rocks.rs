//! Rock cuts beside mountain roads, and creeks with boulders.

use glam::{Affine3A, DVec2, Vec2, Vec3};
use rtd_core::geo::unproject;
use rtd_core::world::EdgeIx;
use rtd_world::surface::ribbon::{self, Ribbon, street};
use rtd_world::surface::{Creek, Ground, SurfaceBuilder, creeks};

use crate::chunks::{Chunks, LEVELS};
use crate::drape::Drape;
use crate::kit::{Builder, Color, Skin, rgb, shade};
use crate::noise::{Dice, hash, unit, value};
use crate::paint::GroundMaterials;
use crate::{Placed, TileInput};

const REACH: [f32; LEVELS] = [90.0, 300.0, 1600.0];
/// From the pavement to the foot of a cut, and to the slope above.
const FOOT: f64 = 1.9;
const SLOPE: f64 = 8.0;
/// Beyond this, slopes keep the terrain's shape.
const FAR: f64 = 9.0;
/// Along the road, at the finest level.
const STEP: f64 = 0.95;
const TALLEST: f32 = 13.0;
/// Longitude of the foothills' edge.  Roads farther east cut through soil.
const FOOTHILLS: f64 = -105.24;

const GRANITE: [Color; 4] = [rgb(0xf2efec), rgb(0xe0dfde), rgb(0xf6e6dc), rgb(0xc9c9ca)];

pub fn build(
    input: &TileInput,
    b: &SurfaceBuilder,
    ground: &Drape,
    m: &GroundMaterials,
) -> Vec<Placed> {
    let origin = input.tile.id.origin();
    let mut chunks = Chunks::default();
    let rocky = unproject(origin).1 < FOOTHILLS;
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
    for (i, c) in creeks(input.tile).iter().enumerate() {
        let seed = hash(origin.x as i64, origin.y as i64, i as u64);
        creek(&mut chunks, c, seed, ground, m);
    }
    chunks.finish(origin, true, REACH, m)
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
    let height = (rise * step((rise - 1.6) / 2.2) * bare * rough).min(TALLEST);
    let top = foot + height;
    let mut back = at(toe + SLOPE);
    let mut o = toe + 0.8;
    while o < toe + SLOPE + 6.0 {
        if land(ground, at(o)).is_some_and(|z| z > top - 0.15) {
            back = at(o + 0.4);
            break;
        }
        o += 0.7;
    }
    Some(Column {
        foot: at(toe).as_vec2().extend(foot - 0.25),
        out: n.as_vec2(),
        height,
        back: back.as_vec2().extend(top - 0.35),
    })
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
    let len = r.len();
    let count = (len / STEP).round().max(1.0) as usize;
    let pitch = len / count as f64;
    let mut columns: Vec<Option<Column>> = (0..=count)
        .map(|i| column(r, i as f64 * pitch, side, ground))
        .collect();
    let high = |c: &Option<Column>| c.as_ref().map_or(0.0, |c| c.height);
    // Faces rise and end gradually.  At a node, the next edge carries on.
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
    let salt = r.edge as u64 * 2 + u64::from(side > 0.0);
    // Joints in granite part the face into blocks.
    let point = |c: &Column, i: usize, v: f32| {
        let s = i as f32 * pitch as f32;
        let z = v * c.height;
        let block = |w: f32, h: f32, k: u64| {
            let row = (z / h + s * 0.06).floor();
            unit(
                (s / w + row * 0.37).floor() as i64,
                row as i64,
                salt ^ k << 40,
            )
        };
        let big = value(DVec2::new(s as f64, z as f64 * 1.4 + 90.0), 4.5, salt);
        let push =
            (big - 0.5) * 1.5 + (block(2.6, 1.9, 1) - 0.5) * 0.9 + (block(1.3, 1.1, 2) - 0.5) * 0.4;
        let give = (c.height / 2.5).min(1.0) * (0.35 + v.min(0.65));
        let o = (push * give + v * c.height * 0.2).max(-0.35);
        c.foot + (c.out * o).extend(z)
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
        chunks.all(mid, |out, level| {
            let (step, row) = [(1, 0.72), (2, 1.5), (4, 3.3)][level];
            let rows = (TALLEST / row).ceil() as usize;
            let mut b = Builder::new();
            let mut a = i;
            while a < j {
                let c = (a + step).min(j);
                if let (Some(p), Some(q)) = (&columns[a], &columns[c])
                    && p.height.max(q.height) > 0.3
                {
                    for v in 0..rows {
                        let (v0, v1) = (v as f32 / rows as f32, (v + 1) as f32 / rows as f32);
                        let quad = [
                            point(p, a, v0),
                            point(q, c, v0),
                            point(q, c, v1),
                            point(p, a, v1),
                        ];
                        face(&mut b, quad, side, tone(salt, a, v), m);
                    }
                    let quad = [point(p, a, 1.0), point(q, c, 1.0), q.back, p.back];
                    face(&mut b, quad, side, tone(salt, a, 99), m);
                }
                a = c;
            }
            // The next edge may lack a cut, so close both ends of this one.
            for (k, flip) in [(0, -side), (count, side)] {
                let Some(p) = columns[k].as_ref().filter(|p| p.height > 0.3) else {
                    continue;
                };
                if k != i && k != j {
                    continue;
                }
                let heel = p.back.truncate().extend(p.foot.z);
                for v in 0..rows {
                    let at = |v: usize| point(p, k, v as f32 / rows as f32);
                    let t = if flip > 0.0 {
                        [at(v), heel, at(v + 1)]
                    } else {
                        [heel, at(v), at(v + 1)]
                    };
                    b.tri(Skin::new(m.rock, tone(salt, k, v)), t);
                }
                let top = point(p, k, 1.0);
                let t = if flip > 0.0 {
                    [top, heel, p.back]
                } else {
                    [heel, top, p.back]
                };
                b.tri(Skin::new(m.rock, tone(salt, k, 0)), t);
            }
            out.append(&b.finish(), Affine3A::IDENTITY);
        });
        i = j;
    }
}

fn tone(salt: u64, i: usize, v: usize) -> Color {
    let k = unit(i as i64 / 5, v as i64 / 4, salt ^ 7);
    let c = GRANITE[(k * 3.99) as usize];
    shade(c, 0.93 + 0.1 * unit(i as i64, v as i64, salt ^ 9))
}

/// Two triangles that face the road, split along the shorter diagonal.
fn face(b: &mut Builder, q: [Vec3; 4], side: f64, c: Color, m: &GroundMaterials) {
    let q = if side > 0.0 {
        q
    } else {
        [q[1], q[0], q[3], q[2]]
    };
    let skin = Skin::new(m.rock, c);
    let split = if q[0].distance_squared(q[2]) < q[1].distance_squared(q[3]) {
        [[0, 1, 2], [0, 2, 3]]
    } else {
        [[0, 1, 3], [1, 2, 3]]
    };
    for t in split {
        b.tri(skin, t.map(|i| q[i]));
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
                    boulder(&mut b, q.extend(g + size * 0.15), size, salt, k, m);
                    out.append(&b.finish(), Affine3A::IDENTITY);
                }
            });
        }
    }
}

fn boulder(b: &mut Builder, c: Vec3, size: f32, salt: f32, k: usize, m: &GroundMaterials) {
    const RING: usize = 6;
    let seed = (salt * 1e6) as i64;
    let r = |i: usize, j: usize| size * (0.75 + 0.5 * unit(seed + i as i64, j as i64, 5));
    let ring = |j: usize, i: usize| {
        let i = i % RING;
        let a = (i as f32 + 0.5 * j as f32) / RING as f32 * std::f32::consts::TAU;
        let (h, w) = [(-0.35, 0.9), (0.35, 0.72)][j];
        c + Vec3::new(a.cos() * w, a.sin() * w, h) * r(i, j)
    };
    let top = c + Vec3::new(0.1, 0.05, 0.72) * size;
    let skin = |i: usize| Skin::new(m.rock, GRANITE[(k + i / 3) % 4]).shaded(0.8 + 0.15 * salt);
    for i in 0..RING {
        let (a, d) = (ring(0, i), ring(0, i + 1));
        let (e, f) = (ring(1, i), ring(1, i + 1));
        b.tri(skin(i), [a, d, e]);
        b.tri(skin(i), [d, f, e]);
        b.tri(skin(i), [e, f, top]);
    }
}
