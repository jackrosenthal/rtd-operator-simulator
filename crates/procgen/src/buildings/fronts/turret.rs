//! Round bays with windows, on the corner of a building.

use std::f32::consts::{PI, TAU};

use glam::Vec2;
use serde::Deserialize;

use super::{Along, Elevation, Finish, Tone};
use crate::facades::Detail;
use crate::kit::{Builder, Frame, skip};
use crate::palette::Glass;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Turret {
    at: Along,
    /// Distance of the axis from the wall.
    out: f32,
    r: f32,
    v: [f32; 2],
    finish: Finish,
    /// Bottom and top of the windows.
    glass: [f32; 2],
    frame: Tone,
    roof: Finish,
    /// Radius of the roof, and height above the walls, from the eaves up.
    cap: Vec<(f32, f32)>,
}

impl Elevation<'_> {
    pub fn turret(&self, b: &mut Builder, s: &Turret) {
        const PANES: u32 = 10;
        let p = self.c.palette;
        let sides = if self.d == Detail::Far { 10 } else { 20 };
        let [low, high] = s.v;
        let half = s.r * (PI / PANES as f32).sin() - 0.07;
        for u in s.at.centers(self.len) {
            let axis = self.f.at(u, 0.0, s.out);
            let walls = [
                (0.25 * s.r, low - 0.7 * s.r),
                (0.75 * s.r, low - 0.4 * s.r),
                (s.r + 0.08, low),
                (s.r + 0.08, low + 0.12),
                (s.r, low + 0.12),
                (s.r, high),
            ];
            b.lathe(self.skin(s.finish), axis, &walls, sides);
            let top = axis + self.f.up * high;
            b.lathe(self.skin(s.roof), top, &s.cap, sides);
            let ahead = self.f.n.y.atan2(self.f.n.x);
            for i in 0..PANES {
                let f = Frame::facing(axis, ahead + TAU * i as f32 / PANES as f32);
                let cells = [Vec2::new(2.0 * half, 3.0), Vec2::new(-half, s.glass[0])];
                let r = [-half, half, s.glass[0], s.glass[1]];
                p.panes(b, &f, Glass::Office, r, s.r + 0.03, cells);
                if !self.near() {
                    continue;
                }
                let bar = self.paint(s.frame);
                let mid = (s.glass[0] + s.glass[1]) / 2.0;
                for v in [s.glass[0], mid, s.glass[1]] {
                    let (v0, v1) = (v - 0.04, v + 0.04);
                    b.bar(bar, &f, -half, half, v0, v1, s.r, s.r + 0.07, skip::BACK);
                }
            }
        }
    }
}
