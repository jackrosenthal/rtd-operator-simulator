//! Layout of the ramps to the first door of a light rail train: what the
//! drawing, the riders on the way up, and everybody who walks around share.

use std::f32::consts::PI;

use glam::{DVec3, Vec2, Vec3};
use rtd_world::Obstacle;
use rtd_world::surface::platform::Deck;

use super::solid;
use crate::kit::{Color, Frame, rgb};
use crate::props::Site;

/// Height of the landing above the platform.
pub(super) const RISE: f32 = 0.74;
/// Height of the railings.
const RAIL: f32 = 1.07;
/// Width of each lane of a ramp which turns back.
pub(super) const LANE: f32 = 1.25;
/// From the end of the rail between the lanes to the tip, and of that, the
/// part which bends.
const TURN: f32 = 2.2;
const BEND: f32 = 1.0;
/// Distance of the rails from the edges.
const INSET: f32 = 0.06;

#[derive(Clone, Copy)]
pub(super) struct HighBlock {
    pub brick: bool,
    pub railing: Color,
    /// Length of the landing, and of the ramp behind.
    pub landing: f32,
    pub ramp: f32,
    /// Height of the ramp's foot, from the platform.
    pub low: f32,
    /// The ramp turns back at a round end.
    pub fold: bool,
    /// A roof covers the landing.
    pub roof: bool,
    /// Meters from the end of the landing to the middle of the train's door.
    pub door: f32,
}

impl HighBlock {
    /// Railings at Union Station.
    pub const PALE: Color = rgb(0xc9c8c0);
    pub const WIDTH: f32 = 1.5;
    pub const PLAIN: Self = Self {
        brick: false,
        railing: rgb(0x1c1e20),
        landing: 1.9,
        ramp: 8.5,
        low: 0.0,
        fold: false,
        roof: false,
        door: 0.95,
    };
}

/// A place on a ramp: meters from the end of the landing toward the ramp,
/// above the platform, and toward the track from the edge.
type Spot = (f32, f32, f32);

/// Heights and lengths of a ramp which turns back.
pub(super) struct Fold {
    pub tip: f32,
    /// End of the rail between the lanes.
    pub turn: f32,
    pub foot: f32,
    /// Height of the turn.
    pub mid: f32,
}

impl HighBlock {
    pub fn folded(&self) -> Fold {
        let tip = self.landing + self.ramp;
        let (turn, foot) = (tip - TURN, 0.3);
        // Both lanes have one slope.
        let run = [turn - self.landing, turn - foot];
        Fold {
            tip,
            turn,
            foot,
            mid: RISE * run[1] / (run[0] + run[1]),
        }
    }

    /// The round end in `n` steps, `inset` from the edge.
    pub fn bend(&self, n: usize, inset: f32) -> impl Iterator<Item = (f32, f32)> + use<> {
        let tip = self.landing + self.ramp;
        (0..=n).map(move |i| {
            let (sin, cos) = (PI * i as f32 / n as f32).sin_cos();
            let t = tip - BEND + (BEND - inset) * sin;
            (t, (LANE - inset) * cos - LANE)
        })
    }

    pub fn rails(&self) -> Vec<Vec<Spot>> {
        let Self { landing, ramp, .. } = *self;
        let i = INSET;
        if self.fold {
            let Fold {
                turn, foot, mid, ..
            } = self.folded();
            let between = vec![
                (i, RISE, -i),
                (i, RISE, -LANE),
                (landing, RISE, -LANE),
                (turn, mid, -LANE),
            ];
            let mut around = vec![(landing + 0.1, RISE, -i), (turn, mid, -i)];
            around.extend(self.bend(8, i).map(|(t, d)| (t, mid, d)));
            around.extend([(turn, mid, i - 2.0 * LANE), (foot, 0.0, i - 2.0 * LANE)]);
            return vec![between, around];
        }
        let (w, foot) = (Self::WIDTH, landing + ramp);
        vec![
            vec![(0.0, RISE, i - w), (landing, RISE, i - w)],
            vec![(landing, RISE, i - w), (foot, self.low, i - w)],
            vec![(landing + 0.1, RISE, -0.08), (foot, self.low, -0.08)],
            vec![(0.05, RISE, -0.1), (0.05, RISE, i - w)],
        ]
    }

    /// From the platform to the train's door.
    fn way(&self) -> Vec<Spot> {
        /// Room to turn, at the foot and past the rail between the lanes.
        const ROOM: [f32; 2] = [0.4, 0.8];
        let Self {
            landing, ramp, low, ..
        } = *self;
        if self.fold {
            let Fold {
                turn, foot, mid, ..
            } = self.folded();
            let (up, back) = (-0.5 * LANE, -1.5 * LANE);
            return vec![
                (foot - ROOM[0], 0.0, back),
                (foot, 0.0, back),
                (turn, mid, back),
                (turn + ROOM[1], mid, back),
                (turn + ROOM[1], mid, up),
                (turn, mid, up),
                (landing, RISE, up),
                (self.door, RISE, up),
            ];
        }
        let (d, foot) = (-Self::WIDTH / 2.0, landing + ramp);
        vec![
            (foot + ROOM[0], low, d),
            (foot, low, d),
            (landing, RISE, d),
            (self.door, RISE, d),
        ]
    }
}

/// A high block on a level platform.
pub(super) struct Standing {
    /// Of the landing beside the track, at the platform's height.
    pub corner: Vec3,
    /// Along the track, from the ramp to the landing.
    pub lead: Vec2,
    pub to_track: Vec2,
    pub block: HighBlock,
}

/// Cuts a path into pieces up to `step` long.  Riders take the slope ahead for
/// an obstacle when a piece climbs more than a step of a stair.
fn split(path: &[Spot], step: f32) -> Vec<Spot> {
    let mut out = vec![path[0]];
    for w in path.windows(2) {
        let [a, b] = [w[0], w[1]].map(|(t, z, d)| Vec3::new(t, z, d));
        let count = (a.distance(b) / step).ceil().max(1.0);
        let points = (1..=count as u32).map(|k| a.lerp(b, k as f32 / count));
        out.extend(points.map(|p| (p.x, p.y, p.z)));
    }
    out
}

impl Standing {
    pub fn frame(&self, s: &Site) -> Frame {
        Frame {
            o: s.local(self.corner),
            r: self.lead.extend(0.0),
            up: Vec3::Z,
            n: self.to_track.extend(0.0),
        }
    }

    fn at(&self, (t, z, d): Spot) -> Vec3 {
        self.corner + (self.to_track * d - self.lead * t).extend(z)
    }

    /// Places past the landing and past the foot of the ramp, for something
    /// which would stand on either.
    pub fn beside(&self, p: Vec2) -> Option<[Vec2; 2]> {
        let wide = if self.block.fold {
            2.0 * LANE
        } else {
            HighBlock::WIDTH
        };
        let long = self.block.landing + self.block.ramp;
        let from = p - self.corner.truncate();
        let (t, d) = (-from.dot(self.lead), from.dot(self.to_track));
        let on = (-0.6..long + 1.5).contains(&t) && (-wide - 0.5..0.5).contains(&d);
        on.then(|| [-1.2, long + 2.5].map(|to| p + self.lead * (t - to)))
    }

    /// The way up, and what stands in the way of others.  A platform on a grade
    /// comes along as `deck`.
    pub fn walk(&self, deck: Option<&Deck>) -> (Vec<DVec3>, Vec<Obstacle>) {
        let rise = |p: Vec3| {
            let middle = |d: &Deck| {
                let (center, _, _) = crate::kit::bounding_box(&d.outline);
                d.grade().dot((p.truncate() - center).as_dvec2())
            };
            deck.map_or(0.0, middle)
        };
        let raise = |p: Vec3| p.as_dvec3() + DVec3::Z * rise(p);
        let way = self.block.way();
        let mut out = Vec::new();
        let mut add = |a: Spot, b: Spot, radius: f32, foot: f32, top: f32| {
            let [p, q] = [a, b].map(|s| self.at(s));
            let z = self.corner.z + rise(p.midpoint(q)) as f32;
            let ends = [p, q].map(Vec3::truncate);
            out.push(solid(ends[0], ends[1], radius, [z + foot, z + top]));
        };
        let low = self.block.low;
        for w in self.block.rails().iter().flat_map(|r| r.windows(2)) {
            add(w[0], w[1], 0.03, low, w[0].1.max(w[1].1) + RAIL);
        }
        // Whoever stands on the landing may step to the train.
        let landing = self.block.landing;
        add((0.0, RISE, 0.0), (landing, RISE, 0.0), 0.03, low, RISE);
        // The body, for those who walk on the platform.
        let wide = if self.block.fold {
            LANE
        } else {
            HighBlock::WIDTH
        };
        for w in split(&way[1..], 1.0).windows(2) {
            add(w[0], w[1], wide / 2.0 - 0.05, low, w[0].1.max(w[1].1));
        }
        let way = split(&way, 1.5);
        (way.into_iter().map(|s| raise(self.at(s))).collect(), out)
    }
}
