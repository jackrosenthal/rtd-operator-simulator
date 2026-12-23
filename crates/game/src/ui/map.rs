use egui::{Color32, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, pos2};
use rtd_core::network::{Mode, Network, Pattern};

use super::theme::{self, INK, MUTED};

/// A trip's path and stops, drawn north up.
pub struct RouteMap {
    path: Vec<[f32; 2]>,
    stops: Vec<Stop>,
    min: [f32; 2],
    max: [f32; 2],
}

struct Stop {
    pos: [f32; 2],
    name: String,
    timepoint: bool,
}

impl RouteMap {
    pub fn new(net: &Network, pattern: &Pattern) -> Self {
        let path = trace(net, pattern, 25.0);
        let stops: Vec<Stop> = pattern
            .stops
            .iter()
            .map(|s| {
                let stop = &net.stops[s.stop.ix()];
                Stop {
                    pos: [stop.pos[0], stop.pos[1]],
                    name: stop.name.clone(),
                    timepoint: s.timepoint,
                }
            })
            .collect();
        let points = || path.iter().copied().chain(stops.iter().map(|s| s.pos));
        let fold = |f: fn(f32, f32) -> f32, from: f32| {
            points().fold([from; 2], |a, p| [f(a[0], p[0]), f(a[1], p[1])])
        };
        Self {
            min: fold(f32::min, f32::INFINITY),
            max: fold(f32::max, f32::NEG_INFINITY),
            path,
            stops,
        }
    }

    pub fn show(&self, ui: &mut Ui, size: Vec2, color: [u8; 3]) {
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 4.0, INK);
        if self.path.len() < 2 {
            return;
        }
        let inner = rect.shrink2(Vec2::new(28.0, 26.0));
        let span = Vec2::new(self.max[0] - self.min[0], self.max[1] - self.min[1]);
        let scale = (inner.width() / span.x.max(1.0)).min(inner.height() / span.y.max(1.0));
        let middle = [
            (self.max[0] + self.min[0]) / 2.0,
            (self.max[1] + self.min[1]) / 2.0,
        ];
        let at = |q: [f32; 2]| -> Pos2 {
            inner.center() + Vec2::new(q[0] - middle[0], middle[1] - q[1]) * scale
        };
        self.grid(ui, rect, scale, &at);
        let line: Vec<Pos2> = self.path.iter().map(|q| at(*q)).collect();
        // Dark route colors would vanish on the dark ground.
        let c = color.map(|c| c.max(60));
        let c = Color32::from_rgb(c[0], c[1], c[2]);
        p.add(Shape::line(
            line.clone(),
            Stroke::new(7.0, Color32::from_black_alpha(160)),
        ));
        p.add(Shape::line(line, Stroke::new(4.0, c)));
        let pointer = response.hover_pos();
        let near = pointer.and_then(|m| {
            self.stops
                .iter()
                .map(|s| (at(s.pos).distance(m), s))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .filter(|(d, _)| *d < 14.0)
                .map(|(_, s)| s)
        });
        for s in &self.stops {
            let r = if s.timepoint { 4.5 } else { 2.2 };
            p.circle(at(s.pos), r, Color32::WHITE, Stroke::new(1.5, INK));
        }
        let ends = [self.stops.first(), self.stops.last()];
        for s in ends.into_iter().flatten().chain(near) {
            label(&p, rect, at(s.pos), &s.name);
        }
    }

    /// Lines every mile, as Denver's section roads run.
    fn grid(&self, ui: &Ui, rect: Rect, scale: f32, at: &dyn Fn([f32; 2]) -> Pos2) {
        const MILE: f32 = 1609.344;
        let step = MILE * (28.0 / (MILE * scale)).max(1.0).ceil();
        let origin = at([0.0, 0.0]);
        let stroke = Stroke::new(1.0, theme::LINE.gamma_multiply(0.35));
        let step = step * scale;
        let mut x = rect.left() + (origin.x - rect.left()).rem_euclid(step);
        while x < rect.right() {
            ui.painter().vline(x, rect.y_range(), stroke);
            x += step;
        }
        let mut y = rect.top() + (origin.y - rect.top()).rem_euclid(step);
        while y < rect.bottom() {
            ui.painter().hline(rect.x_range(), y, stroke);
            y += step;
        }
        let tip = rect.right_top() + Vec2::new(-16.0, 9.0);
        let arrow = [(0.0, 0.0), (5.0, 11.0), (0.0, 8.0), (-5.0, 11.0)];
        let arrow = arrow.map(|(x, y)| tip + Vec2::new(x, y)).to_vec();
        ui.painter()
            .add(egui::Shape::convex_polygon(arrow, MUTED, Stroke::NONE));
        ui.painter().text(
            tip + Vec2::new(0.0, 13.0),
            egui::Align2::CENTER_TOP,
            "N",
            theme::body(13.0),
            MUTED,
        );
    }
}

/// A pattern's path with points at least `step` meters apart.
fn trace(net: &Network, pattern: &Pattern, step: f32) -> Vec<[f32; 2]> {
    let shape = &net.shapes[pattern.shape.ix()].path;
    let mut path: Vec<[f32; 2]> = Vec::new();
    for (i, p) in shape.iter().enumerate() {
        let far = |q: &[f32; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) > step;
        if i + 1 == shape.len() || path.last().is_none_or(far) {
            path.push([p[0], p[1]]);
        }
    }
    path
}

/// Every route on one map, as a backdrop.
pub struct SystemMap {
    /// Buses first, so that trains cross over.
    lines: Vec<Line>,
}

struct Line {
    path: Vec<[f32; 2]>,
    color: Color32,
    rail: bool,
}

impl SystemMap {
    pub fn new(net: &Network) -> Self {
        let mut lines: Vec<Line> = net
            .routes
            .iter()
            .enumerate()
            .filter_map(|(i, route)| {
                let longest = net
                    .patterns
                    .iter()
                    .filter(|p| p.route.ix() == i)
                    .max_by_key(|p| net.shapes[p.shape.ix()].path.len())?;
                let rail = route.mode != Mode::Bus;
                let [r, g, b] = route.color.map(|c| c.max(60));
                Some(Line {
                    path: trace(net, longest, 80.0),
                    color: if rail {
                        Color32::from_rgb(r, g, b)
                    } else {
                        theme::LINE
                    },
                    rail,
                })
            })
            .collect();
        lines.sort_by_key(|l| l.rail);
        Self { lines }
    }

    /// Fills `rect`, with downtown Denver at `center`.
    pub fn show(&self, ui: &Ui, rect: Rect, center: Pos2) {
        const WIDTH: f32 = 62_000.0;
        let p = ui.painter_at(rect);
        let scale = rect.width() / WIDTH;
        for l in &self.lines {
            let points = l
                .path
                .iter()
                .map(|q| center + Vec2::new(q[0], -q[1]) * scale)
                .collect();
            let width = if l.rail { 3.0 } else { 1.2 };
            p.add(Shape::line(points, Stroke::new(width, l.color)));
        }
        // The menu stays readable over the western suburbs.
        let mut fade = egui::Mesh::default();
        let edge = rect.left() + rect.width() * 0.45;
        for (x, c) in [(rect.left(), INK), (edge, INK.gamma_multiply(0.0))] {
            fade.colored_vertex(pos2(x, rect.top()), c);
            fade.colored_vertex(pos2(x, rect.bottom()), c);
        }
        fade.add_triangle(0, 1, 2);
        fade.add_triangle(1, 2, 3);
        p.add(Shape::mesh(fade));
    }
}

fn label(p: &egui::Painter, rect: Rect, at: Pos2, text: &str) {
    let galley = p.layout_no_wrap(text.to_owned(), theme::strong(13.0), Color32::WHITE);
    let size = galley.size() + Vec2::new(12.0, 6.0);
    let x = (at.x + 10.0).min(rect.right() - size.x - 4.0);
    let y = (at.y - size.y - 6.0).max(rect.top() + 4.0);
    let back = Rect::from_min_size(pos2(x, y), size);
    p.rect_filled(back, 3.0, Color32::from_rgba_unmultiplied(8, 11, 14, 225));
    p.galley(back.min + Vec2::new(6.0, 3.0), galley, Color32::WHITE);
}
