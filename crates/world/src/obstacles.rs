use glam::DVec2;
use rtd_core::world::{LineKind, Polygon, PropKind, Tile};

use crate::grid::Grid;

const CELL: f64 = 16.0;

/// A fixed solid: a wall between two points, or a post when both points agree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obstacle {
    pub a: DVec2,
    pub b: DVec2,
    /// Half of the thickness.
    pub radius: f64,
    /// Bottom and top elevation.
    pub z: (f64, f64),
    pub kind: ObstacleKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObstacleKind {
    Building,
    Line(LineKind),
    Tree,
    /// A pole which stops a bus, e.g., a power pole.
    Pole,
    /// Street furniture and signs, which give way.
    Furniture,
}

impl Obstacle {
    fn bounds(&self) -> (DVec2, DVec2) {
        (
            self.a.min(self.b) - self.radius,
            self.a.max(self.b) + self.radius,
        )
    }

    fn distance(&self, p: DVec2) -> f64 {
        let d = self.b - self.a;
        let f = ((p - self.a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
        (self.a + d * f).distance(p) - self.radius
    }
}

/// One tile's obstacles.
pub struct Obstacles {
    all: Vec<Obstacle>,
    grid: Grid,
    pub(crate) min: DVec2,
    pub(crate) max: DVec2,
}

impl Obstacles {
    pub fn new(tile: &Tile) -> Self {
        let mut all = Vec::new();
        for b in &tile.buildings {
            let z = (
                (b.base + b.min_height) as f64,
                (b.base + b.height.max(b.min_height)) as f64,
            );
            rings(&b.footprint, |a, b| {
                all.push(Obstacle {
                    a,
                    b,
                    radius: 0.0,
                    z,
                    kind: ObstacleKind::Building,
                });
            });
        }
        for l in &tile.lines {
            let Some((radius, height)) = line_size(l.kind) else {
                continue;
            };
            for w in l.points.windows(2) {
                let [a, b] = [w[0], w[1]].map(|p| p.map(f64::from));
                all.push(Obstacle {
                    a: DVec2::new(a[0], a[1]),
                    b: DVec2::new(b[0], b[1]),
                    radius,
                    z: (a[2].min(b[2]), a[2].max(b[2]) + height),
                    kind: ObstacleKind::Line(l.kind),
                });
            }
        }
        for p in &tile.props {
            let Some((radius, height, kind)) = prop_size(&p.kind) else {
                continue;
            };
            let [x, y, z] = p.pos.map(f64::from);
            let a = DVec2::new(x, y);
            all.push(Obstacle {
                a,
                b: a,
                radius,
                z: (z, z + height),
                kind,
            });
        }
        let boxes = all.iter().map(Obstacle::bounds);
        let (min, max) = boxes
            .clone()
            .fold((DVec2::MAX, DVec2::MIN), |(a, b), (c, d)| {
                (a.min(c), b.max(d))
            });
        Self {
            grid: Grid::build(CELL, boxes),
            min,
            max,
            all,
        }
    }

    /// Visits each obstacle within `radius` of `p` once.
    pub fn near(&self, p: DVec2, radius: f64, f: &mut impl FnMut(&Obstacle)) {
        if self.all.is_empty() {
            return;
        }
        let range = self.grid.cells(p - radius, p + radius);
        self.grid.visit(range, |i, cell| {
            let o = &self.all[i as usize];
            let (min, max) = o.bounds();
            if (min - radius).cmpgt(p).any() || (max + radius).cmplt(p).any() {
                return;
            }
            // Report from the first cell shared by the obstacle and the range.
            let own = self.grid.cells(min, max).min;
            let first = [own[0].max(range.min[0]), own[1].max(range.min[1])];
            if cell == first && o.distance(p) <= radius {
                f(o);
            }
        });
    }

    pub fn all(&self) -> &[Obstacle] {
        &self.all
    }

    pub(crate) fn bytes(&self) -> usize {
        self.all.len() * size_of::<Obstacle>() + self.grid.bytes()
    }
}

fn rings(polygon: &Polygon, mut f: impl FnMut(DVec2, DVec2)) {
    let p = |p: [f32; 2]| DVec2::new(p[0] as f64, p[1] as f64);
    for ring in std::iter::once(&polygon.outer).chain(&polygon.holes) {
        for i in 0..ring.len() {
            f(p(ring[i]), p(ring[(i + 1) % ring.len()]));
        }
    }
}

/// `(radius, height)`, or `None` when nothing solid stands on the ground.
fn line_size(kind: LineKind) -> Option<(f64, f64)> {
    Some(match kind {
        LineKind::Fence => (0.05, 1.8),
        LineKind::Wall => (0.15, 2.0),
        LineKind::RetainingWall => (0.2, 1.0),
        LineKind::SoundWall { feet, .. } => (0.15, f64::from(feet) * 0.3048),
        LineKind::GuardRail => (0.15, 0.8),
        LineKind::Hedge => (0.4, 1.5),
        LineKind::PowerLine | LineKind::Stream => return None,
    })
}

fn prop_size(kind: &PropKind) -> Option<(f64, f64, ObstacleKind)> {
    use ObstacleKind::{Furniture, Pole, Tree};
    Some(match *kind {
        PropKind::Tree { height, .. } => ((height as f64 * 0.02).max(0.08), height as f64, Tree),
        PropKind::StreetLight => (0.12, 9.0, Pole),
        PropKind::TrafficSignal => (0.15, 6.0, Pole),
        PropKind::PowerPole => (0.18, 11.0, Pole),
        PropKind::CatenaryPole => (0.18, 7.0, Pole),
        PropKind::PowerTower => (1.0, 30.0, Pole),
        PropKind::GuideSign { .. } => (0.2, 7.0, Pole),
        PropKind::Bollard => (0.1, 1.0, Pole),
        PropKind::Flagpole => (0.08, 9.0, Pole),
        PropKind::PublicArt { .. } => (0.8, 3.0, Pole),
        PropKind::CrossingGate => (0.2, 3.0, Pole),
        PropKind::BusShelter => (0.9, 2.6, Furniture),
        PropKind::Bench => (0.5, 0.8, Furniture),
        PropKind::TrashCan => (0.3, 1.1, Furniture),
        PropKind::Hydrant => (0.15, 0.8, Furniture),
        PropKind::TicketMachine => (0.45, 1.9, Furniture),
        PropKind::FareValidator => (0.15, 1.3, Furniture),
        PropKind::BikeRack => (0.4, 0.9, Furniture),
        PropKind::StopSign
        | PropKind::YieldSign
        | PropKind::SpeedLimit { .. }
        | PropKind::StreetNameSign { .. }
        | PropKind::BusStopSign { .. }
        | PropKind::OneWaySign
        | PropKind::BusShoulderSign => (0.04, 2.5, Furniture),
    })
}
