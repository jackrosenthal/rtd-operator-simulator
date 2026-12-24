//! Draws a photo and our map on one sheet.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use anyhow::{Context, Result};
use glam::{DMat2, DVec2};
use rayon::prelude::*;
use rstar::{RTree, primitives::GeomWithData, primitives::Rectangle};
use rtd_core::geo::TileId;
use rtd_core::network::{Mode, Network};
use rtd_core::pack;
use rtd_core::world::*;
use rtd_world::surface::ribbon::Drift;
use tiny_skia::{
    Color, FillRule, Paint, PathBuilder, Pixmap, PremultipliedColorU8, Stroke, Transform,
};

use super::Overlay;
use super::source::Photo;
use crate::geom;
use crate::pavement::Shapes;

/// A place on the ground, seen from above.
#[derive(Clone, Copy)]
pub struct View {
    pub center: DVec2,
    /// Meters across and down.
    pub size: DVec2,
    pub scale: f64,
    /// World direction of the sheet's right side, in radians from east.
    pub angle: f64,
}

impl View {
    fn axes(&self) -> DMat2 {
        let x = DVec2::from_angle(self.angle);
        DMat2::from_cols(x, -x.perp())
    }

    pub fn pixels(&self) -> (u32, u32) {
        let p = (self.size * self.scale).round();
        (p.x as u32, p.y as u32)
    }

    pub fn world(&self, px: DVec2) -> DVec2 {
        self.center + self.axes() * (px / self.scale - self.size / 2.0)
    }

    fn px(&self, p: DVec2) -> DVec2 {
        (self.axes().transpose() * (p - self.center) + self.size / 2.0) * self.scale
    }

    pub fn corners(&self) -> [DVec2; 4] {
        let s = self.size * self.scale;
        [DVec2::ZERO, DVec2::new(s.x, 0.0), DVec2::new(0.0, s.y), s].map(|p| self.world(p))
    }

    fn radius(&self) -> f64 {
        self.size.length() / 2.0
    }
}

pub struct Sheet {
    pub map: Pixmap,
    view: View,
}

impl Sheet {
    /// `shift` leads from a place on our map to the same place in the photo.
    pub fn new(view: View, photo: &Photo, shift: DVec2) -> Result<Self> {
        let (w, h) = view.pixels();
        let mut map = Pixmap::new(w, h).context("bad sheet size")?;
        // The projections differ by a plain affine map over a sheet.
        let [a, b, c, _] = view.corners().map(|p| photo.pixel(p + shift));
        let (right, down) = ((b - a) / w as f64, (c - a) / h as f64);
        let n = (right.length().round() as i32).clamp(1, 8);
        map.pixels_mut()
            .par_chunks_mut(w as usize)
            .enumerate()
            .for_each(|(y, row)| {
                for (x, out) in row.iter_mut().enumerate() {
                    let mut sum = [0.0f32; 3];
                    let mut hits = 0.0;
                    for (i, j) in (0..n).flat_map(|i| (0..n).map(move |j| (i, j))) {
                        let at = |k: i32, v: usize| v as f64 + (k as f64 + 0.5) / n as f64;
                        let q = a + right * at(i, x) + down * at(j, y);
                        if let Some(v) = photo.sample(q) {
                            sum = std::array::from_fn(|k| sum[k] + v[k]);
                            hits += 1.0;
                        }
                    }
                    let v = sum.map(|s| (s / f32::max(hits, 1.0)) as u8);
                    *out = PremultipliedColorU8::from_rgba(v[0], v[1], v[2], 255).unwrap();
                }
            });
        Ok(Self { map, view })
    }

    fn path(&self, pts: &[DVec2], close: bool) -> Option<tiny_skia::Path> {
        let mut b = PathBuilder::new();
        for (i, p) in pts.iter().enumerate() {
            let p = self.view.px(*p).as_vec2();
            if i == 0 {
                b.move_to(p.x, p.y);
            } else {
                b.line_to(p.x, p.y);
            }
        }
        if close {
            b.close();
        }
        b.finish()
    }

    /// Strokes a line of `width` pixels.
    fn line(&mut self, pts: &[DVec2], width: f32, rgb: u32, alpha: u8, close: bool) {
        if let Some(p) = self.path(pts, close) {
            let stroke = Stroke {
                width,
                ..Default::default()
            };
            self.map
                .stroke_path(&p, &paint(rgb, alpha), &stroke, Transform::identity(), None);
        }
    }

    fn dot(&mut self, p: DVec2, radius: f32, rgb: u32) {
        let p = self.view.px(p).as_vec2();
        if let Some(c) = PathBuilder::from_circle(p.x, p.y, radius) {
            self.map.fill_path(
                &c,
                &paint(rgb, 255),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    fn label(&mut self, p: DVec2, text: &str, size: f32, rgb: u32) {
        let p = self.view.px(p).as_vec2();
        write(&mut self.map, p.x + 4.0, p.y - size, text, size, rgb);
    }

    pub fn overlay(&mut self, map: &Map, layers: &[Overlay]) {
        let on = |o| layers.contains(&o);
        let reach = self.view.radius();
        let middle = self.view.center;
        if on(Overlay::Pavement) {
            for (rings, median) in map.pavement.near(middle, reach) {
                for r in rings {
                    self.line(r, 2.0, if median { 0xFF8C00 } else { 0x00E5FF }, 255, true);
                }
            }
        }
        if on(Overlay::Buildings) || on(Overlay::Trees) {
            for t in map.tiles(middle, reach) {
                for b in t.buildings.iter().filter(|_| on(Overlay::Buildings)) {
                    let ring: Vec<DVec2> = b.footprint.outer.iter().map(|p| flat2(*p)).collect();
                    self.line(&ring, 1.5, 0xFFB000, 230, true);
                }
                for p in t.props.iter().filter(|_| on(Overlay::Trees)) {
                    if let PropKind::Tree { height, .. } = p.kind {
                        let c = DVec2::new(p.pos[0].into(), p.pos[1].into());
                        let ring: Vec<DVec2> = (0..12)
                            .map(|k| {
                                c + DVec2::from_angle(k as f64 * std::f64::consts::FRAC_PI_6)
                                    * height as f64
                                    * 0.25
                            })
                            .collect();
                        self.line(&ring, 1.0, 0x60FF60, 220, true);
                    }
                }
            }
        }
        if on(Overlay::Lanes) {
            for &i in &map.edges_near(middle, reach) {
                self.road(map, i, on(Overlay::Ids));
            }
        }
        if on(Overlay::Tracks) {
            for e in &map.rails.edges {
                let p = flat(&e.points);
                if !p
                    .windows(2)
                    .any(|w| geom::seg_dist(middle, w[0], w[1]).0 < reach)
                {
                    continue;
                }
                let alpha = if e.tunnel { 90 } else { 255 };
                for side in [-0.7175, 0.7175] {
                    self.line(&offset(&p, side), 1.2, 0xFF3030, alpha, false);
                }
            }
        }
        if on(Overlay::Paths) {
            for (path, mode) in &map.paths {
                if path
                    .windows(2)
                    .any(|w| geom::seg_dist(middle, w[0], w[1]).0 < reach)
                {
                    let rgb = if *mode == Mode::Bus {
                        0x4080FF
                    } else {
                        0xFF80C0
                    };
                    self.line(path, 1.5, rgb, 255, false);
                }
            }
        }
        if on(Overlay::Stops) {
            for s in map.net.stops.iter().filter(|s| !s.is_station) {
                let p = DVec2::new(s.pos[0].into(), s.pos[1].into());
                if p.distance(middle) < reach + 60.0 {
                    self.dot(p, 4.0, 0xFF00FF);
                    let gate = s
                        .gate
                        .as_ref()
                        .map_or(String::new(), |g| format!(" gate {g}"));
                    self.label(p, &format!("{}{gate}", s.id), 15.0, 0xFFC0FF);
                }
            }
        }
    }

    fn road(&mut self, map: &Map, i: u32, ids: bool) {
        let e = &map.roads.edges[i as usize];
        let p = flat(&e.points);
        let alpha = if e.tunnel { 110 } else { 255 };
        if e.class > RoadClass::Busway {
            self.line(&p, 1.0, 0xC0C0C0, 110, false);
            return;
        }
        let half = f64::from(e.width()) / 2.0;
        let cum = geom::cumulative(&p);
        let total = cum[cum.len() - 1];
        // Lanes swing near the ends, as the game draws them.
        let drift = Drift::new(&map.roads, EdgeIx(i));
        let beside = |by: &dyn Fn(f64) -> f64| {
            if drift.widest().is_none() {
                return offset(&p, by(0.0));
            }
            let n = (total / 2.0).ceil().max(1.0) as usize;
            let mut stops: Vec<f64> = (0..=n).map(|k| total * k as f64 / n as f64).collect();
            stops.extend(&cum);
            stops.sort_by(f64::total_cmp);
            let at = |s| {
                let (q, d) = geom::point_at(&p, &cum, s);
                q - geom::left(d) * by(s)
            };
            stops.into_iter().map(at).collect()
        };
        let last = e.lanes.len() - 1;
        self.line(
            &beside(&|s| drift.lane(0, s) - half),
            1.6,
            0xFFFFFF,
            alpha,
            false,
        );
        self.line(
            &beside(&|s| drift.lane(last, s) + half),
            1.6,
            0xFFFFFF,
            alpha,
            false,
        );
        for (k, l) in e.lanes.iter().enumerate() {
            let middle = f64::from(e.lane_offset(k));
            if k > 0 {
                let same = e.lanes[k - 1].forward == l.forward;
                let rgb = if same { 0xFFFFFF } else { 0xFFE000 };
                let q = beside(&|s| middle + drift.lane(k, s) - f64::from(l.width) / 2.0);
                self.line(&q, 1.0, rgb, alpha / 5 * 4, false);
            }
            let rgb = match l.kind {
                LaneKind::Drive => 0x40FF40,
                LaneKind::Bus => 0xFF4040,
                LaneKind::Bike => 0x00FFC0,
                LaneKind::Parking => 0x4090FF,
                LaneKind::CenterTurn => 0xFFE000,
                LaneKind::Express => 0xC080FF,
                LaneKind::Shoulder => 0xA0A0A0,
                LaneKind::Median => 0xFF8C00,
            };
            let moving = matches!(l.kind, LaneKind::Drive | LaneKind::Bus | LaneKind::Express);
            let line = beside(&|s| middle + drift.lane(k, s));
            if !moving {
                self.line(&line, 1.0, rgb, 170, false);
                continue;
            }
            // Arrows along the lane, and its turns at the far end.
            let along = |s: f64| {
                let (q, d) = geom::point_at(&p, &cum, s);
                let q = q - geom::left(d) * (middle + drift.lane(k, s));
                (q, if l.forward { d } else { -d })
            };
            let n = (total / 30.0).floor() as usize;
            for s in (0..n).map(|k| (k as f64 + 0.5) * total / n as f64) {
                let (q, d) = along(s);
                let side = geom::left(d);
                self.line(
                    &[q - d - side * 0.6, q, q - d + side * 0.6],
                    1.6,
                    rgb,
                    255,
                    false,
                );
            }
            if l.turns != 0 && total > 6.0 {
                let (q, d) = along(if l.forward { total - 4.0 } else { 4.0 });
                for (bit, dir) in [
                    (TURN_LEFT, geom::left(d)),
                    (TURN_THROUGH, d),
                    (TURN_RIGHT, -geom::left(d)),
                ] {
                    if l.turns & bit != 0 {
                        self.line(&[q - d * 2.0, q, q + dir * 1.4], 1.8, rgb, 255, false);
                    }
                }
            }
        }
        // The joint to the next edge, where the lanes may change.
        if total > 3.0 {
            for (s, c) in [(0.0, e.control_from), (total, e.control_to)] {
                let (q, d) = geom::point_at(&p, &cum, s);
                let side = geom::left(d) * half;
                let rgb = if c == Control::None {
                    0x808080
                } else {
                    0xFF2020
                };
                self.line(&[q - side, q + side], 1.0, rgb, 200, false);
            }
        }
        if ids && total > 12.0 {
            let (q, _) = geom::point_at(&p, &cum, total / 2.0);
            if q.distance(self.view.center) < self.view.radius() {
                self.label(q, &i.to_string(), 13.0, 0xFFFF80);
            }
        }
    }

    /// Adds a scale bar, a north arrow, and a caption.
    pub fn finish(&mut self, caption: &str) {
        let (w, h) = (self.map.width() as f32, self.map.height() as f32);
        let bar = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0]
            .into_iter()
            .rfind(|m| m * self.view.scale < f64::from(w) / 4.0)
            .unwrap_or(1.0);
        let mut rect = |x: f32, y: f32, w: f32, h: f32, rgb: u32, alpha: u8| {
            if let Some(r) = tiny_skia::Rect::from_xywh(x, y, w, h) {
                self.map
                    .fill_rect(r, &paint(rgb, alpha), Transform::identity(), None);
            }
        };
        rect(0.0, h - 24.0, w, 24.0, 0x000000, 170);
        let long = (bar * self.view.scale) as f32;
        rect(10.0, h - 10.0, long, 4.0, 0xFFFFFF, 255);
        write(
            &mut self.map,
            14.0 + long,
            h - 21.0,
            &format!("{bar} m"),
            16.0,
            0xFFFFFF,
        );
        write(
            &mut self.map,
            80.0 + long,
            h - 21.0,
            caption,
            16.0,
            0xFFFFFF,
        );
        let north = DVec2::from_angle(self.view.angle + std::f64::consts::FRAC_PI_2);
        let d = glam::Vec2::new(north.x as f32, -north.y as f32);
        // North on the sheet: up when the sheet is not turned.
        let up = glam::Vec2::new(-d.x, d.y);
        let c = glam::Vec2::new(w - 26.0, 30.0);
        let (tip, side) = (c + up * 18.0, up.perp() * 6.0);
        let mut b = PathBuilder::new();
        b.move_to(tip.x, tip.y);
        for q in [c - up * 12.0 + side, c - up * 12.0 - side] {
            b.line_to(q.x, q.y);
        }
        b.close();
        if let Some(p) = b.finish() {
            let id = Transform::identity();
            self.map
                .fill_path(&p, &paint(0xFFFFFF, 255), FillRule::Winding, id, None);
            self.map
                .stroke_path(&p, &paint(0, 255), &Stroke::default(), id, None);
        }
        write(&mut self.map, c.x - 5.0, c.y - 8.0, "N", 15.0, 0xD00000);
    }
}

fn paint(rgb: u32, alpha: u8) -> Paint<'static> {
    let [_, r, g, b] = rgb.to_be_bytes();
    let mut p = Paint::default();
    p.set_color(Color::from_rgba8(r, g, b, alpha));
    p.anti_alias = true;
    p
}

fn write(map: &mut Pixmap, x: f32, y: f32, text: &str, size: f32, rgb: u32) {
    let font = FontRef::try_from_slice(include_bytes!(
        "../../../../assets/fonts/Barlow-SemiBold.ttf"
    ))
    .expect("bundled font");
    let scaled = font.as_scaled(PxScale::from(size));
    let [_, r, g, b] = rgb.to_be_bytes();
    let (w, h) = (map.width() as i32, map.height() as i32);
    // A dark rim keeps text legible over a photo.
    for (dx, dy, ink) in [
        (-1, 0, [0; 3]),
        (1, 0, [0; 3]),
        (0, 1, [0; 3]),
        (0, -1, [0; 3]),
        (0, 0, [r, g, b]),
    ] {
        let mut pen = x;
        for ch in text.chars() {
            let mut glyph = scaled.scaled_glyph(ch);
            glyph.position = ab_glyph::point(pen, y + scaled.ascent());
            pen += scaled.h_advance(glyph.id);
            let Some(o) = font.outline_glyph(glyph) else {
                continue;
            };
            let corner = o.px_bounds().min;
            o.draw(|gx, gy, cover| {
                let (px, py) = (
                    corner.x as i32 + gx as i32 + dx,
                    corner.y as i32 + gy as i32 + dy,
                );
                if px < 0 || py < 0 || px >= w || py >= h {
                    return;
                }
                let p = &mut map.pixels_mut()[(py * w + px) as usize];
                let cover = cover.clamp(0.0, 1.0);
                let mix =
                    |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * cover) as u8;
                let v = PremultipliedColorU8::from_rgba(
                    mix(p.red(), ink[0]),
                    mix(p.green(), ink[1]),
                    mix(p.blue(), ink[2]),
                    255,
                );
                *p = v.unwrap();
            });
        }
    }
}

fn flat(p: &[[f32; 3]]) -> Vec<DVec2> {
    p.iter()
        .map(|q| DVec2::new(q[0].into(), q[1].into()))
        .collect()
}

fn flat2(p: [f32; 2]) -> DVec2 {
    DVec2::new(p[0].into(), p[1].into())
}

/// Moves a line to its right.
fn offset(p: &[DVec2], by: f64) -> Vec<DVec2> {
    (0..p.len())
        .map(|i| {
            let d = p[(i + 1).min(p.len() - 1)] - p[i.saturating_sub(1)];
            p[i] - geom::left(d.normalize_or_zero()) * by
        })
        .collect()
}

type Boxed = GeomWithData<Rectangle<[f64; 2]>, u32>;

fn boxed(i: usize, p: impl Iterator<Item = DVec2>) -> Boxed {
    let (lo, hi) = geom::bounds(p);
    GeomWithData::new(
        Rectangle::from_corners(lo.to_array(), hi.to_array()),
        i as u32,
    )
}

#[derive(Default)]
pub struct Pavement {
    shapes: Shapes,
    index: RTree<Boxed>,
}

impl Pavement {
    pub fn new(shapes: Shapes) -> Self {
        let boxes = shapes
            .iter()
            .enumerate()
            .map(|(i, s)| boxed(i, s.0[0].iter().copied()))
            .collect();
        Self {
            shapes,
            index: RTree::bulk_load(boxes),
        }
    }

    pub fn near(&self, p: DVec2, r: f64) -> impl Iterator<Item = (&Vec<Vec<DVec2>>, bool)> {
        self.index
            .locate_in_envelope_intersecting(geom::around(p, r))
            .map(|b| &self.shapes[b.data as usize])
            .map(|s| (&s.0, s.1))
    }
}

/// Our map, from the packs.
pub struct Map {
    data: std::path::PathBuf,
    pub net: Network,
    pub roads: RoadGraph,
    rails: RailGraph,
    paths: Vec<(Vec<DVec2>, Mode)>,
    index: RTree<Boxed>,
    pub pavement: Pavement,
}

impl Map {
    pub fn load(data: &std::path::Path) -> Result<Self> {
        let net: Network = pack::load(&data.join("pack/network.bin"))?;
        let roads: RoadGraph = pack::load(&data.join("pack/roads.bin"))?;
        let mut modes = vec![Mode::Bus; net.shapes.len()];
        for p in &net.patterns {
            modes[p.shape.ix()] = net.routes[p.route.ix()].mode;
        }
        let index = RTree::bulk_load(
            roads
                .edges
                .iter()
                .enumerate()
                .map(|(i, e)| boxed(i, flat(&e.points).into_iter()))
                .collect(),
        );
        Ok(Self {
            data: data.to_owned(),
            rails: pack::load(&data.join("pack/rails.bin"))?,
            paths: net
                .shapes
                .iter()
                .map(|s| flat(&s.path))
                .zip(modes)
                .collect(),
            net,
            roads,
            index,
            pavement: Pavement::default(),
        })
    }

    /// Edges in drawing order.
    fn edges_near(&self, p: DVec2, r: f64) -> Vec<u32> {
        let mut v: Vec<u32> = self
            .index
            .locate_in_envelope_intersecting(geom::around(p, r))
            .map(|b| b.data)
            .collect();
        v.sort_by_key(|&i| {
            let e = &self.roads.edges[i as usize];
            (e.layer, std::cmp::Reverse(e.class), i)
        });
        v
    }

    fn tiles(&self, p: DVec2, r: f64) -> Vec<Tile> {
        let (lo, hi) = (TileId::containing(p - r), TileId::containing(p + r));
        (lo.x..=hi.x)
            .flat_map(|x| (lo.y..=hi.y).map(move |y| TileId { x, y }))
            .filter_map(|id| pack::load(&pack::tile_path(&self.data, id)).ok())
            .collect()
    }
}
