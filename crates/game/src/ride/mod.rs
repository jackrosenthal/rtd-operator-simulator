//! A trip in a rider's seat, while the computer drives.

pub mod path;
pub mod trial;

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{DQuat, DVec3, Vec2, Vec3};
use rtd_core::network::{RouteIx, StopIx};
use rtd_core::vehicle::VehicleClass;
use rtd_passengers::{Interior, SeatKind};
use rtd_physics::Comfort;
use rtd_schedule::TripQuery;

use crate::config::Config;
use crate::input::{Command, Device, Input};
use crate::job::{Begin, Job};
use crate::sim::{PLAYER, Player, Sim};
use crate::training::cues::{self, Cap, Cue, What, tap};
use crate::view::camera::Rig;
use path::{Floor, Point, STANDS, Walk, aisle, doorway, inside, open_doors};

/// Seconds before departure at which the ride begins at a stop on the way.
const EARLY: f64 = 45.0;
/// Seconds at the end of the line before the message.
const RESTS: f64 = 4.0;
/// Walking speeds in m/s, on board and outside.
const PACE: [f32; 2] = [1.1, 1.6];
/// Meters to walk away from where the player got off.
const STRAYS: f64 = 35.0;
/// Meters between somebody outside and the vehicle.
const APART: f64 = 0.45;
/// Meters to a door through which the player can get on.
const BOARDS: f64 = 14.0;
/// Seconds after which the hints leave a rider in peace.
const PEACE: f32 = 25.0;
/// Seconds after a turn of the head in which the eyes follow no walk.
const HEEDS: f32 = 0.8;
/// Meters at which a seat can be chosen.
const SIGHT: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stance {
    Seat {
        car: usize,
        seat: usize,
    },
    /// On the floor of a car, in body coordinates.
    Aisle {
        car: usize,
        feet: Vec3,
    },
    Ground {
        feet: DVec3,
    },
}

/// What the player wants beyond the ride itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// The next vehicle from here.
    Next,
    Another,
    Quit,
}

/// Where the player got off, and which vehicles go on from there.
#[derive(Clone, Copy)]
struct Origin {
    stop: StopIx,
    route: RouteIx,
    direction: u8,
}

/// The next vehicle of the route from where the player got off.
pub struct Next {
    pub job: Job,
    pub leaves: f64,
}

/// What the message at the end of a ride says.
#[derive(Clone, Debug, PartialEq)]
pub struct End {
    pub title: &'static str,
    pub text: String,
}

pub struct Ride {
    pub stance: Stance,
    walk: Option<Walk>,
    /// Which way to look at the end of the walk.
    aims: Option<f32>,
    /// Which way is ahead outside.
    ground: DQuat,
    /// Where the player got off.
    home: DVec3,
    origin: Option<Origin>,
    speed: Vec2,
    /// Gets off as soon as the doors open.
    pub leaves: bool,
    /// The free seat to which the player points.
    pub aimed: Option<usize>,
    pub next: Option<Next>,
    pub end: Option<End>,
    trip: Option<usize>,
    /// When the doors opened at the last stop.
    arrived: Option<f64>,
    lean: Vec3,
    /// Seconds since the player last did something, and last turned the head.
    quiet: f32,
    still: f32,
    seen: f32,
    pub caps: Vec<(Command, Cap)>,
}

/// The free seat with the best view, about the middle of the first section.
fn favorite(sim: &Sim) -> Option<usize> {
    let interior = &sim.cabins.first()?.interior;
    let long = sim.spec.articulation.unwrap_or(sim.spec.length);
    let worth = |s: &rtd_passengers::Seat| {
        let off = |flag: bool, cost: f32| if flag { cost } else { 0.0 };
        (s.pos.x + 0.5 * long).abs()
            + off(!s.window, 6.0)
            + off(s.facing.cos() < 0.9, 8.0)
            + off(s.pos.y > 0.0, 1.0)
            + off(s.kind != SeatKind::Regular, 6.0)
    };
    let seats = interior.seats.iter().enumerate();
    let best = seats.min_by(|a, b| worth(a.1).total_cmp(&worth(b.1)));
    best.map(|b| b.0)
}

fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

/// The heading of an orientation, without the slope.
fn level(turn: DQuat) -> DQuat {
    let ahead = turn * DVec3::X;
    DQuat::from_rotation_z(ahead.y.atan2(ahead.x))
}

fn interior(sim: &Sim, car: usize) -> Option<&Interior> {
    sim.cabins.get(car).map(|c| &c.interior)
}

impl Ride {
    /// Takes `seat` in a car, or a good one, before the trip's riders come.
    pub fn new(sim: &mut Sim, seat: Option<(usize, usize)>) -> Self {
        if sim.job.stop > 0
            && let Some(t) = sim.trip_plan()
        {
            let leaves = f64::from(t.stops[sim.job.stop].departure.0);
            sim.time = sim.time.max(leaves - EARLY);
        }
        sim.automatic_tickets = true;
        let place = seat
            .filter(|&(car, s)| interior(sim, car).is_some_and(|i| s < i.seats.len()))
            .or_else(|| favorite(sim).map(|s| (0, s)));
        let stance = match place {
            Some((car, seat)) if sim.riders.hold_seat(PLAYER, place) => Stance::Seat { car, seat },
            _ => Stance::Aisle {
                car: 0,
                feet: interior(sim, 0).map_or(Vec3::ZERO, |i| aisle(i, -5.0)),
            },
        };
        Self {
            stance,
            walk: None,
            aims: None,
            ground: DQuat::IDENTITY,
            home: DVec3::ZERO,
            origin: None,
            speed: Vec2::ZERO,
            leaves: false,
            aimed: None,
            next: None,
            end: None,
            trip: sim.trip(),
            arrived: None,
            lean: Vec3::ZERO,
            quiet: 0.0,
            still: HEEDS,
            seen: 0.0,
            caps: Vec::new(),
        }
    }

    pub fn walks(&self) -> bool {
        self.walk.is_some()
    }

    pub fn outside(&self) -> bool {
        matches!(self.stance, Stance::Ground { .. })
    }

    /// The car on which the player rides.
    pub fn car(&self) -> Option<usize> {
        match self.stance {
            Stance::Seat { car, .. } | Stance::Aisle { car, .. } => Some(car),
            Stance::Ground { .. } => None,
        }
    }

    /// Which way the seat faces, unless the player stands.
    fn faces(&self, sim: &Sim) -> Option<f32> {
        match self.stance {
            Stance::Seat { car, seat } => Some(wrap(interior(sim, car)?.seats.get(seat)?.facing)),
            _ => None,
        }
    }

    fn eyes(&self, sim: &Sim) -> Point {
        let up = Vec3::Z * STANDS;
        match self.stance {
            Stance::Seat { car, seat } => match interior(sim, car) {
                Some(i) => path::seat(car, i, seat)[0],
                None => Point::Aboard(car, up),
            },
            Stance::Aisle { car, feet } => Point::Aboard(car, feet + up),
            Stance::Ground { feet } => Point::Ground(feet + up.as_dvec3()),
        }
    }

    /// The first steps from a place on board toward the aisle beside `x`.
    fn rise(&self, sim: &Sim, x: f32) -> Option<(usize, Vec<Point>)> {
        let (car, from, mut way) = match self.stance {
            Stance::Seat { car, seat } => {
                let i = interior(sim, car)?;
                (car, i.seats[seat].pos.x, path::seat(car, i, seat).to_vec())
            }
            Stance::Aisle { car, feet } => (car, feet.x, vec![self.eyes(sim)]),
            Stance::Ground { .. } => return None,
        };
        way.extend(inside(car, interior(sim, car)?, from, x));
        Some((car, way))
    }

    fn set_out(&mut self, sim: &Sim, way: Vec<Point>, to: Stance, aims: Option<f32>) {
        self.walk = Some(Walk::new(way, &Floor::new(sim, 1.0, self.ground)));
        self.stance = to;
        self.aims = aims;
        self.speed = Vec2::ZERO;
        self.still = HEEDS;
    }

    /// Whether nobody has the seat.
    pub fn free(&self, sim: &Sim, car: usize, seat: usize) -> bool {
        let taken = |c: &rtd_passengers::VehicleCabin| {
            c.folded(car, seat) || c.seat_of(car, seat).is_some()
        };
        self.stance != Stance::Seat { car, seat } && !sim.riders.cabin(PLAYER).is_some_and(taken)
    }

    /// Walks to a seat of the same car.
    pub fn sit(&mut self, sim: &mut Sim, seat: usize) {
        let Some(car) = self.car().filter(|_| self.walk.is_none()) else {
            return;
        };
        if !self.free(sim, car, seat) || !sim.riders.hold_seat(PLAYER, Some((car, seat))) {
            return;
        }
        let Some(i) = interior(sim, car) else { return };
        let (x, facing) = (i.seats[seat].pos.x, i.seats[seat].facing);
        let Some((_, mut way)) = self.rise(sim, x) else {
            return;
        };
        let [down, before] = path::seat(car, i, seat);
        way.extend([before, down]);
        self.set_out(sim, way, Stance::Seat { car, seat }, Some(wrap(facing)));
    }

    fn stand(&mut self, sim: &mut Sim) {
        let Stance::Seat { car, seat } = self.stance else {
            return;
        };
        let Some(i) = interior(sim, car) else { return };
        let x = i.seats[seat].pos.x;
        let feet = aisle(i, x);
        if let Some((_, way)) = self.rise(sim, x) {
            self.set_out(sim, way, Stance::Aisle { car, feet }, None);
        }
        sim.riders.hold_seat(PLAYER, None);
    }

    /// Walks out of the nearest open door.  Returns whether there is one.
    fn get_off(&mut self, sim: &mut Sim) -> bool {
        let Point::Aboard(car, at) = self.eyes(sim) else {
            return false;
        };
        let far = |d: &rtd_passengers::Doorway| (d.sill.x - at.x).abs();
        let doors = open_doors(sim, car);
        let Some(door) = doors.min_by(|a, b| far(a).total_cmp(&far(b))) else {
            return false;
        };
        let Some((_, mut way)) = self.rise(sim, door.sill.x) else {
            return false;
        };
        let floor = Floor::new(sim, 1.0, self.ground);
        self.ground = level(floor.at(Point::Aboard(car, door.sill)).1);
        let out = doorway(&floor, car, &door);
        way.extend(out);
        let Point::Ground(eyes) = out[2] else {
            return false;
        };
        let feet = eyes - DVec3::Z * f64::from(STANDS);
        self.home = feet;
        let aims = Some(door.sill.y.signum() * FRAC_PI_2);
        self.set_out(sim, way, Stance::Ground { feet }, aims);
        self.leaves = false;
        sim.riders.hold_seat(PLAYER, None);
        self.origin = origin(sim);
        self.next = self.origin.and_then(|o| next(sim, o));
        true
    }

    /// The nearest open door, by the car, the door, and the distance.
    fn entrance(&self, sim: &Sim) -> Option<(usize, rtd_passengers::Doorway)> {
        let Stance::Ground { feet } = self.stance else {
            return None;
        };
        if self.end.is_some() || !self.serves(sim) {
            return None;
        }
        let floor = Floor::new(sim, 1.0, self.ground);
        let cars = 0..sim.cabins.len();
        let doors = cars.flat_map(|c| open_doors(sim, c).map(move |d| (c, d)));
        let far = |(car, d): &(usize, rtd_passengers::Doorway)| {
            floor.at(Point::Aboard(*car, d.sill)).0.distance(feet)
        };
        doors
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .filter(|d| far(d) < BOARDS)
    }

    /// Whether the vehicle of this ride stands at a stop with open doors.
    fn serves(&self, sim: &Sim) -> bool {
        let berthed = sim.riders.cabin(PLAYER).and_then(|c| c.berthed);
        berthed.is_some()
            && (sim.trip() == self.trip || at_end(sim))
            && sim.controls.doors_open.contains(&true)
    }

    fn get_on(&mut self, sim: &mut Sim) {
        let Some((car, door)) = self.entrance(sim) else {
            return;
        };
        let Some(i) = interior(sim, car) else { return };
        let feet = aisle(i, door.sill.x);
        // Toward the longer part of the car.
        let ends = i.aisle.first().zip(i.aisle.last());
        let back = ends.is_none_or(|(a, b)| a.x - feet.x < feet.x - b.x);
        let floor = Floor::new(sim, 1.0, self.ground);
        let mut way = vec![self.eyes(sim)];
        way.extend(doorway(&floor, car, &door).into_iter().rev());
        way.push(Point::Aboard(car, feet + Vec3::Z * STANDS));
        let aims = Some(if back { PI } else { 0.0 });
        self.set_out(sim, way, Stance::Aisle { car, feet }, aims);
        self.next = None;
    }

    /// What a command means to a rider.  Returns what to tell the player, and
    /// what the player wants from the game.
    pub fn command(&mut self, c: Command, sim: &mut Sim) -> (Option<String>, Option<Wish>) {
        self.quiet = 0.0;
        let (mut says, mut wish) = (None, None);
        if self.end.is_some() {
            wish = match c {
                Command::Skip | Command::GearDrive => Some(Wish::Another),
                Command::RearDoor => Some(Wish::Quit),
                _ => None,
            };
            return (says, wish);
        }
        if self.walk.is_some() {
            return (says, wish);
        }
        match (c, self.stance) {
            (Command::FrontDoor, Stance::Ground { .. }) => self.get_on(sim),
            (Command::RearDoor, Stance::Ground { .. }) => wish = Some(Wish::Another),
            (Command::Skip | Command::GearDrive, Stance::Ground { .. }) => {
                wish = self.next.is_some().then_some(Wish::Next);
            }
            (Command::FrontDoor, _) => {
                if let Some(seat) = self.aimed {
                    self.sit(sim, seat);
                }
            }
            (Command::Walk, Stance::Seat { .. }) => self.stand(sim),
            (Command::Riders, _) => {
                let cabin = sim.riders.cabin(PLAYER);
                if cabin.is_some_and(|c| c.serves_every_stop()) {
                    says = Some(format!("The {} stops at every stop.", name(sim)));
                } else {
                    sim.riders.ring(PLAYER);
                }
            }
            (Command::RearDoor, _) if self.leaves => {
                self.leaves = false;
                says = Some("You stay on board.".into());
            }
            (Command::RearDoor, _) => {
                if !(self.serves(sim) && self.get_off(sim)) {
                    self.leaves = true;
                    says = stop_ahead(sim).map(|s| format!("You get off at {s}."));
                }
            }
            (Command::Skip | Command::GearDrive, _) => {
                let stands = sim
                    .riders
                    .cabin(PLAYER)
                    .is_some_and(|c| c.berthed.is_some());
                if !sim.skip_ahead(!self.leaves) {
                    says = Some(if stands {
                        format!("The {} is about to leave.", name(sim))
                    } else {
                        "The next stop is close.".into()
                    });
                }
            }
            _ => {}
        }
        (says, wish)
    }

    /// One frame.  `wish` is where the player walks, forward and left of
    /// `yaw`, at most 1 long.
    pub fn step(&mut self, sim: &mut Sim, wish: Vec2, yaw: f32, dt: f32) {
        self.quiet += dt;
        if wish != Vec2::ZERO || yaw != self.seen {
            self.quiet = 0.0;
        }
        self.still += dt;
        if yaw != self.seen {
            self.still = 0.0;
        }
        let up = matches!(self.stance, Stance::Seat { car, seat }
            if sim.riders.cabin(PLAYER).is_some_and(|c| c.folded(car, seat)));
        if self.walk.is_none() && (up || wish != Vec2::ZERO) {
            self.stand(sim);
        }
        if self.leaves && self.walk.is_none() {
            sim.riders.ring(PLAYER);
            if self.serves(sim) {
                self.get_off(sim);
            }
        }
        if let Some(w) = &mut self.walk {
            if !w.step(f64::from(dt)) {
                self.walk = None;
                self.aims = None;
            }
        } else {
            self.stroll(sim, wish, yaw, dt);
        }
        self.watch_end(sim);
        if self.next.as_ref().is_some_and(|n| n.leaves < sim.time) {
            self.next = self.origin.and_then(|o| next(sim, o));
        }
        // Nobody closes the doors on a rider, or drives on from the last stop.
        let through = match self.stance {
            Stance::Ground { .. } => true,
            Stance::Aisle { .. } => self.aims.is_some(),
            Stance::Seat { .. } => false,
        };
        sim.holds_doors = self.arrived.is_some() || self.walk.is_some() && through;
        let a = sway(sim, self.car());
        self.lean += (a - self.lean) * (1.0 - (-3.0 * dt).exp());
    }

    fn stroll(&mut self, sim: &Sim, wish: Vec2, yaw: f32, dt: f32) {
        let pace = PACE[usize::from(self.outside())];
        let to = Vec2::from_angle(yaw).rotate(wish.clamp_length_max(1.0)) * pace;
        self.speed += (to - self.speed) * (1.0 - (-8.0 * dt).exp());
        let go = self.speed * dt;
        match &mut self.stance {
            Stance::Seat { .. } => self.speed = Vec2::ZERO,
            Stance::Aisle { car, feet } => {
                /// Meters to either side of the middle.
                const ASIDE: f32 = 0.12;
                let Some(i) = sim.cabins.get(*car).map(|c| &c.interior) else {
                    return;
                };
                let ends = i.aisle.last().zip(i.aisle.first());
                let (back, front) = ends.map_or((0.0, 0.0), |(a, b)| (a.x, b.x));
                let x = (feet.x + go.x).clamp(back.min(front), front);
                let middle = aisle(i, x);
                let y = (feet.y + go.y).clamp(middle.y - ASIDE, middle.y + ASIDE);
                *feet = Vec3::new(x, y, middle.z);
            }
            Stance::Ground { feet } => {
                let to = *feet + self.ground * go.as_dvec2().extend(0.0);
                let to = keep_out(sim, to);
                let off = (to - self.home).truncate().clamp_length_max(STRAYS);
                let to = (self.home.truncate() + off).extend(feet.z);
                let z = sim.on_ground(to).z;
                let ease = 1.0 - (-10.0 * f64::from(dt)).exp();
                *feet = to.with_z(feet.z + (z - feet.z) * ease);
            }
        }
    }

    fn watch_end(&mut self, sim: &Sim) {
        if self.end.is_some() || self.arrived.is_none() && self.outside() {
            return;
        }
        let last = sim.riders.cabin(PLAYER).filter(|_| at_end(sim));
        if self.arrived.is_none() && last.is_some() && self.serves(sim) {
            self.arrived = Some(sim.time);
        }
        let over = sim.trip() != self.trip && last.is_none();
        if self.arrived.is_some_and(|t| sim.time - t > RESTS) || over {
            self.leaves = false;
            let place = last.and_then(|c| Some(&c.plan.stops.last()?.name));
            let time = crate::ui::ride::clock(self.arrived.unwrap_or(sim.time));
            self.end = Some(End {
                title: "End of the line",
                text: match place {
                    Some(p) => format!("You arrived at {p} at {time}."),
                    None => format!("You arrived at {time}."),
                },
            });
        }
    }

    /// Puts the camera where the rider's eyes are.
    pub fn follow(&mut self, sim: &Sim, f: f64, rig: &mut Rig, dt: f32) {
        let floor = Floor::new(sim, f, self.ground);
        let (mut eye, turn) = match &self.walk {
            Some(w) => w.eye(&floor),
            None => floor.at(self.eyes(sim)),
        };
        if !self.outside() {
            let stands = if matches!(self.stance, Stance::Seat { .. }) {
                1.0
            } else {
                1.6
            };
            eye += turn * (self.lean * stands).as_dvec3();
        }
        let (origin, front) = floor.poses[0];
        let back = front.inverse();
        rig.perch = Some(crate::view::camera::Perch {
            eye: back * (eye - origin),
            turn: (back * turn).normalize(),
            faces: self.faces(sim).filter(|_| self.walk.is_none()),
        });
        // The head turns with the body, unless the player looks around.
        if let Some(w) = self.walk.as_ref().filter(|_| self.still >= HEEDS) {
            let way = (turn.inverse() * w.ahead(&floor)).as_vec3();
            let along = (way.truncate().length() > 0.2).then(|| way.y.atan2(way.x));
            let aim = match self.aims {
                Some(a) if w.left() < 1.2 => Some(a),
                Some(_) => along,
                None => None,
            };
            if let Some(a) = aim {
                rig.steer(wrap(a - rig.turned()), 1.0 - (-2.8 * dt).exp());
            }
        }
        self.seen = rig.turned();
    }

    /// The free seat which a ray from the camera meets first, in the world.
    pub fn point(&self, sim: &Sim, f: f64, origin: DVec3, ray: Vec3) -> Option<(usize, DVec3)> {
        let car = self.car().filter(|_| self.walk.is_none())?;
        let floor = Floor::new(sim, f, self.ground);
        let mut best: Option<(f32, usize, DVec3)> = None;
        for (n, s) in interior(sim, car)?.seats.iter().enumerate() {
            let middle = s.pos + Vec3::Z * 0.68;
            let (at, turn) = floor.at(Point::Aboard(car, middle));
            let back = turn.inverse().as_quat();
            let from = back * (origin - at).as_vec3();
            let Some(far) = meets(from, back * ray, Vec3::new(0.25, 0.25, 0.44)) else {
                continue;
            };
            if far < best.map_or(SIGHT, |b| b.0) {
                best = Some((far, n, at));
            }
        }
        let (_, seat, at) = best?;
        self.free(sim, car, seat).then_some((seat, at))
    }

    pub fn hint(&mut self, sim: &Sim, input: &Input, config: &Config) {
        let cues = self.cues(sim, input.device() == Device::Pad);
        let caps = cues.iter().filter_map(|c| match c.what {
            What::Do(command) => Some((command, cues::cap(input, config, c))),
            What::Look => None,
        });
        self.caps = caps.collect();
    }

    /// The keys which matter now, for a gamepad or a keyboard.
    fn cues(&self, sim: &Sim, pad: bool) -> Vec<Cue> {
        let skip = if pad {
            Command::GearDrive
        } else {
            Command::Skip
        };
        if self.end.is_some() {
            return vec![
                tap(skip, "Choose another ride"),
                tap(Command::RearDoor, "Back to the menu"),
            ];
        }
        if self.walk.is_some() {
            return Vec::new();
        }
        let mut cues = Vec::new();
        if self.outside() {
            if self.entrance(sim).is_some() {
                cues.push(tap(Command::FrontDoor, "Get back on"));
            }
            if self.next.is_some() {
                cues.push(tap(skip, "Take the next one"));
            }
            cues.push(tap(Command::RearDoor, "Choose another ride"));
            return cues;
        }
        if self.quiet > PEACE {
            return cues;
        }
        if self.aimed.is_some() {
            cues.push(tap(Command::FrontDoor, "Sit here"));
        }
        if sim.riders.cabin(PLAYER).is_some_and(|c| c.may_ring()) {
            cues.push(tap(Command::Riders, "Request the stop"));
        }
        cues.push(match () {
            () if self.leaves => tap(Command::RearDoor, "Stay on board"),
            () if self.serves(sim) => tap(Command::RearDoor, "Get off"),
            () => tap(Command::RearDoor, "Get off at the next stop"),
        });
        cues.push(tap(skip, "Skip ahead"));
        cues
    }
}

fn name(sim: &Sim) -> &'static str {
    match sim.spec.class {
        VehicleClass::LightRail | VehicleClass::CommuterRail => "train",
        _ => "bus",
    }
}

/// The name of the stop where the vehicle stands next.
fn stop_ahead(sim: &Sim) -> Option<String> {
    let t = sim.ops.tracker()?;
    let here = sim.riders.cabin(PLAYER)?.berthed;
    let next = match here {
        Some(b) => b + 1,
        None => t.next_stop()?,
    };
    Some(t.trip.stops.get(next)?.name.clone())
}

fn comfort(sim: &Sim, car: usize) -> Comfort {
    match &sim.player {
        Player::Bus(b) => *b.comfort(),
        Player::Train(t) => *t.comfort(car),
    }
}

/// Which way the body gives, against the motion of the vehicle.
fn sway(sim: &Sim, car: Option<usize>) -> Vec3 {
    let Some(car) = car else { return Vec3::ZERO };
    let c = comfort(sim, car);
    let a = Vec3::new(c.longitudinal as f32, c.lateral as f32, 0.0);
    (Vec3::new(-0.02, -0.024, 0.0) * a).clamp_length_max(0.07)
}

/// Keeps somebody outside on the near side of the vehicle's walls.
fn keep_out(sim: &Sim, p: DVec3) -> DVec3 {
    let half = f64::from(sim.spec.width) / 2.0 + APART;
    let long = f64::from(sim.spec.length) + APART;
    let mut p = p;
    for (at, turn) in sim.poses(1.0).into_iter().take(sim.cabins.len()) {
        let mut b = turn.inverse() * (p - at);
        if (-long..APART).contains(&b.x) && b.y.abs() < half {
            b.y = half.copysign(b.y);
            p = at + turn * b;
        }
    }
    p
}

/// How far along a ray a box around the origin begins.
fn meets(from: Vec3, ray: Vec3, half: Vec3) -> Option<f32> {
    let a = (-half - from) / ray;
    let b = (half - from) / ray;
    let near = a.min(b).max_element();
    let far = a.max(b).min_element();
    (near <= far && far > 0.0).then_some(near.max(0.0))
}

/// Whether the vehicle stands at the last stop.
fn at_end(sim: &Sim) -> bool {
    let cabin = sim.riders.cabin(PLAYER);
    cabin.is_some_and(|c| c.berthed.is_some_and(|b| b + 1 == c.plan.stops.len()))
}

fn origin(sim: &Sim) -> Option<Origin> {
    sim.trip()?;
    let now = sim.progress();
    let pattern = sim.day.timeline(now.vehicle, now.trip).pattern;
    let here = sim.riders.cabin(PLAYER)?.berthed?;
    Some(Origin {
        stop: pattern.stops.get(here)?.stop,
        route: pattern.route,
        direction: pattern.direction,
    })
}

/// The next trip of the route in the same direction from a stop.
fn next(sim: &Sim, from: Origin) -> Option<Next> {
    /// Seconds to spare.
    const SOON: f64 = 30.0;
    let now = sim.progress();
    let mut best: Option<Next> = None;
    let hits = sim.day.find_trips(&TripQuery {
        route: Some(from.route),
        direction: Some(from.direction),
        ..TripQuery::default()
    });
    for h in hits {
        let vehicle = sim.day.vehicle(h.vehicle);
        let same = h.vehicle == now.vehicle && h.index == now.trip;
        if same || vehicle.equipment.spec.is_none() {
            continue;
        }
        let line = sim.day.timeline(h.vehicle, h.index);
        let stops = &line.pattern.stops[..line.pattern.stops.len() - 1];
        let Some(i) = stops.iter().position(|s| s.stop == from.stop) else {
            continue;
        };
        let leaves = f64::from(line.departure(i).0);
        if leaves < sim.time + SOON || best.as_ref().is_some_and(|b| b.leaves <= leaves) {
            continue;
        }
        best = Some(Next {
            job: Job {
                block: vehicle.block,
                block_date: vehicle.date,
                trip: h.index,
                stop: i,
                begin: Begin::FirstStop,
                spec: None,
                livery: None,
                numbers: Vec::new(),
                ..sim.job.clone()
            },
            leaves,
        });
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ray_meets_the_near_side_of_a_seat() {
        let half = Vec3::new(0.25, 0.25, 0.45);
        let far = |from, to: Vec3| meets(from, to.normalize(), half);
        let near = far(Vec3::new(-3.0, 0.1, 0.0), Vec3::X).unwrap();
        assert!((near - 2.75).abs() < 1e-4);
        assert_eq!(far(Vec3::new(-3.0, 0.1, 0.0), -Vec3::X), None);
        assert_eq!(
            far(Vec3::new(-3.0, 0.0, 0.0), Vec3::new(1.0, 0.3, 0.0)),
            None
        );
        assert_eq!(far(Vec3::ZERO, Vec3::Y), Some(0.0));
    }
}
