//! Body panels of one rigid section: sides, ends, and roof, with openings.

use glam::{Affine3A, Vec2, Vec3};

use crate::build::{Builder, rim};
use crate::model::{Body, Section, VehicleModel};
use crate::palette::Mat;
use crate::parts::{Arch, BLACK, Behind, Window, v2, v3};
use crate::patch::{Face, Patch, Roof, Shell, Side};
use crate::region::Region;

/// Which face of a vehicle a layout belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Chart {
    /// `s` back from the front bumper, and height.
    Right,
    Left,
    /// y left of the center line, and height.
    Front,
    Rear,
    /// `s`, and y.
    Roof,
}

impl Chart {
    /// Layout x that a section's `offset` adds.
    pub fn along(self, offset: f32) -> f32 {
        match self {
            Chart::Front | Chart::Rear => 0.0,
            _ => offset,
        }
    }

    /// Layout coordinates as a viewer sees them: to the right, and up.
    pub fn view(self, p: Vec2) -> Vec2 {
        match self {
            Chart::Left | Chart::Front => p,
            Chart::Right | Chart::Rear => v2(-p.x, p.y),
            Chart::Roof => v2(p.x, -p.y),
        }
    }
}

/// A painted or glazed area that carries livery art.
#[derive(Clone, Debug)]
pub struct Area {
    /// Index into `VehicleModel::shells`.
    pub shell: usize,
    /// Node that moves the area, e.g., a luggage door.
    pub node: usize,
    pub chart: Chart,
    /// In the shell's layout coordinates.
    pub region: Region,
    pub glass: bool,
}

/// Arrangement of a whole vehicle's faces in one livery image.
///
/// Faces keep one scale, and lie as a viewer sees them: the left side on top,
/// then the right side, the front beside the rear, and the roof.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sheet {
    pub length: f32,
    /// Side layout x at the center line of the front, and of the rear.
    pub centers: [f32; 2],
    /// Layout height where the sides end and the roof begins.
    pub rim: f32,
    /// Half width of the roof at the rim.
    pub roof: f32,
}

impl Sheet {
    /// Extra space around each face, in meters.
    const MARGIN: f32 = 0.12;
    const BOTTOM: f32 = 0.12;
    /// Half width of the front and rear, with the corners.
    const HALF: f32 = 1.9;
    /// Height of the strip of plain body color along the bottom.
    pub const STRIP: f32 = 0.1;
    /// UV of plain body color.
    pub const BASE: Vec2 = Vec2::new(0.002, 0.998);

    /// `front` and `rear` are the end sections' shells, or one shell twice.
    pub fn new(length: f32, front: &Shell, rear: &Shell) -> Self {
        Self {
            length,
            centers: [front.front(), rear.back() + length - rear.length],
            rim: front.rim(),
            roof: front.half_width - front.side.at(front.eave()) - front.edge.y,
        }
    }

    fn rows(&self) -> f32 {
        self.rim + Self::MARGIN - Self::BOTTOM
    }

    /// Size of the image in meters.
    pub fn size(&self) -> Vec2 {
        v2(
            (self.length + 2.0 * Self::MARGIN).max(4.0 * Self::HALF),
            3.0 * self.rows() + 2.0 * (self.roof + Self::MARGIN) + Self::STRIP,
        )
    }

    /// Rectangle of a face in the image, in meters from the top left, and the
    /// viewer coordinates of the top left corner.
    pub fn face(&self, chart: Chart) -> ([Vec2; 2], Vec2) {
        let row = self.rows();
        let wide = self.length + 2.0 * Self::MARGIN;
        let top = self.rim + Self::MARGIN;
        let (at, size, corner) = match chart {
            Chart::Left => (v2(0.0, 0.0), v2(wide, row), v2(-Self::MARGIN, top)),
            Chart::Right => (
                v2(0.0, row),
                v2(wide, row),
                v2(-self.length - Self::MARGIN, top),
            ),
            Chart::Front | Chart::Rear => {
                let x = if chart == Chart::Front { 0.0 } else { 2.0 };
                (
                    v2(x * Self::HALF, 2.0 * row),
                    v2(2.0 * Self::HALF, row),
                    v2(-Self::HALF, top),
                )
            }
            Chart::Roof => {
                let half = self.roof + Self::MARGIN;
                (
                    v2(0.0, 3.0 * row),
                    v2(wide, 2.0 * half),
                    v2(-Self::MARGIN, half),
                )
            }
        };
        ([at, at + size], corner)
    }

    /// Image point, in meters from the top left, of viewer coordinates.
    pub fn place(&self, chart: Chart, view: Vec2) -> Vec2 {
        let ([at, _], corner) = self.face(chart);
        at + v2(view.x - corner.x, corner.y - view.y)
    }

    pub fn uv(&self, chart: Chart, p: Vec2) -> Vec2 {
        self.place(chart, chart.view(p)) / self.size()
    }

    /// Continues viewer coordinates of `from` around an edge onto `to`: a turn
    /// of 1 or -1, and then a shift.
    pub fn wrap(&self, from: Chart, to: Chart) -> Option<(f32, Vec2)> {
        let [front, back] = self.centers;
        Some(match (from, to) {
            (Chart::Left, Chart::Front) => (1.0, v2(-front, 0.0)),
            (Chart::Right, Chart::Front) => (1.0, v2(front, 0.0)),
            (Chart::Left, Chart::Rear) => (1.0, v2(-back, 0.0)),
            (Chart::Right, Chart::Rear) => (1.0, v2(back, 0.0)),
            (Chart::Front, Chart::Left) => (1.0, v2(front, 0.0)),
            (Chart::Front, Chart::Right) => (1.0, v2(-front, 0.0)),
            (Chart::Rear, Chart::Left) => (1.0, v2(back, 0.0)),
            (Chart::Rear, Chart::Right) => (1.0, v2(-back, 0.0)),
            (Chart::Left, Chart::Roof) => (1.0, v2(0.0, -self.rim - self.roof)),
            (Chart::Right, Chart::Roof) => (-1.0, v2(0.0, self.rim + self.roof)),
            _ => return None,
        })
    }
}

/// One side's openings and panel gaps.
#[derive(Clone, Debug, Default)]
pub struct SideLayout {
    pub windows: Vec<Window>,
    pub doors: Vec<Region>,
    pub arches: Vec<Arch>,
    /// Other holes, e.g., grilles.
    pub cuts: Vec<Region>,
    /// Holes which the wall inside shares, e.g., an oddly shaped window.
    pub panes: Vec<Region>,
    /// Straight gaps between panels.
    pub seams: Vec<[Vec2; 2]>,
}

#[derive(Clone, Debug)]
pub struct Skin {
    pub shell: Shell,
    /// Offset of the section's front from the bus's front bumper.
    pub offset: f32,
    /// Bottom edge as `(s, height)`, front to rear.
    pub skirt: Vec<(f32, f32)>,
    /// `s` at which the side panels meet the end caps.
    pub ends: [f32; 2],
    pub right: SideLayout,
    pub left: SideLayout,
    pub front_cuts: Vec<Region>,
    pub front_seams: Vec<[Vec2; 2]>,
    pub front_bottom: f32,
    pub rear_cuts: Vec<Region>,
    pub rear_seams: Vec<[Vec2; 2]>,
    pub rear_bottom: f32,
    /// Leaves out the front or rear cap, where an articulation joins.
    pub open: [bool; 2],
    /// Extra holes in the roof, in body x and y.
    pub roof_cuts: Vec<Region>,
}

/// Panel gap.
const GAP: f32 = 0.0022;

pub(crate) fn seam(s: &[Vec2; 2], half: f32) -> Region {
    let (a, b) = (s[0].min(s[1]), s[0].max(s[1]));
    let along = if b.x - a.x > b.y - a.y {
        v2(0.0, half)
    } else {
        v2(half, 0.0)
    };
    Region::rect(a - along, b + along)
}

impl Skin {
    pub fn layout(&self, right: bool) -> &SideLayout {
        if right { &self.right } else { &self.left }
    }

    /// Side panel area, before the panel gaps.
    pub fn side_region(&self, right: bool, segments: u32, windows: bool) -> Region {
        let l = self.layout(right);
        let [a, b] = self.ends;
        let mut p: Vec<Vec2> = vec![v2(a, self.skirt_at(a))];
        p.extend(
            self.skirt
                .iter()
                .filter(|q| q.0 > a && q.0 < b)
                .map(|&(s, z)| v2(s, z)),
        );
        p.push(v2(b, self.skirt_at(b)));
        p.push(v2(b, self.shell.rim()));
        p.push(v2(a, self.shell.rim()));
        let mut r = Region::polygon(p);
        let mut holes = Region::default();
        for w in l.windows.iter().filter(|_| windows) {
            // Under the frame, so that the edge stays hidden.
            let g = Window {
                min: w.min + Vec2::splat(0.004),
                max: w.max - Vec2::splat(0.004),
                ..*w
            };
            holes.shapes.extend(g.opening(segments).shapes);
        }
        for d in l.doors.iter().chain(&l.cuts).chain(&l.panes) {
            holes.shapes.extend(d.shapes.clone());
        }
        for a in &l.arches {
            holes.shapes.extend(a.region(segments * 4).shapes);
        }
        r = r.minus(&holes);
        r
    }

    pub fn skirt_at(&self, s: f32) -> f32 {
        let k = &self.skirt;
        if s <= k[0].0 {
            return k[0].1;
        }
        for w in k.windows(2) {
            if s <= w[1].0 {
                let t = (s - w[0].0) / (w[1].0 - w[0].0).max(1e-6);
                return w[0].1 + (w[1].1 - w[0].1) * t;
            }
        }
        k[k.len() - 1].1
    }

    fn end_region(&self, front: bool) -> Region {
        let f = Face {
            shell: &self.shell,
            front,
        };
        let x = f.from_side(self.ends[if front { 0 } else { 1 }]);
        let (bottom, cuts) = if front {
            (self.front_bottom, &self.front_cuts)
        } else {
            (self.rear_bottom, &self.rear_cuts)
        };
        let mut r = Region::rect(v2(-x, bottom), v2(x, self.shell.rim()));
        let mut holes = Region::default();
        for c in cuts {
            holes.shapes.extend(c.shapes.clone());
        }
        r = r.minus(&holes);
        r
    }

    /// Tells the livery painter about the panels and windows on `node`.
    pub fn declare(&self, m: &mut VehicleModel, node: usize) {
        let shell = m.shells.len();
        m.shells.push(Section {
            node,
            body: Body::Bus(self.shell.clone()),
            offset: self.offset,
        });
        let mut add = |chart, region: Region, glass| {
            m.areas.push(Area {
                shell,
                node,
                chart,
                region,
                glass,
            });
        };
        for (right, chart) in [(true, Chart::Right), (false, Chart::Left)] {
            add(chart, self.side_region(right, 6, true), false);
            for w in &self.layout(right).windows {
                add(chart, w.glass(4), true);
            }
        }
        for (front, chart) in [(true, Chart::Front), (false, Chart::Rear)] {
            if !self.open[if front { 0 } else { 1 }] {
                add(chart, self.end_region(front), false);
            }
        }
        let mut roof = Region::polygon(self.shell.roof_outline(16));
        for c in &self.roof_cuts {
            roof = roof.minus(c);
        }
        add(Chart::Roof, roof.map(|p| v2(-p.x, p.y)), false);
    }

    /// Builds the painted panels.
    pub fn paint(&self, b: &mut Builder) {
        b.offset = self.offset;
        let segs = b.segs(6, 1);
        let gaps = b.detail > 0.45;
        let bevel = if b.detail > 0.6 {
            rim(0.0025, 0.012)
        } else {
            rim(0.0, if gaps { 0.012 } else { 0.0 })
        };
        let finish = |b: &mut Builder, p: &dyn Patch, r: Region, seams: &[[Vec2; 2]]| {
            b.set(Mat::Paint, 0xffffff);
            if !gaps || seams.is_empty() {
                b.sheet(p, &r, 0.0, bevel);
                return;
            }
            let mut cuts = Region::default();
            let mut backs = Region::default();
            for s in seams {
                cuts.shapes.extend(seam(s, GAP + bevel.bevel).shapes);
                backs.shapes.extend(seam(s, 0.014).shapes);
            }
            b.sheet(p, &r.minus(&cuts), 0.0, bevel);
            b.set(Mat::Matte, 0x0d0d0e);
            b.sheet(p, &r.intersect(&backs), -0.009, rim(0.0, 0.0));
        };
        for right in [true, false] {
            let p = self.shell.side_patch(right);
            finish(
                b,
                &p,
                self.side_region(right, segs, b.detail > 0.2),
                &self.layout(right).seams,
            );
        }
        if !self.open[0] {
            finish(
                b,
                &self.shell.front_patch(),
                self.end_region(true),
                &self.front_seams,
            );
        }
        if !self.open[1] {
            finish(
                b,
                &self.shell.rear_patch(),
                self.end_region(false),
                &self.rear_seams,
            );
        }
        self.roof(b);
    }

    fn roof(&self, b: &mut Builder) {
        b.set(Mat::Paint, 0xffffff);
        let l = self.shell.length;
        let mut outline = self.shell.roof_outline((b.detail * 64.0) as usize);
        for p in &mut outline {
            if self.open[0] {
                p.x = p.x.min(-self.ends[0]);
            }
            if self.open[1] {
                p.x = p.x.max(-self.ends[1]);
            }
        }
        debug_assert!(outline.iter().all(|p| p.x <= 0.0 && p.x >= -l));
        let mut r = Region::polygon(outline);
        for c in &self.roof_cuts {
            r = r.minus(c);
        }
        b.sheet(&Roof(&self.shell), &r, 0.0, rim(0.0, 0.0));
    }

    /// Windows and wheel arches of both sides.
    pub fn trim(&self, b: &mut Builder, lip: [f32; 2]) {
        for right in [true, false] {
            let p = self.shell.side_patch(right);
            let l = self.layout(right);
            for w in &l.windows {
                w.build(b, &p);
            }
            for a in &l.arches {
                if b.detail > 0.2 {
                    a.lip(b, &p, lip[0], lip[1]);
                    a.well(
                        b,
                        self.shell.half_width,
                        if right { -1.0 } else { 1.0 },
                        0.62,
                    );
                }
            }
        }
    }

    /// Inside faces of the walls between `floor` heights, with window
    /// openings.  `split` separates the lower panels from the upper wall.
    #[allow(clippy::too_many_arguments)]
    pub fn lining(
        &self,
        b: &mut Builder,
        thick: f32,
        s: [f32; 2],
        floor: f32,
        split: f32,
        top: f32,
        colors: [(Mat, u32); 2],
    ) {
        let segs = b.segs(5, 1);
        for right in [true, false] {
            let p = self.shell.side_patch(right);
            let l = self.layout(right);
            let mut holes = Region::default();
            for w in &l.windows {
                holes.shapes.extend(w.glass(segs).shapes);
            }
            for d in l.doors.iter().chain(&l.panes) {
                holes.shapes.extend(d.shapes.clone());
            }
            for (z0, z1, (mat, color)) in [(floor, split, colors[0]), (split, top, colors[1])] {
                let r = Region::rect(v2(s[0], z0), v2(s[1], z1)).minus(&holes);
                b.set(mat, color);
                b.lining(&p, &r, -thick);
            }
            for w in &l.windows {
                w.trim(b, &p, thick);
            }
            // Trim strip on the joint.
            if b.detail > 0.6 && colors[0] != colors[1] {
                b.set(Mat::Satin, 0xc9c9c5);
                let strip = Region::rect(v2(s[0], split - 0.012), v2(s[1], split + 0.012));
                b.sheet(
                    &Behind(&p, thick),
                    &strip.minus(&holes),
                    0.005,
                    rim(0.002, 0.005),
                );
            }
        }
    }
}

/// Black drip rail along both sides.
pub fn drip_rail(b: &mut Builder, shell: &Shell, z: f32, s: [f32; 2], height: f32) {
    b.set(Mat::Satin, BLACK);
    for right in [true, false] {
        let p: Side = shell.side_patch(right);
        b.sheet(
            &p,
            &Region::rect(v2(s[0], z - height * 0.5), v2(s[1], z + height * 0.5)),
            0.006,
            rim(0.003, 0.006),
        );
    }
}

/// Dark pan that hides the space below the floor.
pub fn underbody(b: &mut Builder, half: f32, s: [f32; 2], z: [f32; 2], wells: &[(f32, f32)]) {
    b.set(Mat::Matte, 0x131313);
    let mut at = s[0];
    let span = |b: &mut Builder, a: f32, c: f32, h: f32| {
        if c - a > 0.02 {
            b.block(v3(-c, -h, z[0]), v3(-a, h, z[1]), 0.0);
        }
    };
    for &(c, w) in wells {
        span(b, at, c - w, half);
        span(b, c - w, c + w, half - 0.62);
        at = c + w;
    }
    span(b, at, s[1], half);
}

pub fn section(offset: f32) -> Affine3A {
    Affine3A::from_translation(Vec3::new(-offset, 0.0, 0.0))
}
