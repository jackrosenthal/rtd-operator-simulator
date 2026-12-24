//! What holds roads up, and the walls and ceilings of tunnels.

use std::collections::HashMap;

use glam::{DVec2, Vec2, Vec3};
use rtd_core::world::{Area, AreaKind, EdgeIx, NodeIx, RoadClass, RoadEdge};
use rtd_render::{Lod, Surface};
use rtd_world::surface::ribbon::{Ribbon, drivable};
use rtd_world::surface::{Ground, Level, Sheet, SurfaceBuilder};

use crate::Placed;
use crate::drape::Drape;
use crate::kit::{Builder, bounding_box, contains, edge_distance, ring, segment};
use crate::paint::GroundMaterials;
use crate::tunnels;

const PARAPET: f32 = 0.86;
/// Deck slab, and the depth of the girders below.
const SLAB: f32 = 0.3;
const GIRDER: f32 = 1.35;
/// The same below a path.
pub(crate) const BEAM: f32 = 0.5;
/// Road to ceiling.
const TUNNEL: f32 = 5.3;
/// The same below a street with little room.
const LOW: f32 = 4.6;
const SPAN: f64 = 30.0;

/// Line where a deck or a tunnel meets the ground outside.
#[derive(Clone, Copy)]
struct Mouth {
    p: Vec2,
    /// Away from the structure.
    out: Vec2,
    half: f32,
    z: f32,
}

/// Rail platform: the outline, and the height of the top.
struct Platform {
    outline: Vec<Vec2>,
    top: f32,
}

impl Platform {
    fn near(&self, p: Vec2) -> bool {
        contains(&self.outline, p) || edge_distance(&self.outline, p) < 1.5
    }

    /// Whether the platform is beside a track or a tunnel's floor there.
    fn beside(&self, p: Vec3) -> bool {
        (self.top - p.z).abs() < 2.8 && self.near(p.truncate())
    }
}

pub fn build(
    b: &SurfaceBuilder,
    sheets: &[Sheet],
    drapes: &[(u32, Drape)],
    areas: &[Area],
    origin: DVec2,
    terrain: &dyn Fn(Vec2) -> f32,
    m: &GroundMaterials,
) -> Option<Placed> {
    let mut out = Builder::new();
    let platforms: Vec<Platform> = areas
        .iter()
        .filter(|a| a.kind == AreaKind::Platform)
        .filter_map(|a| {
            let outline = ring(&a.shape.outer);
            Some(Platform {
                outline: outline.iter().map(|p| *p - origin.as_vec2()).collect(),
                top: a.base?,
            })
        })
        .collect();
    let mut open: Vec<Vec3> = Vec::new();
    let ground = &drapes.first()?.1;
    let edges = b.edges_within(origin - 40.0, origin + 552.0);
    let rails = b.rails_within(origin - 40.0, origin + 552.0);
    let track_below = |p: Vec2, z: f32| {
        rails.iter().any(|e| {
            let points = &b.rails.edges[e.ix()].points;
            points.windows(2).any(|w| {
                let at = |q: [f32; 3]| Vec2::new(q[0], q[1]) - origin.as_vec2();
                w[0][2] < z - 4.0 && segment(p, at(w[0]), at(w[1])).0 < 2.4
            })
        })
    };
    let freeway_below = |p: Vec2, z: f32| {
        let fast = |e: &&EdgeIx| b.roads.edges[e.ix()].class == RoadClass::Motorway;
        edges.iter().filter(fast).any(|e| {
            let e = &b.roads.edges[e.ix()];
            e.points.windows(2).any(|w| {
                let at = |q: [f32; 3]| Vec2::new(q[0], q[1]) - origin.as_vec2();
                w[0][2] < z - 4.0 && segment(p, at(w[0]), at(w[1])).0 < e.width() / 2.0 + 4.0
            })
        })
    };
    let modeled = |s: &Sheet| crate::stations::plaza::footbridge(s, origin);
    for s in sheets.iter().filter(|s| s.part > 0 && !modeled(s)) {
        let mut mouths = Vec::new();
        let mut lines: Vec<(Vec<DVec2>, Vec<f64>, f64, bool)> = Vec::new();
        // Bored through rock, instead of built below a street.
        let mut bored = !rails.iter().any(|e| b.rail_part(*e) == s.part);
        for &e in edges.iter().filter(|e| b.part(**e) == s.part) {
            let drift = b.drift(e);
            let edge = &b.roads.edges[e.ix()];
            let r = if drivable(edge.class) {
                Ribbon::new(&b.roads, e, origin, &drift, |_| false)
            } else {
                b.path(e, origin)
            };
            bored &= !drift.curbed && edge.class < RoadClass::Residential && r.half[0] < 8.0;
            let n = r.p.len();
            for (node, i, j) in [(edge.from, 0, 1), (edge.to, n - 1, n - 2)] {
                let ends = !b.roads.nodes[node.ix()].edges.iter().any(|o| {
                    *o != e
                        && b.part(*o) == s.part
                        && drivable(b.roads.edges[o.ix()].class) == drivable(edge.class)
                });
                if ends {
                    mouths.push(Mouth {
                        p: r.p[i].as_vec2(),
                        out: (r.p[i] - r.p[j]).normalize_or(DVec2::X).as_vec2(),
                        half: r.half[i] as f32 + walk(edge) + 0.5,
                        z: r.z[i] as f32,
                    });
                } else if s.level == Level::Tunnel && drivable(edge.class) {
                    mouths.extend(fork(b, node, e, origin));
                }
            }
            lines.push((r.p, r.z, r.half[0], drivable(edge.class)));
        }
        for &e in rails.iter().filter(|e| b.rail_part(**e) == s.part) {
            let edge = &b.rails.edges[e.ix()];
            let p: Vec<DVec2> = edge
                .points
                .iter()
                .map(|q| DVec2::new(q[0] as f64, q[1] as f64) - origin)
                .collect();
            let z: Vec<f64> = edge.points.iter().map(|q| q[2] as f64 - 0.24).collect();
            let n = p.len();
            for (node, i, j) in [(edge.from, 0, 1), (edge.to, n - 1, n - 2)] {
                let next = &b.rails.nodes[node.ix()].edges;
                if !next.iter().any(|o| *o != e && b.rail_part(*o) == s.part) {
                    mouths.push(Mouth {
                        p: p[i].as_vec2(),
                        out: (p[i] - p[j]).normalize_or(DVec2::X).as_vec2(),
                        half: 2.4,
                        z: z[i] as f32,
                    });
                }
            }
            lines.push((p, z, 2.2, true));
        }
        if s.level == Level::Tunnel {
            let covered = |p: Vec3| inside(p.truncate().as_dvec2()) && buried(p, ground);
            for &e in edges.iter().filter(|e| b.part(**e) == s.part) {
                let e = &b.roads.edges[e.ix()];
                let half = e.width() / 2.0;
                let ceiling = |p: Vec3, x: f32| match bored {
                    true => lining(half, x),
                    false => headroom(p, ground),
                };
                tunnels::road_fixtures(&mut out, e, origin, m, ceiling, covered);
            }
            let tracks: Vec<_> = rails
                .iter()
                .filter(|e| b.rail_part(**e) == s.part)
                .collect();
            let base = Drape::new(s);
            for &&e in &tracks {
                // The floor ends at the wall.
                let wall = |p: Vec2, side: Vec2| {
                    let steps = (4..16).map(|k| k as f32 * 0.25);
                    let open = |x: &f32| base.ground(p + side * *x).is_some();
                    let last = steps.clone().take_while(open).last()?;
                    let (mut floor, mut wall) = (last, last + 0.25);
                    for _ in 0..4 {
                        let mid = (floor + wall) / 2.0;
                        *if open(&mid) { &mut floor } else { &mut wall } = mid;
                    }
                    (last < 3.6).then_some(floor)
                };
                let e = &b.rails.edges[e.ix()];
                tunnels::rail_fixtures(&mut out, e, origin, m, wall, covered);
            }
        }
        let rim = rim(s, &mouths);
        match s.level {
            Level::Bridge => {
                bridge(&mut out, s, &rim, m);
                let carries = |c: fn(RoadClass) -> bool| {
                    let mut on = edges.iter().filter(|e| b.part(**e) == s.part);
                    on.any(|e| c(b.roads.edges[e.ix()].class))
                };
                if carries(drivable) && !carries(|c| c == RoadClass::Motorway) {
                    let over = |s: &&Side| freeway_below(s.a.midpoint(s.b).truncate(), s.a.z);
                    for side in rim.iter().filter(over) {
                        fence(&mut out, side, m);
                    }
                }
                for l in &lines {
                    girders(&mut out, l, m);
                    piers(&mut out, l, ground, m);
                }
                for c in &mouths {
                    // Tracks and platforms below leave no room for a wall.
                    let blocked = [-1.0, -0.5, 0.0, 0.5, 1.0].iter().any(|k| {
                        let p = c.p + c.out.perp() * c.half * *k;
                        [-0.7, 1.5, 4.0].iter().any(|back| {
                            let p = p + c.out * *back;
                            platforms.iter().any(|q| q.top < c.z - 2.5 && q.near(p))
                                || track_below(p, c.z)
                        })
                    });
                    if !blocked {
                        abutment(&mut out, c, ground, m);
                    }
                }
            }
            Level::Tunnel if bored => {
                for l in &lines {
                    bore(&mut out, l, m);
                }
                for c in &mouths {
                    arch_portal(&mut out, c, ground, m);
                }
            }
            Level::Tunnel => {
                // The map marks the paths along a buried platform as tunnels.
                let foot = lines.iter().all(|l| !l.3);
                let on_platform = |p: Vec3| foot && platforms.iter().any(|q| q.near(p.truncate()));
                let rim: Vec<Side> = rim
                    .into_iter()
                    .filter(|side| {
                        let mid = (side.a + side.b) / 2.0;
                        if on_platform(mid) {
                            return false;
                        }
                        if platforms.iter().any(|p| p.beside(mid)) {
                            open.push(mid);
                            return false;
                        }
                        !crate::stations::opens(mid.truncate() + origin.as_vec2())
                            && buried(mid, ground)
                    })
                    .collect();
                // Floors at a bend reach past the portal.
                let past = |p: Vec3| {
                    mouths.iter().any(|c| {
                        let q = p.truncate() - c.p;
                        (-0.4..3.0).contains(&q.dot(c.out))
                            && q.perp_dot(c.out).abs() < c.half + 2.0
                    })
                };
                let covered = |p: Vec3| buried(p, ground) && !on_platform(p) && !past(p);
                tunnel(&mut out, s, &rim, ground, covered, m);
                if lines.iter().any(|l| l.3) {
                    lid(&mut out, s, &rim, ground, covered, terrain, m);
                }
                for c in &mouths {
                    let inside = c.p - c.out * 3.0;
                    if covered(inside.extend(c.z)) && !on_platform(c.p.extend(c.z)) {
                        portal(&mut out, c, ground, &platforms, m);
                    }
                }
            }
            Level::Base => {}
        }
    }
    crate::median::build(&mut out, b, &edges, drapes, origin, m);
    if !open.is_empty() {
        for p in &platforms {
            gallery(&mut out, p, &open, ground, m);
        }
    }
    (!out.is_empty()).then(|| Placed {
        lods: vec![Lod {
            mesh: out.finish(),
            screen_size: 0.0,
        }],
        origin: origin.extend(0.0),
        cast_shadows: true,
    })
}

/// Mouth of a tunnel whose lanes split right at the end, found once per node.
fn fork(b: &SurfaceBuilder, node: NodeIx, e: EdgeIx, origin: DVec2) -> Option<Mouth> {
    let road = |o: &EdgeIx| &b.roads.edges[o.ix()];
    let edges = &b.roads.nodes[node.ix()].edges;
    let (within, outside): (Vec<EdgeIx>, Vec<EdgeIx>) = edges
        .iter()
        .filter(|o| drivable(road(o).class))
        .partition(|o| b.part(**o) == b.part(e));
    let [approach] = outside[..] else {
        return None;
    };
    if within.iter().min() != Some(&e) {
        return None;
    }
    let approach = road(&approach);
    let points = &approach.points;
    let (at, next) = match approach.from == node {
        true => (points[0], points[1]),
        false => (points[points.len() - 1], points[points.len() - 2]),
    };
    let flat = |q: [f32; 3]| DVec2::new(q[0] as f64, q[1] as f64);
    Some(Mouth {
        p: (flat(at) - origin).as_vec2(),
        out: (flat(next) - flat(at)).normalize_or(DVec2::X).as_vec2(),
        half: approach.width() / 2.0 + walk(approach) + 1.5,
        z: at[2],
    })
}

fn walk(e: &RoadEdge) -> f32 {
    if e.sidewalk_left || e.sidewalk_right {
        2.0
    } else {
        0.0
    }
}

/// Side of a sheet: both ends, and the inward direction at each.
struct Side {
    a: Vec3,
    b: Vec3,
    ia: Vec2,
    ib: Vec2,
}

/// Outer sides of a sheet, without its mouths and the tile's borders.
fn rim(s: &Sheet, mouths: &[Mouth]) -> Vec<Side> {
    let mut count: HashMap<(u32, u32), i32> = HashMap::new();
    for t in &s.triangles {
        for k in 0..3 {
            let (a, b) = (t.v[k], t.v[(k + 1) % 3]);
            *count.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let p = |i: u32| s.positions[i as usize];
    let border = |a: Vec2, b: Vec2| {
        [(a.x, b.x), (a.y, b.y)]
            .iter()
            .any(|&(a, b)| a == b && (a == 0.0 || a == 512.0))
    };
    let mut sides = Vec::new();
    let mut inward: HashMap<u32, Vec2> = HashMap::new();
    for t in &s.triangles {
        for k in 0..3 {
            let (a, b) = (t.v[k], t.v[(k + 1) % 3]);
            let (pa, pb) = (p(a).truncate(), p(b).truncate());
            if count[&(a.min(b), a.max(b))] != 1 || border(pa, pb) {
                continue;
            }
            let mid = (pa + pb) / 2.0;
            let d = (pb - pa).normalize_or(Vec2::X);
            let mouth = mouths.iter().any(|c| {
                let q = mid - c.p;
                q.dot(c.out).abs() < 0.6
                    && q.perp_dot(c.out).abs() < c.half + 0.4
                    && d.dot(c.out).abs() < 0.5
            });
            if mouth {
                continue;
            }
            *inward.entry(a).or_default() += d.perp();
            *inward.entry(b).or_default() += d.perp();
            sides.push((a, b, d.perp()));
        }
    }
    let miter = |i: u32, n: Vec2| {
        let m = inward[&i].normalize_or(n);
        m / m.dot(n).max(0.4)
    };
    sides
        .into_iter()
        .map(|(a, b, n)| Side {
            a: p(a),
            b: p(b),
            ia: miter(a, n),
            ib: miter(b, n),
        })
        .collect()
}

/// Sweeps a profile of (inward, up) points along a side.  Faces look toward
/// the profile's left.
fn sweep(out: &mut Builder, s: &Side, m: impl Into<crate::kit::Skin>, profile: &[(f32, f32)]) {
    let m = m.into();
    let at = |p: Vec3, i: Vec2, (x, z): (f32, f32)| p + (i * x).extend(z);
    for w in profile.windows(2) {
        out.quad(
            m,
            [
                at(s.a, s.ia, w[0]),
                at(s.b, s.ib, w[0]),
                at(s.b, s.ib, w[1]),
                at(s.a, s.ia, w[1]),
            ],
        );
    }
}

fn bridge(out: &mut Builder, s: &Sheet, rim: &[Side], m: &GroundMaterials) {
    for side in rim {
        // Outer face, top, then the inner face with a sloped foot.
        sweep(
            out,
            side,
            m.barrier,
            &[
                (0.0, -SLAB),
                (0.0, PARAPET),
                (0.24, PARAPET),
                (0.28, 0.32),
                (0.42, -0.02),
            ],
        );
    }
    out.shaded(70, |out| {
        for t in &s.triangles {
            let p = t.v.map(|i| s.positions[i as usize] - Vec3::Z * SLAB);
            out.tri(m.girder, [p[0], p[2], p[1]]);
        }
    });
}

/// Chain-link fence on the parapet, which keeps litter off the freeway below.
fn fence(out: &mut Builder, s: &Side, m: &GroundMaterials) {
    const TOP: f32 = 2.05;
    let at = |t: f32, z: f32| s.a.lerp(s.b, t) + (s.ia.lerp(s.ib, t) * 0.12).extend(z);
    let len = s.a.distance(s.b);
    let q = [
        at(0.0, PARAPET),
        at(1.0, PARAPET),
        at(1.0, TOP),
        at(0.0, TOP),
    ];
    let (w, h) = (len / 0.4, (TOP - PARAPET) / 0.4);
    let uv = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]].map(Vec2::from);
    out.quad_uv(m.chain_link, q, uv);
    let steel = Surface::MetalGalvanized;
    out.tube(steel, at(0.0, TOP), at(1.0, TOP), 0.022, 0.022, 4, false);
    let n = (len / 3.0).round().max(1.0);
    for i in 0..n as usize {
        let t = i as f32 / n;
        out.tube(
            steel,
            at(t, PARAPET - 0.3),
            at(t, TOP),
            0.035,
            0.035,
            5,
            false,
        );
    }
}

type Line = (Vec<DVec2>, Vec<f64>, f64, bool);

fn girders(out: &mut Builder, (p, z, half, heavy): &Line, m: &GroundMaterials) {
    let n = rtd_world::surface::ribbon::normals(p);
    let reach = half - 0.7;
    let count = if *heavy {
        (reach * 2.0 / 2.7).round().max(1.0) as i32
    } else {
        1
    };
    let depth = if *heavy { GIRDER } else { BEAM };
    out.shaded(120, |out| {
        for i in 1..p.len() {
            let mid = (p[i - 1] + p[i]) / 2.0;
            if !inside(mid) {
                continue;
            }
            for g in 0..=count {
                let o = -reach + 2.0 * reach * g as f64 / count as f64;
                let at = |k: usize, side: f64, dz: f32| {
                    (p[k] + n[k] * (o + side * 0.24))
                        .as_vec2()
                        .extend(z[k] as f32 + dz)
                };
                let (t, b) = (-SLAB + 0.02, -depth);
                let (i, j) = (i - 1, i);
                out.quad(
                    m.girder,
                    [at(j, 1.0, b), at(i, 1.0, b), at(i, 1.0, t), at(j, 1.0, t)],
                );
                out.quad(
                    m.girder,
                    [
                        at(i, -1.0, b),
                        at(j, -1.0, b),
                        at(j, -1.0, t),
                        at(i, -1.0, t),
                    ],
                );
                out.quad(
                    m.girder,
                    [at(i, 1.0, b), at(j, 1.0, b), at(j, -1.0, b), at(i, -1.0, b)],
                );
            }
        }
    });
}

fn inside(p: DVec2) -> bool {
    p.cmpge(DVec2::ZERO).all() && p.cmplt(DVec2::splat(512.0)).all()
}

fn piers(out: &mut Builder, (p, z, half, heavy): &Line, ground: &Drape, m: &GroundMaterials) {
    let s = rtd_world::surface::ribbon::cumulative(p);
    let len = s[s.len() - 1];
    let count = (len / SPAN).floor() as i32;
    let depth = if *heavy { GIRDER } else { BEAM };
    for k in 1..=count {
        let d = len * k as f64 / (count + 1) as f64;
        let i = s.partition_point(|&x| x < d).clamp(1, s.len() - 1);
        let t = (d - s[i - 1]) / (s[i] - s[i - 1]).max(1e-6);
        let c = p[i - 1].lerp(p[i], t);
        if !inside(c) {
            continue;
        }
        let top = (z[i - 1] + (z[i] - z[i - 1]) * t) as f32 - depth;
        let dir = (p[i] - p[i - 1]).normalize_or(DVec2::X).as_vec2();
        let (c, n, half) = (c.as_vec2(), dir.perp(), *half as f32);
        let columns = if half < 3.0 {
            1
        } else {
            (half * 2.0 / 5.5).ceil() as i32
        };
        let spots: Vec<Vec2> = (0..columns)
            .map(|q| {
                let f = (q as f32 + 0.5) / columns as f32 * 2.0 - 1.0;
                c + n * (f * half * 0.86)
            })
            .collect();
        // Never stand in a road or on a track.
        let blocked = spots.iter().any(|&q| {
            [Vec2::ZERO, Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y]
                .iter()
                .any(|o| {
                    ground.ground(q + *o * 1.4).is_none_or(|(z, g)| {
                        top - z < 1.2
                            || matches!(
                                g,
                                Ground::Road(_)
                                    | Ground::Gutter
                                    | Ground::TrackSlab
                                    | Ground::Ballast
                            )
                    })
                })
        });
        if blocked {
            continue;
        }
        let beam = if columns > 1 { 0.95 } else { 0.7 };
        let e = half - 0.3;
        let corner = |x: f32, y: f32, dz: f32| (c + n * x + dir * y).extend(top + dz);
        let w = 0.55;
        let box8 = [
            [
                corner(-e, -w, -beam),
                corner(e, -w, -beam),
                corner(e, -w, 0.0),
                corner(-e, -w, 0.0),
            ],
            [
                corner(e, w, -beam),
                corner(-e, w, -beam),
                corner(-e, w, 0.0),
                corner(e, w, 0.0),
            ],
            [
                corner(e, -w, -beam),
                corner(e, w, -beam),
                corner(e, w, 0.0),
                corner(e, -w, 0.0),
            ],
            [
                corner(-e, w, -beam),
                corner(-e, -w, -beam),
                corner(-e, -w, 0.0),
                corner(-e, w, 0.0),
            ],
            [
                corner(-e, w, -beam),
                corner(e, w, -beam),
                corner(e, -w, -beam),
                corner(-e, -w, -beam),
            ],
        ];
        out.shaded(150, |out| {
            for q in box8 {
                // `n` is to the left of `dir`, so the box is mirrored.
                out.quad(m.wall, [q[1], q[0], q[3], q[2]]);
            }
            for q in &spots {
                let Some((g, _)) = ground.ground(*q) else {
                    continue;
                };
                let r = if columns > 1 { 0.45 } else { 0.62 };
                out.tube(
                    m.wall,
                    q.extend(g - 0.6),
                    q.extend(top - beam),
                    r,
                    r,
                    14,
                    false,
                );
            }
        });
    }
}

/// Wall below the end of a deck.
fn abutment(out: &mut Builder, c: &Mouth, ground: &Drape, m: &GroundMaterials) {
    if !inside(c.p.as_dvec2()) {
        return;
    }
    let n = c.out.perp();
    let at = |x: f32, back: f32, z: f32| (c.p + n * x + c.out * back).extend(z);
    let below = |x: f32| {
        let q = c.p + n * x - c.out * 2.5;
        ground.ground(q).map_or(c.z - 5.0, |g| g.0).min(c.z - 1.0) - 0.8
    };
    let h = c.half;
    let (l, r) = (below(-h), below(h));
    out.shaded(140, |out| {
        // The seat below the girders, and the wall behind them.
        let seat = c.z - GIRDER;
        out.quad(
            m.wall,
            [
                at(-h, -0.7, l),
                at(h, -0.7, r),
                at(h, -0.7, seat),
                at(-h, -0.7, seat),
            ],
        );
        out.quad(
            m.wall,
            [
                at(h, -0.7, r),
                at(-h, -0.7, l),
                at(-h, -0.7, seat),
                at(h, -0.7, seat),
            ],
        );
        out.quad(
            m.wall,
            [
                at(-h, -0.7, seat),
                at(h, -0.7, seat),
                at(h, 0.0, seat),
                at(-h, 0.0, seat),
            ],
        );
        out.quad(
            m.wall,
            [
                at(h, -0.02, seat),
                at(-h, -0.02, seat),
                at(-h, -0.02, c.z - 0.1),
                at(h, -0.02, c.z - 0.1),
            ],
        );
        out.quad(
            m.wall,
            [
                at(-h, -0.02, seat),
                at(h, -0.02, seat),
                at(h, -0.02, c.z - 0.1),
                at(-h, -0.02, c.z - 0.1),
            ],
        );
        // Wing walls hold the approach fill.
        for (x, z) in [(-h, l), (h, r)] {
            // They stop short of pavement.
            let land = |back: f32| {
                let g = ground.ground(at(x, back, 0.0).truncate());
                g.filter(|g| !matches!(g.1, Ground::Road(_) | Ground::Gutter | Ground::Sidewalk))
            };
            let clear = (1..=11).map(|k| k as f32 * 0.5);
            let Some(back) = clear.take_while(|&b| land(b).is_some()).last() else {
                continue;
            };
            let top = c.z - 0.05;
            let end = land(back).map_or(top, |g| top.min(g.0 + 0.4));
            let a = [
                at(x, -0.7, z),
                at(x, back, end - 1.0),
                at(x, back, end),
                at(x, -0.7, top),
            ];
            out.quad(m.wall, a);
            out.quad(m.wall, [a[1], a[0], a[3], a[2]]);
        }
    });
}

/// Whether the ground covers a tunnel at a point of the floor.  A passage
/// through a building has none above.
fn buried(p: Vec3, ground: &Drape) -> bool {
    ground
        .ground(p.truncate())
        .is_none_or(|(z, _)| z > p.z + 1.5)
}

/// Meters from the floor of a tunnel to the ceiling, lower where the street
/// above leaves little room.
fn headroom(p: Vec3, ground: &Drape) -> f32 {
    match ground.ground(p.truncate()) {
        // Closer to the street, the light probes there would shine on the walls.
        Some((z, _)) if z > p.z + 1.5 => (z - p.z - 1.3).clamp(LOW, TUNNEL),
        Some(_) => TUNNEL,
        // The surface leaves out ground which lies too close above.
        None => LOW,
    }
}

fn tunnel(
    out: &mut Builder,
    s: &Sheet,
    rim: &[Side],
    ground: &Drape,
    covered: impl Fn(Vec3) -> bool,
    m: &GroundMaterials,
) {
    out.shaded(18, |out| {
        for side in rim {
            sweep(out, side, m.wall, &[(0.0, 4.0), (0.0, 0.25), (0.25, 0.0)]);
            let top = |p: Vec3| p + Vec3::Z * headroom(p, ground);
            let foot = Vec3::Z * 4.0;
            let (a, b) = (side.a, side.b);
            out.quad(m.wall, [top(a), top(b), b + foot, a + foot]);
        }
        for t in &s.triangles {
            let p = t.v.map(|i| s.positions[i as usize]);
            if !covered((p[0] + p[1] + p[2]) / 3.0) {
                continue;
            }
            let p = p.map(|p| p + Vec3::Z * headroom(p, ground));
            out.tri(m.wall, [p[0], p[2], p[1]]);
        }
    });
}

/// Top of a tunnel where the surface leaves out ground which lies close above.
fn lid(
    out: &mut Builder,
    s: &Sheet,
    rim: &[Side],
    ground: &Drape,
    covered: impl Fn(Vec3) -> bool,
    terrain: &dyn Fn(Vec2) -> f32,
    m: &GroundMaterials,
) {
    /// The ground stops a little way outside the walls.
    const REACH: f32 = 1.2;
    let open = |p: Vec3| covered(p) && ground.ground(p.truncate()).is_none();
    // Models of stations may pave the same place, so stay just below.
    let top = |p: Vec3| {
        let z = terrain(p.truncate()) - 0.1;
        p.with_z(z.max(p.z + headroom(p, ground) + 0.2))
    };
    for t in &s.triangles {
        let p = t.v.map(|i| s.positions[i as usize]);
        let middle = (p[0] + p[1] + p[2]) / 3.0;
        // Reach under the edge of the ground.
        if open(middle) || covered(middle) && p.into_iter().any(open) {
            out.tri(m.sidewalk, p.map(top));
        }
    }
    for side in rim.iter().filter(|s| open((s.a + s.b) / 2.0)) {
        let (a, b) = (top(side.a), top(side.b));
        let past = |p: Vec3, i: Vec2| p - (i * REACH).extend(0.0);
        let (c, d) = (past(a, side.ia), past(b, side.ib));
        out.quad(m.sidewalk, [a, c, d, b]);
        let foot = |p: Vec3| p.with_z(terrain(p.truncate()).min(p.z) - 0.4);
        out.quad(m.wall, [foot(c), foot(d), d, c]);
    }
}

/// Ceiling and outer walls over the part of a platform inside a tunnel.
fn gallery(
    out: &mut Builder,
    platform: &Platform,
    open: &[Vec3],
    ground: &Drape,
    m: &GroundMaterials,
) {
    const STEP: f32 = 2.0;
    let Platform { outline, top } = platform;
    let (center, axis, half) = bounding_box(outline);
    let covered = |p: Vec2| buried(p.extend(*top), ground);
    let ceiling = top + TUNNEL;
    let across = axis.perp();
    let steps = |half: f32| (half * 2.0 / STEP).ceil().max(1.0) as usize;
    let (nx, ny) = (steps(half.x), steps(half.y));
    out.shaded(18, |out| {
        for i in 0..nx {
            for j in 0..ny {
                let at = |i: usize, j: usize| {
                    center
                        + axis * half.x * (i as f32 / nx as f32 * 2.0 - 1.0)
                        + across * half.y * (j as f32 / ny as f32 * 2.0 - 1.0)
                };
                let q = [at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)];
                let mid = (q[0] + q[2]) / 2.0;
                let near = contains(outline, mid) || edge_distance(outline, mid) < STEP;
                if near && covered(mid) {
                    out.quad(m.wall, q.map(|p| p.extend(ceiling)));
                }
            }
        }
        for (k, &a) in outline.iter().enumerate() {
            let b = outline[(k + 1) % outline.len()];
            let n = (a.distance(b) / STEP).ceil().max(1.0);
            for i in 0..n as usize {
                let (p, q) = (a.lerp(b, i as f32 / n), a.lerp(b, (i as f32 + 1.0) / n));
                let mid = (p + q) / 2.0;
                let track = open.iter().any(|o| o.truncate().distance(mid) < STEP);
                if !track && covered(mid) {
                    let at = |p: Vec2, z: f32| p.extend(z);
                    out.quad(
                        m.wall,
                        [at(q, *top), at(p, *top), at(p, ceiling), at(q, ceiling)],
                    );
                }
            }
        }
    });
}

const SPRING: f32 = 1.9;
const RISE: f32 = 4.4;

/// Height of an arched lining, `x` meters from the middle.
fn lining(half: f32, x: f32) -> f32 {
    let k = (x / (half + 0.55)).clamp(-1.0, 1.0);
    SPRING + RISE * (1.0 - k * k).sqrt()
}

/// Points of an arched lining from one foot to the other: across, and up.
fn arch(half: f32) -> impl DoubleEndedIterator<Item = (f32, f32)> + Clone {
    let half = half + 0.55;
    std::iter::once((-half, -0.3))
        .chain((0..=16).map(move |k| {
            let a = std::f32::consts::PI * (1.0 - k as f32 / 16.0);
            (half * a.cos(), SPRING + RISE * a.sin())
        }))
        .chain([(half, -0.3)])
}

/// Concrete lining along a road, seen from the inside.
fn bore(out: &mut Builder, (p, z, half, _): &Line, m: &GroundMaterials) {
    let n = rtd_world::surface::ribbon::normals(p);
    let section: Vec<(f32, f32)> = arch(*half as f32).collect();
    out.shaded(30, |out| {
        for i in 1..p.len() {
            if !inside((p[i - 1] + p[i]) / 2.0) {
                continue;
            }
            let at = |k: usize, (x, y): (f32, f32)| {
                (p[k].as_vec2() + n[k].as_vec2() * x).extend(z[k] as f32 + y)
            };
            for w in section.windows(2) {
                // From the right foot over to the left one.
                let q = [at(i - 1, w[0]), at(i, w[0]), at(i, w[1]), at(i - 1, w[1])];
                out.quad(m.wall, [q[1], q[0], q[3], q[2]]);
            }
        }
    });
}

/// Concrete face with an arched opening.
fn arch_portal(out: &mut Builder, c: &Mouth, ground: &Drape, m: &GroundMaterials) {
    if !inside(c.p.as_dvec2()) {
        return;
    }
    let n = c.out.perp();
    let half = c.half - 0.5;
    let at = |x: f32, y: f32, back: f32| (c.p + n * x + c.out * back).extend(c.z + y);
    let wide = half + 2.6;
    let hill = ground
        .ground(c.p - c.out * 2.0)
        .map_or(8.5, |g| g.0 - c.z + 0.6);
    let top = hill.clamp(7.6, 10.0);
    // Straight up from each foot, then spread along the top.
    let outer = |(x, y): (f32, f32)| {
        if y < 2.0 {
            Vec2::new(wide.copysign(x), y)
        } else {
            let t = (y - 1.9) / 4.4;
            let up = 1.9 + (top - 1.9) * (t * 1.6).min(1.0);
            let side = 1.0 - ((t - 0.62) / 0.38).clamp(0.0, 1.0);
            Vec2::new(wide.copysign(x) * side.max(x.abs() / half * 0.9), up)
        }
    };
    let section: Vec<(f32, f32)> = arch(half).collect();
    for w in section.windows(2) {
        let (o0, o1) = (outer(w[0]), outer(w[1]));
        let ring = [
            at(w[0].0, w[0].1, 0.35),
            at(w[1].0, w[1].1, 0.35),
            at(o1.x, o1.y, 0.35),
            at(o0.x, o0.y, 0.35),
        ];
        out.quad(m.wall, [ring[1], ring[0], ring[3], ring[2]]);
        out.quad(m.wall, ring);
        // Depth of the ring.
        let lip = [
            at(w[0].0, w[0].1, 0.35),
            at(w[0].0, w[0].1, -0.1),
            at(w[1].0, w[1].1, -0.1),
            at(w[1].0, w[1].1, 0.35),
        ];
        out.quad(m.wall, lip);
        out.quad(m.wall, [lip[1], lip[0], lip[3], lip[2]]);
        let cap = [
            at(o0.x, o0.y, 0.35),
            at(o1.x, o1.y, 0.35),
            at(o1.x, o1.y, -2.5),
            at(o0.x, o0.y, -2.5),
        ];
        out.quad(m.wall, cap);
        out.quad(m.wall, [cap[1], cap[0], cap[3], cap[2]]);
    }
}

/// Face of the hill around a tunnel's opening.
fn portal(
    out: &mut Builder,
    c: &Mouth,
    ground: &Drape,
    platforms: &[Platform],
    m: &GroundMaterials,
) {
    if !inside(c.p.as_dvec2()) {
        return;
    }
    let n = c.out.perp();
    let at = |x: f32, back: f32, z: f32| (c.p + n * x + c.out * back).extend(z);
    let lintel = c.z + headroom((c.p - c.out * 3.0).extend(c.z), ground);
    let above = |x: f32| {
        let q = c.p + n * x - c.out * 1.5;
        ground.ground(q).map_or(lintel + 0.8, |g| g.0 + 0.4)
    };
    let (h, wide) = (c.half, c.half + 1.6);
    let top = above(0.0)
        .max(above(-h))
        .max(above(h))
        .clamp(lintel + 0.8, lintel + 4.0);
    // Riders walk past the portal along a platform.
    let foot = |x: f32| {
        let beside = platforms.iter().any(|p| p.beside(at(x, -0.3, c.z)));
        if beside { lintel } else { c.z - 0.5 }
    };
    let faces = [
        (-wide, -h, foot(-wide), top),
        (h, wide, foot(wide), top),
        (-h, h, lintel, top),
    ];
    for (x0, x1, z0, z1) in faces {
        for back in [0.05f32, -0.55] {
            let q = [
                at(x0, back, z0),
                at(x1, back, z0),
                at(x1, back, z1),
                at(x0, back, z1),
            ];
            // The front looks along `out`, whose left is `n`.
            if back > 0.0 {
                out.quad(m.wall, [q[1], q[0], q[3], q[2]]);
            } else {
                out.quad(m.wall, q);
            }
        }
        out.quad(
            m.wall,
            [
                at(x1, 0.05, z1),
                at(x0, 0.05, z1),
                at(x0, -0.55, z1),
                at(x1, -0.55, z1),
            ],
        );
    }
    out.quad(
        m.wall,
        [
            at(h, -0.55, lintel),
            at(-h, -0.55, lintel),
            at(-h, 0.05, lintel),
            at(h, 0.05, lintel),
        ],
    );
}
