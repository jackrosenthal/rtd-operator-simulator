//! What years of traffic, weather, and utility crews leave on pavement:
//! joints, cracks, patches, manholes, drains, and oil.

use std::collections::{BTreeSet, HashMap};
use std::f64::consts::TAU;

use glam::{DVec2, Vec2};
use rtd_core::world::{Control, EdgeIx, LaneKind, Prop, PropKind, RoadClass, RoadEdge, Surface};
use rtd_render::{MaterialId, MeshData};
use rtd_world::surface::ribbon::{Drift, Ribbon, length, street, xy};
use rtd_world::surface::{Ground, SurfaceBuilder, Triangle};

use crate::buildings::district::{District, district};
use crate::drape::{Corner, Drape};
use crate::ground::{self, SLAB};
use crate::noise::{Dice, hash, value};
use crate::paint::GroundMaterials;
use crate::stations::boulder;
use crate::yards::Yards;
use crate::{glyphs, markings, median};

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
    plan: &'a markings::Plan,
    origin: DVec2,
    on: fn(&Triangle) -> bool,
    /// Paint only what belongs to this road, where roads overlap.
    only: Option<EdgeIx>,
}

/// Point at `t`, 0 to 1, between the middle two points of a smooth curve
/// through all four.
fn bend([a, b, c, d]: [DVec2; 4], t: f64) -> DVec2 {
    let turn = 2.0 * a - 5.0 * b + 4.0 * c - d;
    let rest = 3.0 * (b - c) + d - a;
    b + ((rest * t + turn) * t + c - a) * t / 2.0
}

fn on_road(t: &Triangle) -> bool {
    matches!(t.ground, Ground::Road(_) | Ground::BusPad)
}

fn on_slabs(t: &Triangle) -> bool {
    matches!(t.ground, Ground::Road(Surface::Concrete) | Ground::BusPad)
}

fn off_slabs(t: &Triangle) -> bool {
    on_road(t) && t.ground != Ground::Road(Surface::Concrete)
}

impl Brush<'_> {
    fn paints(&self) -> impl Fn(&Triangle) -> bool + use<> {
        let (on, only) = (self.on, self.only);
        move |t| on(t) && only.is_none_or(|e| t.edge == Some(e))
    }

    fn polygon(&mut self, m: MaterialId, p: &[DVec2], color: [f32; 4], lift: f32) {
        let mut q: Vec<Vec2> = p.iter().map(|p| p.as_vec2()).collect();
        glyphs::orient(&mut q);
        let c: Vec<Corner> = q.iter().map(|&p| Corner::new(p, p, color)).collect();
        let on = self.paints();
        self.drape.polygon(self.out, m, &c, lift, on);
    }

    /// Strip through `points`, each with the width and the opacity there.  The
    /// pieces meet without an overlap, which would show where `color` lets the
    /// ground through.
    fn strip(&mut self, m: MaterialId, points: &[(DVec2, f64, f32)], color: [f32; 4]) {
        let last = points.len() - 1;
        let sides: Vec<[Corner; 2]> = (0..=last)
            .map(|i| {
                let (p, width, opacity) = points[i];
                let d = (points[(i + 1).min(last)].0 - points[i.saturating_sub(1)].0)
                    .normalize_or(DVec2::X);
                let end = d * (width * 0.3) * ((i == last) as i32 - (i == 0) as i32) as f64;
                let n = d.perp() * (width / 2.0);
                let [r, g, b, a] = color;
                [p + end - n, p + end + n].map(|p| {
                    let p = p.as_vec2();
                    Corner::new(p, p, [r, g, b, a * opacity])
                })
            })
            .collect();
        for (i, w) in sides.windows(2).enumerate() {
            let [a, b] = [points[i].0, points[i + 1].0];
            if (near(a) || near(b)) && !self.plan.renewed((a + b) / 2.0) {
                let q = [w[0][0], w[1][0], w[1][1], w[0][1]];
                let on = self.paints();
                self.drape.polygon(self.out, m, &q, LIFT, on);
            }
        }
    }

    fn stroke(&mut self, m: MaterialId, points: &[DVec2], width: f64, color: [f32; 4]) {
        let points: Vec<_> = points.iter().map(|&p| (p, width, 1.0)).collect();
        self.strip(m, &points, color);
    }

    /// Sealant poured by hand along a crack through `points`.
    fn crack(
        &mut self,
        m: MaterialId,
        points: &[DVec2],
        width: f64,
        color: [f32; 4],
        dice: &mut Dice,
    ) {
        let mut line = Vec::new();
        let last = points.len() - 1;
        for i in 0..last {
            let (b, c) = (points[i], points[i + 1]);
            let (a, d) = (points[i.saturating_sub(1)], points[(i + 2).min(last)]);
            let n = (b.distance(c) / 0.7).ceil().max(1.0) as usize;
            let side = (c - b).normalize_or_zero().perp();
            for k in 0..n {
                let p = bend([a, b, c, d], k as f64 / n as f64);
                line.push((p, side, dice.range(-1.0, 1.0), dice.range(-1.0, 1.0)));
            }
        }
        line.push((points[last], DVec2::ZERO, 0.0, 0.0));
        let end = line.len() - 1;
        let line: Vec<_> = (0..=end)
            .map(|i| {
                let (p, side, ..) = line[i];
                if i == 0 || i == end {
                    return (p, width * 0.4, 0.6);
                }
                // The hand and the flow change little from one point to the next.
                let [a, b, c] = [i - 1, i, i + 1].map(|k| (line[k].2, line[k].3));
                let sway = (a.0 + 2.0 * b.0 + c.0) / 4.0;
                let flow = (a.1 + 2.0 * b.1 + c.1) / 4.0;
                let wide = width * (1.0 + 0.7 * flow as f64);
                (p + side * 0.06 * sway as f64, wide, 0.85 + 0.15 * flow)
            })
            .collect();
        self.strip(m, &line, color);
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
    plan: &markings::Plan,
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
        let mut brush = Brush {
            out,
            drape,
            plan,
            origin,
            on: on_road,
            only: None,
        };
        for [a, b] in boulder::joints() {
            let (a, b) = (a - origin, b - origin);
            if near(a) || near(b) {
                brush.stroke(m.sealant, &[a, b], 0.024, JOINT);
            }
        }
    }
    let queues = queues(b, plan);
    for &ix in &plan.edges {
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
        let mut brush = Brush {
            out,
            drape,
            plan,
            origin,
            on: on_road,
            only: None,
        };
        let mut dice = Dice::new(hash(ix.0 as i64, 3, 99));
        let slab = crate::stations::poured(e);
        let within = |q: &[f32; 3]| crate::stations::opens(Vec2::new(q[0], q[1]));
        match e.surface {
            // The station floor has the joints.
            _ if slab && e.points.iter().all(within) => {}
            s if slab || s == Surface::Concrete => {
                if !slab {
                    (brush.on, brush.only) = (on_slabs, Some(ix));
                }
                let slabs = ground::slabs_from(&b.roads, ix);
                joints(&mut brush, &road, slabs, yards, m);
            }
            Surface::Asphalt => {
                let name = e.name.map(|n| b.roads.names[n as usize].as_str());
                brush.on = off_slabs;
                asphalt(&mut brush, &road, name, plan.taken(ix), &mut dice, m);
                if e.link {
                    // Turn lanes begin on the slabs of their street.
                    brush.on = on_slabs;
                    brush.only = Some(ix);
                    let slabs = ground::slabs_from(&b.roads, ix);
                    joints(&mut brush, &road, slabs, yards, m);
                }
            }
            _ => {}
        }
        (brush.on, brush.only) = (on_road, None);
        if markings::rebuilt(e) {
            anew(&mut brush, &road, plan.taken(ix), m);
        }
        oil(
            &mut brush,
            &road,
            [true, false].map(|at_from| queues.get(&(ix, at_from)).copied()),
            yards,
            m,
        );
        if e.class == RoadClass::Motorway {
            // Ramps begin and end on the lanes of a street.
            brush.only = (!ground::freeway(&b.roads, ix)).then_some(ix);
            shoulders(&mut brush, &road, m);
            brush.only = None;
        }
        // Photos show which stops have pads, and traces do not hold them yet.
        let guess = e.traced.is_none() && !markings::rebuilt(e);
        if e.surface == Surface::Asphalt && e.class <= RoadClass::Tertiary && guess {
            pads(&mut brush, &road, &stops, m);
        }
        if !e.bridge && !e.tunnel && road.drift.curbed {
            covers(&mut brush, &road, &mut dice, m);
            grates(&mut brush, b, &road, plan, m);
        }
    }
    let mut brush = Brush {
        out,
        drape,
        plan,
        origin,
        on: on_road,
        only: None,
    };
    for line in median::feet(b, part, origin) {
        swept(&mut brush, &line, m);
    }
}

/// Dirt which sweepers leave along the foot of a barrier, and which thins out
/// over the shoulder.
fn swept(brush: &mut Brush, line: &[DVec2], m: &GroundMaterials) {
    const DIRT: [f32; 3] = [0.36, 0.3, 0.23];
    /// How far each band reaches from the middle, and how much ground it hides.
    const BANDS: [(f64, f32); 3] = [(0.42, 0.2), (0.8, 0.14), (1.5, 0.1)];
    let last = line.len() - 1;
    let across = |i: usize| {
        let d = line[(i + 1).min(last)] - line[i.saturating_sub(1)];
        d.normalize_or(DVec2::X).perp()
    };
    let [r, g, b] = DIRT;
    for i in 1..=last {
        if !near(line[i - 1]) && !near(line[i]) {
            continue;
        }
        let (n, o) = (across(i - 1), across(i));
        for side in [1.0, -1.0] {
            for (far, alpha) in BANDS {
                let q = [0.2, far].map(|d| [line[i - 1] + n * side * d, line[i] + o * side * d]);
                let mut q = [q[0][0], q[0][1], q[1][1], q[1][0]].map(|p| p.as_vec2());
                glyphs::orient(&mut q);
                let c = q.map(|p| Corner::new(p, p, [r, g, b, alpha]));
                // The paving between the roadways belongs to neither.
                brush
                    .drape
                    .polygon(brush.out, m.stain, &c, LIFT * 0.7, |_| true);
            }
        }
    }
}

fn near(p: DVec2) -> bool {
    p.cmpge(DVec2::splat(-4.0)).all() && p.cmple(DVec2::splat(516.0)).all()
}

const JOINT: [f32; 4] = [1.0, 1.0, 1.0, 0.8];

/// Sawn joints every 15 feet, and between lanes.  For `slabs`, see
/// [`ground::slabs_from`].
fn joints(brush: &mut Brush, road: &Road, slabs: f64, yards: &Yards, m: &GroundMaterials) {
    let len = road.r.len();
    // Diamond grinding leaves the narrow joints of a freeway hard to see.
    let (wide, alpha) = match road.e.class {
        RoadClass::Motorway => (0.008, 0.45),
        _ => (0.012, 0.8),
    };
    let mut s = (SLAB / 2.0 - slabs).rem_euclid(SLAB);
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
        s += SLAB;
    }
    for i in 0..road.e.lanes.len().saturating_sub(1) {
        along(
            brush,
            road,
            0.0,
            len,
            |s| road.drift.sides(road.e, i, s).1 + 0.12,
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

/// How cracked streets are, from 0 to 1, in aerials of 2022 and photos of 2025.
const SEEN: [(&str, f64); 7] = [
    ("Broadway", 0.0),
    ("Federal Boulevard", 0.1),
    ("Colfax Avenue", 0.08),
    ("Peoria Street", 0.35),
    ("Via Appia Way", 0.8),
    ("Baseline Road", 0.9),
    ("Foothills Parkway", 0.9),
];

/// How cracked the asphalt is, from 0 to 1.  Cities resurface block by block,
/// and about half of the busy streets show no cracks.
fn age(e: &RoadEdge, name: Option<&str>, mid: DVec2) -> f64 {
    let seen = name.and_then(|n| SEEN.iter().find(|s| n.ends_with(s.0)));
    if let Some((_, age)) = seen {
        return *age;
    }
    let sound = if e.class <= RoadClass::Tertiary {
        0.5
    } else {
        0.4
    };
    ((value(mid, 260.0, 31) as f64 - sound) / 0.4).clamp(0.0, 1.0)
}

fn asphalt(
    brush: &mut Brush,
    road: &Road,
    name: Option<&str>,
    taken: [f64; 2],
    dice: &mut Dice,
    m: &GroundMaterials,
) {
    let mid = brush.world(road.at(road.r.len() / 2.0, 0.0).0);
    // CDOT mills and repaves freeways and canyon roads before large cracks
    // spread.
    let repaved =
        road.e.class == RoadClass::Motorway || district(mid.as_vec2()) == District::Foothills;
    if markings::rebuilt(road.e) || repaved || road.e.lanes.is_empty() {
        return;
    }
    let age = age(road.e, name, mid);
    if age > 0.0 {
        // Sealant fades, and crews lay wider bands over wider cracks.
        let sealed = [1.0, 1.0, 1.0, 0.5 + 0.3 * value(mid, 400.0, 32)];
        across(brush, road, age, sealed, dice, m);
        between(brush, road, age, sealed, dice, m);
    }
    repairs(brush, road, age, taken, dice, m);
}

/// Cracks from the cold, which part the pavement every few meters.
fn across(
    brush: &mut Brush,
    road: &Road,
    age: f64,
    sealed: [f32; 4],
    dice: &mut Dice,
    m: &GroundMaterials,
) {
    let len = road.r.len();
    let half = road.r.half[0];
    let gap = 6.0 + 36.0 * (1.0 - age).powi(2);
    let mut s = gap * dice.roll() as f64;
    while s < len - 2.0 {
        // Many end at the joint between two lanes.
        let i = dice.pick(road.e.lanes.len());
        let joint = road.drift.sides(road.e, i, s).1;
        let (from, to) = match dice.pick(5) {
            0 => (-half, joint),
            1 if joint < half - 1.0 => (joint, half),
            _ => (-half, half),
        };
        let n = ((to - from) / 1.1).ceil().max(1.0) as usize;
        let slant = dice.range(-0.07, 0.07) as f64;
        let mut wander = 0.0;
        let line: Vec<DVec2> = (0..=n)
            .map(|k| {
                wander += dice.range(-0.25, 0.25) as f64;
                let o = from + (to - from) * k as f64 / n as f64;
                road.at(s + wander + slant * o, o).0
            })
            .collect();
        let wide = dice.range(0.045, 0.07 + 0.05 * age as f32) as f64;
        let fork = (dice.roll() < 0.35).then(|| {
            let k = dice.pick(n);
            let (_, d) = road.at(s, 0.0);
            let along = d * dice.range(-1.3, 1.3) as f64;
            let out = (line[k + 1] - line[k]).normalize_or(d.perp());
            [
                line[k],
                line[k] + along * 0.6 + out * 0.5,
                line[k] + along + out * 1.5,
            ]
        });
        brush.crack(m.sealant, &line, wide, sealed, dice);
        if let Some(f) = fork {
            brush.crack(m.sealant, &f, 0.035, sealed, dice);
        }
        s += gap * dice.range(0.6, 1.5) as f64;
    }
}

/// Cracks where paving passes meet, near lane lines.
fn between(
    brush: &mut Brush,
    road: &Road,
    age: f64,
    sealed: [f32; 4],
    dice: &mut Dice,
    m: &GroundMaterials,
) {
    let len = road.r.len();
    for i in 0..road.e.lanes.len().saturating_sub(1) {
        if dice.roll() as f64 > 0.2 + 0.8 * age {
            continue;
        }
        let mut s = dice.range(0.0, 25.0) as f64;
        while s < len - 4.0 {
            let end = (s + dice.range(12.0, 60.0) as f64).min(len);
            let n = ((end - s) / 2.2).ceil() as usize;
            let mut wander = 0.22;
            let line: Vec<DVec2> = (0..=n)
                .map(|k| {
                    wander = (wander + dice.range(-0.06, 0.06) as f64).clamp(0.08, 0.45);
                    let at = s + (end - s) * k as f64 / n as f64;
                    road.at(at, road.drift.sides(road.e, i, at).1 + wander).0
                })
                .collect();
            brush.crack(m.sealant, &line, 0.07, sealed, dice);
            s = end + dice.range(4.0, 60.0) as f64 * (1.2 - age);
        }
    }
}

/// What a year leaves on new asphalt: the seam between two passes of the paver,
/// and streaks where crews ground off lines which they moved.
fn anew(brush: &mut Brush, road: &Road, taken: [f64; 2], m: &GroundMaterials) {
    const GROUND_OFF: [f32; 4] = [0.5, 0.5, 0.48, 0.4];
    let e = road.e;
    let (from, to) = (taken[0], road.r.len() - taken[1]);
    if to - from < 4.0 {
        return;
    }
    let n = ((to - from) / 1.5).ceil() as usize;
    let at = |k: usize| from + (to - from) * k as f64 / n as f64;
    for forward in [true, false] {
        // The innermost line with a lane for cars on the outside.
        let outer = |i: usize| if forward { i + 1 } else { i };
        let mut lines = 0..e.lanes.len().saturating_sub(1);
        let line = |&i: &usize| {
            let moving = |l: LaneKind| matches!(l, LaneKind::Drive | LaneKind::Bus);
            let pair = [&e.lanes[i], &e.lanes[i + 1]];
            pair.iter().all(|l| l.forward == forward && moving(l.kind))
                && e.lanes[outer(i)].kind == LaneKind::Drive
        };
        let found = if forward {
            lines.find(line)
        } else {
            lines.rfind(line)
        };
        let Some(i) = found else {
            continue;
        };
        let out = if forward { 1.0 } else { -1.0 };
        let middle = |s: f64| {
            let edge = f64::from(e.lane_offset(i)) + f64::from(e.lanes[i].width) / 2.0;
            edge + road.drift.lane(i, s)
        };
        let place = |s: f64, o: f64| road.at(s, middle(s) + out * o).0;
        // Noise over the ground continues from one edge to the next.
        let seam: Vec<_> = (0..=n)
            .map(|k| {
                let s = at(k);
                let w = brush.world(place(s, 0.5));
                let sway = value(w, 9.0, 61) - 0.5 + 0.3 * (value(w, 2.5, 62) - 0.5);
                let open = 0.35 + 0.65 * value(w, 5.0, 63);
                (place(s, 0.5 + 0.3 * f64::from(sway)), 0.025, open)
            })
            .collect();
        brush.strip(m.sealant, &seam, [1.0, 1.0, 1.0, 0.8]);

        // Crews moved lines in some blocks only.
        let faint = |p: DVec2| {
            let w = brush.world(p);
            let block = ((value(w, 140.0, 64) - 0.5) / 0.15).clamp(0.0, 1.0);
            block * (0.25 + 0.75 * value(w, 1.7, 65))
        };
        let streak = |s: f64, o: f64, width: f64| {
            let p = place(s, o);
            (p, width, faint(p))
        };
        let beside: Vec<_> = (0..=n).map(|k| streak(at(k), -0.24, 0.12)).collect();
        let mut old = vec![beside];
        let mut s = from + 5.0;
        while s + 3.0 < to {
            old.push(
                [0.0, 1.0, 2.0, 3.0]
                    .map(|d| streak(s + d, 1.5, 0.1))
                    .to_vec(),
            );
            s += 12.2;
        }
        for line in old {
            // Ends the strips where no paint lay.
            for run in line.chunk_by(|a, b| a.2 > 0.0 && b.2 > 0.0) {
                if run.len() > 1 {
                    brush.strip(m.stain, run, GROUND_OFF);
                }
            }
        }
    }
}

/// Trenches to a building's pipes, and lanes milled and filled again, outside
/// of the ends which junctions have `taken`.
fn repairs(
    brush: &mut Brush,
    road: &Road,
    age: f64,
    taken: [f64; 2],
    dice: &mut Dice,
    m: &GroundMaterials,
) {
    if road.e.bridge {
        return;
    }
    let len = road.r.len();
    let count = (len * (1.0 + 0.5 * age) / 300.0 + dice.roll() as f64) as usize;
    for _ in 0..count {
        let s = dice.range(3.0, (len - 3.0).max(3.1) as f32) as f64;
        let i = dice.pick(road.e.lanes.len());
        let l = &road.e.lanes[i];
        let half = road.drift.half(road.e, s);
        let trench = dice.roll() < 0.6;
        let side = if dice.roll() < 0.5 { -1.0 } else { 1.0 };
        let reach = dice.range(2.2, 4.5) as f64;
        let long = dice.range(0.0, 1.0) as f64;
        let shade = dice.range(0.74, 1.0);
        let (a, b, from, to) = if trench {
            let (curb, end) = (side * half, side * (half - reach).max(0.0));
            (s, s + 1.1 + 0.8 * long, curb.min(end), curb.max(end))
        } else if matches!(l.kind, LaneKind::Drive | LaneKind::Bus) {
            let o = road.e.lane_offset(i) as f64 + road.drift.lane(i, s);
            let w = l.width as f64 / 2.0 - 0.15;
            (s, s + 4.0 + 10.0 * long, o - w, o + w)
        } else {
            continue;
        };
        let b = b.min(len - taken[1]);
        if a < taken[0] || b - a < 1.0 {
            continue;
        }
        let n = ((b - a) / 5.0).ceil().max(1.0) as usize;
        let at = |k: usize, o: f64| road.at(a + (b - a) * k as f64 / n as f64, o).0;
        for k in 0..n {
            let q = [at(k, from), at(k + 1, from), at(k + 1, to), at(k, to)];
            let middle = q.iter().sum::<DVec2>() / 4.0;
            let renewed = q.iter().chain([&middle]).any(|p| brush.plan.renewed(*p));
            if q.iter().any(|p| near(*p)) && !renewed {
                brush.polygon(m.patch, &q, [shade, shade, shade, 0.95], LIFT);
            }
        }
    }
}

/// Meters before a stop line which waiting traffic darkens, and past the line.
const QUEUE: f64 = 45.0;
const PAST: f64 = 4.0;

/// Meters from the start (`true`) or the end of an edge to the line where
/// traffic toward that end waits.  A line on the next edge counts as negative.
fn queues(b: &SurfaceBuilder, plan: &markings::Plan) -> HashMap<(EdgeIx, bool), f64> {
    let g = &b.roads;
    let nodes = plan.edges.iter().flat_map(|e| {
        let e = &g.edges[e.ix()];
        [e.from, e.to]
    });
    let junctions: BTreeSet<_> = nodes.filter_map(|n| g.nodes[n.ix()].junction).collect();
    let mut found = HashMap::new();
    for arm in junctions.into_iter().flat_map(|j| b.arms(j)) {
        if arm.control == Control::None {
            continue;
        }
        let mut line = arm.stop.unwrap_or(arm.trim);
        for &(e, outward) in &arm.chain {
            found.entry((e, outward)).or_insert(line);
            line -= length(&g.edges[e.ix()]);
            if line < -QUEUE {
                break;
            }
        }
    }
    found
}

/// Dark streaks in the middle of lanes, strongest where traffic waits: `lines`
/// are meters from the start and from the end of the road.
fn oil(
    brush: &mut Brush,
    road: &Road,
    lines: [Option<f64>; 2],
    yards: &Yards,
    m: &GroundMaterials,
) {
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
        let (line, control) = if l.forward {
            (lines[1], road.e.control_to)
        } else {
            (lines[0], road.e.control_from)
        };
        let line = line.or((control != Control::None).then_some(PAST));
        let center = |s: f64| road.e.lane_offset(i) as f64 + road.drift.lane(i, s);
        let n = (len / 9.0).ceil().max(1.0) as usize;
        let mut stations: Vec<f64> = (0..=n).map(|k| len * k as f64 / n as f64).collect();
        for back in line.into_iter().flat_map(|x| [x, x - PAST]) {
            let s = if l.forward { len - back } else { back };
            if stations.iter().all(|x| (x - s).abs() > 0.5) && (0.0..len).contains(&s) {
                stations.push(s);
            }
        }
        stations.sort_by(f64::total_cmp);
        for w in stations.windows(2) {
            let (s0, s1) = (w[0], w[1]);
            let (a, da) = road.at(s0, center(s0));
            let (b, db) = road.at(s1, center(s1));
            if !near(a) && !near(b) || yards.poured(brush.drape, a) && yards.poured(brush.drape, b)
            {
                continue;
            }
            let strength = |s: f64, p: DVec2| {
                let from = if l.forward { len - s } else { s };
                let queue = line.map_or(0.0, |line| {
                    let back = from - line;
                    let gone = if back < 0.0 {
                        -back / PAST
                    } else {
                        back / QUEUE
                    };
                    (1.0 - gone).max(0.0)
                });
                let patchy = 0.55 + 0.9 * value(brush.world(p), 11.0, 41);
                (0.05 + 0.20 * queue as f32) * traffic * patchy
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
    // Dirt pales asphalt, and darkens concrete.
    let ([r, g, b], alpha) = match road.e.surface {
        Surface::Concrete => ([0.42, 0.35, 0.26], 0.12),
        _ => ([0.72, 0.62, 0.49], 0.11),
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

/// Storm drains in the gutters, where water arrives: before the crosswalk at the
/// low end of a block, and along long slopes.  A median's curb has none.
fn grates(
    brush: &mut Brush,
    b: &SurfaceBuilder,
    road: &Road,
    plan: &markings::Plan,
    m: &GroundMaterials,
) {
    /// Meters over which to tell the slope, and the least fall over them.
    const RUN: f64 = 25.0;
    const FALL: f64 = 0.1;
    const APART: f64 = 110.0;
    let g = &*b.roads;
    let (e, r) = (road.e, &road.r);
    let ix = EdgeIx(r.edge);
    let len = r.len();
    let height = |s: f64| {
        let s = s.clamp(0.0, len);
        let k = r.s.partition_point(|&x| x <= s).clamp(1, r.s.len() - 1);
        let t = (s - r.s[k - 1]) / (r.s[k] - r.s[k - 1]).max(1e-6);
        r.z[k - 1] + (r.z[k] - r.z[k - 1]) * t
    };
    let mut places = Vec::new();
    for (node, at_from) in [(e.from, true), (e.to, false)] {
        let from = |d: f64| if at_from { d } else { len - d };
        let run = RUN.min(len);
        if height(from(run)) - height(from(0.0)) < FALL * run / RUN {
            continue;
        }
        let first = plan.clear(ix, at_from) + 1.5;
        if g.nodes[node.ix()].junction.is_some() && first < len - 3.0 {
            places.push(from(first));
        }
        let mut d = first + APART;
        while d < len - 10.0 && height(from(d)) > height(from(d - RUN)) {
            places.push(from(d));
            d += APART;
        }
    }
    // The other half of a divided street, past the median.
    let forward = e.lanes.first().is_none_or(|l| l.forward);
    let way = if forward { 1.0 } else { -1.0 };
    let (p, d) = road.at(len / 2.0, -way * r.half[0]);
    let p = p + brush.origin;
    let divided = r.one_way
        && e.name.is_some()
        && b.edges_within(p - 12.0, p + 12.0).into_iter().any(|o| {
            let o = &g.edges[o.ix()];
            let ends = [o.points[0], o.points[o.points.len() - 1]].map(xy);
            let along = (ends[1] - ends[0]).normalize_or_zero();
            let same = o.lanes.iter().all(|l| l.forward == forward);
            let against = o.lanes.iter().all(|l| l.forward != forward);
            let turn = along.dot(d);
            o.name == e.name && (same && turn < -0.8 || against && turn > 0.8)
        });
    for side in [-1.0, 1.0] {
        if divided && side != way {
            continue;
        }
        for &s in &places {
            let (p, d) = road.at(s, side * (road.drift.half(e, s) - 0.24));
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
        if big && markings::rebuilt(road.e) {
            // Crews cut a wide circle to raise the frame to the new surface.
            const CUT: f64 = 0.85;
            let mut cut: Vec<_> = ring(CUT).iter().map(|&p| (p, 0.07, 1.0)).collect();
            cut.push(cut[0]);
            brush.polygon(m.stain, &ring(CUT), [0.4, 0.4, 0.39, 0.08], LIFT);
            brush.strip(m.stain, &cut, [0.45, 0.45, 0.44, 0.35]);
        } else if big {
            // Collar of newer asphalt around the frame.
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
