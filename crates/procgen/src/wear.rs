//! What years of traffic, weather, and utility crews leave on pavement:
//! joints, cracks, patches, manholes, drains, and oil.

use std::f64::consts::TAU;

use glam::{DVec2, Vec2};
use rtd_core::world::{EdgeIx, LaneKind, Prop, PropKind, RoadClass, RoadEdge, Surface};
use rtd_render::{MaterialId, MeshData};
use rtd_world::surface::ribbon::{Drift, Ribbon, street};
use rtd_world::surface::{Ground, SurfaceBuilder};

use crate::drape::{Corner, Drape};
use crate::noise::{Dice, hash, value};
use crate::paint::GroundMaterials;
use crate::stations::boulder;
use crate::yards::Yards;
use crate::{glyphs, markings};

const LIFT: f32 = 0.0015;

struct Road<'a> {
    e: &'a RoadEdge,
    r: Ribbon,
    drift: Drift,
}

impl Road<'_> {
    /// Point and direction at `s` along the edge, `o` to the right.
    fn at(&self, s: f64, o: f64) -> (DVec2, DVec2) {
        let r = &self.r;
        let k = r.s.partition_point(|&x| x <= s).clamp(1, r.s.len() - 1);
        let t = (s - r.s[k - 1]) / (r.s[k] - r.s[k - 1]).max(1e-6);
        let d = (r.p[k] - r.p[k - 1]).normalize_or(DVec2::X);
        (r.p[k - 1].lerp(r.p[k], t) - d.perp() * o, d)
    }
}

struct Brush<'a> {
    out: &'a mut MeshData,
    drape: &'a Drape<'a>,
    origin: DVec2,
}

fn on_road(t: &rtd_world::surface::Triangle) -> bool {
    matches!(t.ground, Ground::Road(_) | Ground::BusPad)
}

impl Brush<'_> {
    fn polygon(&mut self, m: MaterialId, p: &[DVec2], color: [f32; 4], lift: f32) {
        let mut q: Vec<Vec2> = p.iter().map(|p| p.as_vec2()).collect();
        glyphs::orient(&mut q);
        let c: Vec<Corner> = q.iter().map(|&p| Corner::new(p, p, color)).collect();
        self.drape.polygon(self.out, m, &c, lift, on_road);
    }

    /// Wandering strip through `points`.
    fn stroke(&mut self, m: MaterialId, points: &[DVec2], width: f64, color: [f32; 4]) {
        for w in points.windows(2) {
            let d = (w[1] - w[0]).normalize_or(DVec2::X);
            let (n, e) = (d.perp() * (width / 2.0), d * (width * 0.3));
            self.polygon(
                m,
                &[w[0] - n - e, w[1] - n + e, w[1] + n + e, w[0] + n - e],
                color,
                LIFT,
            );
        }
    }

    fn world(&self, p: DVec2) -> DVec2 {
        self.origin + p
    }
}

/// Adds wear on one sheet.  Decals blend in order, so call this before the
/// markings.
#[allow(clippy::too_many_arguments)]
pub fn build(
    out: &mut MeshData,
    b: &SurfaceBuilder,
    props: &[Prop],
    drape: &Drape,
    part: u32,
    edges: &[EdgeIx],
    origin: DVec2,
    yards: &Yards,
    m: &GroundMaterials,
) {
    let stops: Vec<DVec2> = props
        .iter()
        .filter(|p| matches!(p.kind, PropKind::BusStopSign { .. }))
        .map(|p| DVec2::new(p.pos[0] as f64, p.pos[1] as f64) - origin)
        .collect();
    if part == 0 {
        let mut brush = Brush { out, drape, origin };
        for [a, b] in boulder::joints() {
            let (a, b) = (a - origin, b - origin);
            if near(a) || near(b) {
                brush.stroke(m.sealant, &[a, b], 0.024, JOINT);
            }
        }
    }
    for &ix in edges {
        let e = &b.roads.edges[ix.ix()];
        let bare = matches!(e.surface, Surface::Gravel | Surface::Dirt);
        if b.part(ix) != part || !street(e.class) || bare {
            continue;
        }
        let drift = b.drift(ix);
        let road = Road {
            e,
            r: markings::rounded(Ribbon::new(&b.roads, ix, origin, &drift, |_| false), e),
            drift,
        };
        let mut brush = Brush { out, drape, origin };
        let mut dice = Dice::new(hash(ix.0 as i64, 3, 99));
        match e.surface {
            Surface::Concrete => joints(&mut brush, &road, yards, m),
            Surface::Asphalt => asphalt(&mut brush, &road, &mut dice, m),
            _ => {}
        }
        oil(&mut brush, &road, yards, m);
        if e.class == RoadClass::Motorway {
            shoulders(&mut brush, &road, m);
        }
        if e.surface == Surface::Asphalt && e.class <= RoadClass::Tertiary && !markings::rebuilt(e)
        {
            pads(&mut brush, &road, &stops, m);
        }
        if !e.bridge && !e.tunnel && road.drift.curbed {
            covers(&mut brush, &road, &mut dice, m);
            grates(&mut brush, &road, &mut dice, m);
        }
    }
}

fn near(p: DVec2) -> bool {
    p.cmpge(DVec2::splat(-4.0)).all() && p.cmple(DVec2::splat(516.0)).all()
}

const JOINT: [f32; 4] = [1.0, 1.0, 1.0, 0.8];

/// Sawn joints every 15 feet, and between lanes.
fn joints(brush: &mut Brush, road: &Road, yards: &Yards, m: &GroundMaterials) {
    let len = road.r.len();
    // Diamond grinding leaves the narrow joints of a freeway hard to see.
    let (wide, alpha) = match road.e.class {
        RoadClass::Motorway => (0.008, 0.45),
        _ => (0.012, 0.8),
    };
    let mut s = 2.3;
    while s < len {
        let half = road.drift.half(road.e, s);
        let (a, d) = road.at(s, -half);
        let (b, _) = road.at(s, half);
        let c = (a + b) / 2.0;
        let poured = yards.poured(brush.drape, c) || boulder::jointed(brush.world(c));
        if (near(a) || near(b)) && !poured {
            let e = d * wide;
            brush.polygon(
                m.sealant,
                &[a - e, a + e, b + e, b - e],
                [1.0, 1.0, 1.0, alpha],
                LIFT,
            );
        }
        s += 4.6;
    }
    for i in 0..road.e.lanes.len().saturating_sub(1) {
        let o = road.e.lane_offset(i) as f64 + road.e.lanes[i].width as f64 / 2.0;
        along(
            brush,
            road,
            0.0,
            len,
            |s| o + road.drift.lane(i, s) + 0.12,
            |b, p| {
                if !yards.poured(b.drape, p[0]) && !boulder::jointed(b.world(p[0])) {
                    b.stroke(m.sealant, p, 2.0 * wide, [1.0, 1.0, 1.0, alpha]);
                }
            },
        );
    }
}

/// Calls `f` with points every few meters between `a` and `b`.
fn along(
    brush: &mut Brush,
    road: &Road,
    a: f64,
    b: f64,
    o: impl Fn(f64) -> f64,
    mut f: impl FnMut(&mut Brush, &[DVec2]),
) {
    let n = ((b - a) / 8.0).ceil().max(1.0) as usize;
    let p: Vec<DVec2> = (0..=n)
        .map(|i| {
            let s = a + (b - a) * i as f64 / n as f64;
            road.at(s, o(s)).0
        })
        .collect();
    for w in p.windows(2).filter(|w| near(w[0]) || near(w[1])) {
        f(brush, w);
    }
}

fn asphalt(brush: &mut Brush, road: &Road, dice: &mut Dice, m: &GroundMaterials) {
    // CDOT mills and repaves freeways before large cracks spread.
    if markings::rebuilt(road.e) || road.e.class == RoadClass::Motorway {
        return;
    }
    let len = road.r.len();
    let half = road.r.half[0];
    let (mid, _) = road.at(len / 2.0, 0.0);
    // Denver resurfaces block by block.
    let age = value(brush.world(mid), 260.0, 31) as f64;
    let sealed = [1.0, 1.0, 1.0, 0.92];
    // Transverse cracks from the cold, sealed with tar.
    let gap = 7.0 + 30.0 * (1.0 - age).powi(2);
    let mut s = dice.range(2.0, 14.0) as f64;
    while s < len - 2.0 {
        let (p, _) = road.at(s, 0.0);
        if near(p) {
            let (from, to) = match (dice.roll() * 3.0) as u32 {
                0 => (-half, half * dice.range(-0.2, 0.6) as f64),
                1 => (half * dice.range(-0.6, 0.2) as f64, half),
                _ => (-half, half),
            };
            let n = ((to - from) / 1.1).ceil() as usize;
            let mut wander = 0.0;
            let line: Vec<DVec2> = (0..=n)
                .map(|i| {
                    wander += dice.range(-0.16, 0.16) as f64;
                    let o = from + (to - from) * i as f64 / n as f64;
                    road.at(s + wander, o).0
                })
                .collect();
            let wide = dice.range(0.035, 0.075) as f64;
            brush.stroke(m.sealant, &line, wide, sealed);
        }
        s += gap * dice.range(0.5, 1.6) as f64;
    }
    // Cracks where paving passes meet, near lane lines.
    for i in 0..road.e.lanes.len().saturating_sub(1) {
        if dice.roll() as f64 > 0.25 + 0.6 * age {
            continue;
        }
        let o = road.e.lane_offset(i) as f64 + road.e.lanes[i].width as f64 / 2.0;
        let mut s = dice.range(0.0, 25.0) as f64;
        while s < len - 4.0 {
            let end = (s + dice.range(8.0, 45.0) as f64).min(len);
            let n = ((end - s) / 2.2).ceil() as usize;
            let mut wander = 0.22;
            let line: Vec<DVec2> = (0..=n)
                .map(|k| {
                    wander = (wander + dice.range(-0.07, 0.07) as f64).clamp(0.08, 0.5);
                    let at = s + (end - s) * k as f64 / n as f64;
                    road.at(at, o + wander).0
                })
                .collect();
            for w in line.windows(2).filter(|w| near(w[0])) {
                brush.stroke(m.sealant, w, 0.045, sealed);
            }
            s = end + dice.range(6.0, 60.0) as f64;
        }
    }
    // Utility cuts and patches, darker than the old surface.
    let count = (len / 55.0 * (0.4 + age)).round() as i32;
    for _ in 0..count {
        let s = dice.range(3.0, (len - 3.0).max(3.1) as f32) as f64;
        let o = dice.range(-0.85, 0.85) as f64 * half;
        let across = dice.roll() < 0.35;
        let (l, w) = if across {
            (dice.range(0.8, 1.3) as f64, dice.range(3.0, 7.0) as f64)
        } else {
            (dice.range(1.6, 7.0) as f64, dice.range(1.0, 2.4) as f64)
        };
        let (p, d) = road.at(s, o);
        if !near(p) {
            continue;
        }
        let n = d.perp();
        let (a, b) = (d * (l / 2.0), n * (w / 2.0));
        let c = [p - a - b, p + a - b, p + a + b, p - a + b];
        let shade = dice.range(0.72, 1.0);
        brush.polygon(m.patch, &c, [shade, shade, shade, 0.95], LIFT);
        for k in 0..4 {
            brush.stroke(m.sealant, &[c[k], c[(k + 1) % 4]], 0.06, sealed);
        }
    }
}

/// Dark streaks in the middle of lanes, strongest where traffic waits, and
/// polished wheel paths.
fn oil(brush: &mut Brush, road: &Road, yards: &Yards, m: &GroundMaterials) {
    let len = road.r.len();
    let traffic = match road.e.class {
        RoadClass::Motorway | RoadClass::Trunk | RoadClass::Primary => 1.0,
        RoadClass::Secondary | RoadClass::Busway => 0.8,
        RoadClass::Tertiary => 0.5,
        _ => 0.22,
    };
    for (i, l) in road.e.lanes.iter().enumerate() {
        if !matches!(l.kind, LaneKind::Drive | LaneKind::Bus | LaneKind::Express) {
            continue;
        }
        let to = if l.forward {
            road.e.control_to
        } else {
            road.e.control_from
        };
        let waits = to != rtd_core::world::Control::None;
        let center = |s: f64| road.e.lane_offset(i) as f64 + road.drift.lane(i, s);
        let n = (len / 9.0).ceil().max(1.0) as usize;
        for k in 0..n {
            let (s0, s1) = (len * k as f64 / n as f64, len * (k + 1) as f64 / n as f64);
            let (a, da) = road.at(s0, center(s0));
            let (b, db) = road.at(s1, center(s1));
            if !near(a) && !near(b) || yards.poured(brush.drape, a) && yards.poured(brush.drape, b)
            {
                continue;
            }
            let strength = |s: f64, p: DVec2| {
                let from = if l.forward { len - s } else { s };
                let queue = if waits {
                    (1.0 - from / 45.0).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let patchy = 0.55 + 0.9 * value(brush.world(p), 11.0, 41);
                (0.10 + 0.20 * queue as f32) * traffic * patchy
            };
            let (sa, sb) = (strength(s0, a), strength(s1, b));
            // Soft across: clear at the sides, dark in the middle.
            for (o0, o1, d0, d1) in [(-0.62, 0.0, 0.0, 1.0f32), (0.0, 0.62, 1.0, 0.0)] {
                let dark = [0.06f32, 0.055, 0.05];
                let c = |p: DVec2, d: DVec2, o: f64, a: f32| {
                    let q = (p - d.perp() * o).as_vec2();
                    Corner::new(q, q, [dark[0], dark[1], dark[2], a])
                };
                let quad = [
                    c(a, da, o1, sa * d1),
                    c(b, db, o1, sb * d1),
                    c(b, db, o0, sb * d0),
                    c(a, da, o0, sa * d0),
                ];
                brush
                    .drape
                    .polygon(brush.out, m.stain, &quad, LIFT * 0.7, on_road);
            }
        }
    }
}

/// Dust on freeway shoulders, which tires keep off the lanes.
fn shoulders(brush: &mut Brush, road: &Road, m: &GroundMaterials) {
    const TAN: [f32; 3] = [0.72, 0.62, 0.49];
    let alpha = match road.e.surface {
        Surface::Concrete => 0.08,
        _ => 0.11,
    };
    let len = road.r.len();
    for (i, l) in road.e.lanes.iter().enumerate() {
        // Tires cross the buffer beside express lanes.
        let buffer = i > 0 && road.e.lanes[i - 1].kind == LaneKind::Express;
        if l.kind != LaneKind::Shoulder || buffer {
            continue;
        }
        let n = (len / 16.0).ceil().max(1.0) as usize;
        let at = |k: usize, side: f64| {
            let s = len * k as f64 / n as f64;
            let o = f64::from(road.e.lane_offset(i)) + road.drift.lane(i, s);
            road.at(s, o + side * f64::from(l.width) / 2.0).0
        };
        for k in 0..n {
            let q = [at(k, -1.0), at(k + 1, -1.0), at(k + 1, 1.0), at(k, 1.0)];
            if q.iter().any(|p| near(*p)) {
                let [r, g, b] = TAN;
                brush.polygon(m.stain, &q, [r, g, b, alpha], LIFT * 0.6);
            }
        }
    }
}

/// Concrete slabs in the curb lane, where stopping buses would rut asphalt.
fn pads(brush: &mut Brush, road: &Road, stops: &[DVec2], m: &GroundMaterials) {
    const LENGTH: f64 = 24.0;
    let len = road.r.len();
    let r = &road.r;
    for &p in stops {
        let mut best = (f64::MAX, 0.0, 0.0);
        for i in 1..r.p.len() {
            let d = r.p[i] - r.p[i - 1];
            let t = ((p - r.p[i - 1]).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
            let q = r.p[i - 1] + d * t;
            let far = p.distance(q);
            if far < best.0 {
                let side = -d.perp_dot(p - r.p[i - 1]);
                best = (far, r.s[i - 1] + d.length() * t, side.signum());
            }
        }
        let (far, s, side) = best;
        let half = road.drift.half(road.e, s);
        if !(half..half + 3.5).contains(&far) {
            continue;
        }
        let world = brush.world(p).round().as_i64vec2();
        // About half of the busy streets' stops have one.
        if hash(world.x, world.y, 51).is_multiple_of(2) {
            continue;
        }
        let i = if side > 0.0 {
            road.e.lanes.len() - 1
        } else {
            0
        };
        let forward = road.e.lanes[i].forward;
        let (a, b) = if forward {
            (s - LENGTH + 2.5, s + 2.5)
        } else {
            (s - 2.5, s + LENGTH - 2.5)
        };
        let (a, b) = (a.max(1.0), b.min(len - 1.0));
        if b - a < 9.0 {
            continue;
        }
        let wide = (road.e.lanes[i].width as f64).max(3.0);
        let n = ((b - a) / 4.0).round().max(1.0) as usize;
        let at = |k: usize, o: f64| {
            let s = a + (b - a) * k as f64 / n as f64;
            let half = road.drift.half(road.e, s);
            road.at(s, side * (half - o)).0
        };
        let sealed = [1.0, 1.0, 1.0, 0.85];
        for k in 0..n {
            let shade = 0.84 + 0.12 * value(brush.world(at(k, 0.0)), 3.0, 52);
            brush.polygon(
                m.pad,
                &[at(k, 0.0), at(k + 1, 0.0), at(k + 1, wide), at(k, wide)],
                [shade, shade, shade, 1.0],
                LIFT,
            );
        }
        for k in 0..=n {
            brush.stroke(m.sealant, &[at(k, 0.05), at(k, wide)], 0.03, sealed);
        }
        for k in 0..n {
            brush.stroke(m.sealant, &[at(k, wide), at(k + 1, wide)], 0.03, sealed);
        }
    }
}

/// Storm drains in the gutters.
fn grates(brush: &mut Brush, road: &Road, dice: &mut Dice, m: &GroundMaterials) {
    let len = road.r.len();
    for side in [-1.0, 1.0] {
        let mut s = dice.range(6.0, 40.0) as f64;
        while s < len - 5.0 {
            let half = road.drift.half(road.e, s);
            let (p, d) = road.at(s, side * (half - 0.24));
            s += dice.range(55.0, 130.0) as f64;
            if !near(p) {
                continue;
            }
            let (e, n) = (d * 0.42, d.perp() * 0.2);
            let q = [
                (p - e - n, -0.42, -0.2),
                (p + e - n, 0.42, -0.2),
                (p + e + n, 0.42, 0.2),
                (p - e + n, -0.42, 0.2),
            ]
            .map(|(p, u, v)| Corner::new(p.as_vec2(), Vec2::new(u, v), [0.55, 0.55, 0.55, 1.0]));
            brush
                .drape
                .polygon(brush.out, m.cover, &q, LIFT + 0.002, |t| {
                    on_road(t) || t.ground == Ground::Gutter
                });
        }
    }
}

/// Manholes in the lanes, and valve covers.
fn covers(brush: &mut Brush, road: &Road, dice: &mut Dice, m: &GroundMaterials) {
    let len = road.r.len();
    let half = road.r.half[0];
    let mut s = dice.range(8.0, 60.0) as f64;
    while s < len - 4.0 {
        let o = dice.range(-0.7, 0.7) as f64 * half;
        let (p, d) = road.at(s, o);
        let big = dice.roll() < 0.6;
        let radius = if big { 0.33 } else { 0.11 };
        s += dice.range(28.0, 90.0) as f64;
        if !near(p) {
            continue;
        }
        let ring = |r: f64| -> Vec<DVec2> {
            (0..14)
                .map(|k| p + DVec2::from_angle(k as f64 / 14.0 * TAU) * r)
                .collect()
        };
        if big {
            // Collar of fresh asphalt or concrete around the frame.
            brush.polygon(m.patch, &ring(radius + 0.26), [0.9, 0.9, 0.9, 0.9], LIFT);
        }
        let q: Vec<Corner> = ring(radius)
            .iter()
            .map(|c| {
                let v = *c - p;
                let uv = Vec2::new(v.dot(d) as f32, v.dot(d.perp()) as f32);
                Corner::new(c.as_vec2(), uv, [1.0; 4])
            })
            .collect();
        brush
            .drape
            .polygon(brush.out, m.cover, &q, LIFT + 0.002, on_road);
    }
}
