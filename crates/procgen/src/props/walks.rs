//! Furniture by the curbs of the city's shopping streets: groups at the corners,
//! and a sign or a rack now and then between.

use glam::{Quat, Vec2, Vec3};
use rtd_core::world::{AreaKind, LaneKind, PropKind, RoadClass, RoadEdge};
use rtd_world::surface::Ground;

use super::Site;
use super::items::Item;
use crate::buildings::district::{District, district, in_boulder};
use crate::kit::Rng;
use crate::parking::angled;
use crate::parking::plan::{Plan, marked};

/// What a street's walks look like.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    /// Bins are bright blue near the Bluebird Theater, and dark green elsewhere.
    Colfax {
        blue: bool,
    },
    Broadway,
    /// Wide, fast streets with few people.
    Plain,
}

fn look(name: &str, at: Vec2) -> Option<Look> {
    /// Broadway's shops end near Hampden Avenue.
    const SHOPS: [f32; 2] = [-9100.0, -1450.0];
    /// East of Colorado Boulevard, fewer people walk.
    const COLFAX: [f32; 2] = [1070.0, 7000.0];
    const BLUE: [f32; 2] = [3690.0, 4700.0];
    if in_boulder(at) || matches!(district(at), District::Downtown | District::LoDo) {
        return None;
    }
    match name {
        "East Colfax Avenue" if (COLFAX[0]..COLFAX[1]).contains(&at.x) => Some(Look::Colfax {
            blue: (BLUE[0]..BLUE[1]).contains(&at.x),
        }),
        "North Broadway" | "South Broadway" if (SHOPS[0]..SHOPS[1]).contains(&at.y) => {
            Some(Look::Broadway)
        }
        "East Colfax Avenue"
        | "West Colfax Avenue"
        | "Federal Boulevard"
        | "North Federal Boulevard"
        | "South Federal Boulevard" => Some(Look::Plain),
        _ => None,
    }
}

impl Look {
    /// Things at a corner, with meters from the curb of the street across.
    fn corner(self, r: &mut Rng) -> Vec<(f32, Item)> {
        // Chances of a bin, a row of news boxes, a sign, a cabinet, and a rack.
        let (bin, [can, news, sign, cabinet, rack]) = match self {
            Look::Colfax { blue } => (Item::Bin { blue }, [0.75, 0.45, 0.6, 0.35, 0.15]),
            Look::Broadway => (Item::Bin { blue: false }, [0.75, 0.25, 0.65, 0.3, 0.45]),
            Look::Plain => (Item::Bin { blue: false }, [0.12, 0.04, 0.4, 0.3, 0.0]),
        };
        let mut out = Vec::new();
        let mut next = r.range(4.6, 6.0);
        if r.chance(can) {
            out.push((next, bin));
            next += r.range(0.8, 1.2);
        }
        if r.chance(news) {
            for _ in 0..2 + r.below(3) {
                out.push((next, Item::NewsBox(r.below(4) as u8)));
                next += 0.53;
            }
            next += 0.4;
        }
        if r.chance(sign) {
            out.push((next, Item::ParkingSign(r.below(4) as u8)));
            next += r.range(0.6, 1.1);
        }
        if r.chance(cabinet) {
            let green = r.chance(0.45);
            out.push((next + 0.3, Item::Cabinet { green }));
            next += 1.5;
        }
        if r.chance(rack) {
            out.push((next + 0.6, Item::BikeRack));
        }
        out
    }

    fn between(self, r: &mut Rng) -> Option<Item> {
        // Chances of a sign, a rack, a cabinet, and a bin.
        let odds = match self {
            Look::Colfax { .. } => [0.42, 0.18, 0.1, 0.06],
            Look::Broadway => [0.38, 0.3, 0.06, 0.06],
            Look::Plain => [0.34, 0.0, 0.08, 0.0],
        };
        let blue = self == Look::Colfax { blue: true };
        let items = [
            Item::ParkingSign(r.below(4) as u8),
            Item::BikeRack,
            Item::Cabinet {
                green: r.chance(0.45),
            },
            Item::Bin { blue },
        ];
        let mut luck = r.unit();
        items.into_iter().zip(odds).find_map(|(item, odds)| {
            luck -= odds;
            (luck < 0.0).then_some(item)
        })
    }
}

/// A place by the curb.
#[derive(Clone, Copy)]
struct Spot {
    at: Vec2,
    /// Height of the street.
    z: f32,
    /// Unit vectors with the traffic, and away from it.
    along: Vec2,
    away: Vec2,
    /// Left of one-way traffic, where a median may lie.
    left: bool,
}

struct Walks<'a> {
    plan: &'a Plan,
    /// What stands there already, with the room to leave.
    taken: Vec<(Vec2, f32)>,
}

pub(super) fn build(s: &mut Site, plan: &Plan) {
    /// Meters between looks at the curb.
    const STEP: f32 = 0.4;
    /// Meters along the street which share one thing between corners.
    const PITCH: f32 = 20.0;
    const METERS: f32 = 6.7;
    let input = s.input;
    let props = input.tile.props.iter().map(|p| {
        let room = match p.kind {
            PropKind::BusShelter => 5.0,
            PropKind::BusStopSign { .. } => 4.0,
            _ => 1.0,
        };
        (Vec2::new(p.pos[0], p.pos[1]), room)
    });
    let stands = s.out.instances.iter();
    let stands = stands.map(|i| (i.transform.position.truncate().as_vec2(), 1.0));
    let mut walks = Walks {
        plan,
        taken: props.chain(stands).collect(),
    };
    for &e in &input.tile.roads {
        let edge: &RoadEdge = &input.roads.edges[e.ix()];
        let (Some(name), Some(first)) = (edge.name, edge.points.first()) else {
            continue;
        };
        let start = Vec2::new(first[0], first[1]);
        let Some(look) = look(&input.roads.names[name as usize], start) else {
            continue;
        };
        if edge.bridge || edge.tunnel || edge.class > RoadClass::Tertiary {
            continue;
        }
        let one_way = edge.lanes.iter().all(|l| l.forward);
        for side in [1.0f32, -1.0] {
            let parked = (0..edge.lanes.len()).any(|i| {
                edge.lanes[i].kind == LaneKind::Parking && edge.lane_offset(i) * side > 0.0
            });
            let overhang = angled::overhang(edge, side);
            for w in edge.points.windows(2) {
                let (a, z) = (Vec3::from(w[0]), Vec3::from(w[1]));
                let Some(dir) = (z - a).truncate().try_normalize() else {
                    continue;
                };
                let away = -dir.perp() * side;
                let along = if one_way { dir } else { dir * side };
                let n = (a.distance(z) / STEP).ceil();
                // Counting from a fixed line lets the pieces of a street agree.
                let axis = |p: Vec3| if dir.x.abs() > dir.y.abs() { p.x } else { p.y };
                for i in 0..n as usize {
                    let (p, q) = (a.lerp(z, i as f32 / n), a.lerp(z, (i + 1) as f32 / n));
                    let (lo, hi) = (axis(p).min(axis(q)), axis(p).max(axis(q)));
                    let spot = Spot {
                        at: p.truncate() + away * (edge.width() / 2.0 + 0.6 + overhang),
                        z: p.z,
                        along,
                        away,
                        left: one_way && side < 0.0,
                    };
                    let across = s.streets.crossing(spot.at, dir, 16.0);
                    let far = across.map_or(f32::MAX, |c| c.1.abs());
                    if let Some((cross, c)) = across {
                        let which = u64::from(c > 0.0) * 2 + u64::from(side > 0.0);
                        let mut r = Rng::new(u64::from(cross.0) * 4 + which);
                        let here = far..far + p.distance(q);
                        for (_, item) in look
                            .corner(&mut r)
                            .into_iter()
                            .filter(|t| here.contains(&t.0))
                        {
                            walks.put(s, spot, item);
                        }
                    }
                    let k = (lo / PITCH).floor();
                    let mut r = Rng::at(k * 3.0 + (away.x + away.y).signum(), name as f32);
                    if (lo..hi).contains(&((k + r.range(0.15, 0.85)) * PITCH))
                        && far > 13.0
                        && let Some(item) = look.between(&mut r)
                    {
                        walks.put(s, spot, item);
                    }
                    let meter = (lo / METERS).ceil() * METERS;
                    if parked && look != Look::Plain && far > 7.0 && meter < hi {
                        let mut block = Rng::at((lo / 130.0).floor(), side * 9.0);
                        if block.chance(0.6) {
                            walks.put(s, spot, Item::ParkingMeter);
                        }
                    }
                }
            }
        }
    }
}

impl Walks<'_> {
    /// Height of the walk, where the spot leaves people room to pass, and buses
    /// which cut the curb.
    fn free(&self, s: &Site, spot: Spot, item: Item) -> Option<f32> {
        /// Clear way between furniture and a wall, and half of the furniture.
        const WAY: f32 = 2.2;
        /// Half the width of a bus, and some room.
        const BUS: f32 = 1.5;
        let hit = s.input.surface.at(spot.at.as_dvec2(), spot.z.into(), 1.0)?;
        let walk = match hit.ground {
            Ground::Sidewalk | Ground::Paving => true,
            Ground::Land(kind) => !matches!(
                kind,
                Some(
                    AreaKind::Parking
                        | AreaKind::GravelLot
                        | AreaKind::Driveway
                        | AreaKind::Roadway
                        | AreaKind::Water
                )
            ),
            _ => false,
        };
        let local = spot.at - s.input.tile.id.origin().as_vec2();
        let behind = |v: f32| local + spot.away * v;
        let room = &self.plan.room;
        let open = [0.3, 0.8, 1.3, 1.8, WAY]
            .iter()
            .all(|v| !marked(&room.walls, behind(*v)))
            && [1.0, 2.0, 3.0, 4.0, 5.0]
                .iter()
                .all(|v| !marked(&room.lanes, behind(*v)));
        let median = spot.left
            && [1.5, 3.0, 5.0, 8.0].iter().any(|v| {
                s.street(spot.at + spot.away * v, spot.z)
                    .is_some_and(|h| h.1)
            });
        let clear = s.streets.clearance(spot.at) > 0.25
            && self.taken.iter().all(|(p, r)| p.distance(spot.at) > *r);
        // Half the length by the curb, and half the width.
        let (long, wide) = match item {
            Item::BikeRack => (0.9, 0.45),
            Item::Cabinet { .. } => (0.4, 0.4),
            Item::Bin { .. } => (0.0, 0.35),
            _ => (0.2, 0.25),
        };
        let safe = || {
            [-long, 0.0, long].iter().all(|v| {
                let reach = BUS + wide;
                let at = spot.at + spot.along * *v;
                s.service.bus(at.extend(spot.z), reach) >= reach
            })
        };
        (walk && open && !median && clear && safe()).then_some(hit.z as f32)
    }

    fn put(&mut self, s: &mut Site, spot: Spot, item: Item) {
        /// Middle of a rack to the next.
        const RACKS: f32 = 2.1;
        let mut r = Rng::at(spot.at.x, spot.at.y);
        let count = if item == Item::BikeRack {
            1 + r.below(3)
        } else {
            1
        };
        let mut set = Vec::new();
        for i in 0..count {
            let spot = Spot {
                at: spot.at + spot.along * (i as f32 * RACKS),
                ..spot
            };
            let Some(z) = self.free(s, spot, item) else {
                break;
            };
            let toward = match item {
                // Drivers read signs from an angle.
                Item::ParkingSign(_) => -spot.along * 0.85 - spot.away * 0.5,
                Item::ParkingMeter => -spot.away,
                _ => spot.away,
            };
            // Posts and boxes rarely stand quite straight.
            let lean = if item == Item::BikeRack { 0.015 } else { 0.035 };
            let turn = Quat::from_rotation_x(r.range(-lean, lean))
                * Quat::from_rotation_y(r.range(-lean, lean))
                * Quat::from_rotation_z(toward.to_angle() + r.range(-0.05, 0.05));
            let at = spot.at.extend(z);
            s.add_turned(item, at, turn);
            // Boxes of one row stand closer.
            let room = match item {
                Item::NewsBox(_) => 0.5,
                Item::BikeRack => 1.2,
                Item::Cabinet { .. } => 0.9,
                _ => 0.55,
            };
            set.push((spot.at, room));
            if item == Item::BikeRack && r.chance(0.45) {
                bike(s, at, spot, &mut r);
            }
        }
        self.taken.extend(set);
    }
}

/// Locks a bicycle to a rack.
fn bike(s: &mut Site, rack: Vec3, spot: Spot, r: &mut Rng) {
    // Linear: black, red, blue, green, white, and orange.
    const PAINTS: [[f32; 3]; 6] = [
        [0.02, 0.02, 0.022],
        [0.35, 0.03, 0.025],
        [0.03, 0.1, 0.3],
        [0.05, 0.2, 0.12],
        [0.65, 0.65, 0.62],
        [0.55, 0.16, 0.02],
    ];
    let side = r.pick(&[-1.0f32, 1.0]);
    let heading = spot.along * r.pick(&[-1.0f32, 1.0]);
    let foot = rack + (spot.away * (side * 0.14) + spot.along * r.range(-0.25, 0.25)).extend(0.0);
    // Leans on the rack.
    let turn = Quat::from_axis_angle(spot.along.extend(0.0), side * 0.06)
        * Quat::from_rotation_z(heading.to_angle());
    let i = s.add_turned(Item::Bike, foot, turn);
    s.out.instances[i].tint = r.pick(&PAINTS);
}
