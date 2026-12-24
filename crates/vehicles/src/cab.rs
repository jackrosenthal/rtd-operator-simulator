//! Operator's cab.
//!
//! Instrument panels are lists of [`Item`]s.  One list gives the artwork, the
//! moving parts, the telltales, and the clickable [`Control`]s, so that
//! labels always match what they name.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Affine3A, Mat3, Quat, Vec2, Vec3};
use rtd_render::Image;

use crate::animate::{Input, Path};
use crate::build::{Builder, fillet, plastic, rim};
use crate::bus::Detail;
use crate::canvas::{Align, Art, Atlas, Face, Uv};
use crate::model::{Control, ControlKind, Level, Mirror, Motion, VehicleModel};
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::{Flat, Patch};
use crate::region::Region;

const TRIM: u32 = 0x2b2d30;
const DARK: u32 = 0x1b1c1e;
const INK: u32 = 0xe9ebe6;

/// Something on a panel, at `at` meters right of and above the center.
#[derive(Clone, Debug)]
pub struct Item {
    pub at: Vec2,
    /// Name of the control, needle, or telltale.  See [`crate::Animator`].
    pub name: &'static str,
    pub label: &'static str,
    pub kind: Kind,
}

#[derive(Clone, Debug)]
pub enum Kind {
    Gauge {
        radius: f32,
        max: f32,
        /// Units between numbers, and ticks between numbers.
        step: f32,
        ticks: u32,
        /// Values shown in red.
        red: [f32; 2],
        /// Node names of one or two needles.
        needles: &'static [&'static str],
        /// Printed instead of numbers at the ends, e.g., E and F.
        ends: Option<[&'static str; 2]>,
    },
    Rocker {
        positions: u8,
        /// Color of a hinged guard's frame.
        guard: Option<u32>,
        marks: &'static [&'static str],
    },
    Knob {
        radius: f32,
        marks: &'static [&'static str],
        color: u32,
    },
    Push {
        size: Vec2,
        color: u32,
        text: &'static str,
    },
    /// Telltale with a printed legend.
    Lamp {
        mat: Mat,
    },
    Text {
        height: f32,
    },
}

pub fn item(name: &'static str, label: &'static str, x: f32, y: f32, kind: Kind) -> Item {
    Item {
        at: v2(x, y),
        name,
        label,
        kind,
    }
}

pub fn rocker(
    name: &'static str,
    label: &'static str,
    x: f32,
    y: f32,
    marks: &'static [&'static str],
) -> Item {
    item(
        name,
        label,
        x,
        y,
        Kind::Rocker {
            positions: marks.len().max(2) as u8,
            guard: None,
            marks,
        },
    )
}

pub fn knob(
    name: &'static str,
    label: &'static str,
    x: f32,
    y: f32,
    marks: &'static [&'static str],
) -> Item {
    item(
        name,
        label,
        x,
        y,
        Kind::Knob {
            radius: 0.016,
            marks,
            color: 0x18191b,
        },
    )
}

pub fn gauge(
    name: &'static str,
    label: &'static str,
    at: (f32, f32),
    radius: f32,
    scale: (f32, f32, u32),
    red: [f32; 2],
    needles: &'static [&'static str],
) -> Item {
    item(
        name,
        label,
        at.0,
        at.1,
        Kind::Gauge {
            radius,
            max: scale.0,
            step: scale.1,
            ticks: scale.2,
            red,
            needles,
            ends: None,
        },
    )
}

pub fn key(
    name: &'static str,
    label: &'static str,
    x: f32,
    y: f32,
    color: u32,
    text: &'static str,
) -> Item {
    item(
        name,
        label,
        x,
        y,
        Kind::Push {
            size: Vec2::new(0.024, 0.024),
            color,
            text,
        },
    )
}

pub fn lamp(name: &'static str, label: &'static str, x: f32, y: f32, mat: Mat) -> Item {
    item(name, label, x, y, Kind::Lamp { mat })
}

/// Flat instrument panel, in coordinates relative to the seat point.
#[derive(Clone, Debug)]
pub struct Panel {
    pub center: Vec3,
    /// Direction the panel faces.
    pub normal: Vec3,
    pub size: Vec2,
    pub items: Vec<Item>,
}

/// Seat point and floor of an operator's place.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    /// Top center of the seat cushion, in body coordinates.
    pub seat: Vec3,
    pub eye: f32,
    /// Height of the operator's floor above the ground.
    pub floor: f32,
    /// 1 when the operator sits on the left, and -1 on the right.
    pub side: f32,
}

impl Place {
    /// Converts from (forward, toward the operator's window, up).
    pub fn at(&self, x: f32, y: f32, z: f32) -> Vec3 {
        self.seat + v3(x, y * self.side, z)
    }

    pub fn eye(&self) -> Vec3 {
        self.at(0.0, 0.0, self.eye)
    }
}

fn panel_frame(place: &Place, p: &Panel) -> Affine3A {
    let n = v3(p.normal.x, p.normal.y * place.side, p.normal.z).normalize();
    // Consoles that face up read from the operator's seat.
    let up = if n.z > 0.8 { Vec3::X } else { Vec3::Z };
    let right = up.cross(n).normalize();
    Affine3A::from_mat3_translation(
        Mat3::from_cols(right, n.cross(right), n),
        place.at(p.center.x, p.center.y, p.center.z),
    )
}

/// Artwork of all panels of a cab: colors, and what glows at night.
pub struct Artwork {
    pub images: [Image; 2],
    uvs: Vec<Uv>,
}

pub fn draw(panels: &[Panel]) -> Artwork {
    let mut color = Atlas::new(2048, 0xff202123);
    let mut glow = Atlas::new(1024, 0xff000000);
    let mut uvs = Vec::new();
    for p in panels {
        let a = color.draw(p.size, 2300.0, |a| draw_panel(a, p, false));
        // Half of every size, so the UVs match.
        glow.draw(p.size, 1150.0, |a| draw_panel(a, p, true));
        uvs.push(a);
    }
    Artwork {
        images: [color.image(), glow.image()],
        uvs,
    }
}

pub fn blank() -> [Image; 2] {
    [0xff202123, 0xff000000].map(|c| Atlas::new(8, c).image())
}

/// Gauges sweep from the lower left, clockwise, to the lower right.
const SWEEP: f32 = 2.25;

fn dial_angle(t: f32) -> f32 {
    -SWEEP + 2.0 * SWEEP * t.clamp(0.0, 1.0)
}

fn draw_panel(a: &mut Art, p: &Panel, glow: bool) {
    let half = p.size * 0.5;
    let ink = if glow { 0xd8f0d0 } else { INK };
    if !glow {
        a.fill(plastic(0x26282b));
        // Moulded border and screws.
        a.outline(
            &[
                v2(0.004, 0.004),
                v2(p.size.x - 0.004, 0.004),
                v2(p.size.x - 0.004, p.size.y - 0.004),
                v2(0.004, p.size.y - 0.004),
            ],
            0.0016,
            plastic(0x35383c),
        );
        for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            let c = v2(
                0.010 + x * (p.size.x - 0.020),
                0.010 + y * (p.size.y - 0.020),
            );
            a.circle(c, 0.0035, 0x4b4e52);
            a.line(&[c - v2(0.002, 0.0), c + v2(0.002, 0.0)], 0.0009, 0x1c1d1f);
        }
    }
    for i in &p.items {
        let c = v2(half.x + i.at.x, half.y - i.at.y);
        match &i.kind {
            Kind::Gauge {
                radius,
                max,
                step,
                ticks,
                red,
                ends,
                ..
            } => {
                let r = *radius;
                if !glow {
                    a.circle(c, r, 0x0c0d0e);
                }
                let dir = |t: f32| {
                    let (s, k) = dial_angle(t).sin_cos();
                    v2(s, -k)
                };
                if red[1] > red[0] && !glow {
                    let pts: Vec<Vec2> = (0..=16)
                        .map(|k| {
                            let v = red[0] + (red[1] - red[0]) * k as f32 / 16.0;
                            c + dir(v / max) * r * 0.90
                        })
                        .collect();
                    a.line(&pts, r * 0.07, 0xc8282c);
                }
                let tick = step / *ticks as f32;
                let n = (max / tick + 0.01) as u32;
                for k in 0..=n {
                    let t = k as f32 * tick / max;
                    let major = k % ticks == 0;
                    let d = dir(t);
                    let from = if major { 0.78 } else { 0.86 };
                    a.line(
                        &[c + d * r * from, c + d * r * 0.94],
                        r * if major { 0.035 } else { 0.018 },
                        ink,
                    );
                    if major && ends.is_none() {
                        let v = (max * t).round() as i32;
                        let h = r * if max / step > 7.0 { 0.125 } else { 0.15 };
                        a.text(
                            Face::Regular,
                            c + d * r * 0.61 + v2(0.0, h * 0.5),
                            Align::Center,
                            h,
                            ink,
                            &v.to_string(),
                        );
                    }
                }
                if let Some([lo, hi]) = ends {
                    for (t, s) in [(0.0, lo), (1.0, hi)] {
                        a.text(
                            Face::Regular,
                            c + dir(t) * r * 0.58 + v2(0.0, r * 0.1),
                            Align::Center,
                            r * 0.22,
                            ink,
                            s,
                        );
                    }
                }
                let y = if ends.is_some() { -0.32 } else { 0.42 };
                a.label(c + v2(0.0, r * y), r * 0.95, r * 0.14, ink, i.label);
            }
            Kind::Rocker { marks, .. } => {
                label_above(a, c, 0.024, i.label, ink);
                for (k, s) in marks.iter().enumerate() {
                    let t = if marks.len() > 1 {
                        1.0 - 2.0 * k as f32 / (marks.len() - 1) as f32
                    } else {
                        0.0
                    };
                    a.text(
                        Face::Condensed,
                        c + v2(0.0135, t * 0.013 + 0.002),
                        Align::Left,
                        0.0038,
                        ink,
                        s,
                    );
                }
            }
            Kind::Knob { radius, marks, .. } => {
                let r = *radius;
                label_above(a, c, r + 0.018, i.label, ink);
                for (k, s) in marks.iter().enumerate() {
                    let (x, y) = knob_angle(k, marks.len()).sin_cos();
                    let d = v2(x, -y);
                    a.line(&[c + d * r * 1.12, c + d * r * 1.38], 0.0011, ink);
                    let align = if x.abs() < 0.3 {
                        Align::Center
                    } else if x < 0.0 {
                        Align::Right
                    } else {
                        Align::Left
                    };
                    a.text(
                        Face::Condensed,
                        c + d * (r * 1.38 + 0.0045) + v2(0.0, 0.0018),
                        align,
                        0.0038,
                        ink,
                        s,
                    );
                }
            }
            Kind::Push { size, text, .. } => {
                if text.is_empty() || text != &i.label {
                    label_above(a, c, size.y * 0.5 + 0.007, i.label, ink);
                }
            }
            Kind::Lamp { .. } => {
                if !glow {
                    a.rounded(
                        c - v2(0.0145, 0.0065),
                        c + v2(0.0145, 0.0065),
                        0.001,
                        0x0f1011,
                    );
                }
                a.label(c + v2(0.0, 0.0105), 0.030, 0.0033, ink, i.label);
            }
            Kind::Text { height } => a.label(c, p.size.x * 0.9, *height, ink, i.label),
        }
    }
}

fn label_above(a: &mut Art, c: Vec2, up: f32, text: &str, ink: u32) {
    let lines: Vec<&str> = text.split('/').collect();
    let n = lines.len() as f32;
    for (k, line) in lines.iter().enumerate() {
        let y = up + 0.0056 * (n - 1.0 - k as f32);
        a.label(c - v2(0.0, y), 0.044, 0.0042, ink, line);
    }
}

fn knob_angle(k: usize, n: usize) -> f32 {
    if n < 2 {
        return 0.0;
    }
    let spread = (0.55 * (n - 1) as f32).min(2.2);
    -spread + 2.0 * spread * k as f32 / (n - 1) as f32
}

/// The cab under construction.
pub struct Cab<'a> {
    pub m: &'a mut VehicleModel,
    pub place: Place,
    pub detail: Detail,
}

impl Cab<'_> {
    /// Adds a part that only the player's cab shows.
    pub fn part(
        &mut self,
        name: &str,
        parent: Option<usize>,
        local: Affine3A,
        f: impl Fn(&mut Builder),
    ) -> usize {
        let node = self.m.node(name, parent, local);
        if self.detail == Detail::Player {
            self.m.mesh(node, Level::Cab, |b| {
                b.sky = 120;
                f(b);
            });
        }
        node
    }

    /// Adds a static part, and shows the part in traffic up to `last`.
    pub fn fixed(&mut self, name: &str, last: Level, f: impl Fn(&mut Builder)) -> usize {
        let node = self.m.node(name, Some(0), Affine3A::IDENTITY);
        for &level in self.detail.levels() {
            if level <= last {
                self.m.mesh(node, level, |b| {
                    b.sky = 120;
                    f(b);
                });
            }
        }
        node
    }

    #[allow(clippy::too_many_arguments)]
    pub fn control(
        &mut self,
        name: &str,
        label: &str,
        node: usize,
        center: Vec3,
        half: Vec3,
        kind: ControlKind,
        motion: Motion,
    ) {
        self.m.controls.push(Control {
            name: name.into(),
            label: label.replace('/', " "),
            node,
            center,
            half,
            kind,
            motion,
        });
    }

    /// Builds the panels and everything on them.
    pub fn panels(&mut self, panels: &[Panel], art: &Artwork) {
        if self.detail != Detail::Player {
            return;
        }
        for (p, uv) in panels.iter().zip(&art.uvs) {
            let frame = panel_frame(&self.place, p);
            let h = p.size * 0.5;
            let face = self.m.node("lamp.dash", Some(0), Affine3A::IDENTITY);
            let mut faces = Builder::new(1.0);
            faces.sky = 230;
            faces.set(Mat::Dash, 0xffffff);
            faces.within(frame, |b| {
                b.picture(
                    [
                        v3(-h.x, -h.y, 0.0),
                        v3(h.x, -h.y, 0.0),
                        v3(h.x, h.y, 0.0),
                        v3(-h.x, h.y, 0.0),
                    ],
                    *uv,
                );
            });
            self.m.extend(face, Level::Cab, faces.mesh);
            for i in &p.items {
                self.item(frame, i);
            }
        }
    }

    fn item(&mut self, frame: Affine3A, i: &Item) {
        let at = frame * Affine3A::from_translation(i.at.extend(0.0));
        let body = Some(0);
        let trim = |c: &mut Self, f: &dyn Fn(&mut Builder)| {
            let mut b = Builder::new(1.0);
            b.sky = 200;
            b.within(at, |b| f(b));
            let n = c.m.node("cab.trim", body, Affine3A::IDENTITY);
            c.m.extend(n, Level::Cab, b.mesh);
        };
        let control = |c: &mut Self, node, half, kind, motion| {
            c.control(i.name, i.label, node, Vec3::ZERO, half, kind, motion);
        };
        match &i.kind {
            Kind::Gauge {
                radius,
                max,
                needles,
                ends,
                ..
            } => {
                let r = *radius;
                trim(self, &|b| {
                    b.set(Mat::Satin, 0x121314);
                    b.lathe(
                        Vec3::ZERO,
                        Vec3::Z,
                        &[
                            (r * 1.10, 0.0),
                            (r * 1.09, 0.010),
                            (r * 1.04, 0.013),
                            (r * 0.99, 0.010),
                            (r * 0.97, 0.0),
                        ],
                        40,
                    );
                    b.set(Mat::Clear, 0xffffff);
                    // The lens reflects the dark cab.
                    b.sky = 10;
                    let segs = 28;
                    b.sheet(
                        &Flat::new(Vec3::ZERO, Vec3::X, Vec3::Y),
                        &Region::circle(Vec2::ZERO, r, segs),
                        0.0095,
                        rim(0.0, 0.0),
                    );
                });
                for (k, name) in needles.iter().enumerate() {
                    let long = if ends.is_some() { 0.72 } else { 0.84 } - 0.16 * k as f32;
                    let lift = 0.0035 + 0.0022 * k as f32;
                    let xf = at * Affine3A::from_translation(v3(0.0, 0.0, lift));
                    let node = self.part(name, body, xf, |b| {
                        b.set(Mat::Matte, if k == 0 { 0xff5a1e } else { 0xf0f0ea });
                        b.sheet(
                            &Flat::new(Vec3::ZERO, Vec3::X, Vec3::Y),
                            &Region::points(&[
                                (-0.028 * r, -0.2 * r),
                                (0.028 * r, -0.2 * r),
                                (0.008 * r, long * r),
                                (-0.008 * r, long * r),
                            ]),
                            0.0,
                            rim(0.0, 0.0),
                        );
                        b.set(Mat::Satin, 0x141416);
                        b.lathe(
                            Vec3::ZERO,
                            Vec3::Z,
                            &[(r * 0.10, 0.0), (r * 0.09, 0.0018), (0.0, 0.0018)],
                            16,
                        );
                    });
                    self.m.drive(
                        node,
                        Input::Reading((*name).into()),
                        Path::Dial {
                            axis: Vec3::Z,
                            input: [0.0, *max],
                            angle: [SWEEP, -SWEEP],
                        },
                    );
                }
            }
            Kind::Rocker {
                positions, guard, ..
            } => {
                let s = v3(0.0095, 0.0165, 0.004);
                trim(self, &|b| {
                    b.set(Mat::Matte, 0x0d0e0f);
                    b.block(v3(-0.0115, -0.0185, 0.0), v3(0.0115, 0.0185, 0.0022), 0.001);
                    if let Some(color) = guard {
                        b.set(Mat::Satin, *color);
                        for x in [-0.0145, 0.0125] {
                            b.block(v3(x, -0.022, 0.0), v3(x + 0.002, 0.022, 0.014), 0.0006);
                        }
                        b.tube(
                            &[v3(-0.0135, -0.021, 0.012), v3(0.0135, -0.021, 0.012)],
                            0.0018,
                            8,
                        );
                    }
                });
                let node = self.part(&format!("control.{}", i.name), body, at, |b| {
                    b.set(Mat::Satin, 0x2c2e31);
                    // Two sloped halves meet in a shallow valley.
                    let side = |b: &mut Builder, k: f32| {
                        b.quad([
                            v3(
                                -s.x,
                                if k > 0.0 { 0.0 } else { -s.y },
                                if k > 0.0 { 0.005 } else { 0.0085 },
                            ),
                            v3(
                                s.x,
                                if k > 0.0 { 0.0 } else { -s.y },
                                if k > 0.0 { 0.005 } else { 0.0085 },
                            ),
                            v3(
                                s.x,
                                if k > 0.0 { s.y } else { 0.0 },
                                if k > 0.0 { 0.0085 } else { 0.005 },
                            ),
                            v3(
                                -s.x,
                                if k > 0.0 { s.y } else { 0.0 },
                                if k > 0.0 { 0.0085 } else { 0.005 },
                            ),
                        ]);
                    };
                    side(b, 1.0);
                    side(b, -1.0);
                    b.block(v3(-s.x, -s.y, -0.004), v3(s.x, s.y, 0.0049), 0.001);
                    for x in [-s.x, s.x - 0.0008] {
                        b.block(v3(x, -s.y, 0.0), v3(x + 0.0008, s.y, 0.0085), 0.0);
                    }
                    b.set(Mat::Satin, 0xe8e8e2);
                    b.block(v3(-0.004, 0.010, 0.0073), v3(0.004, 0.0112, 0.0079), 0.0);
                });
                control(
                    self,
                    node,
                    v3(0.013, 0.020, 0.012),
                    ControlKind::Switch {
                        positions: *positions,
                    },
                    Motion::Turn {
                        axis: Vec3::X,
                        from: 0.22,
                        to: -0.22,
                    },
                );
            }
            Kind::Knob {
                radius,
                marks,
                color,
            } => {
                let r = *radius;
                let n = marks.len();
                let node = self.part(&format!("control.{}", i.name), body, at, |b| {
                    b.set(Mat::Satin, *color);
                    b.lathe(
                        Vec3::ZERO,
                        Vec3::Z,
                        &[
                            (r, 0.0),
                            (r, 0.004),
                            (r * 0.82, 0.006),
                            (r * 0.76, 0.019),
                            (r * 0.68, 0.021),
                            (0.0, 0.021),
                        ],
                        24,
                    );
                    b.block(
                        v3(-r * 0.2, -r * 0.92, 0.004),
                        v3(r * 0.2, r * 0.92, 0.0245),
                        0.0015,
                    );
                    b.set(Mat::Matte, 0xf4f4f0);
                    b.block(
                        v3(-0.0008, r * 0.25, 0.0245),
                        v3(0.0008, r * 0.9, 0.0249),
                        0.0,
                    );
                });
                let (kind, from, to) = if n > 1 {
                    (
                        ControlKind::Switch { positions: n as u8 },
                        -knob_angle(0, n),
                        -knob_angle(n - 1, n),
                    )
                } else {
                    (ControlKind::Analog, 2.2, -2.2)
                };
                control(
                    self,
                    node,
                    v3(r * 1.1, r * 1.1, 0.026),
                    kind,
                    Motion::Turn {
                        axis: Vec3::Z,
                        from,
                        to,
                    },
                );
            }
            Kind::Push { size, color, text } => {
                let h = *size * 0.5;
                trim(self, &|b| {
                    b.set(Mat::Matte, 0x0d0e0f);
                    b.block(
                        v3(-h.x - 0.002, -h.y - 0.002, 0.0),
                        v3(h.x + 0.002, h.y + 0.002, 0.0025),
                        0.001,
                    );
                });
                let node = self.part(&format!("control.{}", i.name), body, at, |b| {
                    b.set(Mat::Satin, *color);
                    b.block(v3(-h.x, -h.y, 0.0), v3(h.x, h.y, 0.007), 0.0018);
                    engrave(b, text, h.y * 1.05, 0.0072);
                });
                control(
                    self,
                    node,
                    v3(h.x + 0.003, h.y + 0.003, 0.012),
                    ControlKind::Button,
                    Motion::Slide(v3(0.0, 0.0, -0.0035)),
                );
            }
            Kind::Lamp { mat } => {
                self.part(&format!("lamp.tell.{}", i.name), body, at, |b| {
                    b.set(*mat, telltale_color(*mat));
                    b.sheet(
                        &Flat::new(Vec3::ZERO, Vec3::X, Vec3::Y),
                        &Region::rounded(v2(-0.0125, -0.0045), v2(0.0125, 0.0045), 0.001, 2),
                        0.0025,
                        rim(0.0008, 0.0025),
                    );
                });
            }
            Kind::Text { .. } => {}
        }
    }
}

/// Unlit lens color.
fn telltale_color(mat: Mat) -> u32 {
    match mat {
        Mat::LampRed => 0x4a1416,
        Mat::LampGreen => 0x123c20,
        Mat::LampBlue => 0x14244e,
        Mat::LampWhite => 0x5a5a56,
        _ => 0x4e3310,
    }
}

/// Raised lettering, centered on the z axis, `height` tall.
pub fn engrave(b: &mut Builder, text: &str, height: f32, z: f32) {
    if text.is_empty() || b.detail < 0.6 {
        return;
    }
    let light = u32::from(b.color[0]) + u32::from(b.color[1]) > 300;
    b.set(Mat::Matte, if light { 0x141414 } else { 0xf2f2ee });
    let (region, width) = lettering(text, height);
    b.within(
        Affine3A::from_translation(v3(-width * 0.5, -height * 0.5, z)),
        |b| {
            b.sheet(
                &Flat::new(Vec3::ZERO, Vec3::X, Vec3::Y),
                &region,
                0.0,
                rim(0.0, 0.0),
            )
        },
    );
}

/// Outline of a line of text, with the baseline at the origin and y up.
pub fn lettering(text: &str, height: f32) -> (Region, f32) {
    use tiny_skia::PathSegment as S;
    let (path, width) = crate::canvas::text_path(Face::Regular, text, height);
    let mut contours: Vec<Vec<Vec2>> = Vec::new();
    let f = |p: tiny_skia::Point| v2(p.x, -p.y);
    let n = 3;
    if let Some(path) = path {
        for s in path.segments() {
            match s {
                S::MoveTo(p) => contours.push(vec![f(p)]),
                S::LineTo(p) => contours.last_mut().expect("starts with a move").push(f(p)),
                S::QuadTo(c, p) => {
                    let run = contours.last_mut().expect("starts with a move");
                    let a = run[run.len() - 1];
                    for k in 1..=n {
                        let t = k as f32 / n as f32;
                        run.push(a.lerp(f(c), t).lerp(f(c).lerp(f(p), t), t));
                    }
                }
                S::CubicTo(c, d, p) => {
                    let run = contours.last_mut().expect("starts with a move");
                    let a = run[run.len() - 1];
                    for k in 1..=n {
                        let t = k as f32 / n as f32;
                        let (q, r, s) = (a.lerp(f(c), t), f(c).lerp(f(d), t), f(d).lerp(f(p), t));
                        run.push(q.lerp(r, t).lerp(r.lerp(s, t), t));
                    }
                }
                S::Close => {}
            }
        }
    }
    (Region::contours_of(contours), width)
}

impl Cab<'_> {
    /// Steering wheel, column, and horn button.  `tilt` is the angle between
    /// the column and vertical.
    pub fn steering(&mut self, at: Vec3, radius: f32, tilt: f32, spokes: (Mat, u32)) {
        let c = self.place.at(at.x, at.y, at.z);
        let frame = Affine3A::from_rotation_translation(Quat::from_rotation_y(-tilt), c);
        let foot = self
            .place
            .at(at.x + 0.30, at.y, self.place.floor - self.place.seat.z);
        let near = self.fixed("cab.column", Level::Near, |b| {
            b.set(Mat::Matte, DARK);
            let top = frame.transform_point3(v3(0.0, 0.0, -0.045));
            b.tube(&[foot, foot.lerp(top, 0.55), top], 0.045, 14);
            b.within(frame, |b| {
                b.lathe(
                    v3(0.0, 0.0, -0.20),
                    Vec3::Z,
                    &[(0.05, 0.0), (0.062, 0.03), (0.058, 0.13), (0.04, 0.16)],
                    20,
                );
                b.set(Mat::Satin, 0x0f1011);
                // Tilt lever.
                b.tube(&[v3(0.0, 0.05, -0.12), v3(-0.03, 0.17, -0.10)], 0.007, 8);
                b.block(v3(-0.045, 0.15, -0.112), v3(-0.015, 0.20, -0.088), 0.008);
            });
        });
        let _ = near;
        let r = radius;
        let draw = move |b: &mut Builder| {
            b.set(Mat::Satin, 0x141517);
            let sides = b.segs(56, 14);
            let ring: Vec<Vec3> = (0..=sides)
                .map(|k| (Vec2::from_angle(k as f32 / sides as f32 * TAU) * r).extend(0.0))
                .collect();
            b.tube(&ring, 0.0155, 14);
            b.set(spokes.0, spokes.1);
            for a in [FRAC_PI_2, FRAC_PI_2 + 2.15, FRAC_PI_2 - 2.15] {
                let d = Vec2::from_angle(a);
                b.pipe(
                    &[
                        (d * 0.05).extend(-0.030),
                        (d * r * 0.55).extend(-0.022),
                        (d * (r - 0.004)).extend(-0.002),
                    ],
                    &[
                        v2(-0.021, -0.005),
                        v2(0.021, -0.005),
                        v2(0.018, 0.005),
                        v2(-0.018, 0.005),
                    ],
                    false,
                );
            }
            b.set(Mat::Satin, 0x141517);
            b.lathe(
                v3(0.0, 0.0, -0.045),
                Vec3::Z,
                &[
                    (0.055, 0.0),
                    (0.068, 0.012),
                    (0.066, 0.034),
                    (0.052, 0.044),
                    (0.044, 0.044),
                ],
                28,
            );
        };
        let node = self.m.node("steering", Some(0), frame);
        for &level in self.detail.levels() {
            if level <= Level::Near {
                self.m.mesh(node, level, |b| {
                    b.sky = 120;
                    draw(b);
                });
            }
        }
        self.control(
            "steering",
            "Steering wheel",
            node,
            Vec3::ZERO,
            v3(r, r, 0.02),
            ControlKind::Analog,
            Motion::Turn {
                axis: Vec3::Z,
                from: 8.0,
                to: -8.0,
            },
        );
        let horn = self.part(
            "control.horn",
            Some(node),
            Affine3A::from_translation(v3(0.0, 0.0, -0.004)),
            |b| {
                b.set(Mat::Satin, 0xa4a5a5);
                b.lathe(
                    Vec3::ZERO,
                    Vec3::Z,
                    &[(0.043, 0.0), (0.043, 0.004), (0.036, 0.009), (0.0, 0.011)],
                    28,
                );
            },
        );
        self.control(
            "horn",
            "Horn",
            horn,
            Vec3::ZERO,
            v3(0.045, 0.045, 0.014),
            ControlKind::Button,
            Motion::Slide(v3(0.0, 0.0, -0.004)),
        );
    }

    /// Brake and throttle treadles, and the foot buttons left of them.
    pub fn pedals(
        &mut self,
        brake: Vec3,
        throttle: Vec3,
        buttons: &[(&'static str, &'static str, f32, f32)],
    ) {
        let floor = self.place.floor;
        for (name, label, at, size, swing) in [
            ("brake", "Service brake", brake, v2(0.105, 0.24), 0.30),
            ("throttle", "Throttle", throttle, v2(0.085, 0.26), 0.30),
        ] {
            let p = self.place.at(at.x, at.y, 0.0).with_z(floor + 0.012);
            // Hinged at the heel, facing up and back.
            let xf = Affine3A::from_rotation_translation(Quat::from_rotation_y(-0.72), p);
            let node = self.part(&format!("control.{name}"), Some(0), xf, |b| {
                b.set(Mat::Matte, 0x17181a);
                b.block(
                    v3(0.0, -size.x * 0.5, 0.0),
                    v3(size.y, size.x * 0.5, 0.016),
                    0.005,
                );
                b.set(Mat::Rubber, 0x2a2b2d);
                for k in 0..9 {
                    let x = 0.02 + (size.y - 0.04) * k as f32 / 8.0;
                    b.block(
                        v3(x - 0.004, -size.x * 0.44, 0.015),
                        v3(x + 0.004, size.x * 0.44, 0.0205),
                        0.0015,
                    );
                }
                b.set(Mat::Steel, 0x8f8f8b);
                b.block(
                    v3(-0.02, -size.x * 0.4, -0.012),
                    v3(0.02, size.x * 0.4, 0.002),
                    0.003,
                );
            });
            self.control(
                name,
                label,
                node,
                v3(size.y * 0.5, 0.0, 0.01),
                v3(size.y * 0.5, size.x * 0.5, 0.02),
                ControlKind::Analog,
                Motion::Turn {
                    axis: Vec3::Y,
                    from: 0.0,
                    to: swing,
                },
            );
        }
        let plate = self.place;
        let list: Vec<_> = buttons.to_vec();
        self.fixed("cab.footrest", Level::Cab, |b| {
            b.set(Mat::Matte, 0x202124);
            for &(_, _, x, y) in &list {
                let p = plate.at(x, y, 0.0).with_z(floor);
                b.lathe(
                    p,
                    Vec3::Z,
                    &[(0.034, 0.0), (0.030, 0.022), (0.020, 0.024)],
                    18,
                );
            }
        });
        for &(name, label, x, y) in buttons {
            let p = self.place.at(x, y, 0.0).with_z(floor + 0.022);
            let node = self.part(
                &format!("control.{name}"),
                Some(0),
                Affine3A::from_translation(p),
                |b| {
                    b.set(Mat::Steel, 0xc0beb8);
                    b.lathe(
                        Vec3::ZERO,
                        Vec3::Z,
                        &[(0.021, 0.0), (0.021, 0.016), (0.017, 0.020), (0.0, 0.021)],
                        18,
                    );
                },
            );
            self.control(
                name,
                label,
                node,
                v3(0.0, 0.0, 0.01),
                v3(0.026, 0.026, 0.016),
                ControlKind::Button,
                Motion::Slide(v3(0.0, 0.0, -0.012)),
            );
        }
    }

    /// Air-suspended operator's seat with a tall back.
    pub fn seat(&mut self) {
        let place = self.place;
        self.fixed("cab.seat", Level::Near, |b| {
            let o = Affine3A::from_translation(place.seat);
            b.within(o, |b| {
                b.set(Mat::Matte, 0x2c2e32);
                b.block(v3(-0.25, -0.255, -0.115), v3(0.25, 0.255, 0.0), 0.05);
                b.set(Mat::Satin, 0x25262a);
                b.block(v3(-0.24, 0.20, -0.10), v3(0.245, 0.262, 0.012), 0.03);
                b.block(v3(-0.24, -0.262, -0.10), v3(0.245, -0.20, 0.012), 0.03);
                let lean = Affine3A::from_rotation_translation(
                    Quat::from_rotation_y(-0.20),
                    v3(-0.24, 0.0, -0.04),
                );
                b.within(lean, |b| {
                    b.set(Mat::Matte, 0x2c2e32);
                    b.block(v3(-0.10, -0.20, 0.0), v3(0.02, 0.20, 0.58), 0.045);
                    b.set(Mat::Satin, 0x25262a);
                    b.block(v3(-0.115, -0.25, 0.02), v3(0.045, -0.17, 0.52), 0.035);
                    b.block(v3(-0.115, 0.17, 0.02), v3(0.045, 0.25, 0.52), 0.035);
                    b.block(v3(-0.09, -0.15, 0.61), v3(0.02, 0.15, 0.81), 0.04);
                    b.set(Mat::Steel, 0xa0a09a);
                    for y in [-0.07, 0.07] {
                        b.tube(&[v3(-0.04, y, 0.55), v3(-0.04, y, 0.64)], 0.006, 8);
                    }
                    // Belt over the left shoulder.
                    b.set(Mat::Matte, 0xc8622a);
                    b.block(v3(0.046, 0.12, 0.05), v3(0.049, 0.168, 0.60), 0.0);
                });
                // Bellows and base.
                b.set(Mat::Rubber, 0x1b1b1d);
                let z0 = place.floor - place.seat.z;
                let folds = 6;
                let mut p = vec![(0.0, 0.0), (0.20, 0.0)];
                for k in 0..folds {
                    let z = (-0.12 - z0) * (k as f32 + 0.5) / folds as f32;
                    p.push((if k % 2 == 0 { 0.17 } else { 0.205 }, z));
                }
                p.push((0.19, -0.12 - z0));
                b.lathe(v3(0.0, 0.0, z0), Vec3::Z, &p, 20);
            });
        });
    }

    /// Touch terminal in a housing on a bracket.
    pub fn terminal(&mut self, at: Vec3, foot: Vec3) {
        let c = self.place.at(at.x, at.y, at.z);
        let eye = self.place.eye();
        let n = (eye - c).normalize();
        let xf = aim(c, n);
        let foot = self.place.at(foot.x, foot.y, foot.z);
        self.fixed("cab.terminal", Level::Near, |b| {
            b.set(Mat::Satin, 0xa9acad);
            b.within(xf, |b| {
                b.block(v3(-0.034, -0.120, -0.085), v3(-0.001, 0.120, 0.085), 0.010);
                b.set(Mat::Matte, 0x0a0b0c);
                b.block(v3(-0.004, -0.0885, -0.067), v3(0.0004, 0.0885, 0.067), 0.0);
                b.set(Mat::Satin, 0x35373b);
                b.block(v3(-0.05, -0.05, -0.05), v3(-0.03, 0.05, 0.05), 0.006);
            });
            let back = xf.transform_point3(v3(-0.045, 0.0, 0.0));
            b.set(Mat::Satin, 0x1b1c1f);
            b.tube(
                &fillet(&[back, back.with_z(foot.z + 0.10), foot], 0.03, 4),
                0.014,
                10,
            );
            b.lathe(
                foot,
                Vec3::Z,
                &[(0.04, 0.0), (0.036, 0.012), (0.016, 0.016)],
                16,
            );
        });
        self.screen(
            "terminal",
            c + n * 0.0012,
            n,
            v2(0.1709, 0.1282),
            [640, 480],
            false,
        );
    }

    pub fn screen(
        &mut self,
        name: &str,
        center: Vec3,
        normal: Vec3,
        size: Vec2,
        pixels: [u32; 2],
        led: bool,
    ) -> usize {
        crate::bus::common::screen(self.m, self.detail, name, center, normal, size, pixels, led)
    }

    /// Dispatch telephone, hung over a cradle.  `at` is the middle of the
    /// handset, 0.056 m in front of the wall behind the cradle.  `turn` is
    /// the angle from straight back toward the middle of the bus.
    pub fn handset(&mut self, at: Vec3, turn: f32) {
        let c = self.place.at(at.x, at.y, at.z);
        let xf = Affine3A::from_rotation_translation(
            Quat::from_rotation_z(PI + turn * self.place.side),
            c,
        );
        // Local x points away from the wall, and z up.
        self.part("cab.cradle", Some(0), xf, |b| {
            b.set(Mat::Satin, 0x5c6064);
            b.block(v3(-0.056, -0.031, -0.090), v3(-0.052, 0.031, 0.150), 0.001);
            for y in [-0.031, 0.028] {
                b.block(v3(-0.054, y, -0.056), v3(-0.026, y + 0.003, 0.046), 0.001);
            }
            b.block(v3(-0.056, -0.031, 0.147), v3(-0.020, 0.031, 0.150), 0.001);
            b.set(Mat::Matte, 0x141517);
            b.block(v3(-0.052, -0.027, -0.054), v3(-0.010, 0.027, 0.044), 0.004);
            b.block(v3(-0.052, -0.022, 0.124), v3(-0.024, 0.022, 0.146), 0.003);
            // Lips which carry the ear and mouth pieces.
            for z in [0.048, -0.066] {
                b.block(v3(-0.052, -0.029, z), v3(-0.026, 0.029, z + 0.006), 0.002);
            }
            b.set(Mat::Satin, 0xd9d8d0);
            b.block(v3(-0.048, -0.008, 0.120), v3(-0.004, 0.008, 0.128), 0.003);
            b.block(v3(-0.030, -0.004, 0.044), v3(-0.024, 0.004, 0.058), 0.001);
            b.set(Mat::Chrome, 0xc4c6c8);
            for (y, z) in [
                (-0.021, 0.137),
                (0.021, 0.137),
                (-0.021, -0.080),
                (0.021, -0.080),
            ] {
                let head = [(0.0048, 0.0), (0.0044, 0.0016), (0.0, 0.0026)];
                b.lathe(v3(-0.052, y, z), Vec3::X, &head, 12);
            }
        });
        let node = self.part("control.handset", Some(0), xf, |b| {
            b.set(Mat::Satin, 0x101113);
            // Bowed grip, thicker toward the ends.
            let sides = 28;
            let rows: Vec<Vec<Vec3>> = (0..=24)
                .map(|k| {
                    let t = k as f32 / 12.0 - 1.0;
                    // Rounds the ends over.
                    let round = (1.0 - ((t.abs() - 0.90) / 0.10).max(0.0).powi(2))
                        .max(0.0)
                        .sqrt();
                    let (wide, thick) = (0.0250 + 0.0025 * t * t, 0.0105 + 0.0035 * t * t);
                    let x = 0.032 - 0.015 * t * t;
                    (0..=sides)
                        .map(|j| {
                            let (sin, cos) = (j as f32 / sides as f32 * TAU).sin_cos();
                            let soft = |v: f32| v.signum() * v.abs().powf(0.42);
                            v3(
                                x + soft(cos) * thick * round,
                                soft(sin) * wide * round,
                                0.122 * t,
                            )
                        })
                        .collect()
                })
                .collect();
            b.grid(&rows, |i, j| v2(j as f32 * 0.004, i as f32 * 0.010));
            let ear = [
                (0.0, -0.001),
                (0.017, 0.0),
                (0.0245, 0.003),
                (0.0265, 0.010),
                (0.0255, 0.030),
                (0.021, 0.046),
            ];
            b.lathe(v3(-0.027, 0.0, 0.088), Vec3::X, &ear, 28);
            let mouth = [
                (0.0, -0.002),
                (0.013, 0.0),
                (0.022, 0.005),
                (0.0260, 0.014),
                (0.0245, 0.032),
                (0.020, 0.046),
            ];
            b.lathe(v3(-0.030, 0.0, -0.092), Vec3::X, &mouth, 28);
            // Transmit bar, under the fingers.
            b.set(Mat::Matte, 0x2c2e31);
            b.block(v3(0.010, -0.009, -0.040), v3(0.020, 0.009, 0.036), 0.004);
            b.set(Mat::Rubber, 0x0c0d0e);
            b.lathe(
                v3(0.016, 0.0, -0.142),
                Vec3::Z,
                &[(0.0034, 0.0), (0.0052, 0.004), (0.0062, 0.026)],
                14,
            );
        });
        self.part("cab.cord", Some(0), xf, |b| {
            b.set(Mat::Rubber, 0x0c0d0e);
            let loop_ = [
                v3(0.016, 0.0, -0.138),
                v3(0.016, 0.004, -0.205),
                v3(-0.014, 0.010, -0.230),
                v3(-0.046, 0.012, -0.200),
                v3(-0.046, 0.012, -0.088),
            ];
            b.tube(&fillet(&loop_, 0.022, 6), 0.003, 10);
        });
        self.control(
            "handset",
            "Dispatch telephone",
            node,
            Vec3::ZERO,
            v3(0.045, 0.03, 0.125),
            ControlKind::Button,
            Motion::Slide(v3(0.05, 0.0, 0.02)),
        );
    }

    /// Farebox on a pedestal, with the keypad toward the operator.  `turn`
    /// is the heading of the riders' side.
    pub fn farebox(&mut self, at: Vec3, turn: f32) {
        // Local x points to the operator, and the rider pays at the top.
        let xf = Affine3A::from_rotation_translation(Quat::from_rotation_z(turn), at);
        self.fixed("cab.farebox", Level::Near, |b| {
            b.within(xf, |b| {
                b.set(Mat::Steel, 0x8f8a84);
                b.block(v3(-0.13, -0.125, 0.0), v3(0.12, 0.125, 0.86), 0.008);
                b.set(Mat::Matte, 0x17181a);
                b.block(v3(-0.10, -0.14, -0.005), v3(0.14, 0.14, 0.10), 0.02);
                // Molded top, with a raised coin hopper.
                b.set(Mat::Satin, 0x17181b);
                b.block(v3(-0.145, -0.14, 0.845), v3(0.09, 0.14, 0.965), 0.018);
                b.block(v3(-0.115, -0.115, 0.955), v3(0.02, 0.005, 0.992), 0.010);
                b.block(v3(-0.125, 0.045, 0.955), v3(0.05, 0.125, 0.985), 0.010);
                if b.detail < 0.35 {
                    return;
                }
                b.set(Mat::Matte, 0x050506);
                b.block(v3(-0.095, -0.095, 0.988), v3(0.0, -0.015, 0.9925), 0.0);
                b.block(v3(-0.1275, 0.060, 0.962), v3(-0.120, 0.112, 0.968), 0.0);
                // Seam, lock, and peephole on the riders' side.
                b.block(v3(-0.1305, -0.125, 0.555), v3(-0.128, 0.125, 0.558), 0.0);
                b.block(v3(-0.045, -0.1265, 0.38), v3(0.0, -0.124, 0.45), 0.0);
                b.set(Mat::Chrome, 0xb0b0ac);
                b.lathe(
                    v3(-0.128, 0.085, 0.80),
                    Vec3::NEG_X,
                    &[(0.014, 0.0), (0.012, 0.012), (0.0, 0.014)],
                    14,
                );
                // Windows through which the operator sees coins and bills.
                b.set(Mat::Matte, 0x0c0d0e);
                for y in [-0.062, 0.062] {
                    b.block(v3(0.119, y - 0.034, 0.36), v3(0.123, y + 0.034, 0.74), 0.0);
                }
                crate::interior::sign(
                    b,
                    "cash_fares",
                    v3(-0.1305, -0.012, 0.60),
                    Vec3::NEG_X,
                    crate::interior::sign_size("cash_fares"),
                );
            });
        });
        // Sloped operator's side.
        let slope = xf
            * Affine3A::from_rotation_translation(
                Quat::from_rotation_y(-0.5),
                v3(0.145, 0.0, 0.905),
            );
        self.fixed("cab.farebox.head", Level::Cab, |b| {
            b.within(slope, |b| {
                b.set(Mat::Satin, 0x1d1f22);
                b.block(v3(-0.06, -0.125, -0.095), v3(0.0, 0.125, 0.075), 0.010);
            });
        });
        let n = slope.transform_vector3(Vec3::X);
        self.screen(
            "farebox",
            slope.transform_point3(v3(0.0012, 0.0, 0.050)),
            n,
            v2(0.18, 0.030),
            [480, 80],
            true,
        );
        let keys = [
            ("1", 0),
            ("2", 1),
            ("3", 2),
            ("4", 3),
            ("5", 4),
            ("6", 5),
            ("7", 6),
            ("8", 7),
            ("9", 8),
            ("*", 9),
            ("0", 10),
            ("#", 11),
        ];
        let labels = [
            "Full fare",
            "Day Pass",
            "Discount",
            "Wheelchair",
            "Bicycle",
            "Partial or upgrade",
            "Access-a-Ride",
            "8",
            "9",
            "Star, output",
            "Hold coin",
            "Input",
        ];
        for (text, k) in keys {
            let (col, row) = ((k % 3) as f32, (k / 3) as f32);
            let at = v3(0.0, -0.085 + 0.036 * col, 0.018 - 0.030 * row);
            let key = slope
                * Affine3A::from_translation(at)
                * Affine3A::from_mat3(Mat3::from_cols(Vec3::Y, Vec3::Z, Vec3::X));
            let name = format!("farebox.{text}");
            let node = self.part(&format!("control.{name}"), Some(0), key, |b| {
                b.set(Mat::Satin, 0xd9dad6);
                b.block(
                    v3(-0.0145, -0.0115, -0.002),
                    v3(0.0145, 0.0115, 0.005),
                    0.002,
                );
                engrave(b, text, 0.010, 0.0052);
            });
            self.control(
                &name,
                labels[k],
                node,
                Vec3::ZERO,
                v3(0.016, 0.013, 0.008),
                ControlKind::Button,
                Motion::Slide(v3(0.0, 0.0, -0.002)),
            );
        }
        let key = slope
            * Affine3A::from_translation(v3(0.0, 0.075, -0.03))
            * Affine3A::from_mat3(Mat3::from_cols(Vec3::Y, Vec3::Z, Vec3::X));
        let node = self.part("control.farebox.dump", Some(0), key, |b| {
            b.set(Mat::Satin, 0x2a9a48);
            b.lathe(
                Vec3::ZERO,
                Vec3::Z,
                &[(0.018, -0.002), (0.018, 0.006), (0.0, 0.008)],
                20,
            );
        });
        self.control(
            "farebox.dump",
            "Dump",
            node,
            Vec3::ZERO,
            v3(0.02, 0.02, 0.01),
            ControlKind::Button,
            Motion::Slide(v3(0.0, 0.0, -0.003)),
        );
    }

    /// Fare validator: a black pill on a post.  `at` is the center of the
    /// face, and `normal` points to the riders.
    pub fn validator(&mut self, at: Vec3, normal: Vec3, post: f32) {
        let xf = aim(at, normal);
        self.fixed("cab.validator", Level::Near, |b| {
            b.set(Mat::Steel, 0xd4d2cc);
            let back = xf.transform_point3(v3(-0.05, 0.0, 0.0));
            b.tube(&[back.with_z(post), back + v3(0.0, 0.0, 0.12)], 0.018, 12);
            b.within(xf, |b| {
                let f = Flat::new(Vec3::ZERO, Vec3::Y, Vec3::Z);
                let segs = b.segs(12, 4);
                let pill = |k: f32| {
                    Region::rounded(
                        v2(-0.063 + k, -0.165 + k),
                        v2(0.063 - k, 0.165 - k),
                        0.063 - k,
                        segs,
                    )
                };
                b.set(Mat::Satin, 0x0e0f10);
                b.sheet(&f, &pill(0.0), 0.0, rim(0.008, 0.055));
                b.set(Mat::Satin, 0x8d9092);
                b.sheet(&f, &pill(0.009).minus(&pill(0.0125)), 0.0006, rim(0.0, 0.0));
                b.sheet(
                    &Flat::new(v3(-0.055, 0.0, 0.0), Vec3::NEG_Y, Vec3::Z),
                    &pill(0.0),
                    0.0,
                    rim(0.0, 0.0),
                );
                b.set(Mat::Matte, 0x191a1c);
                b.sheet(
                    &f,
                    &Region::rounded(v2(-0.031, -0.125), v2(0.031, -0.075), 0.004, 2),
                    0.0008,
                    rim(0.0, 0.0),
                );
                b.set(Mat::Satin, 0x54575a);
                b.sheet(
                    &f,
                    &Region::rounded(v2(-0.031, -0.125), v2(0.031, -0.075), 0.004, 2).minus(
                        &Region::rounded(v2(-0.0295, -0.1235), v2(0.0295, -0.0765), 0.003, 2),
                    ),
                    0.0010,
                    rim(0.0, 0.0),
                );
                b.set(Mat::Matte, 0x101112);
                b.sheet(
                    &f,
                    &Region::rect(v2(-0.010, -0.038), v2(0.010, -0.018)),
                    0.0014,
                    rim(0.0, 0.0),
                );
            });
        });
        self.part("lamp.validator", Some(0), xf, |b| {
            b.set(Mat::LampWhite, 0xc9ccce);
            b.sheet(
                &Flat::new(Vec3::ZERO, Vec3::Y, Vec3::Z),
                &Region::rounded(v2(-0.030, -0.058), v2(0.030, 0.002), 0.003, 2)
                    .minus(&Region::rect(v2(-0.0115, -0.0395), v2(0.0115, -0.0165))),
                0.0009,
                rim(0.0, 0.0),
            );
        });
        self.screen(
            "validator",
            xf.transform_point3(v3(0.0012, 0.0, 0.058)),
            xf.transform_vector3(Vec3::X),
            v2(0.060, 0.080),
            [240, 320],
            false,
        );
    }

    /// Mirror with a secondary view: glass facing `look`, `size` meters.
    pub fn mirror(&mut self, name: &str, at: Vec3, look: Vec3, size: Vec2, curvature: f32) {
        let xf = aim(at, look);
        self.fixed(&format!("cab.mirror.{name}"), Level::Near, |b| {
            b.within(xf, |b| {
                b.set(Mat::Satin, 0x17181a);
                let h = size * 0.5 + Vec2::splat(0.008);
                let f = Flat::new(v3(-0.012, 0.0, 0.0), Vec3::NEG_Y, Vec3::Z);
                let r = Region::rounded(-h, h, h.min_element() * 0.45, b.segs(6, 2));
                b.within(Affine3A::from_rotation_z(PI), |b| {
                    b.sheet(&f, &r, 0.018, rim(0.010, 0.02))
                });
                let segs = b.segs(6, 2);
                let front = Flat::new(v3(-0.002, 0.0, 0.0), Vec3::Y, Vec3::Z);
                let g = size * 0.5;
                b.sheet(
                    &front,
                    &r.minus(&Region::rounded(-g, g, g.min_element() * 0.45, segs)),
                    0.004,
                    rim(0.002, 0.012),
                );
            });
            b.tube(
                &[
                    xf.transform_point3(v3(-0.02, 0.0, 0.0)),
                    xf.transform_point3(v3(-0.05, 0.0, size.y * 0.4)),
                    xf.transform_point3(v3(-0.05, 0.0, size.y * 0.5 + 0.10)),
                ],
                0.008,
                8,
            );
        });
        let node = self.part(&format!("mirror.{name}"), Some(0), xf, |b| {
            let start = b.mesh.positions.len();
            let g = size * 0.5;
            b.set(Mat::Slot, 0xffffff);
            b.sheet(
                &Flat::new(Vec3::ZERO, Vec3::Y, Vec3::Z),
                &Region::rounded(-g, g, g.min_element() * 0.45, 6),
                0.0,
                rim(0.0, 0.0),
            );
            for uv in &mut b.mesh.uvs[start..] {
                *uv = v2(uv.x / size.x + 0.5, 0.5 - uv.y / size.y);
            }
        });
        if self.detail == Detail::Player {
            self.m.mirrors.push(Mirror {
                name: name.into(),
                node,
                size,
                curvature,
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    /// Roller shade: a dark film that slides down from `top`.
    pub fn visor(
        &mut self,
        name: &str,
        label: &str,
        top: Vec3,
        width: f32,
        height: f32,
        travel: f32,
        normal: Vec3,
    ) {
        let xf = aim(top, normal);
        self.fixed(&format!("cab.{name}.roll"), Level::Near, |b| {
            b.within(xf, |b| {
                b.set(Mat::Satin, 0x1b1c1e);
                b.tube(
                    &[v3(0.0, -width * 0.52, 0.02), v3(0.0, width * 0.52, 0.02)],
                    0.022,
                    12,
                );
            });
        });
        let node = self.part(&format!("control.{name}"), Some(0), xf, |b| {
            b.set(Mat::Matte, 0x17191c);
            b.block(
                v3(-0.001, -width * 0.5, -height),
                v3(0.001, width * 0.5, 0.02),
                0.0,
            );
            b.set(Mat::Satin, 0x303236);
            b.block(
                v3(-0.006, -width * 0.5, -height - 0.012),
                v3(0.006, width * 0.5, -height + 0.006),
                0.003,
            );
            b.block(
                v3(-0.004, -0.03, -height - 0.035),
                v3(0.004, 0.03, -height - 0.010),
                0.003,
            );
        });
        self.control(
            name,
            label,
            node,
            v3(0.0, 0.0, -height),
            v3(0.03, width * 0.5, 0.04),
            ControlKind::Analog,
            Motion::Slide(v3(0.0, 0.0, -travel)),
        );
    }

    /// Small fan in a wire cage.
    pub fn fan(&mut self, at: Vec3) {
        let c = self.place.at(at.x, at.y, at.z);
        let look = (self.place.eye() - c).normalize();
        let xf = aim(c, look);
        self.fixed("cab.fan", Level::Cab, |b| {
            b.within(xf, |b| {
                b.set(Mat::Satin, 0x141517);
                b.lathe(
                    v3(-0.10, 0.0, 0.0),
                    Vec3::X,
                    &[
                        (0.0, 0.0),
                        (0.030, 0.0),
                        (0.034, 0.05),
                        (0.026, 0.07),
                        (0.0, 0.07),
                    ],
                    16,
                );
                for r in [0.030, 0.052, 0.074] {
                    let ring: Vec<Vec3> = (0..=28)
                        .map(|k| {
                            let d = Vec2::from_angle(k as f32 / 28.0 * TAU) * r;
                            v3(0.026 - r * 0.12, d.x, d.y)
                        })
                        .collect();
                    b.tube(&ring, 0.0014, 5);
                }
                for k in 0..12 {
                    let d = Vec2::from_angle(k as f32 / 12.0 * TAU);
                    b.tube(
                        &[
                            v3(0.026, d.x * 0.012, d.y * 0.012),
                            v3(0.018, d.x * 0.074, d.y * 0.074),
                            v3(-0.03, d.x * 0.074, d.y * 0.074),
                        ],
                        0.0012,
                        5,
                    );
                }
                b.tube(&[v3(-0.06, 0.0, -0.03), v3(-0.08, 0.0, -0.11)], 0.008, 8);
            });
        });
        self.part("fan.blades", Some(0), xf, |b| {
            b.set(Mat::Satin, 0x2a2c30);
            for k in 0..3 {
                b.within(Affine3A::from_rotation_x(k as f32 * TAU / 3.0), |b| {
                    b.within(Affine3A::from_rotation_z(0.5), |b| {
                        b.block(v3(-0.002, -0.020, 0.008), v3(0.001, 0.020, 0.066), 0.0008);
                    });
                });
            }
        });
    }

    /// Clear security door beside the operator, hinged at the rear, and
    /// turned toward the aisle by `turn`.  `z` holds the bottom of the glass
    /// at the front, and the top.
    pub fn barrier(&mut self, hinge: Vec3, turn: f32, length: f32, z: [f32; 2]) {
        let h = self.place.at(hinge.x, hinge.y, hinge.z);
        let frame =
            Affine3A::from_rotation_translation(Quat::from_rotation_z(-turn * self.place.side), h);
        let floor = self.place.floor - h.z + 0.04;
        let node = self.m.node("control.barrier", Some(0), frame);
        for &level in self.detail.levels() {
            if level > Level::Near {
                continue;
            }
            self.m.mesh(node, level, |b| {
                b.sky = 120;
                let side = -self.place.side;
                let f = Flat::new(Vec3::ZERO, v3(-side, 0.0, 0.0), Vec3::Z);
                let sx = -side;
                let flip = |p: &[(f32, f32)]| {
                    let mut q: Vec<Vec2> = p.iter().map(|&(x, z)| v2(x * sx, z)).collect();
                    if sx < 0.0 {
                        q.reverse();
                    }
                    Region::polygon(q)
                };
                // The solid panel falls toward the front.
                let back = z[0] + 0.24;
                let edge = |x: f32| back + (z[0] - back) * x / length;
                let split = length * 0.44;
                b.set(Mat::Clear, 0xffffff);
                let mut pane = vec![
                    (split - 0.03, edge(split - 0.03)),
                    (length + 0.02, edge(length + 0.02)),
                ];
                let r = 0.14;
                pane.extend((0..=5).map(|k| {
                    let d = Vec2::from_angle(k as f32 / 5.0 * FRAC_PI_2) * r;
                    (length + 0.02 - r + d.x, z[1] - r + d.y)
                }));
                pane.push((split - 0.03, z[1]));
                b.sheet(&f, &flip(&pane), 0.012, rim(0.0, 0.0));
                b.sheet(
                    &f,
                    &flip(&[
                        (0.02, edge(0.02)),
                        (split, edge(split)),
                        (split, z[1]),
                        (0.02, z[1]),
                    ]),
                    -0.004,
                    rim(0.0, 0.0),
                );
                b.set(Mat::Satin, DARK);
                let panel = [
                    (0.0, back),
                    (length, z[0]),
                    (length, floor),
                    (length * 0.82, floor),
                    (length * 0.45, floor + 0.12),
                    (length * 0.18, floor + 0.32),
                    (0.0, floor + 0.42),
                ];
                for flat in [
                    Flat::new(Vec3::ZERO, v3(-side, 0.0, 0.0), Vec3::Z),
                    Flat::new(Vec3::ZERO, v3(side, 0.0, 0.0), Vec3::Z),
                ] {
                    let turned = flat.at(v2(1.0, 0.0)).x;
                    let mut q: Vec<Vec2> = panel.iter().map(|&(x, z)| v2(x * turned, z)).collect();
                    if turned > 0.0 {
                        q.reverse();
                    }
                    b.sheet(&flat, &Region::polygon(q), 0.013, rim(0.003, 0.013));
                }
                b.block(
                    v3(-0.016, -0.016, floor + 0.42),
                    v3(0.024, 0.016, z[1]),
                    0.006,
                );
                b.block(
                    v3(-0.016, -0.018, z[1] - 0.02),
                    v3(split + 0.06, 0.018, z[1] + 0.03),
                    0.006,
                );
                b.set(Mat::Steel, 0xb8b6b0);
                b.block(
                    v3(length * 0.80, -0.03, z[0] + 0.05),
                    v3(length * 0.92, 0.03, z[0] + 0.075),
                    0.005,
                );
            });
        }
        self.control(
            "barrier",
            "Operator barrier",
            node,
            v3(length * 0.5, 0.0, (z[0] + z[1]) * 0.5),
            v3(length * 0.5, 0.02, (z[1] - z[0]) * 0.5),
            ControlKind::Switch { positions: 2 },
            Motion::Turn {
                axis: Vec3::Z,
                from: 0.0,
                to: -1.35 * self.place.side,
            },
        );
    }

    /// Yellow parking brake knob: pull to apply.  `up` is the direction in
    /// which the knob pulls.
    pub fn parking_brake(&mut self, at: Vec3, up: Vec3) {
        let c = self.place.at(at.x, at.y, at.z);
        let up = v3(up.x, up.y * self.place.side, up.z).normalize();
        let xf = Affine3A::from_rotation_translation(Quat::from_rotation_arc(Vec3::Z, up), c);
        let node = self.part("control.parking_brake", Some(0), xf, |b| {
            b.set(Mat::Steel, 0xb8b6b0);
            b.cylinder(v3(0.0, 0.0, -0.03), v3(0.0, 0.0, 0.03), 0.007, 12);
            b.set(Mat::Satin, 0xf0bf1c);
            let k = 0.030;
            let shape = Region::polygon([v2(k, 0.0), v2(0.0, k), v2(-k, 0.0), v2(0.0, -k)]);
            b.plate(
                &Flat::new(v3(0.0, 0.0, 0.022), Vec3::X, Vec3::Y),
                &shape,
                0.020,
                0.005,
            );
            b.sheet(
                &Flat::new(v3(0.0, 0.0, 0.022), Vec3::NEG_X, Vec3::Y),
                &shape,
                0.0,
                rim(0.0, 0.0),
            );
            b.within(Affine3A::from_rotation_z(-FRAC_PI_2), |b| {
                b.set(Mat::Satin, 0xf0bf1c);
                engrave(b, "PARK", 0.0085, 0.0422);
            });
        });
        self.part("cab.parking_brake.seat", Some(0), xf, |b| {
            b.set(Mat::Satin, 0x101113);
            b.lathe(
                Vec3::ZERO,
                Vec3::Z,
                &[
                    (0.034, -0.01),
                    (0.034, 0.004),
                    (0.026, 0.008),
                    (0.010, 0.008),
                ],
                24,
            );
        });
        self.control(
            "parking_brake",
            "Parking brake: pull to apply",
            node,
            v3(0.0, 0.0, 0.03),
            v3(0.034, 0.034, 0.02),
            ControlKind::Switch { positions: 2 },
            Motion::Slide(v3(0.0, 0.0, 0.028)),
        );
    }

    /// Door controller lever on a round plate, with `marks` positions.
    pub fn door_lever(&mut self, name: &str, label: &str, at: Vec3, marks: u8) {
        let c = self.place.at(at.x, at.y, at.z);
        self.part(
            &format!("cab.{name}.seat"),
            Some(0),
            Affine3A::from_translation(c),
            |b| {
                b.set(Mat::Satin, 0x101113);
                b.lathe(
                    Vec3::ZERO,
                    Vec3::Z,
                    &[(0.046, -0.01), (0.046, 0.006), (0.038, 0.014), (0.0, 0.016)],
                    28,
                );
            },
        );
        let node = self.part(
            &format!("control.{name}"),
            Some(0),
            Affine3A::from_translation(c),
            |b| {
                b.set(Mat::Steel, 0xc8c6c0);
                b.tube(
                    &[
                        v3(0.0, 0.0, 0.012),
                        v3(0.0, 0.0, 0.03),
                        v3(0.05, 0.0, 0.055),
                    ],
                    0.008,
                    12,
                );
                b.set(Mat::Satin, 0x141517);
                b.lathe(
                    v3(0.045, 0.0, 0.050),
                    v3(0.55, 0.0, 0.32),
                    &[
                        (0.0, 0.0),
                        (0.010, 0.0),
                        (0.017, 0.018),
                        (0.017, 0.034),
                        (0.010, 0.046),
                        (0.0, 0.048),
                    ],
                    18,
                );
            },
        );
        let t = 0.42 * (marks - 1) as f32;
        self.control(
            name,
            label,
            node,
            v3(0.05, 0.0, 0.05),
            v3(0.05, 0.03, 0.04),
            ControlKind::Switch { positions: marks },
            Motion::Turn {
                axis: Vec3::Z,
                from: t,
                to: -t,
            },
        );
    }

    /// Turn-signal stalk on the steering column, with a button at the end for
    /// the high beams.
    pub fn stalk(&mut self, root: Vec3, tip: Vec3) {
        let c = self.place.at(root.x, root.y, root.z);
        let reach = self.place.at(tip.x, tip.y, tip.z) - c;
        let node = self.part(
            "control.stalk",
            Some(0),
            Affine3A::from_translation(c),
            |b| {
                b.set(Mat::Satin, 0x17181a);
                b.tube(&[Vec3::ZERO, reach * 0.7], 0.007, 10);
                b.tube(&[reach * 0.6, reach], 0.012, 12);
            },
        );
        self.control(
            "stalk",
            "Turn signals: down for left, up for right",
            node,
            reach * 0.6,
            (reach * 0.4).abs().max(Vec3::splat(0.018)),
            ControlKind::Switch { positions: 3 },
            Motion::Turn {
                axis: Vec3::X,
                from: 0.22 * self.place.side,
                to: -0.22 * self.place.side,
            },
        );
        let button = self.part(
            "control.high_beams",
            Some(node),
            Affine3A::from_translation(reach),
            |b| {
                b.set(Mat::Satin, 0x35373b);
                b.lathe(
                    Vec3::ZERO,
                    reach,
                    &[(0.009, 0.0), (0.009, 0.007), (0.0, 0.009)],
                    12,
                );
            },
        );
        self.control(
            "high_beams",
            "High beams",
            button,
            Vec3::ZERO,
            Vec3::splat(0.014),
            ControlKind::Button,
            Motion::Slide(-reach.normalize() * 0.004),
        );
    }

    /// Block with rounded edges in seat coordinates.
    pub fn case(&mut self, name: &str, last: Level, min: Vec3, max: Vec3, radius: f32, color: u32) {
        let (a, c) = (
            self.place.at(min.x, min.y, min.z),
            self.place.at(max.x, max.y, max.z),
        );
        self.fixed(name, last, |b| {
            b.set(Mat::Matte, color);
            b.block(a.min(c), a.max(c), radius);
        });
    }

    /// Housing behind a panel: `depth` deep, with a small border.
    pub fn housing(&mut self, name: &str, p: &Panel, depth: f32) {
        let frame = panel_frame(&self.place, p);
        let h = p.size * 0.5 + Vec2::splat(0.012);
        self.fixed(name, Level::Near, |b| {
            b.set(Mat::Matte, TRIM);
            b.within(frame, |b| {
                b.block(v3(-h.x, -h.y, -depth), v3(h.x, h.y, -0.0015), 0.01);
            });
        });
    }
}
