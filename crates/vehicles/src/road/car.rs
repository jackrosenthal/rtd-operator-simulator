//! Cars, pickups, vans, and the cabs of trucks, from side views and widths.

use std::f32::consts::{PI, TAU};

use glam::{Affine3A, Vec2, Vec3};

use super::mesh::{Finish, cover, cover_with, line, pod};
use super::solid::{End, Flare, Fold, Mass, Outline, Skin, Solid, Tag, View, strip};
use super::{Kit, Lamp, SHINY, Spot, TAPE};
use crate::build::Builder;
use crate::palette::Mat;
use crate::parts::{shift, v2, v3};
use crate::patch::Curve;
use crate::region::Region;

const PAINT: Tag = 0;
const GLASS: Tag = 1;
const PRIVACY: Tag = 2;
const TRIM: Tag = 3;
const CLAD: Tag = 4;
const SEAM: Tag = 5;
const GRILLE: Tag = 6;
const HEAD: Tag = 7;
const TAIL: Tag = 8;
const TURN: Tag = 9;
const REVERSE: Tag = 10;
const HOLE: Tag = 11;
const BAR: Tag = 12;
const UNDER: Tag = 13;
const AMBER: Tag = 14;
const HIGH: Tag = 15;
const BUMPER: Tag = 16;
const BED: Tag = 17;
/// Lit parts within the lamps.
const EYE: Tag = 18;
const LENS: Tag = 19;
const REFLECTOR: Tag = 20;
const RECESS: Tag = 21;
const HANDLE: Tag = 22;
const CHROME: Tag = 23;

const BLACK: u32 = 0x0d0e10;
const PLASTIC: u32 = 0x1d1e20;

type Corners = Vec<(f32, f32, f32)>;
type Path = Vec<(f32, f32)>;

/// Lamp outlines are points on the body: (s, y, z).
pub type Points = Vec<(f32, f32, f32)>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rack {
    None,
    /// Raised rails along the roof.
    Rails,
    /// Rails and crossbars.
    Bars,
    /// A cargo box on crossbars.
    Box,
    /// Skis on crossbars.
    Skis,
    /// A contractor's ladders.
    Ladder,
}

/// Everything that sets one model apart.  Lengths are in meters: `s` is the
/// distance behind the front bumper, `y` from the center line, and `z` up.
#[derive(Clone, Debug)]
pub struct Car {
    /// Width without mirrors.
    pub width: f32,
    /// Front end to rear end of the painted body.
    pub ends: [f32; 2],
    pub axles: Vec<f32>,
    pub wheel: f32,
    /// Side view of the body below the windows, and of the cabin: (s, z,
    /// softness of the corner).
    pub low: Corners,
    pub top: Corners,
    /// Inset of the body side by height.
    pub side: Path,
    /// Half width of the cabin at the belt line, and how far the sides lean
    /// in by the roof.
    pub cabin: [f32; 2],
    pub nose: End,
    pub tail: End,
    pub glass_bow: [f32; 2],
    pub crown: [f32; 2],
    pub edge: [f32; 2],
    /// Width and height of the bulge over the wheels.
    pub flare: [f32; 2],
    pub arch: f32,
    /// Bottom and top of the windshield, and of the rear window.
    pub windshield: [(f32, f32); 2],
    pub backlight: Option<[(f32, f32); 2]>,
    /// Lower edge of the side windows.
    pub belt: Path,
    /// Width of the roof's edge over the side windows.
    pub rail: f32,
    /// Line that ends the side windows, from the bottom.
    pub quarter: [(f32, f32); 2],
    /// Bottom, top, and width of each pillar between side windows.
    pub pillars: Vec<(f32, f32, f32)>,
    /// Side windows behind here have dark glass.
    pub privacy: f32,
    pub seams: Vec<Path>,
    /// Hood seam from above, (s, y).
    pub hood: Path,
    /// Tailgate seam from behind, (y, z).
    pub gate: Path,
    /// Front openings, and bars across them as (bottom, top).
    pub grilles: Vec<Path>,
    pub bars: Vec<(f32, f32)>,
    pub bar: u32,
    pub head: Points,
    pub head_angle: f32,
    /// Lenses of each headlamp: (y, z, radius).
    pub bulbs: Vec<(f32, f32, f32)>,
    /// Front turn signal.
    pub amber: Points,
    pub tail_lamp: Points,
    pub tail_angle: f32,
    /// Parts of the tail lamp.
    pub turn: Points,
    pub reverse: Points,
    /// Color of the rear turn signals: amber, or red like the brake lamps.
    pub amber_rear: bool,
    /// Black plastic: up to this height, this far around the arches, and up
    /// to these heights on the front and rear bumpers.
    pub clad: Option<[f32; 4]>,
    /// Heights of the front and rear plates.
    pub plates: [f32; 2],
    pub handles: Path,
    pub mirror: (f32, f32),
    pub rack: Rack,
    /// Color of trim around the windows.
    pub trim: u32,
    /// Whether a bright line frames the side windows.
    pub chrome: bool,
    /// Hip point of the driver.
    pub seat: (f32, f32),
    /// Distances behind the front of the rows of rear seats.
    pub rows: Vec<f32>,
    pub floor: f32,
    /// Where the cabin ends inside.
    pub back: f32,
    /// Cargo bed: from, to, half width, and floor.
    pub bed: Option<[f32; 4]>,
    /// Whether a flat black cover closes the bed.
    pub covered: bool,
    /// Bumpers between two heights, in this color.
    pub bumper: Option<(f32, f32, u32)>,
    /// Highest point of the side windows.
    pub lintel: f32,
    /// Windows in the rear doors, as (y, z).
    pub ports: Vec<Path>,
    /// Whether the roof is black plastic.
    pub hard_top: bool,
    pub extra: fn(&mut Kit, &Car, &Solid),
}

fn pts(p: &[(f32, f32)]) -> Vec<Vec2> {
    p.iter().map(|&(a, b)| v2(a, b)).collect()
}

/// Region on one side of the center line, continued across the line.
fn across(p: &[(f32, f32)]) -> Region {
    let points = p
        .iter()
        .map(|&(y, z)| v2(if y <= 0.001 { -0.2 } else { y }, z));
    Region::polygon(points)
}

impl Car {
    /// Moves every point of the design.
    pub fn map(
        mut self,
        s: impl Fn(f32) -> f32,
        y: impl Fn(f32) -> f32,
        z: impl Fn(f32) -> f32,
    ) -> Self {
        for c in self.low.iter_mut().chain(&mut self.top) {
            (c.0, c.1) = (s(c.0), z(c.1));
        }
        for a in self
            .axles
            .iter_mut()
            .chain(&mut self.ends)
            .chain(&mut self.rows)
        {
            *a = s(*a);
        }
        for p in &mut self.side {
            p.0 = z(p.0);
        }
        self.width = y(self.width);
        self.cabin[0] = y(self.cabin[0]);
        let ends = self
            .windshield
            .iter_mut()
            .chain(self.backlight.iter_mut().flatten());
        let side = ends.chain(&mut self.belt).chain(&mut self.quarter);
        for p in side
            .chain(self.seams.iter_mut().flatten())
            .chain(&mut self.handles)
            .chain([&mut self.mirror, &mut self.seat])
        {
            *p = (s(p.0), z(p.1));
        }
        for p in &mut self.pillars {
            (p.0, p.1) = (s(p.0), s(p.1));
        }
        self.privacy = s(self.privacy);
        for p in &mut self.hood {
            *p = (s(p.0), y(p.1));
        }
        let across = self
            .gate
            .iter_mut()
            .chain(self.grilles.iter_mut().flatten());
        for p in across.chain(self.ports.iter_mut().flatten()) {
            *p = (y(p.0), z(p.1));
        }
        for p in &mut self.bars {
            *p = (z(p.0), z(p.1));
        }
        for p in &mut self.bulbs {
            (p.0, p.1) = (y(p.0), z(p.1));
        }
        let lamps = [
            &mut self.head,
            &mut self.amber,
            &mut self.tail_lamp,
            &mut self.turn,
            &mut self.reverse,
        ];
        for p in lamps.into_iter().flatten() {
            *p = (s(p.0), y(p.1), z(p.2));
        }
        if let Some(c) = &mut self.clad {
            for i in [0, 2, 3] {
                c[i] = z(c[i]);
            }
        }
        if let Some(b) = &mut self.bed {
            *b = [s(b[0]), s(b[1]), y(b[2]), z(b[3])];
        }
        if let Some(b) = &mut self.bumper {
            (b.0, b.1) = (z(b.0), z(b.1));
        }
        self.plates = self.plates.map(&z);
        self.floor = z(self.floor);
        self.back = s(self.back);
        self.lintel = z(self.lintel);
        self
    }

    /// The same design at another length, width, and height.
    pub fn fit(self, length: f32, width: f32, height: f32) -> Self {
        let roof = self.top.iter().map(|p| p.1).fold(0.0, f32::max);
        let (a, b, c) = (length / self.ends[1], width / self.width, height / roof);
        self.map(|s| s * a, |y| y * b, |z| z * c)
    }

    /// The same design at another length.
    pub fn long(self, length: f32) -> Self {
        let k = length / self.ends[1];
        self.map(|s| s * k, |y| y, |z| z)
    }

    pub fn moved(self, by: f32) -> Self {
        self.map(|s| s + by, |y| y, |z| z)
    }

    pub fn solid(&self, round: bool) -> Solid {
        let k = if round { 1.0 } else { 0.0 };
        let flares = self
            .axles
            .iter()
            .map(|&s| Flare {
                center: v2(s, self.wheel),
                radius: self.wheel + self.arch,
                band: self.flare[0],
                out: self.flare[1] * k,
            })
            .collect();
        let half = self.width * 0.5 - self.flare[1];
        let mut masses = vec![Mass {
            outline: Outline::new(&self.low),
            half,
            side: Curve::new(&self.side),
            front: self.nose,
            rear: self.tail,
            crown: self.crown[0],
            edge: self.edge[0],
            flares,
            folds: self.folds(),
            shelf: self.shelf().map(|z| [z, 0.028]),
        }];
        if !self.top.is_empty() {
            let outline = Outline::new(&self.top);
            let belt = self.belt[self.belt.len() / 2].1;
            let roof = outline.0.iter().map(|p| p.y).fold(0.0, f32::max);
            let lean = self.cabin[1];
            masses.push(Mass {
                outline,
                half: self.cabin[0],
                side: Curve::new(&[
                    (belt - 0.05, 0.0),
                    (belt + (roof - belt) * 0.5, lean * 0.42),
                    (roof, lean),
                ]),
                front: End {
                    taper: [0.5, 0.04],
                    bow: self.glass_bow[0],
                },
                rear: End {
                    taper: [0.8, 0.05],
                    bow: self.glass_bow[1],
                },
                crown: self.crown[1],
                edge: self.edge[1],
                flares: Vec::new(),
                folds: Vec::new(),
                shelf: None,
            });
        }
        Solid::new(masses, 0.035)
    }

    /// Height of the rear bumper's top, below a tailgate or trunk lid.
    fn shelf(&self) -> Option<f32> {
        self.gate
            .first()
            .filter(|p| p.0 < 0.0 && self.bumper.is_none())
            .map(|p| p.1 + 0.02)
    }

    /// Creases through the door handles and above the sills.
    fn folds(&self) -> Vec<Fold> {
        let [(s0, z0), .., (s1, z1)] = self.handles[..] else {
            return Vec::new();
        };
        let (Some(&fore), Some(&aft)) = (self.axles.first(), self.axles.last()) else {
            return Vec::new();
        };
        let floor = self.low.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        let rise = (z1 - z0) / (s1 - s0) + 0.015;
        let at = |s: f32| v2(s, z0 - 0.055 + (s - s0) * rise);
        let r = self.wheel + self.arch + 0.05;
        vec![
            Fold {
                line: [at(self.ends[0] + 0.55), at(self.ends[1] - 0.12)],
                depth: 0.016,
                run: [0.07, 9.0],
            },
            Fold {
                line: [v2(fore + r, floor + 0.17), v2(aft - r, floor + 0.25)],
                depth: 0.02,
                run: [0.035, 0.34],
            },
        ]
    }

    /// Side windows, with trim, before the pillars divide them.
    fn daylight(&self, margin: f32) -> Region {
        let pane = Outline::new(&self.top).inset(self.rail + self.crown[1] + margin);
        let mut belt: Vec<Vec2> = pts(&self.belt)
            .into_iter()
            .map(|p| p + Vec2::Y * margin)
            .collect();
        let (a, b) = (belt[0], belt[belt.len() - 1]);
        belt.insert(0, a - Vec2::X);
        belt.push(b + Vec2::X * 2.0);
        belt.push(v2(b.x + 2.0, self.lintel - margin));
        belt.push(v2(a.x - 1.0, self.lintel - margin));
        let [(s0, z0), (s1, z1)] = self.quarter;
        let end = Region::points(&[
            (-1.0, z0 - 1.0),
            (s0 - margin, z0 - 1.0),
            (s0 - margin, z0),
            (s1 - margin, z1),
            (s1 - margin, 4.0),
            (-1.0, 4.0),
        ]);
        round_off(
            &pane.intersect(&Region::polygon(belt)).intersect(&end),
            0.03,
        )
    }

    fn panes(&self, margin: f32) -> Region {
        let mut glass = self.daylight(margin);
        for &(s0, s1, w) in &self.pillars {
            let (z0, z1) = (self.belt[0].1 - 0.3, 3.2);
            let top = self.top.iter().map(|p| p.1).fold(0.0, f32::max);
            let k = (z1 - z0) / (top - z0);
            let s1 = s0 + (s1 - s0) * k;
            let h = w * 0.5;
            glass = glass.minus(&Region::points(&[
                (s0 - h, z0),
                (s0 + h, z0),
                (s1 + h, z1),
                (s1 - h, z1),
            ]));
        }
        glass
    }

    /// A leaning window, as seen square on.
    fn pane(&self, solid: &Solid, ends: [(f32, f32); 2], front: bool, m: f32) -> (View, Region) {
        let [a, b] = ends.map(|(s, z)| v2(s, z));
        let view = View::pane(a, b, front);
        let run = a.distance(b);
        let (mass, span) = solid.mass(1);
        let side = |f: f32| {
            let p = a.lerp(b, f);
            // The side reaches farther along the body than the center does.
            let bow = if front {
                mass.front.bow
            } else {
                -mass.rear.bow
            };
            mass.width(p.x + bow, p.y, span) - mass.edge * 0.55 - m
        };
        let (lo, hi) = (m * 0.8, run - m * 0.8);
        let r = Region::polygon([
            v2(-0.2, lo),
            v2(side(0.0) - 0.05, lo),
            v2(side(0.03), lo + 0.04),
            v2(side(0.5), run * 0.5),
            v2(side(0.97), hi - 0.05),
            v2(side(1.0) - 0.06, hi),
            v2(-0.2, hi),
        ]);
        (view, r)
    }

    /// Cuts every feature into the surface.
    fn carve<'a>(&self, solid: &'a Solid, kit: &Kit) -> Skin<'a> {
        let near = kit.level == 0;
        let mut k = solid.skin(kit.pick([0.05, 0.075, 0.11, 0.15]));
        let r = self.wheel + self.arch;
        let floor = self.low.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        for &s in &self.axles {
            let c = v2(s, self.wheel);
            let hole = Region::circle(c, r, kit.pick([40, 24, 14, 10]));
            let foot = Region::rect(v2(s - r, -0.5), v2(s + r, self.wheel * 0.7));
            k.cut(&View::SIDE, &hole.union(&foot), &[PAINT], HOLE);
        }
        k.mark(PAINT, UNDER, |p, n| p.z < floor + 0.05 && n.z < -0.7);
        if let Some([s0, s1, half, _]) = self.bed {
            let r = Region::rect(v2(s0, -0.2), v2(s1, half));
            k.cut(&View::TOP, &r, &[PAINT], BED);
        }
        if !self.top.is_empty() {
            if kit.level < 3 {
                // Wide enough to last until the next level.
                let edge = kit.pick([0.018, 0.026, 0.03, 0.0]);
                let glass = self.panes(edge);
                let split = Region::rect(v2(-1.0, -1.0), v2(self.privacy, 4.0));
                k.cut(&View::SIDE, &glass.intersect(&split), &[PAINT], GLASS);
                k.cut(&View::SIDE, &glass.minus(&split), &[PAINT], PRIVACY);
                if self.chrome && kit.level < 2 {
                    let line = self.daylight(0.0).minus(&self.daylight(edge * 0.7));
                    k.cut(&View::SIDE, &line, &[PAINT], CHROME);
                }
                k.cut(&View::SIDE, &self.daylight(0.0), &[PAINT], TRIM);
            } else {
                k.cut(&View::SIDE, &self.daylight(0.0), &[PAINT], GLASS);
            }
            let (view, r) = self.pane(solid, self.windshield, true, 0.045);
            k.cut(&view, &r, &[PAINT], GLASS);
            if kit.level < 2 {
                let (view, r) = self.pane(solid, self.windshield, true, 0.02);
                k.cut(&view, &r, &[PAINT], TRIM);
            }
            if let Some(b) = self.backlight {
                let (view, r) = self.pane(solid, b, false, 0.05);
                k.cut(&view, &r, &[PAINT], PRIVACY);
                if kit.level < 2 {
                    let (view, r) = self.pane(solid, b, false, 0.025);
                    k.cut(&view, &r, &[PAINT], TRIM);
                }
            }
        }
        let lamp = |p: &Points, view: &View| {
            Region::polygon(p.iter().map(|&(s, y, z)| view.flat(v3(s, y, z))))
        };
        let front = View::front_corner(self.head_angle);
        let rear = View::rear_corner(self.tail_angle);
        // The part of an outline within a border.
        let within = |r: Region| {
            let (lo, hi) = r.bounds();
            let c = (lo + hi) * 0.5;
            let half = (hi - lo) * 0.5;
            let f = ((half - 0.022) / half).max(v2(0.3, 0.3));
            Region::polygon(
                r.contours()
                    .next()
                    .into_iter()
                    .flatten()
                    .map(|&p| c + (p - c) * f),
            )
        };
        if kit.level < 3 {
            k.cut(&front, &lamp(&self.amber, &front), &[PAINT], AMBER);
        }
        if (1..3).contains(&kit.level) && !self.head.is_empty() {
            k.cut(&front, &within(lamp(&self.head, &front)), &[PAINT], EYE);
        }
        k.cut(&front, &lamp(&self.head, &front), &[PAINT], HEAD);
        if kit.level < 3 && !self.tail_lamp.is_empty() {
            let lens = within(lamp(&self.tail_lamp, &rear));
            for (part, tag) in [(&self.turn, TURN), (&self.reverse, REVERSE)] {
                if !part.is_empty() {
                    k.cut(&rear, &lamp(part, &rear).intersect(&lens), &[PAINT], tag);
                }
            }
            k.cut(&rear, &lens, &[PAINT], LENS);
        }
        k.cut(&rear, &lamp(&self.tail_lamp, &rear), &[PAINT], TAIL);
        for g in &self.grilles {
            let g = across(g);
            let mut open = g.clone();
            if near {
                let (lo, hi) = g.bounds();
                for &(z0, z1) in self.bars.iter().filter(|b| b.0 > lo.y && b.1 < hi.y) {
                    open = open.minus(&Region::rect(v2(-1.0, z0), v2(2.0, z1)));
                }
            }
            k.cut(&View::FRONT, &open, &[PAINT], GRILLE);
            k.cut(&View::FRONT, &g, &[PAINT], BAR);
        }
        if kit.level < 2
            && let Some(z) = self.shelf()
        {
            let w = self.width * 0.5;
            let garnish = self.plates[1] + 0.10;
            if self.plates[1] > z + 0.05 {
                let r = Region::rect(v2(-0.2, garnish), v2(0.34, garnish + 0.03));
                k.cut(&View::REAR, &r, &[PAINT], TRIM);
                let r = Region::points(&[
                    (-0.2, garnish - 0.2),
                    (0.20, garnish - 0.2),
                    (0.27, garnish),
                    (-0.2, garnish),
                ]);
                k.cut(&View::REAR, &r, &[PAINT], RECESS);
            }
            let r = Region::rect(v2(w - 0.36, z - 0.13), v2(w - 0.17, z - 0.095));
            k.cut(&View::REAR, &r, &[PAINT], REFLECTOR);
            if self.clad.is_none() {
                let r = Region::points(&[
                    (-0.2, 0.0),
                    (w - 0.22, 0.0),
                    (w - 0.30, z - 0.2),
                    (-0.2, z - 0.2),
                ]);
                k.cut(&View::REAR, &r, &[PAINT], CLAD);
            }
        }
        if kit.level == 1 {
            // The finest level has solid handles.
            for &(s, z) in &self.handles {
                let grip = Region::rect(v2(s - 0.095, z), v2(s + 0.095, z + 0.022));
                k.cut(&View::SIDE, &grip, &[PAINT], HANDLE);
                let hollow = Region::rect(v2(s - 0.08, z - 0.03), v2(s + 0.08, z));
                k.cut(&View::SIDE, &hollow, &[PAINT], SEAM);
            }
        }
        if kit.level < 2 {
            // About a pixel wide where each level starts to show.
            let w = kit.pick([0.011, 0.015, 0.0, 0.0]);
            for p in &self.seams {
                k.cut(&View::SIDE, &strip(&pts(p), w), &[PAINT], SEAM);
            }
            if self.hood.len() > 1 {
                k.cut(&View::TOP, &strip(&pts(&self.hood), w), &[PAINT], SEAM);
            }
            let mut gate = &self.gate[..];
            if let Some(z) = self.shelf() {
                // The gap over the bumper wraps around the corners.
                let s = self.ends[1];
                let r = Region::rect(v2(s - 0.3, z - 0.012), v2(s + 0.2, z - 0.003 + w));
                k.cut(&View::AROUND, &r, &[PAINT], SEAM);
                gate = &gate[1..];
            }
            if gate.len() > 1 {
                let mut gap = strip(&pts(gate), w);
                if !near && !self.tail_lamp.is_empty() {
                    // Scraps of the gap around a lamp would look like splinters.
                    let least = |f: fn(&(f32, f32, f32)) -> f32| {
                        self.tail_lamp.iter().map(f).fold(f32::INFINITY, f32::min)
                    };
                    let from = v2(least(|p| p.1) - 0.02, least(|p| p.2) - 0.07);
                    gap = gap.minus(&Region::rect(from, v2(9.0, 9.0)));
                }
                k.cut(&View::REAR, &gap, &[PAINT], SEAM);
            }
        }
        if near {
            // Rows of vertices keep the creases sharp.
            for f in self.folds() {
                k.cut(&View::SIDE, &strip(&f.line, 0.01), &[PAINT], PAINT);
            }
            if let Some(z) = self.shelf() {
                let s = self.ends[1];
                let r = Region::rect(v2(s - 0.9, z - 0.012), v2(s + 0.2, z + 0.012));
                k.cut(&View::AROUND, &r, &[PAINT], PAINT);
            }
        }
        if self.hard_top && kit.level < 3 {
            let belt = self.belt[0].1 - 0.02;
            let r = Region::rect(v2(-1.0, belt), v2(9.0, 5.0));
            let back = Region::rect(v2(self.windshield[1].0 - 0.05, belt), v2(9.0, 5.0));
            k.cut(&View::AROUND, &back.intersect(&r), &[PAINT], CLAD);
        }
        if let Some((z0, z1, _)) = self.bumper
            && kit.level < 3
        {
            let [a, b] = self.ends;
            let r = Region::rect(v2(a - 1.0, z0), v2(a + 0.32, z1))
                .union(&Region::rect(v2(b - 0.12, z0), v2(b + 1.0, z1)));
            k.cut(&View::AROUND, &r, &[PAINT, SEAM], BUMPER);
        }
        for p in &self.ports {
            k.cut(&View::REAR, &Region::polygon(pts(p)), &[PAINT, SEAM], HIGH);
        }
        if self.clad.is_none() && kit.level < 2 {
            let r = Region::rect(v2(-9.0, -1.0), v2(30.0, floor + 0.075));
            k.cut(&View::AROUND, &r, &[PAINT, SEAM], CLAD);
        }
        if let Some([sill, band, fore, aft]) = self.clad
            && kit.level < 3
        {
            let [a, b] = self.ends;
            let (first, last) = (self.axles[0], self.axles[self.axles.len() - 1]);
            let mut r = Region::points(&[
                (a - 1.0, -1.0),
                (b + 1.0, -1.0),
                (b + 1.0, aft),
                (last, aft),
                (last, sill),
                (first, sill),
                (first, fore),
                (a - 1.0, fore),
            ]);
            for &s in &self.axles {
                let c = v2(s, self.wheel);
                r = r.union(&Region::circle(
                    c,
                    self.wheel + self.arch + band,
                    kit.pick([40, 20, 12, 8]),
                ));
            }
            k.cut(&View::AROUND, &r, &[PAINT, SEAM], CLAD);
        }
        k
    }

    /// Adds the car to the kit.
    pub fn build(&self, kit: &mut Kit) {
        let solid = self.solid(true);
        let skin = self.carve(&solid, kit);
        let near = kit.level == 0;
        // Far levels show one color for each whole lamp.
        let housing = kit.pick([0x34383c, 0x34383c, 0x4a4e52, 0x9ea3a7]);
        let tail = kit.pick([0x4a070a, 0x4a070a, 0x5c080c, 0x8c0b10]);
        let floor = self.low.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        let b = &mut kit.b;
        // Road film darkens the lowest panels.
        let film = |p: Vec3, _| {
            let k = ((p.z - floor) / 0.35).clamp(0.0, 1.0);
            let c = (214.0 + 41.0 * k) as u32;
            c << 16 | c << 8 | (c as f32 * (0.97 + 0.03 * k)) as u32
        };
        cover_with(
            b,
            &skin,
            &[PAINT],
            Finish::new(Mat::Gloss, 0xffffff),
            None,
            film,
        );
        let glass = |m: Mat, c: u32| {
            if near {
                Finish::new(m, 0xffffff)
            } else {
                Finish::new(SHINY, c)
            }
        };
        cover(b, &skin, &[GLASS], glass(Mat::Windshield, 0x23292b), None);
        cover(b, &skin, &[PRIVACY], glass(Mat::Glass, 0x14181a), None);
        cover(b, &skin, &[TRIM], Finish::new(SHINY, self.trim), None);
        // Duller from afar, before the line gives way to black trim.
        let bright = if near { 0xa2a5a8 } else { 0x7c7f82 };
        cover(b, &skin, &[CHROME], Finish::new(SHINY, bright), None);
        if let Some((.., color)) = self.bumper {
            let mat = if color == 0xffffff {
                Mat::Chrome
            } else {
                SHINY
            };
            cover(b, &skin, &[BUMPER], Finish::new(mat, color), None);
        }
        self.load(b, &skin, kit.level);
        cover(b, &skin, &[CLAD], Finish::new(Mat::Matte, 0x2a2b2d), None);
        let gap = if near { 0x262626 } else { 0x303030 };
        cover(b, &skin, &[SEAM], Finish::new(Mat::Gloss, gap), None);
        cover(b, &skin, &[RECESS], Finish::new(Mat::Gloss, 0xb4b4b4), None);
        cover(b, &skin, &[HANDLE], Finish::new(Mat::Gloss, 0xf4f4f4), None);
        cover(b, &skin, &[REFLECTOR], Finish::new(SHINY, 0x6d0a0e), None);
        cover(b, &skin, &[UNDER], Finish::new(Mat::Matte, 0x101112), None);
        let deep = |d: f32| if near { -d } else { 0.0 };
        let wall = near.then_some(BLACK);
        let grille = Finish::new(Mat::Matte, BLACK).lift(deep(0.035));
        cover(b, &skin, &[GRILLE], grille, wall);
        cover(b, &skin, &[BAR], Finish::new(SHINY, self.bar), None);
        let bowl = Finish::new(SHINY, housing).lift(deep(0.04));
        cover(b, &skin, &[EYE], Finish::new(SHINY, 0xc3c8cc), None);
        cover(b, &skin, &[HEAD], bowl, wall);
        if near {
            cover(b, &skin, &[HEAD], Finish::new(Mat::Clear, 0xffffff), None);
        }
        cover(b, &skin, &[AMBER], Finish::new(SHINY, 0xb4560c), None);
        cover(b, &skin, &[HIGH], Finish::new(SHINY, 0x111517), None);
        cover(b, &skin, &[TAIL], Finish::new(SHINY, tail), None);
        cover(b, &skin, &[LENS], Finish::new(SHINY, 0xa80d14), None);
        let turn = if self.amber_rear { 0xa84f10 } else { 0x6d080c };
        cover(b, &skin, &[TURN], Finish::new(SHINY, turn), None);
        cover(b, &skin, &[REVERSE], Finish::new(SHINY, 0x7a7576), None);
        // The fender's lip, and the dark well.
        for &s in &self.axles {
            well(b, &solid, s, self.wheel, self.wheel + self.arch);
        }
        self.lamps(kit, &skin, &solid);
        self.equip(kit, &solid);
        if near && !self.top.is_empty() {
            self.furnish(kit, &skin);
        }
        (self.extra)(kit, self, &solid);
    }

    /// Bed or its cover.
    fn load(&self, b: &mut Builder, skin: &Skin, level: usize) {
        let Some([s0, s1, half, floor]) = self.bed else {
            return;
        };
        let liner = Finish::new(Mat::Matte, 0x1a1b1c);
        if self.covered || level > 2 {
            cover(b, skin, &[BED], liner, None);
            return;
        }
        let top = self.low.iter().map(|p| p.1).fold(0.0, f32::max);
        b.set(Mat::Matte, 0x1c1d1f);
        b.sky = 150;
        let (x0, x1) = (-s1, -s0);
        b.quad([
            v3(x0, -half, floor),
            v3(x1, -half, floor),
            v3(x1, half, floor),
            v3(x0, half, floor),
        ]);
        b.set(Mat::Gloss, 0xd8d8d8);
        b.sky = 190;
        b.mirrored(|b| {
            b.quad([
                v3(x0, half, floor),
                v3(x1, half, floor),
                v3(x1, half, top),
                v3(x0, half, top),
            ]);
        });
        b.quad([
            v3(x0, -half, floor),
            v3(x0, half, floor),
            v3(x0, half, top),
            v3(x0, -half, top),
        ]);
        b.quad([
            v3(x1, half, floor),
            v3(x1, -half, floor),
            v3(x1, -half, top),
            v3(x1, half, top),
        ]);
        b.sky = 255;
        if let Some(&s) = self.axles.last() {
            let r = self.wheel + 0.1;
            b.set(Mat::Matte, 0x1c1d1f);
            b.mirrored(|b| {
                b.block(
                    v3(-s - r, half - 0.2, floor),
                    v3(-s + r, half, floor + 0.2),
                    0.05,
                );
            });
        }
    }

    fn lamps(&self, kit: &mut Kit, skin: &Skin, solid: &Solid) {
        let near = kit.level == 0;
        // Overlays stand off farther where depth is coarser.
        let off = kit.pick([0.002, 0.006, 0.02, 0.03]);
        let over = |m: Mat| Finish::new(m, 0xffffff).lift(off);
        let hit = |y: f32, z: f32| solid.hit(v3(-1.0, y, z), Vec3::X);
        if near {
            for &(y, z, r) in &self.bulbs {
                let Some(p) = hit(y, z) else { continue };
                let o = v3(-p.x - 0.036, y, z);
                kit.b.mirrored(|b| {
                    b.set(Mat::Chrome, 0xffffff);
                    let bowl = [(r * 1.18, 0.024), (r * 1.1, 0.026), (r * 0.98, 0.01)];
                    b.lathe(o, Vec3::X, &bowl, 16);
                    b.set(SHINY, 0xdfe6ea);
                    let lens = [(r, 0.012), (r * 0.8, 0.02), (0.0, 0.026)];
                    b.lathe(o, Vec3::X, &lens, 16);
                });
            }
        }
        let bulbs = self.bulbs.clone();
        let level = kit.level;
        kit.lamp(Lamp::Head, |b| {
            b.set(Mat::LampHeadlight, 0xffffff);
            for &(y, z, r) in &bulbs {
                let Some(p) = hit(y, z) else { continue };
                let depth = if level == 0 { 0.012 } else { -off };
                let r = r * [1.0, 1.0, 1.2, 1.5][level];
                b.mirrored(|b| {
                    let o = v3(-p.x - depth, y, z);
                    b.lathe_exact(o, Vec3::X, &[(r, 0.0), (0.0, 0.004)], 10, 0.0);
                });
            }
        });
        kit.lamp(Lamp::Tail, |b| {
            cover(b, skin, &[TAIL, LENS], over(Mat::LampRed), None);
        });
        let turn = if self.amber_rear || self.turn.is_empty() {
            Mat::LampAmber
        } else {
            Mat::LampRed
        };
        let flank = |b: &mut Builder, side: f32| {
            let mut both = Builder::new(b.detail);
            cover(&mut both, skin, &[AMBER], over(Mat::LampAmber), None);
            cover(&mut both, skin, &[TURN], over(turn), None);
            b.mesh.append(&half(both.mesh, side), Affine3A::IDENTITY);
        };
        kit.lamp(Lamp::Left, |b| flank(b, 1.0));
        kit.lamp(Lamp::Right, |b| flank(b, -1.0));
        kit.lamp(Lamp::Reverse, |b| {
            cover(b, skin, &[REVERSE], over(Mat::LampWhite), None);
        });
        // Third brake lamp, at the top of the rear window.
        let roof = self.top.iter().map(|p| p.1).fold(0.0, f32::max);
        let end = self.ends[1];
        let doors = [(end, roof - 0.9), (end, roof - 0.05)];
        let rear = self.backlight.or((!self.ports.is_empty()).then_some(doors));
        if let Some([low, high]) = rear {
            let (a, c) = (v2(low.0, low.1), v2(high.0, high.1));
            let up = (c - a).normalize();
            let p = a.lerp(c, 0.93);
            let from = v3(p.x + up.y, 0.0, p.y - up.x);
            if let Some(p) = solid.hit(from, v3(-up.y, 0.0, up.x)) {
                let tilt = glam::Quat::from_rotation_y(up.x.atan2(up.y));
                let xf = Affine3A::from_rotation_translation(tilt, v3(-p.x, 0.0, p.z));
                kit.b.set(SHINY, 0x5a0608);
                kit.b.within(xf, |b| {
                    b.block(v3(-0.004, -0.14, -0.01), v3(0.02, 0.14, 0.01), 0.0);
                });
                kit.lamp(Lamp::Brake, |b| {
                    b.set(Mat::LampRed, 0xffffff);
                    let x = -0.005 - off;
                    b.within(xf, |b| {
                        b.quad([
                            v3(x, 0.13, -0.008),
                            v3(x, -0.13, -0.008),
                            v3(x, -0.13, 0.008),
                            v3(x, 0.13, 0.008),
                        ]);
                    });
                });
            }
        }
        if let Some(&(y, z, _)) = self.bulbs.first()
            && let Some(p) = hit(y, z)
        {
            kit.beam = Some(v3(-p.x, y, z));
        }
        if let Some(&(s, _, z)) = self.tail_lamp.first() {
            kit.glow = Some(v3(-s.max(self.ends[1]) - 0.35, 0.0, z));
        }
    }

    /// Mirrors, handles, plates, racks, and wheels.
    fn equip(&self, kit: &mut Kit, solid: &Solid) {
        let near = kit.level == 0;
        let low = kit.level < 2;
        for (z, front) in [(self.plates[0], true), (self.plates[1], false)] {
            if z <= 0.0 {
                continue;
            }
            let (from, dir) = if front {
                (v3(-1.0, 0.0, z), Vec3::X)
            } else {
                (v3(self.ends[1] + 1.5, 0.0, z), Vec3::NEG_X)
            };
            if let Some(p) = solid.hit(from, dir) {
                kit.plate(v3(-p.x, 0.0, z), front);
            }
        }
        for (i, &s) in self.axles.iter().enumerate() {
            // The tire's outer face sits just inside the fender.
            let tire = if self.wheel > 0.45 {
                0.285
            } else {
                self.wheel * 0.66
            };
            let out = self.width * 0.5 - 0.03 - tire * 0.5;
            for left in [true, false] {
                let y = if left { out } else { -out };
                kit.wheels.push(Spot {
                    at: v3(-s, y, self.wheel),
                    steers: i == 0,
                    left,
                });
            }
        }
        if low && near {
            for &(s, z) in &self.handles {
                if let Some(p) = solid.hit(v3(s, 2.5, z), Vec3::NEG_Y) {
                    kit.b.mirrored(|b| {
                        b.set(Mat::Gloss, 0xf4f4f4);
                        pod(b, v3(-s, p.y + 0.012, z), v3(0.095, 0.014, 0.013), 3.5);
                        b.set(Mat::Matte, BLACK);
                        pod(b, v3(-s, p.y, z - 0.004), v3(0.075, 0.004, 0.022), 2.5);
                    });
                }
            }
        }
        if self.mirror.0 > self.ends[0] && kit.level < 3 {
            let (s, z) = self.mirror;
            let y = solid
                .hit(v3(s, 2.5, z - 0.02), Vec3::NEG_Y)
                .map_or(self.cabin[0], |p| p.y);
            let big = self.floor > 0.55;
            let h = if big {
                v3(0.07, 0.10, 0.13)
            } else {
                v3(0.075, 0.105, 0.075)
            };
            kit.b.mirrored(|b| {
                let c = v3(-s + 0.02, y + 0.06 + h.y, z + h.z * 0.6);
                b.set(Mat::Gloss, 0xffffff);
                pod(b, c, h, 3.2);
                b.set(Mat::Matte, PLASTIC);
                b.pipe(
                    &[
                        v3(-s, y - 0.02, z - 0.02),
                        c - v3(0.0, h.y * 0.6, h.z * 0.6),
                    ],
                    &[
                        v2(-0.03, -0.012),
                        v2(0.03, -0.012),
                        v2(0.03, 0.012),
                        v2(-0.03, 0.012),
                    ],
                    false,
                );
                if near {
                    // The glass faces the driver.
                    b.set(SHINY, 0x59636b);
                    let g = c - v3(h.x * 0.97, 0.0, 0.0);
                    let (w, t) = (h.y * 0.8, h.z * 0.74);
                    b.quad([
                        g + v3(-0.004, w, -t),
                        g + v3(-0.004, -w, -t),
                        g + v3(-0.004, -w, t),
                        g + v3(-0.004, w, t),
                    ]);
                }
            });
        }
        if self.rack != Rack::None && kit.level < 3 {
            self.rack(kit, solid);
        }
    }

    fn rack(&self, kit: &mut Kit, solid: &Solid) {
        let (_, (s1, _)) = (self.windshield[0], self.windshield[1]);
        let start = if self.rack == Rack::Ladder {
            0.95
        } else {
            0.25
        };
        let (a, e) = (s1 + start, self.back - 0.32);
        let half = self.cabin[0] - self.cabin[1] - 0.09;
        let roof = |s: f32, y: f32| solid.hit(v3(s, y, 5.0), Vec3::NEG_Z).map_or(0.0, |p| p.z);
        let n = 6;
        let rail: Vec<Vec3> = (0..=n)
            .map(|i| {
                let f = i as f32 / n as f32;
                let s = a + (e - a) * f;
                let lift = 0.045 * (1.0 - (2.0 * f - 1.0).powi(6));
                v3(-s, half, roof(s, half) + lift)
            })
            .collect();
        let ladder = self.rack == Rack::Ladder;
        kit.b
            .set(Mat::Satin, if ladder { 0xd6d6d2 } else { 0x222326 });
        if !ladder {
            kit.b.mirrored(|b| b.tube(&rail, 0.014, 8));
        }
        if self.rack == Rack::Rails {
            return;
        }
        let bars = [a + (e - a) * 0.2, a + (e - a) * 0.75];
        let top = bars.map(|s| roof(s, 0.0)).into_iter().fold(0.0, f32::max) + 0.075;
        for s in bars {
            kit.b.block(
                v3(-s - 0.03, -half - 0.05, top - 0.02),
                v3(-s + 0.03, half + 0.05, top + 0.005),
                0.008,
            );
            kit.b.mirrored(|b| {
                b.block(
                    v3(-s - 0.025, half - 0.02, roof(s, half) - 0.01),
                    v3(-s + 0.025, half + 0.02, top),
                    0.004,
                );
            });
        }
        let mid = (bars[0] + bars[1]) * 0.5;
        match self.rack {
            Rack::Box => {
                kit.b.set(SHINY, 0x1a1b1e);
                pod(
                    &mut kit.b,
                    v3(-mid, -0.2, top + 0.17),
                    v3(0.95, 0.36, 0.17),
                    4.0,
                );
                kit.b.set(Mat::Matte, 0x3a3c40);
                kit.b.block(
                    v3(-mid - 0.93, -0.555, top + 0.145),
                    v3(-mid + 0.93, 0.155, top + 0.155),
                    0.0,
                );
            }
            Rack::Skis => {
                for (i, c) in [0xc8302c, 0xc8302c, 0x2b6fb0, 0x2b6fb0, 0xe6e6e0, 0xe6e6e0]
                    .into_iter()
                    .enumerate()
                {
                    kit.b.set(SHINY, c);
                    let y = -0.32 + i as f32 * 0.115;
                    let path = [
                        v3(-mid + 0.92, y, top + 0.075),
                        v3(-mid + 0.78, y, top + 0.022),
                        v3(-mid - 0.86, y, top + 0.02),
                    ];
                    let w = 0.043;
                    kit.b.pipe(
                        &path,
                        &[v2(-w, -0.006), v2(w, -0.006), v2(w, 0.006), v2(-w, 0.006)],
                        false,
                    );
                }
            }
            Rack::Ladder => {
                for (y, c) in [(0.32f32, 0xd97a1c), (-0.32, 0xb9bcbe)] {
                    kit.b.set(Mat::Satin, c);
                    let (x0, x1) = (-e - 0.1, -a + 0.35);
                    for q in [y - 0.2, y + 0.2] {
                        kit.b.block(
                            v3(x0, q - 0.015, top + 0.005),
                            v3(x1, q + 0.015, top + 0.08),
                            0.0,
                        );
                    }
                    let rungs = ((x1 - x0) / 0.3) as i32;
                    for i in 0..rungs {
                        let x = x0 + 0.15 + i as f32 * 0.3;
                        kit.b.block(
                            v3(x - 0.012, y - 0.2, top + 0.03),
                            v3(x + 0.012, y + 0.2, top + 0.054),
                            0.0,
                        );
                    }
                }
            }
            _ => {}
        }
    }

    /// What shows through the glass.
    fn furnish(&self, kit: &mut Kit, skin: &Skin) {
        let cowl = self.windshield[0].0;
        let b = &mut kit.b;
        b.sky = 90;
        b.set(Mat::Matte, 0x2b2c2f);
        let (fore, back) = (cowl + 0.05, self.back);
        line(
            b,
            skin,
            0.008,
            |n| if n.z > 0.75 { 0x8d8b85 } else { 0x2c2d30 },
            |p, t| t != GLASS && t != PRIVACY && p.x > fore - 0.1 && p.x < back + 0.3 && p.z > 0.5,
        );
        let half = self.cabin[0] - 0.05;
        let belt = self.belt[0].1;
        let floor = self.floor;
        b.sky = 50;
        b.set(Mat::Matte, 0x18191b);
        b.quad([
            v3(-back - 0.2, -half, floor),
            v3(-fore, -half, floor),
            v3(-fore, half, floor),
            v3(-back - 0.2, half, floor),
        ]);
        // Firewall and rear wall, which closes off the cargo of a van.
        let roof = self.top.iter().map(|p| p.1).fold(0.0, f32::max);
        let closed = self.lintel < 5.0;
        let wall = if closed { roof - 0.15 } else { belt - 0.05 };
        let top = if closed { half - self.cabin[1] } else { half };
        b.quad([
            v3(-fore, half, floor),
            v3(-fore, -half, floor),
            v3(-fore, -half, belt),
            v3(-fore, half, belt),
        ]);
        b.quad([
            v3(-back, -half, floor),
            v3(-back, half, floor),
            v3(-back, top, wall),
            v3(-back, -top, wall),
        ]);
        let (hip, z) = self.seat;
        b.sky = 120;
        b.set(Mat::Matte, 0x26272a);
        let dash = hip - 0.72;
        // The skin of a flat cab curves back at the corners.
        let corner = fore.max(self.nose.bow + 0.22);
        b.block(
            v3(-dash, -half + 0.02, belt - 0.32),
            v3(-corner + 0.05, half - 0.02, belt - 0.03),
            0.06,
        );
        if corner > fore {
            b.block(
                v3(-corner, -half * 0.6, belt - 0.32),
                v3(-fore, half * 0.6, belt - 0.04),
                0.0,
            );
        }
        // Cluster hood, center screen, and steering wheel.
        let y = self.cabin[0] * 0.44;
        b.block(
            v3(-dash - 0.03, y - 0.17, belt - 0.06),
            v3(-dash + 0.16, y + 0.17, belt + 0.03),
            0.03,
        );
        b.set(SHINY, 0x0c0e12);
        b.block(
            v3(-dash - 0.03, -0.13, belt - 0.12),
            v3(-dash + 0.01, 0.13, belt + 0.05),
            0.01,
        );
        b.set(Mat::Matte, 0x17181a);
        let hub = v3(-dash - 0.16, y, z + 0.34);
        let tilt = Affine3A::from_rotation_translation(glam::Quat::from_rotation_y(-0.45), hub);
        b.within(tilt, |b| {
            let rim: Vec<Vec3> = (0..=18)
                .map(|i| {
                    let (s, c) = (i as f32 / 18.0 * TAU).sin_cos();
                    v3(0.0, c * 0.18, s * 0.18)
                })
                .collect();
            b.tube(&rim, 0.014, 6);
            b.block(v3(0.0, -0.17, -0.025), v3(0.03, 0.17, 0.025), 0.0);
            b.block(v3(0.0, -0.07, -0.06), v3(0.05, 0.07, 0.06), 0.02);
        });
        // Mirror on the windshield.
        let (s, h) = self.windshield[1];
        b.block(
            v3(-s - 0.02, -0.12, h - 0.17),
            v3(-s + 0.01, 0.12, h - 0.10),
            0.01,
        );
        let bucket = |b: &mut Builder, s: f32, y: f32, w: f32, heads: &[f32]| {
            b.set(Mat::Matte, 0x37383c);
            b.within(shift(-s, y, z), |b| {
                pod(b, v3(0.12, 0.0, -0.09), v3(0.3, w, 0.1), 4.0);
                b.within(Affine3A::from_rotation_y(-0.28), |b| {
                    pod(b, v3(-0.2, 0.0, 0.24), v3(0.075, w * 0.95, 0.34), 4.0);
                    for &h in heads {
                        pod(b, v3(-0.21, h, 0.68), v3(0.045, 0.125, 0.085), 3.5);
                    }
                });
            });
        };
        for side in [y, -y] {
            bucket(b, hip, side, 0.25, &[0.0]);
        }
        for &row in &self.rows {
            bucket(b, row, 0.0, half - 0.1, &[-0.36, 0.36]);
        }
        b.sky = 255;
        kit.seat = Some(v3(-hip, y, z));
        kit.reach = hub.x + hip;
    }
}

/// Keeps the part of a lamp mesh on one side.
pub fn half(m: rtd_render::MeshData, side: f32) -> rtd_render::MeshData {
    let mut out = rtd_render::MeshData {
        indices: Vec::new(),
        sections: Vec::new(),
        ..m.clone()
    };
    for s in &m.sections {
        let keep: Vec<u32> = m.indices[s.indices.start as usize..s.indices.end as usize]
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|t| t.iter().map(|&i| m.positions[i as usize].y).sum::<f32>() * side > 0.0)
            .flatten()
            .copied()
            .collect();
        out.triangles(s.material, &keep);
    }
    out
}

/// Fender lip and dark housing around a wheel.
pub fn well(b: &mut Builder, solid: &Solid, s: f32, wheel: f32, r: f32) {
    let n = b.segs(26, 7);
    let from = -0.28;
    let ring: Vec<(Vec3, f32)> = (0..=n)
        .map(|i| {
            let a = from + (PI - 2.0 * from) * i as f32 / n as f32;
            let (sin, cos) = a.sin_cos();
            let (x, z) = (s + r * cos, wheel + r * sin);
            let y = solid
                .hit(v3(x, 2.5, z.max(0.3)), Vec3::NEG_Y)
                .map_or(0.8, |p| p.y);
            (v3(-x, 0.0, z), y)
        })
        .collect();
    b.mirrored(|b| {
        b.sky = 40;
        b.set(Mat::Matte, 0x0b0b0c);
        let inner = ring.iter().map(|r| r.1).fold(f32::INFINITY, f32::min) - 0.34;
        for w in ring.windows(2) {
            let ((p, y0), (q, y1)) = (w[0], w[1]);
            b.quad([p.with_y(y0), q.with_y(y1), q.with_y(inner), p.with_y(inner)]);
        }
        let frame = crate::patch::Flat::new(v3(0.0, inner, 0.0), Vec3::NEG_X, Vec3::Z);
        let disc = Region::polygon(ring.iter().map(|(p, _)| v2(-p.x, p.z)));
        b.sheet(&frame, &disc, 0.0, crate::build::Rim::default());
        b.sky = 255;
    });
}

/// Adds nothing.
pub fn plain(_: &mut Kit, _: &Car, _: &Solid) {}

/// Reflective tape along a rail.
pub fn tape(b: &mut Builder, p: [Vec3; 2], up: Vec3, step: f32) {
    let run = p[1] - p[0];
    let n = (run.length() / step).round().max(1.0) as usize;
    for i in 0..n {
        let c = if i % 2 == 0 { 0xc41a1c } else { 0xe8e8e8 };
        b.set(TAPE, c);
        let (a, e) = (
            p[0] + run * (i as f32 / n as f32),
            p[0] + run * ((i + 1) as f32 / n as f32),
        );
        b.quad([a, e, e + up, a + up]);
    }
}

/// Rounds the sharp corners of a region.
fn round_off(r: &Region, t: f32) -> Region {
    let Some(c) = r.shapes.first().and_then(|s| s.first()) else {
        return r.clone();
    };
    let n = c.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (a, p, b) = (c[(i + n - 1) % n], c[i], c[(i + 1) % n]);
        let (u, v) = (a - p, b - p);
        if (-u).angle_to(v).abs() < 0.5 {
            out.push(p);
            continue;
        }
        let (u, v) = (
            u.normalize() * t.min(u.length() * 0.45),
            v.normalize() * t.min(v.length() * 0.45),
        );
        for k in 0..=4 {
            let f = k as f32 / 4.0;
            out.push((p + u * (1.0 - f)).lerp(p + v * f, f));
        }
    }
    Region::polygon(out)
}
