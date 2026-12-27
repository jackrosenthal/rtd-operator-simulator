//! What holds roads up, and the walls and ceilings of tunnels.

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_4;

use glam::{DVec2, Vec2, Vec3};
use rtd_core::underpasses;
use rtd_core::world::{Area, AreaKind, EdgeIx, NodeIx, RailEdgeIx, RoadClass, RoadEdge};
use rtd_render::{Lod, MaterialId, Surface};
use rtd_world::surface::ribbon::{Ribbon, drivable};
use rtd_world::surface::{Ground, Level, Sheet, SurfaceBuilder};
use rtd_world::{Obstacle, ObstacleKind};

use crate::Placed;
use crate::drape::Drape;
use crate::kit::{Builder, Rng, Skin, bounding_box, contains, edge_distance, rgb, ring, segment};
use crate::paint::GroundMaterials;
use crate::{fracture, glyphs, rocks, tunnels};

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
/// The same for paths.  Boulder's guidelines ask for 8 to 10 feet.
const WALK: f32 = 2.7;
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

/// What the bridges and tunnels of one tile stand among.
struct Works<'a> {
    b: &'a SurfaceBuilder,
    edges: Vec<EdgeIx>,
    rails: Vec<RailEdgeIx>,
    platforms: Vec<Platform>,
    /// Pavement of the roads on bridges.
    decks: Vec<Ribbon>,
    ground: &'a Drape<'a>,
    origin: DVec2,
}

/// The ways on one sheet.
struct Ways {
    mouths: Vec<Mouth>,
    lines: Vec<Line>,
    /// Bored through rock, instead of built below a street.
    bored: bool,
    /// For people alone.
    walk: bool,
}

impl<'a> Works<'a> {
    /// Length of the wall to one side of a tunnel's opening, up to the train on
    /// the track beside.
    fn wing(&self, c: &Mouth, side: f32) -> f32 {
        const TRAIN: f32 = 1.75;
        const STEP: f32 = 0.2;
        let at = |q: [f32; 3]| Vec2::new(q[0], q[1]) - self.origin.as_vec2();
        let blocked = |long: f32| {
            let p = c.p + c.out.perp() * side * (c.half + long);
            self.rails.iter().any(|e| {
                let points = &self.b.rails.edges[e.ix()].points;
                points.windows(2).any(|w| {
                    (w[0][2] - c.z).abs() < 4.0 && segment(p, at(w[0]), at(w[1])).0 < TRAIN
                })
            })
        };
        let steps = (WING / STEP).round() as u32;
        let free = (1..=steps).take_while(|k| !blocked(*k as f32 * STEP));
        free.last()
            .map_or(0.0, |k| if k == steps { WING } else { k as f32 * STEP })
    }

    fn new(b: &'a SurfaceBuilder, areas: &[Area], ground: &'a Drape<'a>, origin: DVec2) -> Self {
        let platforms = areas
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
        let edges = b.edges_within(origin - 40.0, origin + 552.0);
        let bridge = |e: &&EdgeIx| {
            let e = &b.roads.edges[e.ix()];
            e.bridge && drivable(e.class)
        };
        let pavement = |&e: &EdgeIx| Ribbon::new(&b.roads, e, origin, &b.drift(e), |_| false);
        Self {
            b,
            decks: edges.iter().filter(bridge).map(pavement).collect(),
            edges,
            rails: b.rails_within(origin - 40.0, origin + 552.0),
            platforms,
            ground,
            origin,
        }
    }

    fn track_below(&self, p: Vec2, z: f32) -> bool {
        self.rails.iter().any(|e| {
            let points = &self.b.rails.edges[e.ix()].points;
            points.windows(2).any(|w| {
                let at = |q: [f32; 3]| Vec2::new(q[0], q[1]) - self.origin.as_vec2();
                w[0][2] < z - 4.0 && segment(p, at(w[0]), at(w[1])).0 < 2.4
            })
        })
    }

    fn freeway_below(&self, p: Vec2, z: f32) -> bool {
        let edges = self.edges.iter().map(|e| &self.b.roads.edges[e.ix()]);
        edges.filter(|e| e.class == RoadClass::Motorway).any(|e| {
            e.points.windows(2).any(|w| {
                let at = |q: [f32; 3]| Vec2::new(q[0], q[1]) - self.origin.as_vec2();
                w[0][2] < z - 4.0 && segment(p, at(w[0]), at(w[1])).0 < e.width() / 2.0 + 4.0
            })
        })
    }

    fn ways(&self, s: &Sheet) -> Ways {
        let (b, origin) = (self.b, self.origin);
        let mut mouths = Vec::new();
        let mut lines: Vec<Line> = Vec::new();
        let mut bored = !self.rails.iter().any(|e| b.rail_part(*e) == s.part);
        for &e in self.edges.iter().filter(|e| b.part(**e) == s.part) {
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
                let out = (r.p[i] - r.p[j]).normalize_or(DVec2::X);
                // Roads which fork right at the end leave the deck side by side.
                let ends = !b.roads.nodes[node.ix()].edges.iter().any(|o| {
                    let other = &b.roads.edges[o.ix()];
                    *o != e
                        && b.part(*o) == s.part
                        && drivable(other.class) == drivable(edge.class)
                        && leaving(other, node).dot(out) > -0.8
                });
                if ends {
                    mouths.push(Mouth {
                        p: r.p[i].as_vec2(),
                        out: out.as_vec2(),
                        half: r.half[i] as f32 + walk(edge) + 0.5,
                        z: r.z[i] as f32,
                    });
                } else if s.level == Level::Tunnel && drivable(edge.class) {
                    mouths.extend(fork(b, node, e, origin));
                }
            }
            lines.push((r.p, r.z, r.half[0], drivable(edge.class)));
        }
        for &e in self.rails.iter().filter(|e| b.rail_part(**e) == s.part) {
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
        let deep = |(p, z): (&DVec2, &f64)| {
            let cover = |g: (f32, Ground)| g.0 - *z as f32 >= HILL;
            !inside(*p) || self.ground.ground(p.as_vec2()).is_some_and(cover)
        };
        bored &= lines.iter().any(|(p, z, ..)| p.iter().zip(z).any(deep));
        Ways {
            walk: lines.iter().all(|l| !l.3),
            mouths,
            lines,
            bored,
        }
    }

    /// Whether `p`, on the side of a deck, lies on lanes: those of another deck,
    /// or those of the same deck where the road splits.
    fn overlapped(&self, p: Vec3) -> bool {
        /// Meters inside the other pavement.
        const DEEP: f64 = 0.6;
        /// Meters up or down to a deck at the same level.
        const LEVEL: f64 = 1.5;
        let q = p.truncate().as_dvec2();
        self.decks.iter().any(|r| {
            (1..r.p.len()).any(|i| {
                let d = r.p[i] - r.p[i - 1];
                let t = (q - r.p[i - 1]).dot(d) / d.length_squared().max(1e-9);
                let mix = |v: &[f64]| v[i - 1] + (v[i] - v[i - 1]) * t;
                (0.0..=1.0).contains(&t)
                    && q.distance(r.p[i - 1] + d * t) < mix(&r.half) - DEEP
                    && (mix(&r.z) - f64::from(p.z)).abs() < LEVEL
            })
        })
    }

    /// Whether `p`, on the side of a deck, lies in the way of trains on the next
    /// track.
    fn between_tracks(&self, p: Vec3) -> bool {
        /// Less than from a track to the side of the track's deck.
        const NEXT: f32 = 2.3;
        let q = p.truncate();
        self.rails.iter().any(|e| {
            let points = &self.b.rails.edges[e.ix()].points;
            points.windows(2).any(|w| {
                let [a, b] = [w[0], w[1]].map(|v| {
                    let xy = DVec2::new(v[0].into(), v[1].into()) - self.origin;
                    xy.as_vec2().extend(v[2])
                });
                let (d, t) = segment(q, a.truncate(), b.truncate());
                d < NEXT && (a.lerp(b, t).z - p.z).abs() < 1.0
            })
        })
    }

    /// Whether traffic turns off right past the end of a deck.
    fn corner(&self, c: &Mouth) -> bool {
        const NEAR: f64 = 14.0;
        self.edges.iter().any(|e| {
            let e = &self.b.roads.edges[e.ix()];
            let turns = |node, end: [f32; 3]| {
                let p = DVec2::new(end[0].into(), end[1].into()) - self.origin;
                p.distance(c.p.as_dvec2()) < NEAR
                    && leaving(e, node).dot(c.out.as_dvec2()).abs() < 0.8
            };
            drivable(e.class)
                && !e.bridge
                && !e.tunnel
                && (turns(e.from, e.points[0]) || turns(e.to, e.points[e.points.len() - 1]))
        })
    }

    /// The sides of a sheet, without those inside a deck which several ways
    /// share.  Lanes of a freeway which run the same way have only paint
    /// between, e.g., express lanes and the other lanes, and walks line and
    /// cross the street.  A turning bus cuts the corner at the end of a deck.
    fn open(
        &self,
        s: &Sheet,
        mouths: &[Mouth],
        rim: Vec<Side>,
        drapes: &[(u32, Drape)],
    ) -> Vec<Side> {
        /// Meters without a parapet at a corner.
        const CORNER: f32 = 3.0;
        if s.level != Level::Bridge {
            return rim;
        }
        let deck = self.deck(s.part);
        let walk = deck == Deck::Walk;
        let street = |c: &&Mouth| deck == Deck::Street && self.corner(c);
        let corners: Vec<&Mouth> = mouths.iter().filter(street).collect();
        let out = |side: &Side| -(side.ia + side.ib).normalize_or_zero();
        let level = |side: &Side, d: &Drape| {
            let mid = side.a.midpoint(side.b);
            // A wheel would drop through a slit between the decks.
            let beyond = mid.truncate() + out(side) * 0.05;
            d.ground(beyond).is_some_and(|g| (g.0 - mid.z).abs() < 0.3)
        };
        let joined = |side: &Side| {
            let mid = side.a.midpoint(side.b);
            let at_corner = |c: &&Mouth| {
                let q = mid.truncate() - c.p;
                q.dot(c.out).abs() < CORNER && q.perp_dot(c.out).abs() < c.half + 2.0
            };
            if corners.iter().any(at_corner)
                || !walk && (self.overlapped(mid) || self.between_tracks(mid))
            {
                return true;
            }
            // The map draws a path closer than a wide road leaves room for.
            let road = |d: &(u32, Drape)| {
                let g = d.1.ground(mid.truncate() + out(side) * 0.3);
                g.is_some_and(|g| matches!(g.1, Ground::Road(_)) && (g.0 - mid.z).abs() < 1.0)
            };
            if walk && drapes.iter().any(road) {
                return true;
            }
            let others = drapes.iter().filter(|d| d.0 != 0 && d.0 != s.part);
            others.filter(|d| level(side, &d.1)).any(|d| {
                let parts = [s.part, d.0];
                let ways = parts.map(|part| self.freeway(part, mid.truncate()));
                matches!(ways, [Some(a), Some(b)] if a.dot(b) > 0.9)
                    || matches!(
                        parts.map(|part| self.deck(part)),
                        [Deck::Walk, Deck::Street] | [Deck::Street, Deck::Walk]
                    )
            })
        };
        let in_lane = |side: &Side| {
            let mut others = drapes.iter().filter(|d| d.0 != s.part);
            let flush = others.any(|d| level(side, &d.1));
            self.in_lane(side, flush)
        };
        let walled = |side: &Side| {
            let mid = side.a.midpoint(side.b).truncate();
            crate::stations::mccaslin::walled(mid + self.origin.as_vec2())
        };
        let sides = rim.into_iter();
        whole(
            sides
                .filter(|q| !joined(q) && !in_lane(q) && !walled(q))
                .collect(),
        )
    }

    /// Whether a side stands in the lanes of a road, and runs across them unless
    /// `along`.
    fn in_lane(&self, side: &Side, along: bool) -> bool {
        let mid = side.a.midpoint(side.b);
        let run = (side.b - side.a).truncate().normalize_or_zero();
        let edges = self.edges.iter().map(|e| &self.b.roads.edges[e.ix()]);
        edges.filter(|e| drivable(e.class)).any(|e| {
            e.points.windows(2).any(|w| {
                let [a, b] = [w[0], w[1]].map(|q| {
                    let p = DVec2::new(q[0].into(), q[1].into()) - self.origin;
                    p.as_vec2().extend(q[2])
                });
                let way = (b - a).truncate().normalize_or_zero();
                let (d, t) = segment(mid.truncate(), a.truncate(), b.truncate());
                (along || way.dot(run).abs() < 0.7)
                    && t > 0.0
                    && t < 1.0
                    && d < e.width() / 2.0 - 0.3
                    && (a.lerp(b, t).z - mid.z).abs() < 0.5
            })
        })
    }

    fn deck(&self, part: u32) -> Deck {
        let edges = self.edges.iter().filter(|e| self.b.part(**e) == part);
        let mut deck = Deck::Other;
        for class in edges.map(|e| self.b.roads.edges[e.ix()].class) {
            match class {
                RoadClass::Motorway => return Deck::Other,
                c if drivable(c) => deck = Deck::Street,
                _ if deck == Deck::Other => deck = Deck::Walk,
                _ => {}
            }
        }
        deck
    }

    /// The way that traffic runs on the closest road of a freeway's sheet, unless
    /// lanes run both ways.
    fn freeway(&self, part: u32, p: Vec2) -> Option<Vec2> {
        let edges = self.edges.iter().filter(|e| self.b.part(**e) == part);
        let edges = edges.map(|e| &self.b.roads.edges[e.ix()]);
        let near = edges
            .filter(|e| e.class == RoadClass::Motorway)
            .flat_map(|e| {
                e.points.windows(2).map(move |w| {
                    let [a, b] = [w[0], w[1]]
                        .map(|q| (DVec2::new(q[0].into(), q[1].into()) - self.origin).as_vec2());
                    (segment(p, a, b).0, (b - a).normalize_or_zero(), e)
                })
            });
        let (_, way, e) = near.min_by(|a, b| a.0.total_cmp(&b.0))?;
        let forward = e.lanes.first()?.forward;
        let one = e.lanes.iter().all(|l| l.forward == forward);
        one.then_some(if forward { way } else { -way })
    }

    /// Whether the end of a deck rests on a wall.  Tracks and platforms below
    /// leave no room for one.
    fn walled(&self, c: &Mouth) -> bool {
        ![-1.0, -0.5, 0.0, 0.5, 1.0].iter().any(|k| {
            let p = c.p + c.out.perp() * c.half * *k;
            [-0.7, 1.5, 4.0].iter().any(|back| {
                let p = p + c.out * *back;
                let below = |q: &Platform| q.top < c.z - 2.5 && q.near(p);
                self.platforms.iter().any(below) || self.track_below(p, c.z)
            })
        })
    }

    /// Whether `p` lies on a buried platform.  The map marks the paths along
    /// those as tunnels.
    fn on_platform(&self, ways: &Ways, p: Vec3) -> bool {
        ways.walk && self.platforms.iter().any(|q| q.near(p.truncate()))
    }

    /// Sides of a tunnel which are walls, and the middle of those which are open
    /// to a platform.
    fn walls(&self, ways: &Ways, rim: Vec<Side>) -> (Vec<Side>, Vec<Vec3>) {
        let mut open = Vec::new();
        let walls = rim.into_iter().filter(|side| {
            let mid = (side.a + side.b) / 2.0;
            if self.on_platform(ways, mid) {
                return false;
            }
            if self.platforms.iter().any(|p| p.beside(mid)) {
                open.push(mid);
                return false;
            }
            !crate::stations::opens(mid.truncate() + self.origin.as_vec2())
                && !self.between_tracks(mid)
                && buried(mid, self.ground)
        });
        (walls.collect(), open)
    }

    /// Whether a tunnel has a ceiling at `p`.
    fn covered(&self, ways: &Ways, p: Vec3) -> bool {
        // Floors at a bend reach past the portal.
        let past = |c: &Mouth| {
            let q = p.truncate() - c.p;
            (-0.4..3.0).contains(&q.dot(c.out)) && q.perp_dot(c.out).abs() < c.half + 2.0
        };
        buried(p, self.ground) && !self.on_platform(ways, p) && !ways.mouths.iter().any(past)
    }

    /// Whether a wall stands around the opening of a tunnel.
    fn faced(&self, ways: &Ways, c: &Mouth) -> bool {
        let within = c.p - c.out * 3.0;
        self.covered(ways, within.extend(c.z)) && !self.on_platform(ways, c.p.extend(c.z))
    }
}

/// Sheets of bridges and tunnels, without those which have a model.
fn parts(sheets: &[Sheet], origin: DVec2) -> impl Iterator<Item = &Sheet> {
    let modeled = move |s: &Sheet| {
        crate::stations::plaza::footbridge(s, origin) || crate::props::grounds::models(s, origin)
    };
    sheets.iter().filter(move |s| s.part > 0 && !modeled(s))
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
    let mut open: Vec<Vec3> = Vec::new();
    let ground = &drapes.first()?.1;
    let works = Works::new(b, areas, ground, origin);
    for s in parts(sheets, origin) {
        let ways = works.ways(s);
        let Ways {
            mouths,
            lines,
            bored,
            walk,
        } = &ways;
        let edges = works.edges.iter().filter(|e| b.part(**e) == s.part);
        let edges: Vec<&RoadEdge> = edges.map(|e| &b.roads.edges[e.ix()]).collect();
        if s.level == Level::Tunnel {
            let hall = |p: Vec3| crate::stations::opens(p.truncate() + origin.as_vec2());
            let covered =
                |p: Vec3| inside(p.truncate().as_dvec2()) && buried(p, ground) && !hall(p);
            for &e in &edges {
                let half = e.width() / 2.0;
                let ceiling = |p: Vec3, x: f32| match bored {
                    true => lining(half, x),
                    false => headroom(p, ground, *walk),
                };
                tunnels::road_fixtures(&mut out, e, origin, m, ceiling, covered);
            }
            let base = Drape::new(s);
            for &e in works.rails.iter().filter(|e| b.rail_part(**e) == s.part) {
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
        let rim = works.open(s, mouths, rim(s, mouths, ground), drapes);
        match s.level {
            Level::Bridge => {
                bridge(&mut out, s, &rim, *walk, m);
                let carries = |c: fn(RoadClass) -> bool| edges.iter().any(|e| c(e.class));
                if carries(drivable) && !carries(|c| c == RoadClass::Motorway) {
                    let over = |s: &&Side| works.freeway_below(s.a.midpoint(s.b).truncate(), s.a.z);
                    for side in rim.iter().filter(over) {
                        fence(&mut out, side, m);
                    }
                }
                for l in lines {
                    girders(&mut out, l, m);
                    let decks = drapes.iter().filter(|d| d.0 != 0 && d.0 != s.part);
                    let decks: Vec<&Drape> = decks.map(|d| &d.1).collect();
                    piers(&mut out, l, ground, &decks, m);
                }
                for c in mouths.iter().filter(|c| works.walled(c)) {
                    abutment(&mut out, c, ground, m);
                }
            }
            Level::Tunnel if *bored => {
                for l in lines {
                    bore(&mut out, l, m);
                }
                for c in mouths {
                    if masonry(c, origin) {
                        stone_portal(&mut out, c, ground, origin, m);
                    } else {
                        arch_portal(&mut out, c, ground, origin, m);
                    }
                }
            }
            Level::Tunnel => {
                let (rim, gaps) = works.walls(&ways, rim);
                open.extend(gaps);
                let covered = |p: Vec3| works.covered(&ways, p);
                let hall = |p: Vec3| crate::stations::opens(p.truncate() + origin.as_vec2());
                let ceiling = |p| covered(p) && !hall(p);
                let poured = edges.iter().any(|e| crate::stations::poured(e));
                let wall = if poured { m.lining } else { m.wall };
                tunnel(&mut out, s, &rim, ground, ceiling, *walk, wall);
                let station = |p: Vec2| crate::stations::junction::builds(p + origin.as_vec2());
                if !walk {
                    let covered = |p: Vec3| covered(p) && !station(p.truncate());
                    lid(&mut out, s, &rim, ground, covered, terrain, m);
                }
                let faced = |c: &&Mouth| works.faced(&ways, c) && !station(c.p);
                for c in mouths.iter().filter(faced) {
                    let wings = [-1.0, 1.0].map(|side| works.wing(c, side));
                    portal(&mut out, c, ground, wings, *walk, &works.platforms, m);
                }
            }
            Level::Base => {}
        }
    }
    if let Some(base) = sheets.iter().find(|s| s.level == Level::Base) {
        for side in drops(base, ground, origin) {
            railing(&mut out, &side, m);
        }
    }
    // Ground with measured heights has models of the stairs.
    let modeled: Vec<Vec<Vec2>> = (underpasses::measured().iter())
        .flat_map(|u| u.courts.iter().filter(|c| !c.z.is_empty()))
        .map(|c| c.ring.iter().map(|p| (*p - origin).as_vec2()).collect())
        .collect();
    let edges = works.edges.iter().map(|e| &b.roads.edges[e.ix()]);
    for e in edges.filter(|e| !drivable(e.class) && !e.bridge && !e.tunnel) {
        for w in e.points.windows(2) {
            let ends =
                [w[0], w[1]].map(|q| (Vec3::from(q).as_dvec3() - origin.extend(0.0)).as_vec3());
            let mid = ends[0].midpoint(ends[1]).truncate();
            if modeled.iter().any(|r| contains(r, mid)) {
                continue;
            }
            steps(&mut out, ends, e.width(), ground, m);
        }
    }
    for s in underpasses::measured().iter().flat_map(|u| &u.steps) {
        let end = |k: usize| (s.ends[k] - origin).extend(s.z[k]).as_vec3();
        steps(&mut out, [end(0), end(1)], s.width as f32, ground, m);
    }
    crate::median::build(&mut out, b, drapes, origin, m);
    if !open.is_empty() {
        for p in &works.platforms {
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

/// The parapets and walls which `build` draws.
pub(crate) fn solids(
    b: &SurfaceBuilder,
    sheets: &[Sheet],
    drapes: &[(u32, Drape)],
    areas: &[Area],
    origin: DVec2,
) -> Vec<Obstacle> {
    let mut out = Vec::new();
    let Some((_, ground)) = drapes.first() else {
        return out;
    };
    let mut add = |a: Vec2, b: Vec2, radius: f32, z: [f32; 2]| {
        out.push(Obstacle {
            a: origin + a.as_dvec2(),
            b: origin + b.as_dvec2(),
            radius: radius.into(),
            z: (z[0].into(), z[1].into()),
            kind: ObstacleKind::Barrier,
        });
    };
    let works = Works::new(b, areas, ground, origin);
    for s in parts(sheets, origin) {
        let ways = works.ways(s);
        let rim = works.open(s, &ways.mouths, rim(s, &ways.mouths, ground), drapes);
        match s.level {
            Level::Bridge => {
                for q in &rim {
                    let mid = |p: Vec3, inward: Vec2| p.truncate() + inward * 0.14;
                    let z = [q.a.z.min(q.b.z), q.a.z.max(q.b.z) + PARAPET];
                    add(mid(q.a, q.ia), mid(q.b, q.ib), 0.14, z);
                }
                // TODO: Add the piers once the map's ways to Denver Airport Station
                // are right.  Those ways turn too tightly for a bus beside a pier.
                // Test with the AB1, the AT, and the 104L to the airport.
                let within = |c: &&Mouth| inside(c.p.as_dvec2()) && works.walled(c);
                for c in ways.mouths.iter().filter(within) {
                    let at = |x: f32| c.p + c.out.perp() * x - c.out * 0.7;
                    let foot = below(c, ground, -c.half).min(below(c, ground, c.half));
                    add(at(-c.half), at(c.half), 0.0, [foot, c.z - GIRDER]);
                }
            }
            Level::Tunnel if ways.bored => {
                for (p, z, half, _) in &ways.lines {
                    let n = rtd_world::surface::ribbon::normals(p);
                    let wide = half + LINING;
                    for i in (1..p.len()).filter(|&i| inside((p[i - 1] + p[i]) / 2.0)) {
                        let (low, high) = (z[i - 1].min(z[i]), z[i - 1].max(z[i]));
                        let z = [low as f32, high as f32 + SPRING];
                        for side in [wide, -wide] {
                            let at = |k: usize| (p[k] + n[k] * side).as_vec2();
                            add(at(i - 1), at(i), 0.0, z);
                        }
                    }
                }
                for c in ways.mouths.iter().filter(|c| inside(c.p.as_dvec2())) {
                    for side in [1.0, -1.0] {
                        let at = |x: f32| c.p + c.out.perp() * side * (c.half + x) + c.out * 0.35;
                        add(at(0.05), at(2.1), 0.0, [c.z, c.z + SPRING]);
                    }
                }
            }
            Level::Tunnel => {
                for q in works.walls(&ways, rim).0 {
                    // Traffic passes over a shallow tunnel.
                    let mid = (q.a + q.b) / 2.0;
                    let over = ground.ground(mid.truncate()).map_or(f32::INFINITY, |g| g.0);
                    let [a, b] = eaves(&q, ground, ways.walk);
                    let z = [q.a.z.min(q.b.z), a.z.min(b.z).min(over)];
                    add(q.a.truncate(), q.b.truncate(), 0.0, z);
                }
                let within = |c: &&Mouth| inside(c.p.as_dvec2()) && works.faced(&ways, c);
                for c in ways.mouths.iter().filter(within) {
                    let top = face(c, ground, ways.walk).1.min(c.z + LOW);
                    for side in [1.0, -1.0] {
                        let at = |x: f32| c.p + c.out.perp() * side * (c.half + x) - c.out * 0.25;
                        let foot = at(WING).extend(c.z);
                        if works.wing(c, side) == WING
                            && !works.platforms.iter().any(|p| p.beside(foot))
                        {
                            add(at(0.3), at(1.3), 0.3, [c.z, top]);
                        }
                    }
                }
            }
            Level::Base => {}
        }
    }
    out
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

#[derive(Clone, Copy, PartialEq)]
enum Deck {
    Street,
    Walk,
    /// Of a freeway or of tracks.
    Other,
}

/// Leaves out short stubs of a parapet which stand alone, except at the tile's
/// borders, where the next tile goes on.
fn whole(sides: Vec<Side>) -> Vec<Side> {
    const SHORT: f32 = 2.5;
    let key = |p: Vec3| [p.x.to_bits(), p.y.to_bits()];
    let border = |p: Vec3| [p.x, p.y].iter().any(|&v| v == 0.0 || v == 512.0);
    let mut at: HashMap<[u32; 2], Vec<usize>> = HashMap::new();
    for (i, s) in sides.iter().enumerate() {
        at.entry(key(s.a)).or_default().push(i);
        at.entry(key(s.b)).or_default().push(i);
    }
    let mut keep: Vec<Option<bool>> = vec![None; sides.len()];
    for i in 0..sides.len() {
        if keep[i].is_some() {
            continue;
        }
        let mut run = vec![i];
        keep[i] = Some(true);
        let mut k = 0;
        while let Some(s) = run.get(k).map(|&i| &sides[i]) {
            for &j in [s.a, s.b].iter().flat_map(|p| &at[&key(*p)]) {
                if keep[j].is_none() {
                    keep[j] = Some(true);
                    run.push(j);
                }
            }
            k += 1;
        }
        let long: f32 = run.iter().map(|&i| sides[i].a.distance(sides[i].b)).sum();
        let cut = |i: &usize| border(sides[*i].a) || border(sides[*i].b);
        if long < SHORT && !run.iter().any(cut) {
            run.iter().for_each(|&i| keep[i] = Some(false));
        }
    }
    let mut keep = keep.into_iter();
    let mut sides = sides;
    sides.retain(|_| keep.next().flatten().unwrap_or(true));
    sides
}

/// The way a road runs from one of its nodes.
fn leaving(e: &RoadEdge, node: NodeIx) -> DVec2 {
    let n = e.points.len();
    let (i, j) = if e.from == node {
        (0, 1)
    } else {
        (n - 1, n - 2)
    };
    let at = |i: usize| DVec2::new(e.points[i][0].into(), e.points[i][1].into());
    (at(j) - at(i)).normalize_or_zero()
}

/// Side of a sheet: both ends, and the inward direction at each.
struct Side {
    a: Vec3,
    b: Vec3,
    ia: Vec2,
    ib: Vec2,
}

/// Outer sides of a sheet, without its mouths and the tile's borders.
fn rim(s: &Sheet, mouths: &[Mouth], ground: &Drape) -> Vec<Side> {
    // Where several roads share the end of a deck, the lanes go on beyond the
    // mouth of each, as do walks, and pavement around tracks.
    let goes_on = |mid: Vec3, out: Vec2| {
        let near = |c: &Mouth| {
            let q = mid.truncate() - c.p;
            q.dot(c.out).abs() < 4.0 && q.perp_dot(c.out).abs() < c.half + 6.0
        };
        let paved = |g: Ground| {
            matches!(
                g,
                Ground::Road(_)
                    | Ground::Gutter
                    | Ground::TrackSlab
                    | Ground::BusPad
                    | Ground::Sidewalk
                    | Ground::CurbRamp
                    | Ground::Tactile
                    | Ground::Paving
                    | Ground::Path
            )
        };
        s.level == Level::Bridge
            && mouths.iter().any(near)
            && ground
                .ground(mid.truncate() + out * 0.5)
                .is_some_and(|(z, g)| paved(g) && (z - mid.z).abs() < 0.3)
    };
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
            if mouth || goes_on(p(a).midpoint(p(b)), -d.perp()) {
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

fn bridge(out: &mut Builder, s: &Sheet, rim: &[Side], walk: bool, m: &GroundMaterials) {
    for side in rim {
        if walk {
            railing(out, side, m);
            continue;
        }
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

/// Low curb and black railing along a path's bridge.
fn railing(out: &mut Builder, s: &Side, m: &GroundMaterials) {
    const CURB: f32 = 0.15;
    const TOP: f32 = 1.1;
    const BARS: usize = 4;
    const POST: f32 = 2.0;
    sweep(
        out,
        s,
        m.barrier,
        &[(0.0, -SLAB), (0.0, CURB), (0.2, CURB), (0.2, -0.02)],
    );
    let black = Skin::new(Surface::MetalPainted.into(), rgb(0x1f2022));
    let at = |t: f32, z: f32| s.a.lerp(s.b, t) + (s.ia.lerp(s.ib, t) * 0.1).extend(z);
    for i in 1..=BARS {
        let z = CURB + (TOP - CURB) * i as f32 / BARS as f32;
        let r = if i == BARS { 0.03 } else { 0.016 };
        out.tube(black, at(0.0, z), at(1.0, z), r, r, 5, false);
    }
    let n = (s.a.distance(s.b) / POST).round().max(1.0);
    for i in 0..n as usize {
        let t = i as f32 / n;
        out.tube(black, at(t, CURB - 0.05), at(t, TOP), 0.03, 0.03, 5, false);
    }
}

/// Tops of the walls above paths to a tunnel, with the drop at the right.
/// Measured underpasses have models of their railings.
fn drops(base: &Sheet, ground: &Drape, origin: DVec2) -> Vec<Side> {
    /// Meters down which need a railing.
    const DROP: f32 = 0.75;
    let known: Vec<DVec2> = underpasses::measured()
        .iter()
        .flat_map(|u| {
            u.courts
                .iter()
                .flat_map(|c| c.ring.iter().map(|p| *p - origin))
        })
        .collect();
    let modeled = |p: Vec2| known.iter().any(|k| k.distance(p.as_dvec2()) < 12.0);
    let walls = base.triangles.iter().filter(|t| t.ground == Ground::Wall);
    walls
        .filter_map(|t| {
            let p = t.v.map(|i| base.positions[i as usize]);
            let k = (0..3).min_by(|&a, &b| p[a].z.total_cmp(&p[b].z))?;
            // The triangle lies at the left of its sides, as seen from above.
            let (low, b, a) = (p[k], p[(k + 1) % 3], p[(k + 2) % 3]);
            if a.z.min(b.z) - low.z < DROP {
                return None;
            }
            let away = -(b - a).truncate().normalize_or_zero().perp();
            let away = if (low - a).truncate().dot(away) > 0.0 {
                -away
            } else {
                away
            };
            let (a, b) = match (b - a).truncate().perp_dot(away) > 0.0 {
                true => (a, b),
                false => (b, a),
            };
            let mid = a.midpoint(b).truncate();
            // Streets and tracks in a cut have barriers instead.
            let floor = ground.ground(mid - away * 0.6)?.1;
            let other = matches!(
                floor,
                Ground::Road(_)
                    | Ground::Gutter
                    | Ground::Shoulder
                    | Ground::Ballast
                    | Ground::TrackSlab
            );
            let skip = other || modeled(mid) || a.distance(b) < 0.05;
            (!skip).then_some(Side {
                a,
                b,
                ia: away,
                ib: away,
            })
        })
        .collect()
}

/// Steps on a path steeper than any ramp.
fn steps(out: &mut Builder, ends: [Vec3; 2], width: f32, ground: &Drape, m: &GroundMaterials) {
    /// Rise for each meter of a ramp, at the most.
    const RAMP: f32 = 0.35;
    const RISER: f32 = 0.16;
    let [low, high] = if ends[0].z < ends[1].z {
        ends
    } else {
        [ends[1], ends[0]]
    };
    let run = (high - low).truncate();
    let rise = high.z - low.z;
    let mid = low.midpoint(high);
    let open = |p: Vec3| {
        let near = ground.ground(p.truncate());
        near.is_some_and(|(z, _)| (z - p.z).abs() < 0.4)
    };
    if rise < 0.3 || rise < RAMP * run.length() || !inside(mid.truncate().as_dvec2()) || !open(mid)
    {
        return;
    }
    let count = (rise / RISER).round().max(1.0);
    let side = (run.normalize_or_zero().perp() * width / 2.0).extend(0.0);
    let (tread, riser) = (run.extend(0.0) / count, Vec3::Z * rise / count);
    for i in 0..count as usize {
        let foot = low + (tread + riser) * i as f32;
        let (near, far) = (foot + riser, foot + riser + tread);
        out.quad(
            m.sidewalk,
            [foot + side, foot - side, near - side, near + side],
        );
        out.quad(
            m.sidewalk,
            [near + side, near - side, far - side, far + side],
        );
        out.tri(m.sidewalk, [foot - side, far - side, near - side]);
        out.tri(m.sidewalk, [foot + side, near + side, far + side]);
    }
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

/// Meters from the middle of a column to the pavement, where there is room and
/// where there is little.
const ROOMY: f32 = 3.0;
const NARROW: f32 = 1.4;
/// How far a pier may move along the deck for more room.
const SHIFTS: [f64; 5] = [0.0, 3.0, -3.0, 6.0, -6.0];

/// Columns below a deck, which stand in a row across.
struct Pier {
    c: Vec2,
    dir: Vec2,
    half: f32,
    /// Below the girders.
    top: f32,
    spots: Vec<Vec2>,
}

impl Pier {
    fn radius(&self) -> f32 {
        if self.spots.len() > 1 { 0.45 } else { 0.62 }
    }
}

fn columns((p, z, half, heavy): &Line, ground: &Drape, decks: &[&Drape]) -> Vec<Pier> {
    let s = rtd_world::surface::ribbon::cumulative(p);
    let len = s[s.len() - 1];
    let count = (len / SPAN).floor() as i32;
    let depth = if *heavy { GIRDER } else { BEAM };
    let mut out = Vec::new();
    let at = |d: f64| {
        let i = s.partition_point(|&x| x < d).clamp(1, s.len() - 1);
        let t = (d - s[i - 1]) / (s[i] - s[i - 1]).max(1e-6);
        let c = p[i - 1].lerp(p[i], t);
        let top = (z[i - 1] + (z[i] - z[i - 1]) * t) as f32 - depth;
        let dir = (p[i] - p[i - 1]).normalize_or(DVec2::X).as_vec2();
        let half = *half as f32;
        let columns = if half < 3.0 {
            1
        } else {
            (half * 2.0 / 5.5).ceil() as i32
        };
        let spots = (0..columns)
            .map(|q| {
                let f = (q as f32 + 0.5) / columns as f32 * 2.0 - 1.0;
                c.as_vec2() + dir.perp() * (f * half * 0.86)
            })
            .collect();
        Pier {
            c: c.as_vec2(),
            dir,
            half,
            top,
            spots,
        }
    };
    // Never stand in a road or on a track, nor reach through another bridge.
    let blocked = |pier: &Pier, clear: f32| {
        let mut around = pier.spots.iter().flat_map(|&q| {
            let ring = (0..8).map(|i| Vec2::from_angle(i as f32 * std::f32::consts::FRAC_PI_4));
            ring.chain([Vec2::ZERO]).map(move |o| q + o * clear)
        });
        around.any(|q| {
            ground.ground(q).is_none_or(|(z, g)| {
                let through = |d: &&Drape| {
                    let deck = d.ground(q).map(|h| h.0);
                    deck.is_some_and(|h| (z + 1.0..pier.top).contains(&h))
                };
                pier.top - z < 1.2
                    || decks.iter().any(through)
                    || matches!(
                        g,
                        Ground::Road(_) | Ground::Gutter | Ground::TrackSlab | Ground::Ballast
                    )
            })
        })
    };
    for k in 1..=count {
        let d = len * k as f64 / (count + 1) as f64;
        let first = at(d);
        if !inside(first.c.as_dvec2()) || blocked(&first, NARROW) {
            continue;
        }
        // The front of a bus swings over the curb in tight turns.
        let roomy = SHIFTS
            .into_iter()
            .map(|shift| at(d + shift))
            .find(|pier| inside(pier.c.as_dvec2()) && !blocked(pier, ROOMY));
        out.push(roomy.unwrap_or(first));
    }
    out
}

fn piers(out: &mut Builder, line: &Line, ground: &Drape, decks: &[&Drape], m: &GroundMaterials) {
    for pier in columns(line, ground, decks) {
        let r = pier.radius();
        let Pier {
            c,
            dir,
            half,
            top,
            spots,
        } = pier;
        let n = dir.perp();
        let beam = if spots.len() > 1 { 0.95 } else { 0.7 };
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

/// Foot of the wall below the end of a deck, `x` meters from the middle.
fn below(c: &Mouth, ground: &Drape, x: f32) -> f32 {
    let q = c.p + c.out.perp() * x - c.out * 2.5;
    ground.ground(q).map_or(c.z - 5.0, |g| g.0).min(c.z - 1.0) - 0.8
}

/// Wall below the end of a deck.
fn abutment(out: &mut Builder, c: &Mouth, ground: &Drape, m: &GroundMaterials) {
    if !inside(c.p.as_dvec2()) {
        return;
    }
    let n = c.out.perp();
    let at = |x: f32, back: f32, z: f32| (c.p + n * x + c.out * back).extend(z);
    let h = c.half;
    let (l, r) = (below(c, ground, -h), below(c, ground, h));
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
/// above leaves little room.  A path fits below any street, but vehicles need
/// their height.
fn headroom(p: Vec3, ground: &Drape, walk: bool) -> f32 {
    // Closer to the street, the light probes there would shine on the walls.
    let room = |gap: f32| match walk {
        true => (gap - 0.4).min(WALK),
        false => (gap - 1.3).clamp(LOW, TUNNEL),
    };
    match ground.ground(p.truncate()) {
        Some((z, _)) if z > p.z + 1.5 => room(z - p.z),
        Some(_) if walk => WALK,
        Some(_) => TUNNEL,
        // The tile may end between a path and the street above.
        None if walk => {
            let above = (0..32).filter_map(|i| {
                let way = Vec2::from_angle((i % 8) as f32 * FRAC_PI_4);
                let q = p.truncate() + way * (1 + i / 8) as f32;
                ground.ground(q).map(|g| g.0).filter(|z| *z > p.z + 1.5)
            });
            above.reduce(f32::max).map_or(WALK, |z| room(z - p.z))
        }
        // The surface leaves out ground which lies too close above.
        None => LOW,
    }
}

/// The ceiling above `p`.  Where `p` lies in the open, the height comes from
/// the `middle` of the piece, so that no corner reaches up through a street.
fn roof(p: Vec3, middle: Vec3, ground: &Drape, walk: bool) -> Vec3 {
    let at = if buried(p, ground) { p } else { middle };
    p + Vec3::Z * headroom(at, ground, walk)
}

/// Top of a tunnel's wall at both ends.
fn eaves(q: &Side, ground: &Drape, walk: bool) -> [Vec3; 2] {
    let middle = (q.a + q.b) / 2.0;
    [q.a, q.b].map(|p| roof(p, middle, ground, walk))
}

fn tunnel(
    out: &mut Builder,
    s: &Sheet,
    rim: &[Side],
    ground: &Drape,
    covered: impl Fn(Vec3) -> bool,
    walk: bool,
    wall: MaterialId,
) {
    out.shaded(18, |out| {
        for side in rim {
            sweep(out, side, wall, &[(0.0, 0.25), (0.25, 0.0)]);
            let [a, b] = eaves(side, ground, walk);
            let foot = Vec3::Z * 0.25;
            out.quad(wall, [a, b, side.b + foot, side.a + foot]);
        }
        for t in &s.triangles {
            let p = t.v.map(|i| s.positions[i as usize]);
            let middle = (p[0] + p[1] + p[2]) / 3.0;
            if !covered(middle) {
                continue;
            }
            let p = p.map(|p| roof(p, middle, ground, walk));
            out.tri(wall, [p[0], p[2], p[1]]);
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
        p.with_z(z.max(p.z + headroom(p, ground, false) + 0.2))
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

/// Floor to the top of a hill which tunnels are bored through.  Streets and
/// parks on lids lie lower, and have flat ceilings.
const HILL: f32 = 9.5;
const SPRING: f32 = 1.9;
const RISE: f32 = 4.4;
/// From the pavement to the lining.
const LINING: f64 = 0.55;

/// Height of an arched lining, `x` meters from the middle.
fn lining(half: f32, x: f32) -> f32 {
    let k = (x / (half + LINING as f32)).clamp(-1.0, 1.0);
    SPRING + RISE * (1.0 - k * k).sqrt()
}

/// Points of an arched lining from one foot to the other: across, and up.
fn arch(half: f32) -> impl DoubleEndedIterator<Item = (f32, f32)> + Clone {
    let half = half + LINING as f32;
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
fn arch_portal(out: &mut Builder, c: &Mouth, ground: &Drape, origin: DVec2, m: &GroundMaterials) {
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
    brow(out, c, (wide, top - 0.4), ground, origin, m);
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

/// The west end of the tunnel in Boulder Canyon has a face of stone, unlike
/// the east end.
fn masonry(c: &Mouth, origin: DVec2) -> bool {
    let tunnel = rtd_core::geo::project(40.0056, -105.3349);
    c.out.x < 0.0 && (origin + c.p.as_dvec2()).distance(tunnel) < 200.0
}

/// Face of pink stone in steps, with a ring of pale blocks around an arched
/// opening.
fn stone_portal(out: &mut Builder, c: &Mouth, ground: &Drape, origin: DVec2, m: &GroundMaterials) {
    /// Depth of the blocks around the opening.
    const RING: f32 = 1.1;
    const FOOT: f32 = -0.4;
    const CAP: f32 = 0.34;
    if !inside(c.p.as_dvec2()) {
        return;
    }
    // To the right for drivers who enter.
    let n = c.out.perp();
    let at = |x: f32, y: f32, front: f32| (c.p + n * x + c.out * front).extend(c.z + y);
    let half = c.half - 0.5;
    let open = half + LINING as f32;
    let wide = open + 2.3;
    let land = |x: f32, back: f32| {
        let g = ground.ground(c.p + n * x - c.out * back);
        g.map_or(8.5, |g| g.0 - c.z)
    };
    let top = (land(0.0, 2.0) + 0.6).clamp(8.4, 9.6);
    brow(out, c, (wide, top - 1.1), ground, origin, m);

    let pink = rgb(0xffe4f4);
    let buff = rgb(0xfff0d4);
    let mut steps = vec![
        (-wide, -0.67 * open, top - 0.35, pink),
        (-0.67 * open, 0.84 * open, top, pink),
        (0.84 * open, wide, top - 0.35, pink),
    ];
    // The wall goes on to the left as far as the hill stands behind.
    let wing = (1..=8)
        .map(|k| wide + 0.5 * k as f32)
        .take_while(|&x| land(-x, 2.0) > 4.0)
        .last();
    if let Some(x) = wing {
        steps.insert(0, (-x, -wide, top - 0.7, buff));
    }

    let stone = Surface::Stone.into();
    let (around, over) = (open + RING - 0.2, RISE + RING - 0.2);
    let facing = c.out.extend(0.0);
    let along = n.extend(0.0).extend(1.0);
    for &(x0, x1, high, color) in &steps {
        let arc = (0..=16)
            .map(|k| -around * (std::f32::consts::PI * k as f32 / 16.0).cos())
            .filter(|x| (x0 + 0.02..x1 - 0.02).contains(x));
        let xs: Vec<f32> = std::iter::once(x0).chain(arc).chain([x1]).collect();
        for w in xs.windows(2) {
            let above = w[0].midpoint(w[1]).abs() < around;
            let low = |x: f32| match above {
                true => SPRING + over * (1.0 - (x / around).powi(2)).max(0.0).sqrt(),
                false => FOOT,
            };
            let corners = [
                (w[0], low(w[0])),
                (w[1], low(w[1])),
                (w[1], high),
                (w[0], high),
            ];
            // Larger stones than those of buildings.
            let v = corners.map(|(x, y)| {
                let uv = Vec2::new(x, y) * 0.42;
                out.vertex(at(x, y, 0.3), facing, along, uv, color)
            });
            out.indices(stone, &[v[0], v[1], v[2], v[0], v[2], v[3]]);
        }
        let mut rng = Rng::at(x0, high);
        let count = ((x1 - x0) / 1.2).round().max(1.0);
        for k in 0..count as usize {
            let x = |k: usize| x0 + (x1 - x0) * k as f32 / count;
            let (a, b) = (x(k) + 0.01, x(k + 1) - 0.01);
            let (y0, y1) = (high, high + CAP);
            let skin = pale(&mut rng);
            out.quad(
                skin,
                [
                    at(a, y0, 0.44),
                    at(b, y0, 0.44),
                    at(b, y1, 0.44),
                    at(a, y1, 0.44),
                ],
            );
            out.quad(
                skin,
                [
                    at(a, y1, 0.44),
                    at(b, y1, 0.44),
                    at(b, y1, -0.5),
                    at(a, y1, -0.5),
                ],
            );
            out.quad(
                skin,
                [
                    at(b, y0, 0.3),
                    at(a, y0, 0.3),
                    at(a, y0, 0.44),
                    at(b, y0, 0.44),
                ],
            );
        }
        for (x, f0, f1) in [(x0, -2.5, 0.3), (x1, 0.3, -2.5)] {
            // Only the ends of the wall reach the ground.
            let low = if x.abs() < wide - 0.01 {
                high - 0.4
            } else {
                FOOT
            };
            let q = [
                at(x, low, f0),
                at(x, low, f1),
                at(x, high + CAP, f1),
                at(x, high + CAP, f0),
            ];
            out.quad(Skin::new(stone, color), q);
        }
    }

    // Blocks from the left foot over the crown to the right foot, as pairs of
    // points on the opening and on the outside.
    const COURSES: usize = 3;
    const BLOCKS: usize = 21;
    let course = |k: usize| FOOT + (SPRING - FOOT) * k as f32 / COURSES as f32;
    let leg = |x: f32, k: usize| {
        [
            Vec2::new(open * x, course(k)),
            Vec2::new((open + RING) * x, course(k)),
        ]
    };
    let bend = |k: usize| {
        let (sin, cos) = (std::f32::consts::PI * k as f32 / BLOCKS as f32).sin_cos();
        [0.0, RING].map(|r| Vec2::new(-(open + r) * cos, SPRING + (RISE + r) * sin))
    };
    let joints: Vec<[Vec2; 2]> = (0..COURSES)
        .map(|k| leg(-1.0, k))
        .chain((0..=BLOCKS).map(bend))
        .chain((0..COURSES).rev().map(|k| leg(1.0, k)))
        .collect();
    let mortar = Skin::new(Surface::ConcreteWall.into(), rgb(0x8c847a));
    let mut rng = Rng::at(c.p.x, c.p.y);
    for w in joints.windows(2) {
        let [a, b] = [w[0], w[1]];
        let front = |[a0, a1]: [Vec2; 2], [b0, b1]: [Vec2; 2], d: f32| {
            [a0, b0, b1, a1].map(|p| at(p.x, p.y, d))
        };
        out.quad(mortar, front(a, b, 0.38));
        let gap = 0.014 / a[1].distance(b[1]);
        let cut = |t: f32| [a[0].lerp(b[0], t), a[1].lerp(b[1], t)];
        let skin = pale(&mut rng);
        out.quad(skin, front(cut(gap), cut(1.0 - gap), 0.42));
        let lip = [(a, 0.42), (a, -0.1), (b, -0.1), (b, 0.42)];
        out.quad(skin, lip.map(|(p, d)| at(p[0].x, p[0].y, d)));
    }

    // Clearance.
    let paint = |hex: u32| Skin::new(Surface::MetalPainted.into(), rgb(hex));
    let (x, y) = (0.45 * open, SPRING + RISE + 0.75);
    let (w, h) = (1.1, 0.34);
    out.quad(
        paint(0xf7b500),
        [(-w, -h), (w, -h), (w, h), (-w, h)].map(|p| at(x + p.0, y + p.1, 0.46)),
    );
    for piece in glyphs::word("14 FT 11 IN", 1.8, 0.34) {
        if let [a, b, c] = piece[..] {
            let q = [a, b, c].map(|p| at(x + p.x, y - 0.17 + p.y, 0.47));
            out.tri(paint(0x101010), q);
        }
    }
}

/// Gray to buff stone of blocks cut to size.
fn pale(rng: &mut Rng) -> Skin {
    let color = rng.pick(&[
        rgb(0xfffaf0),
        rgb(0xf0ece4),
        rgb(0xfff0dc),
        rgb(0xe0dcd6),
        rgb(0xf6e4d0),
    ]);
    Skin::new(Surface::ConcreteWall.into(), color)
}

/// From the opening of a tunnel to the ends of the wall around it.
const WING: f32 = 1.6;

/// Bottom and top of the wall above a tunnel's opening.
fn face(c: &Mouth, ground: &Drape, walk: bool) -> (f32, f32) {
    let lintel = c.z + headroom((c.p - c.out * 3.0).extend(c.z), ground, walk);
    let above = |x: f32, back: f32| ground.ground(c.p + c.out.perp() * x - c.out * back);
    let h = c.half;
    let top = [-h, 0.0, h]
        .map(|x| above(x, 1.5).map_or(lintel + 0.8, |g| g.0 + 0.4))
        .into_iter()
        .fold(f32::MIN, f32::max)
        .clamp(lintel + if walk { 0.3 } else { 0.8 }, lintel + 4.0);
    if !walk {
        return (lintel, top);
    }
    // The wall ends below a street which reaches this far.
    let street = [-h - WING, -h, 0.0, h, h + WING]
        .into_iter()
        .filter_map(|x| above(x, 0.3))
        .filter(|g| matches!(g.1, Ground::Road(_) | Ground::Gutter | Ground::Shoulder))
        .map(|g| g.0 - 0.05)
        .fold(f32::MAX, f32::min);
    (lintel, top.min(street.max(lintel)))
}

/// Rock from the top of a portal back to where the ground goes on.  The ground
/// is open over a road until the hill covers the ceiling.
fn brow(
    out: &mut Builder,
    c: &Mouth,
    (wide, top): (f32, f32),
    ground: &Drape,
    origin: DVec2,
    m: &GroundMaterials,
) {
    const ACROSS: usize = 8;
    const UP: usize = 6;
    let foot = |i: usize| c.p + c.out.perp() * wide * (2.0 * i as f32 / ACROSS as f32 - 1.0);
    let land = |i: usize, k: usize| {
        let p = foot(i) - c.out * (0.5 * k as f32);
        let (z, g) = ground.ground(p)?;
        matches!(g, Ground::Land(_)).then_some((p, z))
    };
    let first: Option<Vec<usize>> = (0..=ACROSS)
        .map(|i| (1..80).find(|&k| land(i, k).is_some_and(|(_, z)| z > c.z + 5.0)))
        .collect();
    let Some(first) = first else { return };
    let columns: Option<Vec<[Vec3; 2]>> = (0..=ACROSS)
        .map(|i| {
            // A slanting hill leaves one side open for longer.
            let around = &first[i.saturating_sub(1)..=(i + 1).min(ACROSS)];
            // Under the edge, so that no gap shows.
            let far = around
                .iter()
                .filter_map(|&k| Some((k, land(i, k + 3).or(land(i, k))?)));
            let (_, (p, z)) = far.max_by_key(|f| f.0)?;
            let low = (foot(i) - c.out * 0.3).extend((c.z + top).min(z));
            Some([low, p.extend(z - 0.1)])
        })
        .collect();
    let Some(columns) = columns else { return };
    let facing = (c.out + Vec2::splat(1e-4)).extend(0.5).normalize();
    let along = c.out.perp().extend(0.0).extend(1.0);
    let grid: Vec<Vec<u32>> = columns
        .iter()
        .enumerate()
        .map(|(i, [low, high])| {
            (0..=UP)
                .map(|j| {
                    let p = low.lerp(*high, j as f32 / UP as f32);
                    let (push, color) = rocks::stone(origin, p, facing);
                    let border = i == 0 || i == ACROSS || j == 0 || j == UP;
                    let p = p + facing * if border { 0.0 } else { push };
                    let uv = fracture::Side::new(origin, facing).uv(p);
                    out.vertex(p, facing, along, uv, color)
                })
                .collect()
        })
        .collect();
    for (a, b) in grid.iter().zip(&grid[1..]) {
        for j in 0..UP {
            out.indices(m.cliff, &[a[j], b[j], b[j + 1], a[j], b[j + 1], a[j + 1]]);
        }
    }
}

/// Face of the hill around a tunnel's opening.
fn portal(
    out: &mut Builder,
    c: &Mouth,
    ground: &Drape,
    wings: [f32; 2],
    walk: bool,
    platforms: &[Platform],
    m: &GroundMaterials,
) {
    if !inside(c.p.as_dvec2()) {
        return;
    }
    let n = c.out.perp();
    let at = |x: f32, back: f32, z: f32| (c.p + n * x + c.out * back).extend(z);
    let (lintel, top) = face(c, ground, walk);
    let h = c.half;
    let [left, right] = wings.map(|w| h + w);
    // Riders walk past the portal along a platform.
    let foot = |x: f32| {
        let beside = platforms.iter().any(|p| p.beside(at(x, -0.3, c.z)));
        if beside { lintel } else { c.z - 0.5 }
    };
    let faces = [
        (-left, -h, foot(-left), top),
        (h, right, foot(right), top),
        (-h, h, lintel, top),
    ];
    for (x0, x1, z0, z1) in faces.into_iter().filter(|f| f.1 > f.0) {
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
