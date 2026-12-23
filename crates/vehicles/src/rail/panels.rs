//! Painted panels, window openings, and wall linings around a [`Hull`].

use glam::Vec2;

use super::hull::{Hull, Top};
use crate::build::{Builder, rim};
use crate::model::{Body, Section, VehicleModel};
use crate::palette::Mat;
use crate::parts::{Behind, Window, v2};
use crate::patch::Patch;
use crate::region::Region;
use crate::skin::{Area, Chart, SideLayout, seam};

#[derive(Clone, Debug)]
pub struct Shell {
    pub hull: Hull,
    /// Bottom edge as `(s, z)`, front to rear.
    pub skirt: Vec<(f32, f32)>,
    pub right: SideLayout,
    pub left: SideLayout,
    pub front_cuts: Vec<Region>,
    pub front_seams: Vec<[Vec2; 2]>,
    pub front_bottom: f32,
    pub roof_cuts: Vec<Region>,
}

/// Half the width of a gap between panels.
const GAP: f32 = 0.0022;

impl Shell {
    pub fn layout(&self, right: bool) -> &SideLayout {
        if right { &self.right } else { &self.left }
    }

    /// Heights at which the slanted edge between the front and the sides
    /// needs a vertex.
    fn slant(&self, from: f32) -> impl Iterator<Item = f32> + use<> {
        let (eave, rim) = (self.hull.eave, self.hull.rim());
        (0..=8)
            .map(move |i| from + (eave - from) * i as f32 / 8.0)
            .chain([rim])
    }

    pub fn side_region(&self, right: bool, segments: u32, windows: bool) -> Region {
        let l = self.layout(right);
        let h = &self.hull;
        let start = self.skirt[0].1;
        let mut p: Vec<Vec2> = self.slant(start).map(|z| v2(h.corner(z).x, z)).collect();
        p.reverse();
        p.extend(self.skirt[1..].iter().map(|&(s, z)| v2(s, z)));
        p.push(v2(h.tail, h.rim()));
        let mut holes = Region::default();
        for w in l.windows.iter().filter(|_| windows) {
            let e = Vec2::splat(0.004);
            let g = Window {
                min: w.min + e,
                max: w.max - e,
                ..*w
            };
            holes.shapes.extend(g.opening(segments).shapes);
        }
        for d in l.doors.iter().chain(&l.cuts).chain(&l.panes) {
            holes.shapes.extend(d.shapes.clone());
        }
        Region::polygon(p).minus(&holes)
    }

    pub fn front_region(&self) -> Region {
        let edge: Vec<Vec2> = self
            .slant(self.front_bottom)
            .map(|z| v2(self.hull.corner(z).y, z))
            .collect();
        let mirror = edge.iter().rev().map(|p| v2(-p.x, p.y));
        let mut r = Region::polygon(edge.iter().copied().chain(mirror));
        for c in &self.front_cuts {
            r = r.minus(c);
        }
        r
    }

    /// Tells the livery painter about the panels and windows on `node`.
    pub fn declare(&self, m: &mut VehicleModel, node: usize) {
        let shell = m.shells.len();
        m.shells.push(Section {
            node,
            body: Body::Rail(self.hull.clone()),
            offset: 0.0,
        });
        let mut add = |home, region: Region, glass| {
            m.areas.push(Area {
                shell,
                node,
                chart: self.hull.livery(home, Vec2::ZERO).0,
                region: region.map(|p| self.hull.livery(home, p).1),
                glass,
            });
        };
        add(Chart::Front, self.front_region(), false);
        for (right, chart) in [(true, Chart::Right), (false, Chart::Left)] {
            add(chart, self.side_region(right, 6, true), false);
            for w in &self.layout(right).windows {
                add(chart, w.glass(4), true);
            }
        }
        // Up to the equipment behind the cab.
        let half = self.hull.half_width - 0.3;
        add(
            Chart::Roof,
            Region::rect(v2(1.0, -half), v2(6.2, half)),
            false,
        );
    }

    pub fn paint(&self, b: &mut Builder) {
        let segs = b.segs(6, 1);
        let holes = b.detail > 0.2;
        for right in [true, false] {
            let r = self.side_region(right, segs, holes);
            self.panel(b, &self.hull.wall(right), r, &self.layout(right).seams);
        }
        let front = self.front_region();
        self.panel(b, &self.hull.mask(), front, &self.front_seams);
        let segs = b.segs(8, 2);
        let mut roof = Region::polygon(self.hull.roof_outline(segs));
        if holes {
            for c in &self.roof_cuts {
                roof = roof.minus(c);
            }
        }
        b.set(Mat::Paint, 0xffffff);
        b.sheet(&Top(&self.hull), &roof, 0.0, rim(0.0, 0.0));
    }

    fn panel(&self, b: &mut Builder, p: &dyn Patch, r: Region, seams: &[[Vec2; 2]]) {
        let gaps = b.detail > 0.45;
        let bevel = if b.detail > 0.6 {
            rim(0.0025, 0.012)
        } else {
            rim(0.0, if gaps { 0.012 } else { 0.0 })
        };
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
    }

    pub fn windows(&self, b: &mut Builder) {
        for right in [true, false] {
            let p = self.hull.wall(right);
            for w in &self.layout(right).windows {
                w.build(b, &p);
            }
        }
    }

    /// Inside faces of the walls between `s` limits, `thick` inside the
    /// skin.  Each band ends at a height and has a material.
    pub fn lining(
        &self,
        b: &mut Builder,
        thick: f32,
        s: [f32; 2],
        floor: f32,
        bands: &[(f32, Mat, u32)],
    ) {
        let segs = b.segs(5, 1);
        for right in [true, false] {
            let p = self.hull.wall(right);
            let l = self.layout(right);
            let mut holes = Region::default();
            for w in &l.windows {
                holes.shapes.extend(w.glass(segs).shapes);
            }
            for d in &l.doors {
                holes.shapes.extend(d.shapes.clone());
            }
            let mut z = floor;
            for &(top, mat, color) in bands {
                b.set(mat, color);
                let r = Region::rect(v2(s[0], z), v2(s[1], top)).minus(&holes);
                b.lining(&p, &r, -thick);
                z = top;
            }
            for w in &l.windows {
                if w.min.x < s[0] || w.max.x > s[1] {
                    continue;
                }
                if b.detail > 0.35 {
                    w.trim(b, &p, thick);
                }
            }
        }
    }

    /// The inner face of a wall.
    pub fn inside<'a>(&self, wall: &'a dyn Patch, thick: f32) -> Behind<'a> {
        Behind(wall, thick)
    }
}
