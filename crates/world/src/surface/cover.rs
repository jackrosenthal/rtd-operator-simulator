//! Snow, ice, and water on the ground.  One definition serves the tires, which
//! read [`Cover::friction`], and `rtd-procgen`, which draws the same state.

use glam::DVec2;
use rtd_core::world::*;

use super::halls::indoors;
use super::ribbon::{Drift, drivable, smooth, street, xy};
use super::{Ground, Hit, Level, SurfaceBuilder};

/// What the weather and the road crews have left, for the whole region.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Conditions {
    /// Water on open pavement, 0..1.
    pub wet: f32,
    /// Meters of snow on open ground in Denver.  More lies at elevation.
    pub snow: f32,
    /// How much of the snow the plows have cleared from main roads, 0..1.
    pub plowed: f32,
    /// Sand and deicer on main roads, 0..1.
    pub sanded: f32,
    /// Air temperature in Denver, in Celsius.
    pub temperature: f32,
}

impl Default for Conditions {
    fn default() -> Self {
        Self {
            wet: 0.0,
            snow: 0.0,
            plowed: 0.0,
            sanded: 0.0,
            temperature: 15.0,
        }
    }
}

/// State of one spot.  Shares run from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cover {
    pub wet: f32,
    /// Meters of loose snow.
    pub snow: f32,
    /// Share under snow pressed firm by traffic.
    pub packed: f32,
    pub slush: f32,
    /// Share glazed with ice, which is hard to see.
    pub ice: f32,
    pub sand: f32,
    /// Dirt that tires have worked into old snow.
    pub grime: f32,
}

impl Cover {
    /// Peak tire friction, given the friction on the dry surface.
    pub fn friction(&self, dry: f32) -> f32 {
        let mix = |a: f32, b: f32, t: f32| a + (b.min(a) - a) * t.clamp(0.0, 1.0);
        let mut mu = mix(dry, dry * 0.7, self.wet);
        mu = mix(mu, 0.36, self.slush);
        mu = mix(mu, 0.27, (self.snow / 0.02).min(1.0));
        mu = mix(mu, 0.23, self.packed);
        mu = mix(mu, 0.10, self.ice);
        let slick = 1.0 - mu / dry.max(0.01);
        mu + 0.13 * self.sand * slick
    }

    /// Share of the ground hidden under white snow.
    pub fn white(&self) -> f32 {
        self.packed.max((self.snow / 0.012).min(1.0))
    }
}

/// Where a spot lies on the road, for the pattern that tires and plows leave.
#[derive(Clone, Copy, Debug)]
pub struct OnRoad {
    pub class: RoadClass,
    /// Meters from the middle of the closest wheel path.
    pub track: f64,
    /// Meters inside the pavement's edge.
    pub edge: f64,
    pub bridge: bool,
    /// Share of a winter day without sun; see [`SurfaceBuilder::shade`].
    pub shade: f32,
}

/// Wheel paths lie this far from the middle of a lane.
pub const TRACK: f64 = 0.92;
/// Plows stack snow this far beyond the pavement.
pub const WINDROW: f64 = 1.5;

/// Vehicles, and plows, relative to the busiest roads.
fn use_of(class: RoadClass) -> (f32, f32) {
    use RoadClass::*;
    match class {
        Motorway => (1.0, 1.0),
        Trunk => (0.95, 1.0),
        Primary => (0.9, 0.97),
        Secondary => (0.8, 0.92),
        Tertiary => (0.55, 0.75),
        Busway => (0.6, 0.95),
        Residential => (0.3, 0.12),
        _ => (0.15, 0.05),
    }
}

/// Traffic on a class of road, relative to the busiest roads.
pub fn traffic(class: RoadClass) -> f32 {
    use_of(class).0
}

fn ramp(lo: f32, hi: f32, x: f32) -> f32 {
    smooth(((x - lo) / (hi - lo)) as f64) as f32
}

impl Conditions {
    /// Snow depth and temperature at an elevation, in meters.
    pub fn at(&self, z: f64) -> (f32, f32) {
        let up = ((z - 1650.0) / 1000.0).clamp(-0.1, 2.0) as f32;
        (self.snow * (1.0 + 1.1 * up), self.temperature - 6.5 * up)
    }

    /// State of pavement at the world point `p`, at the elevation `z`.
    pub fn road(&self, p: DVec2, z: f64, r: &OnRoad) -> Cover {
        let (snow, air) = self.at(z);
        let (traffic, plow) = use_of(r.class);
        let sun = 1.0 - r.shade;
        // Bridges lose heat from both sides.
        let ground = air - if r.bridge { 2.5 } else { 0.0 } + 3.0 * sun - 1.0;
        let (broad, fine) = (noise(p, 23.0, 1), noise(p, 3.1, 2));
        let patchy = 0.6 * broad + 0.4 * fine;

        // Vehicles wear the wheel paths first, and throw snow to the sides.
        let wander = 0.10 + 0.16 * (1.0 - traffic as f64);
        let path = (-(r.track / (0.24 + wander)).powi(2)).exp() as f32;
        let mut left = snow * (1.0 - 0.93 * plow * self.plowed);
        let wear = traffic * (0.012 + 0.046 * path) * (0.4 + 0.6 * sun);
        let warm = ramp(-7.0, 2.0, ground + 5.0 * self.sanded * plow);
        // Where no plow comes, tires and sun take days to open ruts.
        let days = ramp(0.7, 0.95, self.plowed) * (1.0 - plow);
        left -= wear * (0.7 + 0.5 * warm) * (1.0 + 3.0 * days);
        // Banks at the curb outlast the ridges between ruts.
        let driven = 0.02 * ramp(2.0, 1.2, r.track as f32) * noise(p, 5.3, 9);
        let melted = 0.03 * sun * warm * ramp(0.35, 0.7, broad) + driven;
        left = (left - days * melted).max(0.0);
        // Hardpack stays below the blade until sun or salt loosens the bond.
        let cold = ramp(1.0, -4.0, ground);
        let bond = cold * (0.12 + 0.88 * r.shade) * (1.0 - 0.45 * path) * ramp(0.32, 0.62, broad);
        left = left.max(snow.min(0.03) * 0.75 * bond);
        let curbside = ramp(0.9, 0.1, r.edge as f32) * self.plowed * plow;
        left += snow * 0.35 * curbside;

        let depth = left * (0.55 + 0.9 * patchy);
        let cover = ramp(0.001, 0.009, depth);
        let pressed = (traffic * 3.0).min(1.0) * ramp(1.4, 0.7, r.track as f32);
        // Between the ruts, old snow stays hard into the afternoon.
        let hard = 0.75 * days * ramp(0.006, 0.02, depth);
        let slush = cover * ramp(-2.5, 1.5, ground + 4.0 * self.sanded * plow) * (1.0 - hard);
        let firm = cover * pressed * (1.0 - slush);
        let loose = depth * (1.0 - 0.85 * pressed) * (1.0 - slush);

        // Tires polish packed snow, and meltwater from the banks freezes again
        // in the shade.
        let melt = (self.wet + ramp(0.0, 0.03, snow) * 0.8).min(1.0);
        let shaded = (r.shade * r.shade * 0.9).max(if r.bridge { 0.75 } else { 0.0 });
        let glaze = ramp(0.62, 0.30, noise(p, 17.0, 3) + 0.35 * (1.0 - shaded));
        let polish = firm * path * 0.5 * ramp(0.35, 0.75, broad);
        let ice = cold
            * (melt * shaded * glaze * (0.45 + 0.55 * path)).max(polish)
            * (1.0 - 0.55 * self.sanded * plow);
        let water = self.wet.max(slush).max(ramp(0.0, 0.02, snow) * warm * 0.9);
        Cover {
            wet: water * (1.0 - cold * 0.8) * (1.0 - firm),
            snow: loose,
            packed: firm,
            slush,
            ice: ice.clamp(0.0, 1.0),
            sand: self.sanded * plow * (0.35 + 0.65 * fine) * (1.0 - 0.6 * path),
            // Splashes reach past the paths, and some spots stay cleaner.
            grime: days
                * pressed.max(0.7 * ramp(2.8, 1.0, r.track as f32))
                * (0.55 + 0.45 * ramp(0.25, 0.65, patchy)),
        }
    }

    /// Height of the bank that plows leave, `out` meters beyond the pavement.
    pub fn windrow(&self, p: DVec2, z: f64, class: RoadClass, out: f64) -> f32 {
        let snow = self.at(z).0;
        let most = (snow * 2.6 * use_of(class).1 * self.plowed).min(0.9);
        let shape = smooth(out / 0.35 + 0.4) * smooth((WINDROW - out) / 0.9);
        let heap = 0.5 + 0.7 * noise(p, 1.9, 4) * noise(p, 9.0, 5).sqrt();
        // Blades leave clods.
        most * shape as f32 * (heap + 0.9 * noise(p, 0.8, 8).powi(2) - 0.2)
    }

    /// State of ground beside the road.
    pub fn land(&self, p: DVec2, z: f64, ground: Ground) -> Cover {
        // Plows clear the loops at stations along with the busways.
        if ground == Ground::Land(Some(AreaKind::Roadway)) {
            let r = OnRoad {
                class: RoadClass::Busway,
                track: TRACK,
                edge: f64::INFINITY,
                bridge: false,
                shade: 0.4,
            };
            return self.road(p, z, &r);
        }
        let (snow, air) = self.at(z);
        // Most walks are shoveled, some late.
        let cleared = match ground {
            Ground::Sidewalk | Ground::CurbRamp | Ground::Tactile | Ground::Platform => {
                self.plowed * ramp(0.25, 0.4, noise(p, 28.0, 6))
            }
            _ => 0.0,
        };
        let depth = snow * (0.75 + 0.5 * noise(p, 6.0, 7)) * (1.0 - 0.94 * cleared);
        Cover {
            wet: self.wet.max(cleared * ramp(-3.0, 1.0, air) * 0.6),
            snow: depth,
            ice: cleared * ramp(0.0, -4.0, air) * 0.35 * ramp(0.0, 0.03, snow),
            ..Default::default()
        }
    }
}

/// Smooth noise from 0 to 1, `size` meters across.
fn noise(p: DVec2, size: f64, seed: u32) -> f32 {
    let q = p / size;
    let (i, f) = (q.floor(), q - q.floor());
    let f = f * f * (DVec2::splat(3.0) - 2.0 * f);
    let at = |dx: i32, dy: i32| {
        let mut h = (i.x as i32 + dx) as u32 ^ seed.wrapping_mul(0x9E37_79B9);
        h = h.wrapping_mul(0x85EB_CA6B) ^ (h >> 15);
        h = (h ^ (i.y as i32 + dy) as u32).wrapping_mul(0xC2B2_AE35);
        h = (h ^ (h >> 13)).wrapping_mul(0x27D4_EB2F);
        ((h ^ (h >> 16)) & 0xFFFF) as f64 / 65535.0
    };
    let low = at(0, 0) + (at(1, 0) - at(0, 0)) * f.x;
    let high = at(0, 1) + (at(1, 1) - at(0, 1)) * f.x;
    (low + (high - low) * f.y) as f32
}

/// Direction in which `e` leaves `node`, past bends right beside the node.
fn outward(e: &RoadEdge, node: NodeIx) -> DVec2 {
    const PAST: f64 = 8.0;
    let mut points: Vec<DVec2> = e.points.iter().map(|&p| xy(p)).collect();
    if e.from != node {
        points.reverse();
    }
    let far = points.iter().find(|p| p.distance(points[0]) > PAST);
    far.or(points.last())
        .map_or(DVec2::ZERO, |p| (*p - points[0]).normalize_or_zero())
}

impl SurfaceBuilder {
    /// Snow, ice, and water at a point which [`TileSurface::at`] found.
    ///
    /// [`TileSurface::at`]: super::TileSurface::at
    pub fn cover(&self, p: DVec2, hit: &Hit, c: &Conditions) -> Cover {
        if hit.level == Level::Tunnel || indoors(p) {
            return Cover::default();
        }
        let class = |ix: &EdgeIx| self.roads.edges[ix.ix()].class;
        let Some(ix) = hit.edge.filter(|ix| drivable(class(ix))) else {
            return c.land(p, hit.z, hit.ground);
        };
        self.on_road(p, hit, ix)
            .map_or_else(Cover::default, |r| c.road(p, hit.z, &r))
    }

    /// Where `p` lies on the road `ix`, or `None` where snow stays off it.
    pub fn on_road(&self, p: DVec2, hit: &Hit, ix: EdgeIx) -> Option<OnRoad> {
        let e = &self.roads.edges[ix.ix()];
        if hit.level == Level::Tunnel || !drivable(e.class) || indoors(p) {
            return None;
        }
        let (mut best, mut run) = ((f64::MAX, 0.0, 0.0), 0.0);
        for w in e.points.windows(2) {
            let (a, b) = (xy(w[0]), xy(w[1]));
            let (d, len) = (b - a, a.distance(b).max(1e-6));
            let t = ((p - a).dot(d) / (len * len)).clamp(0.0, 1.0);
            let far = p.distance(a + d * t);
            if far < best.0 {
                // Positive to the right, as lane offsets are.
                best = (far, run + t * len, far.copysign(-d.perp_dot(p - a)));
            }
            run += len;
        }
        let (_, s, side) = best;
        let drift = self.drift(ix);
        let edge = drift.reach(e, s)[usize::from(side > 0.0)] - side.abs();
        let track = self.track(e, &drift, s, side);
        Some(OnRoad {
            class: e.class,
            track: self.crossed(ix, p, track),
            // Pavement this far outside belongs to a junction, and goes on.
            edge: if edge < -0.3 { f64::INFINITY } else { edge },
            bridge: e.bridge,
            shade: self.shade(p, hit.z),
        })
    }

    /// Meters to the closest wheel path, given those on the road `ix`, where
    /// another street crosses or ends.
    pub fn crossed(&self, ix: EdgeIx, p: DVec2, track: f64) -> f64 {
        const REACH: f64 = 25.0;
        let e = &self.roads.edges[ix.ix()];
        let mut best = track;
        for node in [e.from, e.to] {
            let at = xy(self.roads.nodes[node.ix()].pos);
            if p.distance_squared(at) > REACH * REACH {
                continue;
            }
            let own = outward(e, node);
            for &o in &self.roads.nodes[node.ix()].edges {
                let other = &self.roads.edges[o.ix()];
                let d = outward(other, node);
                // Streets which fork or go on share their gutters.
                if o == ix || !street(other.class) || d.dot(own).abs() > 0.7 {
                    continue;
                }
                let (along, across) = (d.dot(p - at), d.perp_dot(p - at));
                if along > 0.5 {
                    // Turning cars wear the ground between the paths, too.
                    let out = across.abs() - other.width() as f64 / 2.0;
                    best = best.min(0.4 + 0.8 * (out + 0.5).max(0.0));
                }
            }
        }
        best
    }

    /// Meters to the closest wheel path from the offset `side`, positive to
    /// the right.
    pub fn track(&self, e: &RoadEdge, drift: &Drift, s: f64, side: f64) -> f64 {
        let mut best = f64::MAX;
        for (i, l) in e.lanes.iter().enumerate() {
            if matches!(
                l.kind,
                LaneKind::Drive | LaneKind::Bus | LaneKind::Express | LaneKind::CenterTurn
            ) {
                let x = side - e.lane_offset(i) as f64 - drift.lane(i, s);
                best = best.min((x.abs() - TRACK).abs());
            }
        }
        best
    }

    /// Share of a winter day that hills keep the sun off a point, 0..1.  Zero
    /// without a [`Horizon`].
    pub fn shade(&self, p: DVec2, z: f64) -> f32 {
        let Some(h) = &self.horizon else { return 0.0 };
        // Bearing from south, and the sun's height, on a midwinter day.
        const SUN: [(f64, f64); 7] = [
            (-45.0, 7.0),
            (-31.0, 17.0),
            (-16.0, 24.0),
            (0.0, 26.5),
            (16.0, 24.0),
            (31.0, 17.0),
            (45.0, 7.0),
        ];
        let mut dark = 0.0;
        for (bearing, up) in SUN {
            let d = DVec2::from_angle((bearing - 90.0).to_radians());
            let slope = up.to_radians().tan();
            let mut r = h.cell as f64 * 0.8;
            while r < 2500.0 {
                if elevation(h, p + d * r) > z + 3.0 + r * slope {
                    dark += 1.0;
                    break;
                }
                r *= 1.35;
            }
        }
        dark / SUN.len() as f32
    }
}

/// Bilinear elevation.
fn elevation(h: &Horizon, p: DVec2) -> f64 {
    let q = (p - DVec2::from(h.origin)) / h.cell as f64;
    let top = DVec2::new(h.width as f64 - 1.001, h.height as f64 - 1.001);
    let q = q.clamp(DVec2::ZERO, top.max(DVec2::ZERO));
    let (x, y, f) = (q.x as usize, q.y as usize, q.fract());
    let at = |x: usize, y: usize| {
        h.elevation
            .get(y * h.width as usize + x)
            .copied()
            .unwrap_or(0.0) as f64
    };
    let low = at(x, y) + (at(x + 1, y) - at(x, y)) * f.x;
    let high = at(x, y + 1) + (at(x + 1, y + 1) - at(x, y + 1)) * f.x;
    low + (high - low) * f.y
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Share, friction, and depth averaged over a stretch of road.
    fn average(c: &Conditions, r: OnRoad) -> (Cover, f32) {
        let (mut sum, mut mu) = (Cover::default(), 0.0);
        let n = 400;
        for i in 0..n {
            let k = c.road(DVec2::new(i as f64 * 1.3, i as f64 * 0.4), 1900.0, &r);
            sum.packed += k.packed / n as f32;
            sum.ice += k.ice / n as f32;
            mu += k.friction(0.8) / n as f32;
        }
        (sum, mu)
    }

    #[test]
    fn canyon_after_a_storm() {
        let c = Conditions {
            snow: 0.12,
            plowed: 0.8,
            sanded: 0.4,
            temperature: -6.0,
            wet: 0.0,
        };
        let road = OnRoad {
            class: RoadClass::Primary,
            track: 0.0,
            edge: 3.0,
            bridge: false,
            shade: 0.0,
        };
        let (_, open) = average(&c, road);
        let (_, between) = average(&c, OnRoad { track: 0.9, ..road });
        let (curve, shaded) = average(&c, OnRoad { shade: 1.0, ..road });
        let side = RoadClass::Residential;
        let (local, _) = average(
            &c,
            OnRoad {
                class: side,
                ..road
            },
        );
        assert!(open > between + 0.05, "wheel paths clear first");
        assert!(shaded < open - 0.1 && curve.ice > 0.2);
        assert!(local.packed > 0.5, "side streets stay white");
    }
}
