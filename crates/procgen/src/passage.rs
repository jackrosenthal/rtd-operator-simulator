//! Ways for streets through buildings, e.g., the bus entrance under Civic
//! Center Plaza.

use glam::{DVec3, Vec2, Vec3};
use rtd_core::world::RoadClass;
use rtd_render::{Light, Surface, kelvin};

use crate::kit::{Builder, Color, Cut, Frame, Skin, contains, edge_distance, rgb, segment};
use crate::palette::{Lamp, Palette};
use crate::streets::{Piece, Streets};

/// Meters from the pavement to the ceiling.
const CLEAR: f32 = 4.3;
/// Meters of street inside, below which a building only touches the curb.
const LEAST: f32 = 3.0;
const SLANT: f32 = 4.0;
/// Meters beside the pavement to the walls.
const SIDE: f32 = 0.7;
/// Meters from the rails to the soffit of a hall for light rail, which leaves
/// room for the wire.
const HALL: f32 = 6.6;
/// Meters of track inside, below which a building is a footbridge, or only
/// touches the track because its outline is a little off.
const LEAST_HALL: f32 = 50.0;
/// Meters from the middle of a track to the walls of such a hall, with room
/// for a platform.
const APRON: f32 = 7.5;
/// Metal overhead at the station below the Convention Center.
pub(crate) const GOLD: Color = rgb(0xbaa87a);

pub(crate) struct Passage {
    lanes: Vec<Piece>,
    outline: Vec<Vec<Vec2>>,
    side: f32,
    clear: f32,
    /// Light rail runs through, so that the ceiling is high and wide.
    pub hall: bool,
    /// Where the building stands on columns, without walls beside the way.
    undercroft: Vec<Vec2>,
}

impl Passage {
    /// The streets and the light rail tracks through a building.  `outline` is
    /// relative to `origin`, and so is `base`, the elevation of the ground
    /// floor.  `ground` gives the elevation of a sloping site at a point of the
    /// world.
    pub fn find(
        streets: &Streets,
        outline: Vec<Vec<Vec2>>,
        origin: DVec3,
        base: f32,
        ground: &dyn Fn(Vec2) -> Option<f32>,
        height: f32,
    ) -> Option<Self> {
        let found = Self::streets(streets, outline, origin, base, ground, LEAST, true)?;
        let clear = if found.hall { HALL } else { CLEAR };
        Some(Self {
            clear: clear.min(height - 0.4),
            ..found
        })
    }

    /// Room for streets which pass through a building or just beside the walls,
    /// where photos show how much there is.
    pub fn measured(
        streets: &Streets,
        outline: Vec<Vec<Vec2>>,
        origin: DVec3,
        base: f32,
        [side, clear]: [f32; 2],
    ) -> Option<Self> {
        let found = Self::streets(streets, outline, origin, base, &|_| None, 0.0, false)?;
        (!found.lanes.is_empty()).then(|| found.sized(side, clear))
    }

    /// The streets below a deck, however narrow, whose underside would hang at
    /// `ceiling`, relative to `origin`.
    pub fn below(
        streets: &Streets,
        outline: Vec<Vec2>,
        origin: DVec3,
        ceiling: f32,
    ) -> Option<Self> {
        let found = Self::streets(
            streets,
            vec![outline],
            origin,
            ceiling - 6.5,
            &|_| None,
            0.5,
            false,
        )?;
        let floor = found.lanes.iter().map(|q| q.a.z.max(q.b.z));
        let clear = ceiling - floor.fold(f32::MIN, f32::max);
        Some(found.sized(3.0, clear))
    }

    fn streets(
        streets: &Streets,
        outline: Vec<Vec<Vec2>>,
        origin: DVec3,
        base: f32,
        ground: &dyn Fn(Vec2) -> Option<f32>,
        least: f32,
        trams: bool,
    ) -> Option<Self> {
        let origin = origin.as_vec3();
        let points = || outline.iter().flatten().map(|p| *p + origin.truncate());
        let bounds = [
            points().fold(Vec2::MAX, Vec2::min) - SLANT,
            points().fold(Vec2::MIN, Vec2::max) + SLANT,
        ];
        let near = |p: Vec2| {
            let p = p - origin.truncate();
            // Lanes which leave at a slant pass close by the wall outside.
            let near = |r: &Vec<Vec2>| contains(r, p) || edge_distance(r, p) < SLANT;
            outline.iter().any(near)
        };
        let mut lanes = streets.within(bounds, origin.z + base, ground, &near);
        lanes.retain(|p| p.class != RoadClass::ParkingAisle);
        let inside = |p: &&Piece| {
            let p = p.a.midpoint(p.b).truncate() - origin.truncate();
            outline.iter().any(|r| contains(r, p))
        };
        let run = |lanes: &[Piece]| -> f32 {
            let within = lanes.iter().filter(inside);
            within.map(|p| p.a.distance(p.b)).sum()
        };
        let mut hall = false;
        if trams {
            let tracks = streets.trams_within(bounds, origin.z + base, APRON, &near);
            hall = run(&tracks) >= LEAST_HALL;
            if hall {
                lanes.extend(tracks);
            }
        }
        let length = run(&lanes);
        let bus = lanes.iter().any(|p| p.class == RoadClass::Busway);
        if length < if bus { least.min(0.5) } else { least } {
            return None;
        }
        for p in &mut lanes {
            p.a -= origin;
            p.b -= origin;
        }
        Some(Self {
            lanes,
            outline,
            side: SIDE,
            clear: CLEAR,
            hall,
            undercroft: Vec::new(),
        })
    }

    /// Walls stand `side` meters from the pavement, with room for riders, and
    /// the ceiling `clear` meters above.
    pub fn sized(self, side: f32, clear: f32) -> Self {
        Self {
            side,
            clear,
            ..self
        }
    }

    /// Clears a strip `half` meters to each side of a line, for buses which
    /// swing wide.
    pub fn widened(mut self, a: Vec3, b: Vec3, half: f32) -> Self {
        self.lanes.push(Piece {
            a,
            b,
            half: half - self.side,
            class: RoadClass::Busway,
        });
        self
    }

    /// Leaves out the walls, the ceiling, and the lamps within `ring`.
    pub fn open_below(self, ring: Vec<Vec2>) -> Self {
        Self {
            undercroft: ring,
            ..self
        }
    }

    fn enclosed(&self, q: &Piece) -> bool {
        let mid = q.a.midpoint(q.b).truncate();
        self.undercroft.is_empty() || !contains(&self.undercroft, mid)
    }

    /// Opens the way through what `b` holds since vertex `from`.
    pub fn open(&self, b: &mut Builder, from: usize) {
        let cut = |q: &Piece| Cut {
            a: q.a,
            b: q.b,
            half: q.half + self.side - 0.05,
            low: -1.0,
            high: self.clear - 0.02,
        };
        let cuts: Vec<Cut> = self.lanes.iter().map(cut).collect();
        b.carve(from, &cuts);
    }

    /// Draws the walls and the ceiling inside.
    pub fn line(&self, b: &mut Builder) {
        let sky = std::mem::replace(&mut b.sky, 90);
        let concrete = Skin::from(Surface::ConcreteWall);
        let soffit = if self.hall {
            Skin::new(Surface::MetalPanel.into(), GOLD)
        } else {
            concrete.shaded(0.8)
        };
        let reach = |q: &Piece| q.half + self.side;
        for (i, q) in self.lanes.iter().enumerate() {
            if !self.enclosed(q) {
                continue;
            }
            let along = (q.b - q.a).with_z(0.0).normalize_or(Vec3::X);
            // Meets the next piece on the outside of a bend.
            let (start, end) = (q.a - along * 0.15, q.b + along * 0.15);
            for s in [-1.0, 1.0] {
                let out = along.truncate().perp().extend(0.0) * s * reach(q);
                let (e, f) = if s > 0.0 { (start, end) } else { (end, start) };
                let mid = (e.midpoint(f) + out).truncate();
                let inside = |p: Vec2| self.outline.iter().any(|r| contains(r, p));
                // Where riders wait, the station's deck goes on outside.
                if self.side > SIDE || inside(mid) || inside(mid - out.truncate()) {
                    let ceiling = [e + out, f + out, f, e].map(|v| v + Vec3::Z * self.clear);
                    b.quad(soffit, ceiling);
                }
                let open = self.lanes.iter().enumerate().any(|(k, o)| {
                    let (a, d) = (o.a.truncate(), (o.b - o.a).truncate());
                    // A wider street outside ends at the wall.
                    let beside =
                        (-0.05..d.length() + 0.05).contains(&(mid - a).dot(d.normalize_or_zero()));
                    k != i && beside && segment(mid, a, a + d).0 < reach(o) - 0.05
                });
                if !open && inside(mid) {
                    let wall = Frame::wall(e + out, f + out);
                    b.rect(concrete, &wall, 0.0, e.distance(f), -0.5, self.clear, 0.0);
                }
            }
        }
        b.sky = sky;
    }

    /// Light of one of the fluorescent lamps which [`Self::lamps`] places.
    pub fn lamp(&self, at: DVec3) -> Light {
        Light::point(at, kelvin(4000.0), 1000.0, 20.0).in_hall(self.clear)
    }

    /// Draws lamps on the ceiling, and gives their places.
    pub fn lamps(&self, b: &mut Builder, p: &Palette) -> Vec<Vec3> {
        let gap = if self.hall { 14.0 } else { 8.0 };
        let mut run = 4.0;
        let mut out = Vec::new();
        for q in self.lanes.iter().filter(|q| self.enclosed(q)) {
            run += q.a.distance(q.b);
            if run < gap {
                continue;
            }
            run = 0.0;
            let along = (q.b - q.a).with_z(0.0).normalize_or(Vec3::X);
            let f = Frame {
                o: q.a.midpoint(q.b) + Vec3::Z * (self.clear - 0.06),
                r: along,
                up: -along.truncate().perp().extend(0.0),
                n: -Vec3::Z,
            };
            b.rect(p.lamp(Lamp::Ceiling), &f, -0.6, 0.6, -0.1, 0.1, 0.0);
            out.push(f.o - Vec3::Z * 0.1);
        }
        out
    }
}
