//! Lamps of traffic signals, and arms of crossing gates, as traffic runs them.

use std::f32::consts::FRAC_PI_2;

use glam::{DVec2, Quat};
use rtd_procgen::props::{Furniture, Library, Movement};
use rtd_render::{InstanceId, Scene};
use rtd_traffic::{Aspect, BusAspect, HeadId, SignalHead, Traffic, WalkSign};

/// Crossings and gates within this distance belong together.
const CROSSING: f64 = 45.0;
/// Fraction of a gate arm's swing per second.
const SWING: f32 = 0.12;

struct Head {
    at: DVec2,
    movement: Movement,
    facing: f32,
    lamps: Vec<InstanceId>,
    id: Option<HeadId>,
    /// Lamps lit, as bits, and the countdown.
    shown: (u8, u8),
}

struct Gate {
    at: DVec2,
    arm: InstanceId,
    down: Quat,
    up: Quat,
    flashers: [Vec<InstanceId>; 2],
    /// 0 up, and 1 down.
    lowered: f32,
    flash: Option<bool>,
}

pub struct Signals {
    heads: Vec<Head>,
    gates: Vec<Gate>,
}

impl Signals {
    pub fn new(f: &Furniture, instances: &[InstanceId]) -> Self {
        let ids = |list: &[usize]| list.iter().map(|&i| instances[i]).collect::<Vec<_>>();
        let at = |i: usize| f.instances[i].transform.position.truncate();
        Self {
            heads: f
                .signals
                .iter()
                .filter(|h| !h.lamps.is_empty())
                .map(|h| Head {
                    at: at(h.lamps[0]),
                    movement: h.movement,
                    facing: h.facing,
                    lamps: ids(&h.lamps),
                    id: None,
                    shown: (1, 0),
                })
                .collect(),
            gates: f
                .gates
                .iter()
                .map(|g| Gate {
                    at: at(g.arm),
                    arm: instances[g.arm],
                    down: g.down,
                    up: g.up,
                    flashers: [ids(&g.flashers[0]), ids(&g.flashers[1])],
                    lowered: -1.0,
                    flash: Some(false),
                })
                .collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.heads.is_empty() && self.gates.is_empty()
    }

    pub fn update(
        &mut self,
        scene: &mut Scene,
        library: &Library,
        traffic: &Traffic,
        time: f64,
        dt: f32,
    ) {
        for h in &mut self.heads {
            h.id = h.id.or_else(|| h.find(traffic));
            let Some(state) = h.id.and_then(|id| traffic.signal(id)) else {
                h.id = None;
                continue;
            };
            let (lit, count) = h.lamps_for(&state, time);
            if (lit, count) == h.shown {
                continue;
            }
            for (i, &lamp) in h.lamps.iter().enumerate() {
                if (lit ^ h.shown.0) >> i & 1 == 1 {
                    scene.instance_mut(lamp).visible = lit >> i & 1 == 1;
                }
            }
            if h.movement == Movement::Walk && lit & 4 != 0 {
                scene.instance_mut(h.lamps[2]).mesh = library.countdown(count);
            }
            h.shown = (lit, count);
        }
        for g in &mut self.gates {
            let crossing = traffic
                .crossings()
                .iter()
                .map(|c| (c.position.truncate().distance(g.at), c))
                .filter(|c| c.0 < CROSSING)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let (goal, active) = crossing.map_or((0.0, false), |(_, c)| (c.gates as f32, c.active));
            let lowered = if g.lowered < 0.0 {
                goal
            } else {
                g.lowered + (goal - g.lowered).clamp(-SWING * dt, SWING * dt)
            };
            if lowered != g.lowered {
                g.lowered = lowered;
                let mut t = scene.instance(g.arm).transform;
                t.rotation = g.up.slerp(g.down, lowered);
                scene.set_transform(g.arm, t);
            }
            // 45 flashes per minute.
            let flash = active.then_some((time * 0.75).fract() < 0.5);
            if flash != g.flash {
                g.flash = flash;
                for (i, group) in g.flashers.iter().enumerate() {
                    for &lamp in group {
                        scene.instance_mut(lamp).visible = flash == Some(i == 0);
                    }
                }
            }
        }
    }
}

impl Head {
    fn find(&self, traffic: &Traffic) -> Option<HeadId> {
        if self.movement != Movement::Walk {
            return traffic.signal_head(self.at, self.facing.into());
        }
        // People walk across the approach, either way.
        let near = |turn: f32| {
            let out = f64::from(self.facing + turn);
            let ahead = self.at + DVec2::from_angle(self.facing.into()) * 6.0;
            traffic.signal_head(ahead, out).map(|id| {
                let along = traffic
                    .heads_near(self.at, 60.0)
                    .into_iter()
                    .find(|h| h.id == id)
                    .map_or(f64::MAX, |h| h.position.distance(ahead));
                (along, id)
            })
        };
        let sides = [near(FRAC_PI_2), near(-FRAC_PI_2)];
        let best = sides.into_iter().flatten();
        best.min_by(|a, b| a.0.total_cmp(&b.0)).map(|b| b.1)
    }

    /// Lamps to light, as bits, and the countdown.
    fn lamps_for(&self, s: &SignalHead, time: f64) -> (u8, u8) {
        let blink = time.fract() < 0.5;
        let through = s.through.or(s.right).or(s.left).unwrap_or_default();
        let lit = match self.movement {
            Movement::Through => match through {
                Aspect::Red => 1,
                Aspect::Yellow | Aspect::YellowArrow => 2,
                Aspect::Green | Aspect::GreenArrow | Aspect::FlashingYellowArrow => 4,
                Aspect::FlashingRed => u8::from(blink),
                Aspect::FlashingYellow => u8::from(blink) * 2,
            },
            Movement::Left => match s.left.unwrap_or(through) {
                Aspect::Red => 1,
                Aspect::Yellow | Aspect::YellowArrow => 2,
                Aspect::Green | Aspect::GreenArrow => 4,
                Aspect::FlashingRed => u8::from(blink),
                Aspect::FlashingYellowArrow | Aspect::FlashingYellow => u8::from(blink) * 8,
            },
            Movement::Transit => match through {
                Aspect::Green | Aspect::GreenArrow => 4,
                Aspect::Yellow | Aspect::YellowArrow => 2,
                _ => 1,
            },
            Movement::Bus => match s.bus {
                Some(BusAspect::Go) => 2,
                _ => 1,
            },
            Movement::Walk => match s.walk.unwrap_or_default() {
                WalkSign::DontWalk => 1,
                WalkSign::Walk => 2,
                WalkSign::Clearing { seconds } => return (u8::from(blink) | 4, seconds),
            },
        };
        (lit, 0)
    }
}
