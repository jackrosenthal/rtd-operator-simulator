//! Screens in stations, which list the next departures as RTD's displays of 2026
//! do.  The cases belong to the building; the faces are a mesh to replace
//! every minute.

use std::f32::consts::FRAC_PI_2;

use glam::{DVec3, Vec2};
use rtd_core::network::{Mode, Route};
use rtd_render::{Lod, MeshData};

use crate::clocks::{DAY, stamp};
use crate::kit::{Builder, Color, Frame, WHITE, rgb};
use crate::palette::{Align, Font, Ink, Palette, Text};

/// Names of the stations whose screens list departures.
pub const STATIONS: [&str; 3] = [
    "Union Station",
    "Civic Center Station",
    crate::stations::junction::STATION,
];

/// A trip that riders can still catch.
#[derive(Clone, Debug, PartialEq)]
pub struct Departure {
    /// One of [`STATIONS`].
    pub station: &'static str,
    pub mode: Mode,
    pub route: String,
    pub color: [u8; 3],
    pub place: String,
    /// `B8` for a gate, or `T12` for a track.
    pub gate: String,
    /// Scheduled time, in minutes after midnight.
    pub minute: u32,
    /// Minutes behind schedule.
    pub late: u32,
    /// Whether the scheduled time is over.
    pub overdue: bool,
    wait: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Sheet {
    /// Beside a gate's door.
    Gate(String),
    /// Twelve panels over the stairs of a pavilion.
    Wall,
    /// Portrait screen with a page of the buses.
    Buses(usize),
    LightRail,
    TrainHall,
    /// Half of a poster for paying by phone, which covers two screens.
    Poster(usize),
}

/// The screens of one station, each with a frame at the middle.
#[derive(Clone, Debug)]
pub struct Boards {
    /// One of [`STATIONS`].
    pub station: &'static str,
    pub origin: DVec3,
    pub sheets: Vec<(Frame, Sheet)>,
}

const DARK: u32 = 0x3a4150;
const INK: Color = rgb(0x20242c);
/// Rows on a portrait screen.
const ROWS: usize = 12;

impl Sheet {
    /// Width and height of the lit face.
    pub fn size(&self) -> [f32; 2] {
        match self {
            Sheet::Gate(_) => [1.06, 0.6],
            Sheet::Wall => [4.84, 2.04],
            _ => [0.68, 1.21],
        }
    }
}

impl Boards {
    /// The name as the screens show it.
    fn name(&self) -> &'static str {
        let long = self.station.strip_suffix(" at Depot Square Station");
        long.unwrap_or(self.station)
    }

    /// The faces at a minute of the day.  `next` lists the departures of all stations
    /// by the time at which each is expected.
    pub fn mesh(&self, p: &Palette, minute: u32, next: &[Departure]) -> MeshData {
        let next: Vec<&Departure> = next.iter().filter(|d| d.station == self.station).collect();
        let name = self.name();
        let hall = match name {
            "Union Station" => "Bus Concourse",
            _ => name,
        };
        let mut b = Builder::new();
        for (f, sheet) in &self.sheets {
            let [w, h] = sheet.size();
            let mut page = Page {
                b: &mut b,
                p,
                f: f.moved(-w / 2.0, -h / 2.0, 0.0),
                w,
                h,
            };
            let kind = |m: Mode| next.iter().copied().filter(move |d| d.mode == m);
            match sheet {
                Sheet::Gate(gate) => {
                    let here = next.iter().copied().filter(|d| d.gate == *gate);
                    let here: Vec<_> = here.collect();
                    page.gate(name, gate, minute, &here);
                }
                Sheet::Wall => page.wall(minute, kind(Mode::Bus)),
                Sheet::Buses(n) => {
                    page.portrait(hall, "Gate", minute, kind(Mode::Bus).skip(n * ROWS))
                }
                Sheet::LightRail => page.portrait(
                    "Light Rail Platform",
                    "Track",
                    minute,
                    kind(Mode::LightRail),
                ),
                Sheet::TrainHall => {
                    page.portrait("Train Hall", "Track", minute, kind(Mode::CommuterRail))
                }
                Sheet::Poster(half) => page.poster(*half),
            }
        }
        b.finish()
    }

    /// The mesh, which leaves too few pixels to read when far away.
    pub fn lod(&self, p: &Palette, minute: u32, next: &[Departure]) -> Lod {
        Lod {
            mesh: self.mesh(p, minute, next),
            screen_size: 0.004,
        }
    }
}

impl Departure {
    /// A trip that leaves `at` seconds after the day starts, or `late` seconds
    /// later.  Gives `None` once the vehicle has left.
    pub fn new(
        station: &'static str,
        route: &Route,
        headsign: &str,
        gate: &str,
        at: f64,
        late: f64,
        now: f64,
    ) -> Option<Self> {
        let [at, now] = [at, now].map(|t| (t / 60.0).floor() as i64);
        // Screens let a minute pass.
        let late = (late / 60.0).max(0.0) as u32;
        let late = if late < 2 { 0 } else { late };
        let wait = at + i64::from(late) - now;
        let gate = match route.mode {
            Mode::Bus => gate.to_owned(),
            _ => format!("T{gate}"),
        };
        (wait >= 0).then(|| Self {
            station,
            mode: route.mode,
            route: route.short_name.clone(),
            color: route.color,
            place: crate::stations::title(headsign),
            gate,
            minute: at.rem_euclid(DAY.into()) as u32,
            late,
            overdue: at < now,
            wait: wait as u32,
        })
    }

    /// Minutes until the vehicle leaves.
    pub fn wait(&self) -> u32 {
        self.wait
    }

    /// When the vehicle leaves, as far as anybody knows.
    fn expected(&self) -> String {
        stamp((self.minute + self.late) % DAY)
    }
}

/// One screen, with the origin at the lower left.
struct Page<'a> {
    b: &'a mut Builder,
    p: &'a Palette,
    f: Frame,
    w: f32,
    h: f32,
}

/// Middles of the columns.
struct Columns {
    route: f32,
    place: f32,
    /// Room for the destination.
    wide: f32,
    time: f32,
    last: f32,
}

impl Page<'_> {
    /// Lights `[u0, u1, v0, v1]` in a color.
    fn fill(&mut self, color: u32, r: [f32; 4], d: f32) {
        let (skin, uv) = self.p.shown(rgb(color));
        self.b.rect_uv(skin, &self.f, r, d, [uv; 2]);
    }

    fn text(&mut self, at: [f32; 2], s: &str, t: Text, max: f32) {
        // Letters of all inks lie at the same depth, above every fill.
        let at = [at[0], at[1], 0.001];
        self.p.write_within(self.b, &self.f, t, at, max, s);
    }

    /// Red tile with the logo in the corner of a title `high` meters tall.
    fn tile(&mut self, high: f32) {
        let r = [0.0, high, self.h - high, self.h];
        self.b
            .picture(self.p.shown_logo, &self.f, r, 0.002, [0.0, 0.0, 1.0, 1.0]);
    }

    /// Rounded box around `c`, for a route's number or a status.
    fn pill(&mut self, color: Color, c: [f32; 2], half: [f32; 2], round: f32) {
        const STEPS: usize = 3;
        let (skin, uv) = self.p.shown(color);
        let f = self.f;
        let mut point = |x: f32, y: f32| {
            let at = f.at(c[0] + x, c[1] + y, 0.004);
            self.b.vertex(at, f.n, f.r.extend(1.0), uv, skin.color)
        };
        let middle = point(0.0, 0.0);
        let mut rim = Vec::new();
        for (k, (x, y)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
            .into_iter()
            .enumerate()
        {
            for i in 0..=STEPS {
                let a = FRAC_PI_2 * (k as f32 + i as f32 / STEPS as f32);
                let d = Vec2::from_angle(a) * round;
                rim.push(point(
                    x * (half[0] - round) + d.x,
                    y * (half[1] - round) + d.y,
                ));
            }
        }
        let n = rim.len();
        let fan: Vec<u32> = (0..n)
            .flat_map(|i| [middle, rim[i], rim[(i + 1) % n]])
            .collect();
        self.b.indices(skin.mat, &fan);
    }

    fn header(&mut self, v: [f32; 2], c: &Columns, names: [&str; 4], from: f32) {
        self.fill(
            DARK,
            [from, from + self.w.min(c.last + c.route), v[0], v[1]],
            0.002,
        );
        let high = (v[1] - v[0]) * 0.52;
        let t = Text::new(Font::Nova, high, WHITE).ink(Ink::Shown);
        let v = (v[0] + v[1] - high) / 2.0;
        for (u, s) in [c.route, c.place, c.time, c.last].into_iter().zip(names) {
            self.text([from + u, v], s, t, f32::MAX);
        }
    }

    /// The route's badge and the destination, on a row of height `high` around
    /// `v`.
    fn trip(&mut self, d: &Departure, c: &Columns, from: f32, v: f32, high: f32) {
        let [r, g, b] = d.color;
        let color = [r, g, b, 255];
        let t = Text::new(Font::Nova, high * 0.3, WHITE).ink(Ink::Shown);
        let room = if d.mode == Mode::Bus {
            let half = [high * 0.62, high * 0.36];
            self.pill(color, [from + c.route, v], half, high * 0.13);
            half[0] * 1.7
        } else {
            let half = high * 0.38;
            self.pill(color, [from + c.route, v], [half; 2], half * 0.99);
            half * 1.6
        };
        let base = v - high * 0.15;
        self.text([from + c.route, base], &d.route, t, room);
        let t = Text::new(Font::Nova, high * 0.33, INK);
        self.text([from + c.place, v - high * 0.165], &d.place, t, c.wide);
    }

    fn gate(&mut self, station: &str, gate: &str, minute: u32, next: &[&Departure]) {
        let (w, h) = (self.w, self.h);
        self.fill(0xf4f6fa, [0.0, w, 0.0, h], 0.0);
        let title = 0.115;
        self.tile(title);
        let t = Text::new(Font::Nova, 0.034, WHITE)
            .align(Align::Left)
            .ink(Ink::ShownRed);
        self.text([title + 0.02, h - 0.05], station, t, f32::MAX);
        let name = format!("Gate {gate}");
        self.text([title + 0.02, h - 0.1], &name, t, f32::MAX);
        let t = Text::new(Font::Nova, 0.046, INK).align(Align::Right);
        self.text([w - 0.05, h - 0.08], &stamp(minute), t, f32::MAX);
        let c = Columns {
            route: 0.12,
            place: 0.42,
            wide: 0.4,
            time: 0.73,
            last: 0.94,
        };
        let head = h - title - 0.032;
        let names = ["Route", "Destination", "Departure", "Status"];
        self.header([head, h - title], &c, names, 0.0);
        // Word of a late bus takes the place of the last row.
        let held = next.iter().find(|d| d.late >= 5);
        let foot = if held.is_some() { 0.085 } else { 0.0 };
        let rows = if held.is_some() { 5 } else { 6 };
        let high = (head - foot) / rows as f32;
        for i in 0..rows {
            let top = head - high * i as f32;
            if i % 2 == 1 {
                self.fill(0xdde4ee, [0.0, w, top - high, top], 0.002);
            }
            let Some(d) = next.get(i) else { continue };
            let v = top - high / 2.0;
            self.trip(d, &c, 0.0, v, high);
            if !d.overdue {
                let t = Text::new(Font::Nova, high * 0.35, INK);
                self.text([c.time, v - high * 0.175], &stamp(d.minute), t, 0.2);
            }
            let (color, ink, status) = if d.late > 0 {
                let t = Text::new(Font::Nova, high * 0.21, INK);
                (0xf5b942, t, format!("+{} min", d.late))
            } else {
                let t = Text::new(Font::Nova, high * 0.21, WHITE).ink(Ink::Shown);
                (0x7b8494, t, "Scheduled".to_owned())
            };
            let half = [0.018 + high * 0.6, high * 0.22];
            self.pill(rgb(color), [c.last, v], half, high * 0.09);
            self.text([c.last, v - high * 0.105], &status, ink, half[0] * 1.8);
        }
        if let Some(d) = held {
            self.fill(DARK, [0.0, w, 0.0, foot], 0.002);
            let t = Text::new(Font::Nova, 0.021, WHITE).ink(Ink::Shown);
            let first = format!(
                "{} Trip {} from {station} Gate {gate} experiencing",
                d.route,
                stamp(d.minute).to_lowercase()
            );
            let most = d.late.next_multiple_of(5);
            let second = format!("up to {most} minute delays today.");
            self.text([w / 2.0, 0.05], &first, t, w - 0.08);
            self.text([w / 2.0, 0.018], &second, t, w - 0.08);
        }
    }

    fn wall<'a>(&mut self, minute: u32, next: impl Iterator<Item = &'a Departure>) {
        let (w, h) = (self.w, self.h);
        self.fill(0xf4f6fa, [0.0, w, 0.0, h], 0.0);
        let title = 0.27;
        self.tile(title);
        let black = Text::new(Font::Nova, 0.135, INK).align(Align::Left);
        let v = h - title / 2.0 - 0.068;
        let u = title + 0.12;
        self.text([u, v], "Welcome to ", black, f32::MAX);
        let u = u + self.p.text_width(Font::Nova, 0.135, "Welcome to ");
        self.text([u, v], "Union Station", black.ink(Ink::ShownRed), f32::MAX);
        let t = black.align(Align::Right);
        self.text([w - 0.2, v], &stamp(minute), t, f32::MAX);
        let c = Columns {
            route: 0.22,
            place: 0.95,
            wide: 1.02,
            time: 1.76,
            last: 2.2,
        };
        let head = h - title - 0.13;
        let half = w / 2.0;
        let names = ["Route", "Destination", "Departure", "Gate"];
        for from in [0.0, half] {
            self.header([head, h - title], &c, names, from);
        }
        const LINES: usize = 7;
        let high = head / LINES as f32;
        for (i, d) in next.take(LINES * 2).enumerate() {
            let from = half * (i / LINES) as f32;
            let v = head - high * ((i % LINES) as f32 + 0.5);
            self.trip(d, &c, from, v, high);
            let t = Text::new(Font::Nova, high * 0.32, INK);
            self.text([from + c.time, v - high * 0.16], &d.expected(), t, 0.5);
            self.text([from + c.last, v - high * 0.16], &d.gate, t, 0.26);
        }
        // Seams between the panels.
        for i in 1..4 {
            let u = w * i as f32 / 4.0;
            self.fill(0x111111, [u - 0.004, u + 0.004, 0.0, h], 0.006);
        }
        for i in 1..3 {
            let v = h * i as f32 / 3.0;
            self.fill(0x111111, [0.0, w, v - 0.004, v + 0.004], 0.006);
        }
    }

    fn portrait<'a>(
        &mut self,
        title: &str,
        last: &str,
        minute: u32,
        next: impl Iterator<Item = &'a Departure>,
    ) {
        let (w, h) = (self.w, self.h);
        self.fill(0xf4f6fa, [0.0, w, 0.0, h], 0.0);
        let top = 0.1;
        self.tile(top);
        let t = Text::new(Font::Nova, 0.029, WHITE)
            .align(Align::Left)
            .ink(Ink::ShownRed);
        let clock = stamp(minute);
        let (left, right) = (top + 0.018, w - 0.02);
        let room = right - left - self.p.text_width(Font::Nova, 0.03, &clock) - 0.02;
        self.text([left, h - 0.064], title, t, room);
        let t = Text::new(Font::Nova, 0.03, INK).align(Align::Right);
        self.text([right, h - 0.065], &clock, t, f32::MAX);
        let c = Columns {
            route: 0.075,
            place: 0.27,
            wide: 0.26,
            time: 0.485,
            last: 0.622,
        };
        let head = h - top - 0.036;
        let names = ["Route", "Destination", "Departure", last];
        self.header([head, h - top], &c, names, 0.0);
        let high = head / ROWS as f32;
        for (i, d) in next.take(ROWS).enumerate() {
            let v = head - high * (i as f32 + 0.5);
            self.trip(d, &c, 0.0, v, high * 0.8);
            let t = Text::new(Font::Nova, high * 0.23, INK);
            self.text([c.time, v - high * 0.115], &d.expected(), t, 0.15);
            self.text([c.last, v - high * 0.115], &d.gate, t, 0.08);
        }
    }

    fn poster(&mut self, half: usize) {
        let (w, h) = (self.w, self.h);
        const BANDS: usize = 8;
        for i in 0..BANDS {
            let t = i as f32 / (BANDS - 1) as f32;
            let color = crate::kit::mix(rgb(0x0a0c3c), rgb(0x3d35c8), t);
            let hex = u32::from_be_bytes([0, color[0], color[1], color[2]]);
            let v = |k: usize| h * k as f32 / BANDS as f32;
            self.fill(hex, [0.0, w, v(i), v(i + 1)], 0.0);
        }
        let t = Text::new(Font::Nova, 0.09, WHITE).ink(Ink::Shown);
        if half == 0 {
            let t = t.align(Align::Left);
            self.text([0.06, h * 0.62], "Tap-n-Ride", t, w - 0.1);
            let t = Text { height: 0.034, ..t };
            self.text([0.06, h * 0.54], "Pay with your phone or card.", t, w - 0.1);
            return;
        }
        // A phone over a validator.
        self.pill(rgb(0x05060a), [w * 0.44, h * 0.55], [0.15, 0.29], 0.04);
        self.pill(rgb(0x20242c), [w * 0.5, h * 0.13], [0.2, 0.1], 0.05);
        let t = Text { height: 0.026, ..t };
        self.text([w * 0.44, h * 0.55], "RTD", t, 0.2);
        self.text([w * 0.5, 0.05], "rtd-denver.com/tap-n-ride", t, w - 0.08);
    }
}
