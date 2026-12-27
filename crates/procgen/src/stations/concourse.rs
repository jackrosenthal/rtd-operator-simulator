//! Inside of Union Station's bus concourse, as of 2026.  See
//! `docs/research/union-station.md` for where everything stands, and how we know.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Quat, Vec2, Vec3};
use rtd_core::world::Polygon;
use rtd_render::{Instance, Light, MeshHandle, Surface, Transform, kelvin};
use rtd_world::Obstacle;

use super::signs::{self, Symbol};
use super::union::{
    ALUMINUM, BLACK, EAST, ENDS, FAR, FLOOR, GRAY, LEVEL, NORTHEAST, POSTS, Plan, RIVER,
    SKYLIGHT_WIDTH, SKYLIGHTS, STREET, WALLS, WEST,
};
use crate::boards::Sheet;
use crate::bystanders::{Bystander, QUEUE, Role};
use crate::clocks::{Digits, Style};
use crate::finishes::{MOSAIC, PANEL, TERRAZZO};
use crate::kit::{Builder, Frame, Skin, WHITE, inset, polygon, rgb, skip};
use crate::letters::raised;
use crate::palette::{Align, Font, Ink, Lamp, Logo, Palette, Text};
use crate::props::{Door, Item, Rest, RestKind, Site};

/// Underside of the soffit over the doors, and of the ceiling.
const SOFFIT: f32 = 3.3;
pub(super) const CEILING: f32 = 4.7;
/// Reach of the soffit from the walls, up to the sides of the skylights.
const LEDGE: f32 = SKYLIGHT_WIDTH[0] - WALLS[0];
/// From the middle of a gate's doors to the column beside, which almost touches
/// the frame.
const COLUMN: f32 = 2.02;
const MIDDLE: f32 = (WALLS[0] + WALLS[1]) / 2.0;
/// Coves under the skylights: length and height of the rounded edge.  Trees hang
/// over the glass at street level, so the coves end there.
const ROUND: [f32; 2] = [1.5, 1.2];
const GLASS: f32 = STREET - FLOOR;
/// Pavement of the bus lanes.
const LANE: f32 = (LEVEL.lanes - LEVEL.walk) as f32;
/// Lines above the curbs, where the ceiling steps up and most ducts and lamps hang.
const KERBS: [f32; 2] = [17.4, 39.6];
/// Ceiling over the walk where buses board, over the ways around the ends of the
/// hall, and over the lanes.
const LANES: f32 = 4.75;
const LOW: f32 = 4.85;
/// Daylight shows on what stands less than about 0.5 m below a street.
const ROOF: f32 = 4.9;
/// Where the street lies high enough above the lanes for the highest ceiling.
const SPAN: [f32; 2] = [ENDS[0] + 18.0, ENDS[1] - 3.0];
/// Lamps which hang over the bus lanes.
const BOWL: f32 = 3.9;

/// Stairs up to a pavilion between two escalators, by the foot along the hall and
/// the middle across.
struct Stairs {
    foot: f32,
    middle: f32,
}

const STAIRS: [Stairs; 2] = [
    Stairs {
        foot: 163.0,
        middle: 28.7,
    },
    Stairs {
        foot: 325.0,
        middle: 28.8,
    },
];
/// Length along the hall, and half of the width.
const RUN: f32 = 13.4;
const HALF: f32 = 3.3;

/// Openings in the floors of the pavilions, as ranges along the hall and across, with
/// the elevator behind each.
pub(super) fn openings() -> impl Iterator<Item = ([f32; 4], [f32; 4])> {
    let holes = STAIRS.iter().map(Stairs::hole);
    holes.zip(LIFTS)
}

impl Stairs {
    fn hole(&self) -> [f32; 4] {
        [
            self.foot + 1.6,
            self.foot + RUN,
            self.middle - HALF,
            self.middle + HALF,
        ]
    }
}

/// Glass elevators to the pavilions and the platforms, as corners along the hall
/// and across.  Those to the pavilions come first.
const LIFTS: [[f32; 4]; 4] = [
    [178.9, 182.7, 26.6, 30.8],
    [341.0, 344.6, 26.7, 30.9],
    [106.9, 110.9, 27.6, 30.6],
    [126.2, 130.2, 27.6, 30.6],
];

/// Stairs to the train hall, which climb toward the southeast.
const CLIMB: ([f32; 2], [f32; 2]) = ([94.6, 105.6], [30.0, 32.2]);

/// Block of rooms beside Gate B15, from the security desk to the ticket windows.
const BLOCK: [f32; 2] = [245.0, 262.0];
const DESK: [f32; 2] = [245.1, 248.3];
const WINDOWS: [f32; 2] = [253.9, 261.9];
const BAYS: usize = 7;
/// The front of the block, and the height of the panels.
const FRONT: f32 = 32.1;
const TOP: f32 = 3.62;

/// Middles of the groups of benches between gates, along the southwest wall and
/// the northeast wall.
const BENCHES: [(f32, &[f32]); 2] = [
    (23.5, &[131.0, 156.5, 205.0, 229.5, 280.0, 304.0]),
    (33.7, &[132.0, 158.0, 202.5, 227.0, 285.0]),
];

const BINS: [Vec2; 6] = [
    Vec2::new(124.5, 34.2),
    Vec2::new(184.0, 25.6),
    Vec2::new(213.5, 23.0),
    Vec2::new(235.5, 23.0),
    Vec2::new(293.5, 23.0),
    Vec2::new(313.0, 34.2),
];

const MACHINES: [f32; 2] = [247.0, 248.7];

/// Arrow, and symbols or words, on one line of a sign.
type Line = (Option<f32>, &'static [Symbol], &'static str);

const LEFT: Option<f32> = Some(FRAC_PI_2);
const RIGHT: Option<f32> = Some(-FRAC_PI_2);
const AHEAD: Option<f32> = Some(0.0);
const DOWN: Option<f32> = Some(PI);

const TRAINS: &[Symbol] = &[Symbol::Train, Symbol::LightRail, Symbol::Bus];
const RIVERSIDE: &[Symbol] = &[Symbol::LightRail, Symbol::MallRide, Symbol::Restrooms];

struct Board {
    /// Place along the hall.
    at: f32,
    /// Whether people see the front who walk toward the river.
    river: bool,
    title: Option<[&'static str; 2]>,
    /// The last column stands at the right edge.
    columns: &'static [&'static [Line]],
}

/// Signs under the ceiling.
const SIGNS: [Board; 5] = [
    Board {
        at: 113.5,
        river: false,
        title: Some(["UNION STATION", "PAVILION"]),
        columns: &[
            &[
                (LEFT, TRAINS, ""),
                (None, &[], "Train Tracks 2 - 7"),
                (None, &[], "Gate B21"),
                (DOWN, &[], "Elevator to Train Hall"),
            ],
            &[
                (AHEAD, &[Symbol::Train, Symbol::Restrooms], ""),
                (None, &[], "Train Hall & Train Track 1"),
                (None, &[], "Amtrak & Train Ticketing"),
                (None, &[], "Restrooms Located in Union Station"),
            ],
            &[
                (RIGHT, TRAINS, ""),
                (None, &[], "Train Tracks 2 - 7"),
                (None, &[], "Gate B2"),
                (DOWN, &[], "Gates B1 & B22"),
            ],
        ],
    },
    Board {
        at: 189.0,
        river: true,
        title: None,
        columns: &[
            &[
                (LEFT, &[Symbol::Bus], ""),
                (None, &[], "Gate B5"),
                (DOWN, &[], "Gates B6 - B11"),
            ],
            &[
                (DOWN, RIVERSIDE, ""),
                (None, &[], "Information - Ticketing"),
                (None, &[], "Light Rail / Free 16th St MallRide"),
                (None, &[], "Restrooms / First Aid"),
            ],
            &[
                (RIGHT, &[Symbol::Bus], ""),
                (None, &[], "Gate B18"),
                (DOWN, &[], "Gates B12 - B17"),
            ],
        ],
    },
    Board {
        at: 244.6,
        river: true,
        title: None,
        columns: &[
            &[
                (LEFT, &[Symbol::Bus], ""),
                (None, &[], "Ticket Machines"),
                (DOWN, &[], "Gates B8 - B11"),
            ],
            &[
                (DOWN, RIVERSIDE, ""),
                (None, &[], "Light Rail"),
                (None, &[], "Free 16th St MallRide"),
                (None, &[], "Chestnut Place / 17th St Promenade"),
                (None, &[], "Restrooms / First Aid"),
            ],
            &[
                (RIGHT, &[Symbol::Bus], ""),
                (None, &[], "Tickets / Information"),
                (DOWN, &[], "Gates B12 - B15"),
            ],
        ],
    },
    Board {
        at: 257.6,
        river: false,
        title: None,
        columns: &[
            &[(LEFT, &[], "Tickets / Information")],
            &[
                (DOWN, TRAINS, ""),
                (None, &[], "Gates B1 - B7 & B16 - B22"),
                (None, &[], "Train Hall"),
                (None, &[], "Wewatta Pavilion"),
            ],
            &[(RIGHT, &[], "Ticket Machines")],
        ],
    },
    Board {
        at: 308.0,
        river: true,
        title: Some(["CHESTNUT", "PAVILION"]),
        columns: &[
            &[
                (AHEAD, &[Symbol::LightRail, Symbol::MallRide], ""),
                (None, &[], "Light Rail"),
                (None, &[], "Free 16th St MallRide"),
                (None, &[], "Chestnut Place / 17th St Promenade"),
            ],
            &[
                (
                    DOWN,
                    &[Symbol::FirstAid, Symbol::Restrooms, Symbol::Bus],
                    "",
                ),
                (None, &[], "Gates B10 - B13"),
                (None, &[], "Restrooms / First Aid"),
                (None, &[], "Elevator to Chestnut Place"),
            ],
        ],
    },
];

pub(super) fn build(site: &mut Site) {
    let plan = Plan::new(site, FLOOR);
    let gaps = gaps(site);
    let lib = site.lib;
    let p = &lib.palette;
    for fine in [true, false] {
        let b = if fine { &mut site.near } else { &mut site.far };
        let sky = std::mem::replace(&mut b.sky, 30);
        floor(b, p, &plan, fine);
        bed(b, p, &plan, fine);
        shell(b, p, &plan, &gaps);
        ceiling(b, p, &plan, fine);
        for (s, half) in SKYLIGHTS {
            cove(b, p, &plan, s, half, fine);
        }
        for (gates, k) in [(WEST, 0), (EAST, 1)] {
            wall(b, p, &plan, &gates, k, fine);
            lanes(b, p, &plan, &gates, k, fine);
        }
        ends(b, p, &plan, fine);
        for s in &STAIRS {
            stairs(b, p, &plan, s, fine);
        }
        climb(b, p, &plan, fine);
        for l in &LIFTS {
            lift(b, p, &plan, l, CEILING);
        }
        block(b, p, &plan, fine);
        b.sky = sky;
    }
    let near = &mut site.near;
    let sky = std::mem::replace(&mut near.sky, 30);
    for board in &SIGNS {
        let f = plan.across(board.at, MIDDLE, if board.river { -1.0 } else { 1.0 });
        sign(near, p, &f.moved(0.0, 2.85, 0.0), board);
    }
    for at in BINS {
        bin(near, p, plan.at(at.x, at.y, 0.0));
    }
    let f = plan.wall(257.6, WALLS[0] + 0.55, true);
    totem(near, p, &f);
    near.sky = sky;
    let amber = Digits {
        places: [-0.33, -0.15, 0.15, 0.33],
        size: [0.13, 0.24],
        slant: 0.0,
        stroke: 0.03,
        colon: true,
        on: p.lamp(Lamp::PanelYellow).into(),
    };
    let f = plan
        .across(ENDS[0], MIDDLE - 1.5, 1.0)
        .moved(0.0, 2.78, 0.12);
    site.clock(vec![f], Style::Digits(amber));
    screens(site, &plan);
    panes(site);
    furnish(site);
    lights(site);
}

/// On the floor of the hall.
fn place(s: f32, n: f32) -> Vec3 {
    (RIVER * s + NORTHEAST * n).extend(FLOOR)
}

/// Direction across the hall, toward the northeast wall.
fn across() -> f32 {
    NORTHEAST.y.atan2(NORTHEAST.x)
}

/// Where the sun never casts a shadow.
fn buried(mesh: MeshHandle, at: Transform) -> Instance {
    Instance {
        cast_shadows: false,
        ..Instance::new(mesh, at)
    }
}

/// Panes over the coves, which show the daylight.
fn panes(site: &mut Site) {
    let mesh = site.lib.mesh(Item::Pane);
    let n = SKYLIGHT_WIDTH[0];
    for (s, half) in SKYLIGHTS {
        let at = place(s - half, n) + Vec3::Z * GLASS;
        let t = Transform {
            scale: Vec3::new(SKYLIGHT_WIDTH[1] - n, 2.0 * half, 1.0),
            ..Transform::heading(at.as_dvec3(), across())
        };
        site.out.daylight.push(site.out.instances.len());
        site.out.instances.push(buried(mesh, t));
    }
}

fn furnish(site: &mut Site) {
    let turn = across();
    let mut stand = |item: Item, at: Vec3, heading: f32| {
        let mesh = site.lib.mesh(item);
        let t = Transform::heading(at.as_dvec3(), heading);
        site.out.instances.push(buried(mesh, t));
        site.out.offer(item, at, Quat::from_rotation_z(heading));
    };
    // Everybody sits facing along the hall.
    let river = turn + FRAC_PI_2;
    let backed = Item::Settee { back: true };
    for (n, all) in BENCHES {
        for &s in all {
            for d in [-1.4, 1.4] {
                stand(backed, place(s + d + 0.33, n), river);
                stand(backed, place(s + d - 0.33, n), river + PI);
            }
            for (d, heading) in [(-4.2, river + PI), (4.2, river)] {
                stand(Item::Settee { back: false }, place(s + d, n), heading);
            }
        }
    }
    stand(backed, place(97.4, 26.4), river);
    // Somebody holds one seat of each bench, and riders share the others.
    let seats = site.out.rests.iter().enumerate();
    let seats =
        seats.filter(|(_, r)| r.kind == RestKind::Seat && super::union::below(r.pos.as_vec3()));
    let held: Vec<usize> = seats
        .map(|(i, _)| i)
        .collect::<Vec<_>>()
        .chunks(3)
        .enumerate()
        .map(|(k, bench)| bench[k * 5 % 3 % bench.len()])
        .collect();
    for &i in held.iter().rev() {
        let r = site.out.rests.remove(i);
        site.out.bystanders.push(Bystander {
            role: Role::Sitter,
            pos: r.pos,
            heading: r.heading,
            seed: i as u64 * 977,
        });
    }
    let mut stand = |item: Item, at: Vec3, heading: f32| {
        let mesh = site.lib.mesh(item);
        let t = Transform::heading(at.as_dvec3(), heading);
        site.out.instances.push(buried(mesh, t));
    };
    let mut people = Vec::new();
    let mut person = |role: Role, at: Vec3, heading: f32, seed: u64| {
        people.push(Bystander {
            role,
            pos: at.as_dvec3(),
            heading: heading.into(),
            seed,
        });
    };
    for (i, s) in MACHINES.into_iter().enumerate() {
        stand(Item::TicketMachine, place(s, WALLS[0] + 0.75), turn);
        for k in 0..QUEUE {
            // People do not stand in a straight line.
            let aside = 0.16 * ((k * 5 + i as u32 * 3) as f32).sin();
            let n = WALLS[0] + 1.6 + 0.85 * k as f32;
            person(
                Role::Queue(k),
                place(s + aside, n),
                turn + PI,
                31 + i as u64,
            );
        }
    }
    let bay = (WINDOWS[1] - WINDOWS[0]) / BAYS as f32;
    for i in [1, 5] {
        let s = WINDOWS[0] + bay * (i as f32 + 0.5);
        person(Role::Clerk, place(s, FRONT + 0.75), turn + PI, 5 + i);
    }
    let s = (DESK[0] + DESK[1]) / 2.0;
    person(Role::Officer, place(s, FRONT + 1.35), turn + PI, 3);
    site.out.bystanders.extend(people);
    // The leaf on the right of each pair opens into the hall.
    let mesh = site.lib.mesh(Item::HallDoor);
    for (k, (gates, toward)) in [(WEST, 1.0f32), (EAST, -1.0)].into_iter().enumerate() {
        for (_, s) in gates {
            let sill = place(s + 0.49 * toward, WALLS[k]).as_dvec3();
            let hinge = place(s + 0.97 * toward, WALLS[k]).as_dvec3();
            let shut = Transform::heading(hinge, turn - FRAC_PI_2 * toward);
            site.out.doors.push(Door {
                leaf: site.out.instances.len(),
                sill,
                turn: 1.0,
            });
            site.out.instances.push(buried(mesh, shut));
            site.out.rests.push(Rest {
                kind: RestKind::Door,
                pos: sill,
                heading: f64::from(if k == 0 { turn + PI } else { turn }),
            });
        }
    }
    site.out.rests.extend(BINS.map(|at| Rest {
        kind: RestKind::Can,
        pos: place(at.x, at.y).as_dvec3(),
        heading: 0.0,
    }));
}

/// Lamps over the bus lanes, as places along the hall and across: a row over
/// each curb, and a row with wider gaps near the outer wall.
fn pendants() -> impl Iterator<Item = (f32, f32)> {
    let [first, last] = [FAR[0][0] + 4.0, FAR[0][1] - 6.0];
    [(0usize, -1.0f32), (1, 1.0)]
        .into_iter()
        .flat_map(move |(k, out)| {
            [(0.3, 8.7), (6.5, 13.0)]
                .into_iter()
                .flat_map(move |(away, step)| {
                    let n = ((last - first) / step) as usize;
                    let gap = (last - first) / n as f32;
                    (0..n).map(move |i| (first + gap * (i as f32 + 0.5), KERBS[k] + out * away))
                })
        })
}

fn lights(site: &mut Site) {
    for (s, _) in SKYLIGHTS {
        let at = place(s, MIDDLE) + Vec3::Z * (GLASS - 0.3);
        let day = Light::daylight(at.as_dvec3(), 0.01, 7.0);
        site.out.always.push(day);
    }
    let mut add = |s: f32, n: f32, up: f32, k: f32, power: f32, reach: f32| {
        let at = place(s, n) + Vec3::Z * up;
        let light = Light::point(at.as_dvec3(), kelvin(k), power, reach);
        site.out.always.push(Light {
            // Strips as long as the hall's middle is wide leave wide highlights.
            radius: if up == CEILING { 0.6 } else { light.radius },
            ..light.in_hall(up)
        });
    };
    const CLEAR: f32 = 2.6;
    let count = |step: f32| ((ENDS[1] - ENDS[0]) / step) as usize;
    let spread = |i: usize, n: usize| ENDS[0] + (ENDS[1] - ENDS[0]) * (i as f32 + 0.5) / n as f32;
    let n = count(8.6);
    for i in 0..n {
        // A lamp close to a sign would wash out the words.
        let s = spread(i, n);
        let sign = SIGNS
            .iter()
            .map(|sign| sign.at)
            .find(|at| (at - s).abs() < CLEAR);
        let s = sign.map_or(s, |at| at + CLEAR.copysign(s - at));
        add(s, MIDDLE, CEILING, 5400.0, 2400.0, 18.0);
    }
    for (s, n) in pendants() {
        add(s, n, BOWL, 4600.0, 1100.0, 15.0);
    }
    let [desk, windows] = [DESK, WINDOWS].map(|s| (s[0] + s[1]) / 2.0);
    add(windows, FRONT + 1.1, 2.9, 3000.0, 160.0, 6.0);
    add(desk, FRONT + 1.1, 2.9, 3500.0, 90.0, 5.0);
}

/// Hangs every screen of the hall.
fn screens(site: &mut Site, plan: &Plan) {
    let p = &site.lib.palette;
    let b = &mut site.near;
    let sheets = &mut site.sheets;
    let mut hang = |f: Frame, sheet: Sheet, top: Option<f32>| {
        case(b, p, &f, sheet.size(), top);
        sheets.push((f, sheet));
    };
    for (gates, k) in [(WEST, 0usize), (EAST, 1)] {
        for (g, s) in gates {
            let f = plan.wall(s, WALLS[k], k == 0);
            let sheet = Sheet::Gate(format!("B{g}"));
            hang(f.moved(-COLUMN, 2.47, 0.32), sheet, None);
        }
    }
    let rows = [
        plan.wall(118.0, WALLS[0] + LEDGE + 0.16, true)
            .moved(0.0, 3.62, 0.0),
        plan.across(195.0, MIDDLE, 1.0).moved(0.0, 3.75, 0.0),
    ];
    for f in rows {
        let row = [
            Sheet::Buses(0),
            Sheet::Buses(1),
            Sheet::Buses(2),
            Sheet::Buses(3),
            Sheet::Poster(0),
            Sheet::Poster(1),
            Sheet::LightRail,
            Sheet::TrainHall,
        ];
        for (i, sheet) in row.into_iter().enumerate() {
            let u = (i as f32 - 3.5) * 0.74;
            hang(f.moved(u, 0.0, 0.0), sheet, Some(CEILING - f.o.z + plan.z));
        }
    }
    for (k, gates) in [WEST, EAST].into_iter().enumerate() {
        for (g, s) in gates {
            let f = plan.wall(s, WALLS[k], k == 0);
            let f = f.moved(1.9, 2.72, 0.7).turned(FRAC_PI_2);
            gate_disk(b, p, &f, &format!("B{g}"));
        }
    }
}

/// Black case around a lit face of `size`, which may hang from `top` meters above.
pub(super) fn case(b: &mut Builder, p: &Palette, f: &Frame, size: [f32; 2], top: Option<f32>) {
    let [u, v] = [size[0] / 2.0, size[1] / 2.0];
    let rim = 0.02;
    let black = p.painted(BLACK);
    let (du, dv) = (u + rim, v + rim);
    b.bar(black, f, -du, du, -dv, dv, -0.08, -0.004, 0);
    if let Some(top) = top {
        for x in [-u * 0.6, u * 0.6] {
            let (a, z) = (f.at(x, dv, -0.04), f.at(x, top, -0.04));
            b.tube(black, a, z, 0.012, 0.012, 5, false);
        }
    }
}

fn floor(b: &mut Builder, p: &Palette, plan: &Plan, fine: bool) {
    let stone = b.mark();
    let pale = Skin::new(p.terrazzo, rgb(0xf3f1ec));
    let dark = Skin::new(p.terrazzo, rgb(0x474b50));
    let gray = Skin::new(p.terrazzo, rgb(0x94979a));
    plan.sheet(b, pale, ENDS, WALLS, 0.0, true);
    let step = if fine { 1.0 } else { 4.0 };
    let steps = ((ENDS[1] - ENDS[0]) / step) as i32;
    for (k, sign, gates) in [(0, 1.0f32, WEST), (1, -1.0, EAST)] {
        // Dark terrazzo between the gates, and a fan of gray at each.
        let edge = |i: i32| {
            let s = ENDS[0] + (ENDS[1] - ENDS[0]) * i as f32 / steps as f32;
            let away = gates.iter().map(|g| (g.1 - s).abs());
            let away = away.fold(f32::MAX, f32::min);
            let bulge = 1.0 - (-(away / 4.0).powi(2)).exp();
            (s, 1.5 + 3.0 * bulge, away)
        };
        for i in 0..steps {
            let ((s0, w0, a0), (s1, w1, a1)) = (edge(i), edge(i + 1));
            let n = WALLS[k];
            let q = [
                plan.at(s0, n, 0.006),
                plan.at(s0, n + w0 * sign, 0.006),
                plan.at(s1, n + w1 * sign, 0.006),
                plan.at(s1, n, 0.006),
            ];
            let skin = if a0 + a1 < 4.4 { gray } else { dark };
            b.quad(
                skin,
                if sign > 0.0 {
                    q
                } else {
                    [q[1], q[0], q[3], q[2]]
                },
            );
        }
    }
    b.map_uvs(stone, |uv| uv / TERRAZZO);
    for (k, sign) in [(0, 1.0f32), (1, -1.0)] {
        // Soffit over the doors, and yellow glass tile above.
        let inner = WALLS[k] + LEDGE * sign;
        let white = Skin::new(p.panels, rgb(0xdcdcd8));
        let mark = b.mark();
        let across = [WALLS[k].min(inner), WALLS[k].max(inner)];
        plan.sheet(b, white, ENDS, across, SOFFIT, false);
        b.map_uvs(mark, |uv| uv / Vec2::from(PANEL));
        let f = plan.wall(0.0, inner, k == 0);
        let ways = |s: [f32; 2]| if k == 0 { s } else { [-s[1], -s[0]] };
        tiles(b, p, &f, ways(ENDS));
        for (s, half) in SKYLIGHTS {
            let edge = half + ROUND[0];
            mosaic(
                b,
                p,
                &f,
                ways([s - edge, s + edge]),
                [CEILING, CEILING + ROUND[1]],
            );
            mosaic(
                b,
                p,
                &f,
                ways([s - half, s + half]),
                [CEILING + ROUND[1], GLASS],
            );
        }
    }
}

/// Place of the curb across the hall, southwest or northeast.  The middle past the
/// ends of the island.
fn curb(k: usize, s: f32) -> f32 {
    let ring = LEVEL.island.iter();
    let sides = ring.clone().zip(ring.cycle().skip(1));
    let crossed = sides.filter(|(a, z)| (a[0] <= s) != (z[0] <= s));
    let at = crossed.map(|(a, z)| a[1] + (z[1] - a[1]) * (s - a[0]) / (z[0] - a[0]));
    if k == 0 {
        at.fold(MIDDLE, f32::min)
    } else {
        at.fold(MIDDLE, f32::max)
    }
}

/// The walks with their yellow curb, and the lanes around them.
fn bed(b: &mut Builder, p: &Palette, plan: &Plan, fine: bool) {
    let corners = |r: &[[f32; 2]]| -> Vec<Vec2> {
        let at = r.iter().map(|q| plan.at(q[0], q[1], 0.0).truncate());
        at.collect()
    };
    let (hall, island) = (corners(LEVEL.hall), corners(LEVEL.island));
    // Below the floor of the hall.
    let concrete = Skin::from(Surface::Sidewalk).shaded(0.8);
    b.floor(concrete, &polygon(&island), plan.z - 0.012, true);
    let paint = p.painted(rgb(0xe2b22c));
    b.band(paint, &island, plan.z + LANE - 0.3, plan.z);
    let inner = inset(&island, 0.16);
    for i in 0..island.len() {
        let j = (i + 1) % island.len();
        let q = [island[i], island[j], inner[j], inner[i]];
        b.quad(paint, q.map(|c| c.extend(plan.z)));
    }
    let lanes = Polygon {
        holes: vec![island.iter().rev().map(|c| c.to_array()).collect()],
        ..polygon(&hall)
    };
    let slab = Skin::from(Surface::ConcreteRoad);
    b.floor(slab, &lanes, plan.z + LANE - 0.01, true);
    if !fine {
        return;
    }
    let joint = p.painted(rgb(0x4d4b47));
    let [s, n] = FAR;
    let mut at = s[0] + 4.6;
    while at < 362.0 {
        for (k, far) in n.into_iter().enumerate() {
            let near = curb(k, at);
            let across = [far.min(near), far.max(near)];
            plan.sheet(b, joint, [at, at + 0.014], across, LANE - 0.005, true);
        }
        at += 4.6;
    }
    for at in [n[0] + 4.7, n[1] - 4.7] {
        plan.sheet(
            b,
            joint,
            [s[0], 362.0],
            [at, at + 0.014],
            LANE - 0.005,
            true,
        );
    }
}

/// Walls behind the lanes, each from the first to the second corner, and whether the
/// ways to the ramps pass through.
fn walls() -> impl Iterator<Item = ([Vec2; 2], bool)> {
    let ring = LEVEL.hall.iter();
    let sides = ring.clone().zip(ring.cycle().skip(1));
    sides.flat_map(|(a, z)| {
        let [a, z] = [*a, *z].map(Vec2::from);
        // The ramp to Wynkoop Street leaves at the station's end.
        let door = Vec2::new(90.6, FAR[1][1]);
        if a.y == z.y && a.y == FAR[1][1] {
            return vec![([a, door], false), ([door, z], true)];
        }
        vec![([a, z], a.x != z.x && a.y != z.y)]
    })
}

/// Parts of the openings to the ramps where the map has no road behind.
fn gaps(site: &Site) -> Vec<[Vec2; 2]> {
    const STEP: f32 = 0.5;
    let mut out = Vec::new();
    for ([a, z], _) in walls().filter(|w| w.1) {
        let way = (z - a).normalize();
        let away = Vec2::new(way.y, -way.x) * 0.6;
        let count = (a.distance(z) / STEP).ceil();
        for i in 0..count as i32 {
            let q = [i, i + 1].map(|i| a.lerp(z, i as f32 / count));
            let at = (q[0] + q[1]) / 2.0 + away;
            let hit =
                site.input
                    .surface
                    .at(place(at.x, at.y).truncate().as_dvec2(), FLOOR.into(), 1.2);
            if hit.is_none() {
                out.push(q);
            }
        }
    }
    out
}

/// The concrete box around the lanes: walls with a low curb at the foot, and the
/// ceiling.
fn shell(b: &mut Builder, p: &Palette, plan: &Plan, gaps: &[[Vec2; 2]]) {
    let concrete = Skin::from(p.lining);
    let foot = Skin::from(Surface::Sidewalk);
    let shut = walls().filter(|w| !w.1).map(|w| w.0);
    for [a, z] in shut.chain(gaps.iter().copied()) {
        let f = Frame::wall(plan.at(a.x, a.y, 0.0), plan.at(z.x, z.y, 0.0));
        let len = a.distance(z);
        b.rect(concrete, &f, 0.0, len, LANE - 0.3, ROOF, 0.0);
        let omit = skip::BACK | skip::ENDS;
        b.bar(foot, &f, 0.0, len, LANE - 0.3, LANE + 0.15, 0.0, 0.3, omit);
    }
    let over = concrete.shaded(0.9);
    let [s, n] = FAR;
    for (k, far) in n.into_iter().enumerate() {
        let across = |a: f32, z: f32| [a.min(z), a.max(z)];
        let (wall, kerb) = (WALLS[k], KERBS[k]);
        plan.sheet(b, over, SPAN, across(wall, kerb), LANES, false);
        plan.sheet(b, over, SPAN, across(kerb, far), ROOF, false);
        for s in [[ENDS[0], SPAN[0]], [SPAN[1], ENDS[1]]] {
            plan.sheet(b, over, s, across(wall, far), LOW, false);
        }
        let step = plan.wall(0.0, kerb, k == 1);
        let [u0, u1] = if k == 1 { SPAN } else { [-SPAN[1], -SPAN[0]] };
        b.rect(over, &step, u0, u1, LANES, ROOF, 0.0);
        // Steps down to the ceiling around the ends.
        let middle = (kerb + far) / 2.0;
        let half = (far - kerb).abs() / 2.0;
        for (s, faces) in [(SPAN[0], 1.0), (SPAN[1], -1.0)] {
            let f = plan.across(s, middle, faces);
            b.rect(over, &f, -half, half, LOW, ROOF, 0.0);
        }
    }
    plan.sheet(b, over, [s[0], ENDS[0]], n, LOW, false);
    let river = LEVEL
        .hall
        .iter()
        .map(|q| Vec2::new(q[0].max(ENDS[1]), q[1]));
    let river: Vec<Vec2> = river.map(|q| plan.at(q.x, q.y, 0.0).truncate()).collect();
    b.floor(over, &polygon(&river), plan.z + LOW, false);
}

/// Holes in the ceiling, as ranges along the hall and across.
fn holes() -> Vec<[f32; 4]> {
    let mut out: Vec<[f32; 4]> = STAIRS.iter().map(Stairs::hole).collect();
    let ([a, z], [lo, hi]) = CLIMB;
    out.push([a, z - 2.4, lo - 0.2, hi + 0.2]);
    let [lo, hi] = SKYLIGHT_WIDTH;
    out.extend(SKYLIGHTS.map(|(s, half)| {
        let edge = half + ROUND[0];
        [s - edge, s + edge, lo, hi]
    }));
    out
}

/// Flat white panels between the coves, with strip lights across the hall.
fn ceiling(b: &mut Builder, p: &Palette, plan: &Plan, fine: bool) {
    let white = Skin::new(p.panels, rgb(0xf6f5f1));
    let [n0, n1] = SKYLIGHT_WIDTH;
    let holes = holes();
    let mut cuts: Vec<f32> = holes.iter().flat_map(|h| [h[0], h[1]]).collect();
    cuts.extend(ENDS);
    cuts.sort_by(f32::total_cmp);
    let lamp = Skin::from(p.lamp(Lamp::Ceiling));
    let slot = p.painted(BLACK);
    for w in cuts.windows(2) {
        let (a, z) = (w[0], w[1]);
        if z - a < 1e-3 {
            continue;
        }
        let mark = b.mark();
        // Every hole spans the middle, so that at most one crosses each section.
        if let Some(h) = holes.iter().find(|h| h[0] < z - 1e-3 && a + 1e-3 < h[1]) {
            for n in [[n0, h[2]], [h[3], n1]] {
                if n[1] - n[0] > 0.01 {
                    plan.sheet(b, white, [a, z], n, CEILING, false);
                }
            }
            b.map_uvs(mark, |uv| uv / Vec2::from(PANEL));
            continue;
        }
        plan.sheet(b, white, [a, z], [n0, n1], CEILING, false);
        b.map_uvs(mark, |uv| uv / Vec2::from(PANEL));
        // One strip follows each end.
        let (first, last) = (a + 0.4, z - 0.49);
        let n = ((last - first) / 4.0).round().max(1.0);
        for i in 0..=n as i32 {
            let s = first + (last - first) * i as f32 / n;
            let across = [n0 + 0.78, n1 - 0.78];
            plan.sheet(b, lamp, [s, s + 0.09], across, CEILING - 0.01, false);
            if fine {
                for n in [[n0 + 0.05, n0 + 0.7], [n1 - 0.7, n1 - 0.05]] {
                    plan.sheet(b, slot, [s, s + 0.07], n, CEILING - 0.01, false);
                }
            }
        }
    }
    // Daylight comes down the stairs to the train hall.
    let [a, z, lo, hi] = holes[STAIRS.len()];
    well(
        b,
        plan,
        Skin::new(p.matte, rgb(0xf4f3ee)),
        [a, z, lo, hi],
        5.36,
    );
    let glow = p.lamp(Lamp::PanelWhite).into();
    plan.sheet(b, glow, [a, z], [lo, hi], 5.36, false);
}

/// White plaster which curves up from the ceiling to the glass of a skylight.
fn cove(b: &mut Builder, p: &Palette, plan: &Plan, s: f32, half: f32, fine: bool) {
    let plaster = rgb(0xf6f5f1);
    let [n0, n1] = SKYLIGHT_WIDTH;
    let count = if fine { 9 } else { 3 };
    // Distance from the middle, height, and the tilt of the surface.
    let mut path: Vec<(f32, f32, f32)> = (0..=count)
        .map(|i| {
            let turn = FRAC_PI_2 * i as f32 / count as f32;
            let away = half + ROUND[0] * (1.0 - turn.sin());
            (away, CEILING + ROUND[1] * (1.0 - turn.cos()), turn)
        })
        .collect();
    path.push((half, GLASS, FRAC_PI_2));
    for side in [-1.0f32, 1.0] {
        let row: Vec<[u32; 2]> = path
            .iter()
            .map(|&(away, up, turn)| {
                let inward = (RIVER * -side * turn.sin()).extend(-turn.cos());
                let t = (NORTHEAST * side).extend(0.0).extend(1.0);
                [n0, n1].map(|n| {
                    let at = plan.at(s + away * side, n, up);
                    b.vertex(at, inward, t, Vec2::new(n, up), plaster)
                })
            })
            .collect();
        for w in row.windows(2) {
            let [[a, d], [e, f]] = [w[0], w[1]];
            let q = if side > 0.0 {
                [a, d, f, a, f, e]
            } else {
                [a, f, d, a, e, f]
            };
            b.indices(p.plaster, &q);
        }
    }
    if fine {
        let bar = p.painted(rgb(0xc9cccb));
        for i in 1..9 {
            let f = plan.wall(s - half, n0 + (n1 - n0) * i as f32 / 9.0, true);
            b.bar(
                bar,
                &f,
                0.0,
                2.0 * half,
                GLASS - 0.12,
                GLASS,
                -0.04,
                0.04,
                0,
            );
        }
    }
}

/// Sides of an opening `[s0, s1, n0, n1]` from the ceiling up to `top`.
fn well(b: &mut Builder, plan: &Plan, skin: Skin, [a, z, lo, hi]: [f32; 4], top: f32) {
    let middle = (lo + hi) / 2.0;
    let half = (hi - lo) / 2.0;
    for (f, len) in [
        (plan.wall(a, lo, true), [0.0, z - a]),
        (plan.wall(z, hi, false), [0.0, z - a]),
        (plan.across(a, middle, 1.0), [-half, half]),
        (plan.across(z, middle, -1.0), [-half, half]),
    ] {
        b.rect(skin, &f, len[0], len[1], CEILING, top, 0.0);
    }
}

/// Follows `path` of depths and heights at `u`, seen from both sides, from `lo` to
/// `hi` meters above the path, or from the floor.
fn follow(b: &mut Builder, skin: Skin, f: &Frame, u: f32, path: &[Vec2], lo: Option<f32>, hi: f32) {
    for w in path.windows(2) {
        let low = |q: Vec2| lo.map_or(0.0, |lo| q.y + lo);
        let q = [
            f.at(u, low(w[0]), w[0].x),
            f.at(u, low(w[1]), w[1].x),
            f.at(u, w[1].y + hi, w[1].x),
            f.at(u, w[0].y + hi, w[0].x),
        ];
        b.quad(skin, q);
        b.quad(skin, [q[1], q[0], q[3], q[2]]);
    }
}

/// Steps from `u[0]` to `u[1]`, which climb away from the viewer from `d` to
/// `rise`.
fn steps(
    b: &mut Builder,
    skin: Skin,
    f: &Frame,
    u: [f32; 2],
    d: [f32; 2],
    rise: f32,
    count: usize,
) {
    let (high, deep) = (rise / count as f32, (d[0] - d[1]) / count as f32);
    for i in 0..count {
        let (v, near) = (high * i as f32, d[0] - deep * i as f32);
        let omit = skip::ENDS | skip::BOTTOM | skip::BACK;
        b.bar(skin, f, u[0], u[1], v, v + high, near - deep, near, omit);
    }
}

fn stairs(b: &mut Builder, p: &Palette, plan: &Plan, at: &Stairs, fine: bool) {
    let rise = STREET - FLOOR;
    let f = plan.across(at.foot, at.middle, -1.0);
    let gray = p.painted(GRAY);
    let stone = Skin::new(p.matte, rgb(0xa9a9a5));
    let metal = p.painted(rgb(0x55595c));
    let black = p.painted(BLACK);
    // Level at both ends, as escalators are.
    const FLAT: f32 = 1.3;
    let path = [
        Vec2::ZERO,
        Vec2::new(-FLAT, 0.0),
        Vec2::new(FLAT - RUN, rise),
        Vec2::new(-RUN, rise),
    ];
    let slope = [-FLAT, FLAT - RUN];
    let count = if fine { 1 } else { 4 };
    steps(b, stone, &f, [-1.5, 1.5], slope, rise, 40 / count);
    b.bar(stone, &f, -1.5, 1.5, rise - 0.1, rise, -RUN, slope[1], 0);
    for side in [-1.0f32, 1.0] {
        let u = [side * 1.62, side * HALF];
        let (a, z) = (u[0].min(u[1]), u[0].max(u[1]));
        steps(b, metal, &f, [a + 0.28, z - 0.28], slope, rise, 32 / count);
        for d in [[-FLAT, 0.0], [-RUN, slope[1]]] {
            let v = if d[1] == 0.0 { 0.01 } else { rise };
            b.bar(metal, &f, a, z, v - 0.05, v, d[0], d[1], 0);
        }
        for u in [a, z] {
            follow(b, gray, &f, u, &path, None, 0.22);
        }
        for u in [a + 0.14, z - 0.14] {
            follow(b, p.clear.into(), &f, u, &path, Some(0.22), 0.92);
            let rail = path.map(|q| f.at(u, q.y + 0.95, q.x));
            b.pipe(black, &rail, 0.035, if fine { 6 } else { 3 });
        }
        // Caps over the panels.
        for w in path.windows(2) {
            for [a, z] in [[a, a + 0.28], [z - 0.28, z]] {
                let q = [(a, w[0]), (z, w[0]), (z, w[1]), (a, w[1])];
                b.quad(gray, q.map(|(u, q)| f.at(u, q.y + 0.22, q.x)));
            }
        }
        if fine {
            let rail = path[1..3]
                .iter()
                .map(|q| f.at(side * 1.42, q.y + 0.95, q.x))
                .collect::<Vec<_>>();
            b.pipe(p.steel, &rail, 0.022, 6);
        }
    }
    if fine {
        let rail = [path[1], path[2]].map(|q| f.at(0.0, q.y + 0.95, q.x));
        b.pipe(p.steel, &rail, 0.022, 6);
        for i in 0..=4 {
            let q = path[1].lerp(path[2], i as f32 / 4.0);
            let post = [f.at(0.0, q.y, q.x), f.at(0.0, q.y + 0.95, q.x)];
            b.pipe(p.steel, &post, 0.018, 5);
        }
    }
    b.rect(gray, &f.flipped(), -HALF, HALF, 0.0, rise, RUN);
    let sky = std::mem::replace(&mut b.sky, 120);
    let white = p.flat(rgb(0xeeede8));
    well(b, plan, white, at.hole(), rise);
    b.sky = sky;
}

/// Stairs to the train hall between mesh railings.
fn climb(b: &mut Builder, p: &Palette, plan: &Plan, fine: bool) {
    let ([top, foot], n) = CLIMB;
    let (middle, half) = ((n[0] + n[1]) / 2.0, (n[1] - n[0]) / 2.0);
    let f = plan.across(foot, middle, 1.0);
    let rise = CEILING + 0.1;
    let stone = Skin::new(p.matte, rgb(0xa9a9a5));
    let white = p.painted(rgb(0xe6e7e4));
    let end = top - foot + 1.4;
    let count = if fine { 29 } else { 8 };
    steps(b, stone, &f, [-half, half], [0.0, end], rise, count);
    b.bar(stone, &f, -half, half, rise - 0.2, rise, top - foot, end, 0);
    let path = [Vec2::ZERO, Vec2::new(end, rise)];
    for u in [-half, half] {
        // Round stringers.
        let line = path.map(|q| f.at(u, q.y + 0.02, q.x));
        b.pipe(white, &line, 0.16, if fine { 10 } else { 5 });
        if fine {
            let rail = path.map(|q| f.at(u, q.y + 1.02, q.x));
            b.pipe(p.steel, &rail, 0.022, 6);
            for i in 0..=8 {
                let q = path[0].lerp(path[1], i as f32 / 8.0);
                let post = [f.at(u, q.y, q.x), f.at(u, q.y + 1.02, q.x)];
                b.pipe(p.steel, &post, 0.016, 4);
            }
        }
        follow(b, p.frosted.into(), &f, u, &path, Some(0.2), 0.94);
    }
    let under = [
        (half, path[0]),
        (-half, path[0]),
        (-half, path[1]),
        (half, path[1]),
    ];
    b.quad(white, under.map(|(u, q)| f.at(u, q.y - 0.05, q.x - 0.1)));
    // Glass tower of the elevator on the other side.
    lift(b, p, plan, &[91.2, 95.4, 24.7, 27.3], CEILING);
}

/// Glass shaft in light frames on a base of stone, with doors at both ends of `at`,
/// which is a range along the hall and one across.
pub(super) fn lift(b: &mut Builder, p: &Palette, plan: &Plan, at: &[f32; 4], top: f32) {
    let [s0, s1, n0, n1] = *at;
    let frame = p.painted(rgb(0xd3d6d6));
    let stone = Skin::new(p.matte, rgb(0x8f8f8b));
    let g = plan.wall(0.0, 0.0, true);
    b.bar(stone, &g, s0, s1, 0.0, 0.28, n0, n1, skip::BOTTOM);
    let post = |b: &mut Builder, s: f32, n: f32| {
        let (s, n) = ([s - 0.05, s + 0.05], [n - 0.05, n + 0.05]);
        b.bar(frame, &g, s[0], s[1], 0.0, top, n[0], n[1], skip::CAPS);
    };
    let middle = (n0 + n1) / 2.0;
    let door = 0.62;
    for s in [s0, (s0 + s1) / 2.0, s1] {
        post(b, s, n0);
        post(b, s, n1);
    }
    for n in [middle - door, middle + door] {
        post(b, s0, n);
        post(b, s1, n);
    }
    let half = (n1 - n0) / 2.0;
    let sides = [
        (plan.wall(s0, n1, true), [0.0, s1 - s0]),
        (plan.wall(s1, n0, false), [0.0, s1 - s0]),
        (plan.across(s1, middle, 1.0), [-half, half]),
        (plan.across(s0, middle, -1.0), [-half, half]),
    ];
    for (f, [a, z]) in &sides {
        b.rect(p.clear, f, *a, *z, 0.28, top, 0.0);
        for v in [2.3, top - 0.08] {
            b.bar(frame, f, *a, *z, v, v + 0.08, -0.04, 0.04, 0);
        }
    }
    for (f, _) in &sides[2..] {
        b.rect(p.steel, f, -door, door, 0.0, 2.26, 0.03);
        b.rect(p.painted(BLACK), f, -0.006, 0.006, 0.0, 2.26, 0.034);
        b.bar(
            p.steel,
            f,
            door + 0.2,
            door + 0.32,
            0.95,
            1.25,
            0.0,
            0.05,
            0,
        );
    }
}

/// Rooms along the northeast wall: the security desk behind the corner's windows,
/// a wall with two doors, and the ticket windows around the other corner.
fn block(b: &mut Builder, p: &Palette, plan: &Plan, fine: bool) {
    let gray = p.painted(rgb(0xa3abb0));
    let frame = p.painted(ALUMINUM);
    let plinth = p.painted(rgb(0x7d8385));
    let warm = p.flat(rgb(0xe8dcc6));
    let seam = p.painted(rgb(0x565c5f));
    let back = WALLS[1] - 0.12;
    let [sill, head] = [1.02, 2.42];
    const DOORS: [f32; 2] = [249.3, 252.3];
    let door = |b: &mut Builder, f: &Frame, c: f32| {
        let leaf = p.painted(rgb(0x949b9e));
        b.rect(leaf, f, c - 0.48, c + 0.48, 0.02, 2.14, 0.024);
        for [u0, u1, v0, v1] in [
            [c - 0.54, c - 0.48, 0.0, 2.2],
            [c + 0.48, c + 0.54, 0.0, 2.2],
            [c - 0.48, c + 0.48, 2.14, 2.2],
        ] {
            b.bar(frame, f, u0, u1, v0, v1, 0.0, 0.04, skip::BACK);
        }
        if fine {
            b.bar(p.steel, f, c - 0.4, c + 0.4, 1.0, 1.05, 0.05, 0.09, 0);
        }
    };

    // The front as the hall sees it, with `u` toward the train hall.
    let f = plan.wall(0.0, FRONT, false);
    let inside = plan.wall(0.0, back - 0.01, false);
    let front = |b: &mut Builder, k: Skin, s: [f32; 2], v: [f32; 2], d: [f32; 2]| {
        b.bar(k, &f, -s[1], -s[0], v[0], v[1], d[0], d[1], 0);
    };
    let thick = [-0.1, 0.0];
    front(
        b,
        gray,
        BLOCK,
        [head, TOP],
        [FRONT - WALLS[1] + LEDGE - 0.02, 0.0],
    );
    front(b, gray, [DESK[1], WINDOWS[0]], [0.0, head], thick);
    front(b, plinth, BLOCK, [0.0, 0.24], [0.0, 0.02]);
    for (s, bays) in [(DESK, 3), (WINDOWS, BAYS)] {
        front(b, gray, s, [0.0, sill], thick);
        b.rect(warm, &inside, -s[1], -s[0], 0.0, SOFFIT, 0.0);
        plan.sheet(b, warm, s, [FRONT, back], 0.01, true);
        let lamp = p.lamp(Lamp::Ceiling).into();
        let n = [FRONT + 0.9, FRONT + 1.2];
        plan.sheet(b, lamp, [s[0] + 0.4, s[1] - 0.4], n, SOFFIT - 0.02, false);
        b.rect(p.clear, &f, -s[1], -s[0], sill, head, -0.05);
        for i in 0..=bays {
            let at = s[0] + (s[1] - s[0]) * i as f32 / bays as f32;
            front(b, frame, [at - 0.03, at + 0.03], [sill, head], [-0.1, 0.02]);
        }
        for v in [[sill, sill + 0.06], [head - 0.06, head]] {
            front(b, frame, s, v, [-0.1, 0.02]);
        }
    }
    let g = plan.wall(0.0, 0.0, true);
    for s in [DESK[1], WINDOWS[0]] {
        let n = [FRONT, back];
        b.bar(gray, &g, s - 0.05, s + 0.05, 0.0, SOFFIT, n[0], n[1], 0);
    }
    for s in DOORS {
        door(b, &f, -s);
    }

    // Each side has a window by the corner, and a door by the glass wall.
    for (s, k) in [(BLOCK[0], -1.0f32), (BLOCK[1], 1.0)] {
        let f = plan.across(s, 0.0, k);
        let u = |n: [f32; 2]| {
            let u = n.map(|n| -k * n);
            [u[0].min(u[1]), u[0].max(u[1])]
        };
        let part = |b: &mut Builder, skin: Skin, n: [f32; 2], v: [f32; 2], d: [f32; 2]| {
            let u = u(n);
            b.bar(skin, &f, u[0], u[1], v[0], v[1], d[0], d[1], 0);
        };
        let pane = [FRONT + 0.1, FRONT + 1.15];
        part(b, gray, [FRONT, back], [head, SOFFIT], thick);
        part(b, gray, [FRONT, pane[1]], [0.0, sill], thick);
        part(b, gray, [pane[1], back], [0.0, head], thick);
        part(b, plinth, [FRONT - 0.02, back], [0.0, 0.24], [0.0, 0.02]);
        for n in pane {
            part(b, frame, [n - 0.05, n + 0.05], [sill, head], [-0.1, 0.02]);
        }
        let [u0, u1] = u(pane);
        b.rect(p.clear, &f, u0, u1, sill, head, -0.05);
        door(b, &f, -k * (back - 0.9));
        if fine {
            for n in [pane[1], back - 1.6] {
                part(
                    b,
                    seam,
                    [n - 0.006, n + 0.006],
                    [0.24, SOFFIT],
                    [0.0, 0.003],
                );
            }
            part(
                b,
                seam,
                [FRONT, back],
                [head - 0.006, head + 0.006],
                [0.0, 0.003],
            );
        }
    }

    // Ledge along the ticket windows, and the officer's desk.
    let ledge = p.painted(rgb(0x3b3e42));
    front(b, ledge, WINDOWS, [sill, sill + 0.05], [-0.5, 0.28]);
    let wood = p.painted(rgb(0x6b5138));
    let desk = [DESK[0] + 0.4, DESK[1] - 0.3];
    front(b, wood, desk, [0.0, 1.08], [-0.95, -0.35]);
    let black = p.painted(BLACK);
    let screen = [desk[1] - 0.9, desk[1] - 0.4];
    front(b, black, screen, [1.12, 1.42], [-0.55, -0.52]);
    let ink = [black; 2];
    let word = |b: &mut Builder, s: [f32; 2], v: f32, text: &str| {
        let (d, font) = ([0.0, 0.03], (Font::Black, 0.2));
        raised(b, ink, &f.moved(0.0, v, 0.0), font, s, d, text);
    };
    word(b, [-260.3, -255.5], 2.6, "INFORMATION - TICKETING");
    word(b, [-247.4, -246.0], 2.6, "SECURITY");
    p.logo(b, &f.moved(-257.9, 3.2, 0.004), Logo::Red, 0.42);
    if !fine {
        return;
    }
    // Joints between the panels.
    const PANELS: usize = 15;
    for i in 1..PANELS {
        let s = BLOCK[0] + (BLOCK[1] - BLOCK[0]) * i as f32 / PANELS as f32;
        let joint = [s - 0.006, s + 0.006];
        front(b, seam, joint, [head, TOP], [0.0, 0.003]);
        if DOORS.iter().all(|d| (d - s).abs() > 0.6) {
            let glazed = [DESK, WINDOWS].iter().any(|w| (w[0]..w[1]).contains(&s));
            let top = if glazed { sill } else { head };
            front(b, seam, joint, [0.24, top], [0.0, 0.003]);
        }
    }
    front(b, seam, BLOCK, [head - 0.006, head + 0.006], [0.0, 0.003]);
    let green = p.lamp(Lamp::PanelGreen);
    b.rect(green, &f, -250.95, -250.55, 2.72, 2.9, 0.03);
    let t = Text::new(Font::Sans, 0.11, WHITE).ink(Ink::Lit);
    p.label(b, &f.moved(-250.75, 2.755, 0.032), "EXIT", &t);
    // Ticket on a blue disc, which both ends of the hall see.
    let g = plan.across(WINDOWS[0] - 0.2, FRONT - 0.36, 1.0);
    for g in [g, g.flipped()] {
        let g = g.moved(0.0, 2.9, 0.02);
        b.disc(p.painted(rgb(0x1f69ad)), g.o, g.n, 0.26, 28);
        b.rect(p.painted(WHITE), &g, -0.17, 0.17, -0.09, 0.09, 0.003);
        let blue = p.painted(rgb(0x1f69ad));
        b.rect(blue, &g, 0.07, 0.085, -0.09, 0.09, 0.005);
        b.rect(blue, &g, -0.12, 0.03, -0.015, 0.015, 0.005);
    }
    // Screens and papers behind the clerks.
    for (i, s) in [254.8, 256.6, 258.6, 260.7].into_iter().enumerate() {
        let color = [0x2f4f8f, 0xb0303a, 0xf1efe6, 0x4b7f59][i];
        let paper = p.painted(rgb(color));
        b.rect(paper, &inside, -s - 0.3, -s + 0.3, 1.5, 2.1, 0.01);
        front(b, black, [s - 0.22, s + 0.22], [1.12, 1.4], [-0.42, -0.4]);
    }
}

/// Black post that marks the ticket machines.
fn totem(b: &mut Builder, p: &Palette, f: &Frame) {
    let black = p.painted(BLACK);
    b.bar(black, f, -0.2, 0.2, 0.0, 2.25, -0.06, 0.06, skip::BOTTOM);
    for f in [*f, f.flipped()] {
        let g = f.moved(0.0, 2.25, 0.058);
        b.disc(black, g.o, g.n, 0.2, 24);
        b.disc(
            p.painted(rgb(0x1f69ad)),
            g.at(0.0, 0.0, 0.004),
            g.n,
            0.15,
            24,
        );
        b.rect(p.painted(WHITE), &g, -0.1, 0.1, -0.05, 0.05, 0.007);
        let t = Text::new(Font::Black, 0.05, WHITE);
        p.label_within(b, &g.moved(0.0, -0.32, 0.004), "TICKETING", &t, 0.36);
    }
}

fn bin(b: &mut Builder, p: &Palette, at: Vec3) {
    let black = p.painted(BLACK);
    let bag = [(0.2, 0.1), (0.24, 0.3), (0.25, 0.84)];
    b.lathe(p.frosted, at, &bag, 14);
    b.lathe(
        black,
        at,
        &[(0.27, 0.84), (0.3, 0.86), (0.3, 0.92), (0.2, 0.94)],
        18,
    );
    b.lathe(black, at, &[(0.28, 0.0), (0.28, 0.08), (0.0, 0.1)], 18);
    for i in 0..3 {
        let d = Vec2::from_angle(i as f32 * 2.0 * PI / 3.0) * 0.275;
        let foot = at + d.extend(0.05);
        b.tube(black, foot, foot + Vec3::Z * 0.8, 0.014, 0.014, 5, false);
    }
}

/// Black panel in a light frame with columns of directions, hung from the ceiling.
fn sign(b: &mut Builder, p: &Palette, f: &Frame, board: &Board) {
    const WIDE: f32 = 2.05;
    const CAPITAL: f32 = 0.078;
    let count = board.columns.len();
    let u = WIDE * count as f32 / 2.0;
    let high = if board.title.is_some() { 0.92 } else { 0.8 };
    b.bar(p.painted(ALUMINUM), f, -u, u, 0.0, high, -0.05, 0.05, 0);
    for f in [*f, f.flipped()] {
        let face = [-u + 0.03, 0.03, u - 0.03, high - 0.03];
        b.panel(p.flat(BLACK), &f, face, 0.053);
    }
    let t = Text::new(Font::Sans, CAPITAL, WHITE)
        .track(0.02)
        .ink(Ink::Lit);
    let mut top = high - 0.17;
    if let Some(title) = board.title {
        let t = Text { height: 0.09, ..t }.track(0.05);
        signs::pair(b, p, &f.moved(0.0, top, 0.054), title, t);
        top -= 0.19;
    }
    let white = Skin::from(p.lamp(Lamp::PanelWhite));
    for (i, lines) in board.columns.iter().enumerate() {
        let last = i + 1 == count;
        // Lines run away from this edge.
        let (edge, k) = if last {
            (u - 0.12, -1.0)
        } else {
            (-u + WIDE * i as f32 + 0.12, 1.0)
        };
        let t = t.align(if last { Align::Right } else { Align::Left });
        for (row, (turn, symbols, words)) in lines.iter().enumerate() {
            let g = f.moved(edge, top - 0.123 * row as f32, 0.054);
            if let Some(turn) = turn {
                signs::arrow(b, white, &g.moved(0.05 * k, 0.039, 0.0), 0.105, *turn);
            }
            for (j, s) in symbols.iter().enumerate() {
                let at = g.moved(k * (0.2 + 0.14 * j as f32), 0.039, -0.009);
                signs::symbol(b, p, &at, 0.055, *s);
            }
            p.label_within(b, &g.moved(0.14 * k, 0.0, 0.0), words, &t, WIDE - 0.3);
        }
    }
    for x in [-u + 0.3, u - 0.3] {
        let (a, z) = (f.at(x, high, 0.0), f.at(x, CEILING - 2.85, 0.0));
        b.tube(p.steel, a, z, 0.015, 0.015, 6, false);
    }
}

/// What hangs over the bus lane and the walk on one side: beams, ducts, pipes,
/// lamps, and the gates' signs.
fn lanes(b: &mut Builder, p: &Palette, plan: &Plan, gates: &[(u8, f32)], k: usize, fine: bool) {
    let out = if k == 0 { -1.0f32 } else { 1.0 };
    let curb = KERBS[k];
    // `u` runs along the hall, and depth from the curb over the lane.
    let f = plan.wall(0.0, curb, k == 1);
    let along = |s: [f32; 2]| if k == 1 { s } else { [-s[1], -s[0]] };
    let concrete = Skin::from(p.lining);
    let zinc = p.painted(rgb(0xa3a7a8));
    let wrap = p.painted(rgb(0xc8c4ba));
    let [u0, u1] = along(SPAN);
    let count = ((SPAN[1] - SPAN[0]) / 9.2) as usize;
    for i in 0..=count {
        let s = SPAN[0] + 9.2 * i as f32;
        let [a, z] = along([s, s + 0.5]);
        b.bar(
            concrete,
            &f,
            a,
            z,
            4.32,
            ROOF,
            0.0,
            (FAR[1][k] - curb).abs(),
            skip::TOP | skip::FRONT,
        );
    }
    b.bar(zinc, &f, u0, u1, 3.9, 4.42, 0.75, 1.95, skip::TOP);
    b.bar(wrap, &f, u0, u1, 4.0, 4.36, 2.15, 2.8, skip::TOP);
    if !fine {
        return;
    }
    let mut s = SPAN[0] + 0.75;
    while s < SPAN[1] {
        // Flanges between the pieces of the duct, and the racks of the pipes.
        let [a, z] = along([s, s + 0.04]);
        b.bar(zinc, &f, a, z, 3.87, 4.42, 0.72, 1.98, skip::TOP);
        b.bar(zinc, &f, a, z, 4.12, 4.16, -2.1, 2.9, 0);
        s += 3.0;
    }
    for (i, r) in [0.03, 0.03, 0.045, 0.03, 0.03, 0.045, 0.045, 0.07, 0.07]
        .into_iter()
        .enumerate()
    {
        let d = -0.55 - 0.17 * i as f32;
        let ends = [u0, u1].map(|u| f.at(u, 4.16 + r, d));
        b.tube(zinc, ends[0], ends[1], r, r, 6, false);
    }
    let housing = p.painted(rgb(0xb9bcbc));
    let bowl = Skin::from(p.lamp(Lamp::Ceiling));
    for (s, n) in pendants().filter(|q| (q.1 - curb).abs() < 7.0) {
        let at = |up: f32| plan.at(s, n, up);
        b.tube(zinc, at(BOWL + 0.2), at(ROOF), 0.012, 0.012, 5, false);
        b.tube(
            housing,
            at(BOWL + 0.06),
            at(BOWL + 0.26),
            0.23,
            0.09,
            12,
            true,
        );
        b.tube(bowl, at(BOWL - 0.09), at(BOWL + 0.06), 0.13, 0.21, 12, true);
    }
    for ((g, _), [s, n]) in gates.iter().zip(POSTS[k]) {
        let f = plan.across(s, n - 0.95 * out, 1.0).moved(0.0, 3.05, 0.0);
        signs::lane_gate(b, p, &f, &format!("B{g}"));
        for x in [-0.3, 0.3] {
            b.tube(
                zinc,
                f.at(x, 0.42, 0.0),
                f.at(x, 1.1, 0.0),
                0.01,
                0.01,
                5,
                false,
            );
        }
    }
}

/// The walls at both ends: doors toward the train hall, and restrooms.
fn ends(b: &mut Builder, p: &Palette, plan: &Plan, fine: bool) {
    let half = (WALLS[1] - WALLS[0]) / 2.0;
    let top = 5.4;
    for (s, k) in [(ENDS[0], 1.0f32), (ENDS[1], -1.0)] {
        let f = plan.across(s, MIDDLE, k);
        b.rect(p.painted(GRAY), &f, -half, half, 0.0, top, 0.0);
        // The back faces buses which turn past the end of the hall.
        let back = f.flipped().moved(0.0, 0.0, 0.25);
        let wall = Skin::from(p.lining).shaded(0.9);
        b.rect(wall, &back, -half, half, -0.1, top, 0.0);
    }
    let black = p.painted(BLACK);
    let frame = p.painted(ALUMINUM);

    let f = plan.across(ENDS[0], MIDDLE, 1.0);
    tiles(b, p, &f.moved(0.0, 0.0, 0.01), [LEDGE - half, half - LEDGE]);
    let [a, z] = [-2.4f32, 4.2];
    b.rect(p.painted(rgb(0x2d3134)), &f, a, z, 0.0, 2.5, 0.01);
    b.rect(p.clear, &f, a, z, 0.0, 2.5, 0.05);
    for i in 0..=6 {
        let u = a + (z - a) * i as f32 / 6.0;
        b.bar(frame, &f, u - 0.04, u + 0.04, 0.0, 2.5, 0.0, 0.1, 0);
        if fine && i % 2 == 1 {
            for u in [u - 0.1, u + 0.1] {
                let pull = [f.at(u, 0.85, 0.14), f.at(u, 1.3, 0.14)];
                b.pipe(p.steel, &pull, 0.014, 6);
            }
        }
    }
    b.bar(frame, &f, a, z, 2.44, 2.54, 0.0, 0.1, 0);
    b.bar(black, &f, 0.9, 2.1, 2.58, 2.98, 0.0, 0.115, 0);

    let f = plan.across(ENDS[1], MIDDLE, -1.0);
    b.rect(p.painted(rgb(0x3a3e42)), &f, -half, half, 0.0, 3.0, 0.01);
    for u in [-3.2f32, 3.2] {
        b.rect(
            p.flat(rgb(0xcfd3d2)),
            &f,
            u - 0.65,
            u + 0.65,
            0.0,
            2.25,
            0.012,
        );
        for side in [-0.69, 0.69] {
            let u = u + side;
            b.bar(frame, &f, u - 0.05, u + 0.05, 0.0, 2.3, 0.0, 0.06, 0);
        }
        b.bar(frame, &f, u - 0.74, u + 0.74, 2.25, 2.35, 0.0, 0.06, 0);
        let t = Text::new(Font::Sans, 0.13, WHITE);
        let word = if u < 0.0 { "Women" } else { "Men" };
        p.label(b, &f.moved(u, 2.5, 0.014), word, &t);
    }
    let t = Text::new(Font::Sans, 0.2, WHITE);
    p.label(b, &f.moved(0.0, 2.55, 0.014), "Restrooms", &t);
}

/// Band of glass tile between the soffit and the ceiling.
fn tiles(b: &mut Builder, p: &Palette, f: &Frame, u: [f32; 2]) {
    mosaic(b, p, f, u, [SOFFIT, CEILING]);
    let trim = p.painted(rgb(0x8e9294));
    b.bar(trim, f, u[0], u[1], SOFFIT - 0.06, SOFFIT, -0.02, 0.03, 0);
}

fn mosaic(b: &mut Builder, p: &Palette, f: &Frame, u: [f32; 2], v: [f32; 2]) {
    let mark = b.mark();
    b.rect(p.mosaic, f, u[0], u[1], v[0], v[1], 0.0);
    b.map_uvs(mark, |uv| uv / MOSAIC);
}

/// Middles of the columns along a wall, upstream of the doors and midway between
/// gates.
fn columns(gates: &[(u8, f32)], northeast: bool) -> Vec<f32> {
    let mut posts = vec![ENDS[0], ENDS[1]];
    for (i, g) in gates.iter().enumerate() {
        let left = if northeast { -COLUMN } else { COLUMN };
        posts.push(g.1 + left);
        if let Some(n) = gates.get(i + 1) {
            let mid = (g.1 + n.1) / 2.0;
            if n.1 - g.1 > 16.0 {
                posts.push(mid + if northeast { 1.0 } else { -1.0 });
            }
        }
    }
    posts.sort_by(f32::total_cmp);
    posts.dedup_by(|a, z| (*a - *z).abs() < 2.0);
    posts
}

/// What stands on the floor: walls with openings at the gates, columns, benches,
/// stairs, elevators, and the block of rooms.
pub(super) fn solids() -> Vec<Obstacle> {
    let mut out = Vec::new();
    let mut add = |a: [f32; 2], b: [f32; 2], radius: f32| {
        let [a, b] = [a, b].map(|[s, n]| RIVER * s + NORTHEAST * n);
        out.push(super::solid(a, b, radius, [FLOOR, FLOOR + CEILING]));
    };
    for (k, gates) in [WEST, EAST].into_iter().enumerate() {
        let n = WALLS[k];
        let mut from = ENDS[0];
        // People pass through the one leaf which opens.
        let leaf = if k == 0 { [0.01, 0.97] } else { [-0.97, -0.01] };
        for (_, g) in gates {
            add([from, n], [g + leaf[0], n], 0.05);
            from = g + leaf[1];
            let (rail, reach) = if k == 0 { (1.12, 0.95) } else { (-1.12, -0.95) };
            add([g + rail, n], [g + rail, n + reach], 0.03);
        }
        add([from, n], [ENDS[1], n], 0.05);
        for c in columns(&gates, k == 0) {
            add([c - 0.65, n], [c + 0.65, n], 0.3);
        }
    }
    for (n, all) in BENCHES {
        for &s in all {
            for (d, half, deep) in [
                (-4.2, 0.75, 0.25),
                (-1.4, 0.5, 0.5),
                (1.4, 0.5, 0.5),
                (4.2, 0.75, 0.25),
            ] {
                add([s + d, n - half], [s + d, n + half], deep);
            }
        }
    }
    let flights = STAIRS.iter().map(|s| {
        let [_, end, lo, hi] = s.hole();
        [s.foot, end, lo, hi]
    });
    let ([s0, s1], [n0, n1]) = CLIMB;
    let rooms = [[s0, s1, n0, n1], [BLOCK[0], BLOCK[1], FRONT, WALLS[1]]];
    for [s0, s1, n0, n1] in flights.chain(LIFTS).chain(rooms) {
        add([s0, n0], [s0, n1], 0.1);
        add([s1, n0], [s1, n1], 0.1);
        add([s0, n0], [s1, n0], 0.1);
        add([s0, n1], [s1, n1], 0.1);
    }
    for s in ENDS {
        add([s, WALLS[0]], [s, WALLS[1]], 0.2);
    }
    for ([a, z], _) in walls().filter(|w| !w.1) {
        add(a.to_array(), z.to_array(), 0.0);
    }
    out
}

/// Glass between gray columns, with a pair of doors at each gate.
fn wall(b: &mut Builder, p: &Palette, plan: &Plan, gates: &[(u8, f32)], k: usize, fine: bool) {
    let frame = p.painted(ALUMINUM);
    let gray = p.painted(GRAY);
    let northeast = k == 0;
    let f = plan.wall(0.0, WALLS[k], northeast);
    let turn = |s: f32| if northeast { s } else { -s };
    let depth = 0.2;
    let column = |b: &mut Builder, c: f32, w: f32| {
        let c = turn(c);
        b.bar(
            gray,
            &f,
            c - w / 2.0,
            c + w / 2.0,
            0.0,
            5.0,
            -depth - 0.1,
            0.22,
            skip::CAPS,
        );
        if fine {
            for v in [0.25, 1.35, 2.45] {
                b.rect(
                    p.painted(rgb(0x6f7476)),
                    &f,
                    c - w / 2.0,
                    c + w / 2.0,
                    v,
                    v + 0.012,
                    0.222,
                );
            }
            let base = p.painted(rgb(0x84898b));
            b.rect(base, &f, c - w / 2.0, c + w / 2.0, 0.0, 0.2, 0.223);
        }
    };
    let posts = columns(gates, northeast);
    for &c in &posts {
        column(b, c, 1.9);
    }
    for w in posts.windows(2) {
        let (a, z) = (w[0] + 0.95, w[1] - 0.95);
        if z - a < 0.4 {
            continue;
        }
        let door = gates.iter().map(|g| g.1).find(|g| (a..z).contains(g));
        let mut runs = Vec::new();
        match door {
            Some(g) => runs.extend([(a, g - 1.0), (g + 1.0, z)]),
            None => runs.push((a, z)),
        }
        let edge = |b: &mut Builder, s: f32, top: f32| {
            let c = turn(s);
            b.bar(
                frame,
                &f,
                c - 0.035,
                c + 0.035,
                0.0,
                top,
                -0.07,
                0.07,
                skip::CAPS,
            );
        };
        for (a, z) in runs {
            let (u0, u1) = (turn(a).min(turn(z)), turn(a).max(turn(z)));
            if z - a < 0.3 {
                b.bar(frame, &f, u0, u1, 0.0, SOFFIT, -0.07, 0.07, 0);
                continue;
            }
            b.rect(p.clear, &f, u0, u1, 0.28, SOFFIT, 0.0);
            b.bar(gray, &f, u0, u1, 0.0, 0.3, -0.09, 0.09, 0);
            let n = ((z - a) / 1.5).ceil() as usize;
            for i in 0..=n {
                edge(b, a + (z - a) * i as f32 / n as f32, SOFFIT);
            }
        }
        let (u0, u1) = (turn(a).min(turn(z)), turn(a).max(turn(z)));
        b.bar(frame, &f, u0, u1, 2.36, 2.44, -0.07, 0.07, 0);
        b.bar(gray, &f, u0, u1, SOFFIT, 5.0, -depth, 0.05, 0);
        let Some(g) = door else { continue };
        let c = turn(g);
        b.rect(p.clear, &f, c - 1.0, c + 1.0, 2.44, SOFFIT, 0.0);
        door_leaf(b, p, &f.moved(c - 0.97, 0.0, 0.0), [0.0, 0.96], fine);
        b.bar(
            p.flat(rgb(0x6b655c)),
            &f,
            c - 1.0,
            c + 1.0,
            0.0,
            0.012,
            0.1,
            1.7,
            0,
        );
        if fine {
            guard(b, p, &f.moved(c + 1.12, 0.0, 0.0));
            // Exit sign over the doors.
            b.rect(
                p.lamp(Lamp::PanelGreen),
                &f,
                c - 0.18,
                c + 0.18,
                2.52,
                2.7,
                0.08,
            );
            let t = Text::new(Font::Sans, 0.11, WHITE)
                .align(Align::Center)
                .ink(Ink::Lit);
            p.label(b, &f.moved(c, 2.56, 0.083), "EXIT", &t);
        }
    }
}

/// Rail which keeps people out of the way of an open door.
fn guard(b: &mut Builder, p: &Palette, f: &Frame) {
    const DEEP: [f32; 2] = [0.12, 0.95];
    const HIGH: f32 = 1.05;
    let mut bar = |from: (f32, f32), to: (f32, f32)| {
        let [from, to] = [from, to].map(|(d, v)| f.at(0.0, v, d));
        b.tube(p.steel, from, to, 0.021, 0.021, 8, true);
    };
    for d in DEEP {
        bar((d, 0.0), (d, HIGH));
    }
    for v in [0.45, HIGH] {
        bar((DEEP[0], v), (DEEP[1], v));
    }
}

/// Leaf of glass in a frame, `u` from the hinge to the pull.
pub(crate) fn door_leaf(b: &mut Builder, p: &Palette, f: &Frame, u: [f32; 2], fine: bool) {
    let frame = p.painted(ALUMINUM);
    let [d0, d1] = u;
    b.rect(p.clear, f, d0 + 0.12, d1 - 0.12, 0.3, 2.2, 0.0);
    for (x0, x1, y0, y1) in [
        (d0, d0 + 0.12, 0.0, 2.36),
        (d1 - 0.12, d1, 0.0, 2.36),
        (d0 + 0.12, d1 - 0.12, 0.0, 0.3),
        (d0 + 0.12, d1 - 0.12, 0.8, 1.04),
        (d0 + 0.12, d1 - 0.12, 2.2, 2.36),
    ] {
        b.bar(frame, f, x0, x1, y0, y1, -0.025, 0.025, 0);
    }
    if !fine {
        return;
    }
    let orange = p.sheeted(rgb(0xd98a2b));
    b.rect(orange, f, d0 + 0.25, d1 - 0.25, 1.32, 1.46, 0.006);
    b.rect(
        orange,
        &f.flipped(),
        0.25 - d1,
        -d0 - 0.25,
        1.32,
        1.46,
        0.006,
    );
    for d in [0.09f32, -0.09] {
        let pull = [0.85, 1.25].map(|v| f.at(d1 - 0.06, v, d));
        b.tube(p.steel, pull[0], pull[1], 0.013, 0.013, 6, true);
    }
}

pub(super) fn gate_disk(b: &mut Builder, p: &Palette, f: &Frame, gate: &str) {
    for f in [*f, f.flipped()] {
        b.disc(
            p.painted(rgb(0xd4d7d8)),
            f.at(0.0, 0.0, 0.015),
            f.n,
            0.31,
            32,
        );
        b.disc(p.painted(BLACK), f.at(0.0, 0.0, 0.018), f.n, 0.29, 32);
        let t = Text::new(Font::Black, 0.07, WHITE).oblique();
        p.label(b, &f.moved(-0.01, 0.1, 0.02), "GATE", &t);
        let t = Text::new(Font::Black, 0.19, WHITE);
        p.label_within(b, &f.moved(0.0, -0.14, 0.02), gate, &t, 0.46);
    }
    b.tube(
        p.steel,
        f.at(0.0, 0.3, 0.0),
        f.at(0.0, 0.58, 0.0),
        0.015,
        0.015,
        6,
        false,
    );
}
