//! The instruction on the screen, and the marks in the picture.

use egui::{Align2, Color32, Context, Id, Pos2, Rect, RichText, Sense, Shape as Paint, Ui, vec2};
use glam::{DVec2, DVec3};
use rtd_render::Camera;

use super::cues::{Cap, Shape};
use super::lessons::Task;
use super::lot::{self, Piece};
use super::{Tone, Training};
use crate::config::Units;
use crate::play::project;
use crate::sim::Sim;
use crate::ui::hud::{self, Panel};
use crate::ui::theme::{self, AMBER, GREEN, MUTED, TEXT};
use crate::view::camera::Look;

/// What the player chose with the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Next,
    Again,
    Skip,
    Lessons,
}

/// What the panel needs besides the lesson.
pub struct Scene<'a> {
    pub sim: &'a Sim,
    pub camera: &'a Camera,
    pub units: Units,
    pub looking: Option<Look>,
    pub seated: bool,
    pub panel: Panel,
    /// Names of the controls for another try, for the next step, and for the
    /// menu.
    pub names: [Option<String>; 3],
    /// Where the control or the mirror of the step is.
    pub sought: Option<DVec3>,
}

fn width(ui: &Ui, text: &str, font: egui::FontId) -> f32 {
    let text = ui.painter().layout_no_wrap(text.to_owned(), font, TEXT);
    text.size().x
}

/// A picture of a key or of a button.
fn cap(ui: &mut Ui, c: &Cap) {
    let font = theme::strong(17.0);
    let ink = if c.lit { theme::INK } else { Color32::WHITE };
    let galley = ui.painter().layout_no_wrap(c.label.clone(), font, ink);
    let high = 32.0;
    let wide = match c.shape {
        Shape::Key => (galley.size().x + 18.0).max(34.0),
        Shape::Round => high,
        Shape::Wide => galley.size().x + 26.0,
    };
    let (rect, _) = ui.allocate_exact_size(vec2(wide, high + 3.0), Sense::hover());
    let top = Rect::from_min_size(rect.min, vec2(wide, high));
    let p = ui.painter();
    let (fill, side) = if c.lit {
        (AMBER, Color32::from_rgb(0xb4, 0x76, 0x08))
    } else {
        (theme::RAISED, Color32::from_rgb(0x07, 0x0a, 0x0d))
    };
    let corner = match c.shape {
        Shape::Key => 5.0,
        _ => high / 2.0,
    };
    // A key stands out from the keyboard until somebody presses the key.
    let sunk = if c.lit { 2.0 } else { 0.0 };
    p.rect_filled(top.translate(vec2(0.0, 3.0)), corner, side);
    let face = top.translate(vec2(0.0, sunk));
    p.rect_filled(face, corner, fill);
    let line = egui::Stroke::new(1.5, if c.lit { AMBER } else { MUTED });
    p.rect_stroke(face, corner, line, egui::StrokeKind::Inside);
    p.galley(face.center() - galley.size() / 2.0, galley, ink);
}

/// A key and its caption.
pub fn cue(ui: &mut Ui, c: &Cap) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        let color = if c.lit { AMBER } else { TEXT };
        let label = |ui: &mut Ui, says| {
            ui.label(RichText::new(says).size(15.0).color(color));
        };
        if c.hold {
            label(ui, "Hold");
        }
        cap(ui, c);
        label(ui, c.says);
    });
}

fn cues(ui: &mut Ui, caps: &[Cap]) {
    ui.spacing_mut().interact_size.y = 35.0;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(7.0, 6.0);
        for (i, c) in caps.iter().enumerate() {
            // Keeps a key and its caption on one line.
            let font = egui::TextStyle::Body.resolve(ui.style());
            let font = egui::FontId { size: 15.0, ..font };
            let hold = if c.hold {
                width(ui, "Hold", font.clone()) + 7.0
            } else {
                0.0
            };
            let key = width(ui, &c.label, theme::strong(17.0)) + 33.0;
            let whole = 12.0 + hold + key + width(ui, c.says, font);
            if i > 0 && whole > ui.available_size_before_wrap().x {
                ui.end_row();
            } else if i > 0 {
                ui.add_space(12.0);
            }
            cue(ui, c);
        }
    });
}

/// A check mark, since fonts often lack one.
fn check(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
    let at = |x: f32, y: f32| rect.min + vec2(x, y);
    let line = vec![at(2.0, 10.0), at(7.0, 15.0), at(16.0, 4.0)];
    ui.painter()
        .add(Paint::line(line, egui::Stroke::new(3.0, color)));
}

fn small_button(ui: &mut Ui, key: Option<&String>, says: &str) -> bool {
    let text = match key {
        Some(k) => format!("{k}  {says}"),
        None => says.to_owned(),
    };
    let text = RichText::new(text).size(13.0).color(MUTED);
    ui.add(egui::Button::new(text).frame(false)).clicked()
}

impl Training {
    pub fn show(&mut self, ctx: &Context, s: &Scene<'_>) -> Option<Choice> {
        if self.finished() {
            return self.card(ctx, s);
        }
        if s.seated && s.panel == Panel::None {
            self.marks(ctx, s);
        }
        let choice = self.instruction(ctx, s);
        if self.lesson().map && s.looking.is_none() {
            self.map(ctx);
        }
        choice
    }

    fn instruction(&self, ctx: &Context, s: &Scene<'_>) -> Option<Choice> {
        let step = self.step()?;
        let mut choice = None;
        // The top of the windshield shows only the sky, except when the head
        // turns to a mirror.  The terminal needs the right side.
        let mirror = s.looking.is_some() || matches!(step.task, Task::Mirror(_));
        let (anchor, offset) = if s.panel != Panel::None {
            (Align2::LEFT_TOP, vec2(16.0, 12.0))
        } else if mirror {
            (Align2::CENTER_BOTTOM, vec2(0.0, -12.0))
        } else {
            (Align2::CENTER_TOP, vec2(0.0, 12.0))
        };
        let room = ctx.content_rect().width();
        let wide = if s.panel == Panel::None {
            (room * 0.46).clamp(320.0, 560.0)
        } else {
            (room - 640.0).clamp(260.0, 480.0)
        };
        egui::Area::new(Id::unique("training"))
            .anchor(anchor, offset)
            .show(ctx, |ui| {
                theme::glass().show(ui, |ui| {
                    ui.set_width(wide);
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.horizontal(|ui| {
                        let steps = self.lesson().steps.len();
                        let title = self.lesson().title;
                        ui.label(theme::muted(title).size(13.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            self.dots(ui, steps)
                        });
                    });
                    if let Some(r) = &self.remark {
                        ui.horizontal(|ui| {
                            let color = match r.tone {
                                Tone::Good => GREEN,
                                Tone::Gentle => AMBER,
                            };
                            if r.tone == Tone::Good {
                                check(ui, color);
                            }
                            let text = RichText::new(&r.text).font(theme::strong(15.0));
                            ui.add(egui::Label::new(text.color(color)).wrap());
                        });
                    }
                    let text = RichText::new(step.text).font(theme::strong(20.0));
                    ui.label(text.color(Color32::WHITE));
                    if !self.caps.is_empty() {
                        ui.scope(|ui| cues(ui, &self.caps));
                    }
                    if let Some(text) = self.reading(s) {
                        ui.label(RichText::new(text).font(theme::strong(16.0)).color(TEXT));
                    }
                    if let Some(h) = self.hint(s.sim, self.blocked.clone()) {
                        ui.label(RichText::new(h).size(15.0).color(AMBER));
                    }
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 16.0;
                        let [again, skip, menu] = &s.names;
                        if self.practices() && small_button(ui, again.as_ref(), "Try again") {
                            choice = Some(Choice::Again);
                        }
                        if small_button(ui, skip.as_ref(), "Skip this step") {
                            choice = Some(Choice::Skip);
                        }
                        if small_button(ui, menu.as_ref(), "All lessons, or quit") {
                            choice = Some(Choice::Lessons);
                        }
                    });
                });
            });
        choice
    }

    /// One dot per step, right to left.
    fn dots(&self, ui: &mut Ui, steps: usize) {
        let (rect, _) = ui.allocate_exact_size(vec2(11.0 * steps as f32, 10.0), Sense::hover());
        for i in 0..steps {
            let c = rect.left_center() + vec2(11.0 * i as f32 + 5.5, 0.0);
            let (r, color) = match i.cmp(&self.step) {
                std::cmp::Ordering::Less => (3.0, GREEN),
                std::cmp::Ordering::Equal => (4.0, AMBER),
                std::cmp::Ordering::Greater => (3.0, theme::LINE),
            };
            ui.painter().circle_filled(c, r, color);
        }
    }

    /// How far the bus is from the target.
    fn reading(&self, s: &Scene<'_>) -> Option<String> {
        let bus = self.bus?;
        let feet = |m: f64| match s.units {
            Units::Imperial => format!("{:.0} ft", (m / 0.3048).max(0.0)),
            Units::Metric => format!("{:.0} m", m.max(0.0)),
        };
        match self.step()?.task {
            Task::Stop(g) => {
                let along = DVec2::from_angle(g.heading.to_radians());
                let left = (g.at - bus.front).dot(along).abs();
                (left < 40.0).then(|| format!("{} to go", feet(left)))
            }
            Task::Curb => {
                let left = super::lessons::BERTH.0 - bus.front.x;
                if left > 30.0 {
                    return Some(format!("{} to the stop", feet(left)));
                }
                let [front, rear] = bus.curb_gaps().map(|g| match s.units {
                    Units::Imperial if g < 0.6 => format!("{:.0} in", (g / 0.0254).max(0.0)),
                    Units::Imperial => format!("{:.0} ft", g / 0.3048),
                    Units::Metric => format!("{:.0} cm", (g * 100.0).max(0.0)),
                });
                Some(format!(
                    "{} to go.  Curb: {front} at the front door, {rear} at the rear wheels.",
                    feet(left)
                ))
            }
            // A train needs to brake long before the target.
            Task::Halt(at, _) => {
                let left = at - bus.front.x;
                let far = s.units.distance(left);
                let near = left.abs() < 100.0;
                Some(format!(
                    "{} to go",
                    if near { feet(left.abs()) } else { far }
                ))
            }
            _ => None,
        }
    }

    /// Circles what the step is about, or points to it, and shows where the
    /// player looks.
    fn marks(&self, ctx: &Context, s: &Scene<'_>) {
        let screen = ctx.content_rect();
        let p = ctx.layer_painter(egui::LayerId::background());
        let pulse = 1.0 + 0.12 * (ctx.input(|i| i.time) * 4.0).sin() as f32;
        let seeks = matches!(self.step().map(|s| s.task), Some(Task::See(_)));
        if seeks {
            let c = screen.center();
            p.circle_filled(c, 4.5, theme::INK);
            p.circle_filled(c, 3.0, Color32::WHITE);
        }
        if let Some(at) = s.sought {
            let ring = |at: Pos2| {
                p.circle_stroke(at, 30.0 * pulse, (5.0, theme::INK.gamma_multiply(0.6)));
                p.circle_stroke(at, 30.0 * pulse, (3.0, AMBER));
            };
            match project(s.camera, screen, at).filter(|q| screen.shrink(20.0).contains(*q)) {
                Some(q) => ring(q),
                None if seeks => {
                    let v = s.camera.rotation.inverse() * (at - s.camera.position).as_vec3();
                    let way = vec2(-v.y, -v.z).normalized();
                    let reach = screen.size() / 2.0 - vec2(60.0, 60.0);
                    let far =
                        (reach.x / way.x.abs().max(1e-3)).min(reach.y / way.y.abs().max(1e-3));
                    pointer(&p, screen.center() + way * far, way, AMBER);
                }
                None => {}
            }
        }
        // Points down at the next target on the ground.
        if let Some((target, bus)) = self.target().zip(self.bus)
            && s.looking.is_none()
        {
            let at = self.ground.place(s.sim, target).0 + DVec3::Z * 3.2;
            if let Some(q) = project(s.camera, screen, at).filter(|q| screen.contains(*q)) {
                let far = target.distance(bus.front);
                if far > 6.0 {
                    let bob = vec2(0.0, 4.0 * (pulse - 1.0) * 8.0);
                    pointer(&p, q + bob, vec2(0.0, 1.0), GREEN);
                }
            }
        }
    }

    /// The lot from above, with the direction along the lot up.
    fn map(&self, ctx: &Context) {
        let Some(bus) = self.bus else { return };
        let side = 190.0;
        egui::Area::new(Id::unique("lot map"))
            .anchor(Align2::RIGHT_TOP, vec2(-16.0, 12.0))
            .interactable(false)
            .show(ctx, |ui| {
                theme::glass().inner_margin(6).show(ui, |ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
                    let p = ui.painter().with_clip_rect(rect);
                    let middle = bus.at(bus.length / 2.0, 0.0);
                    // Meters across the map.
                    let k = side / 42.0;
                    let at = |q: DVec2| {
                        let d = (q - middle).as_vec2() * k;
                        rect.center() + vec2(-d.y, -d.x)
                    };
                    let [from, to] = lot::CURB_ENDS;
                    let face = lot::CURB_FACE;
                    let curb = Rect::from_two_pos(
                        at(DVec2::new(from, face)),
                        at(DVec2::new(to, face - lot::CURB_WIDTH)),
                    );
                    p.rect_filled(curb, 0.0, Color32::from_rgb(0x8a, 0x88, 0x80));
                    for piece in self.stage() {
                        match *piece {
                            Piece::Cone { at: q, fallen } => {
                                let color = if fallen.is_some() { MUTED } else { ORANGE };
                                p.circle_filled(at(q), 3.0, color);
                            }
                            Piece::Post(q) => {
                                p.circle_filled(at(q), 3.5, GREEN);
                            }
                            Piece::Line(a, b) => {
                                p.line_segment([at(a), at(b)], (1.0, MUTED));
                            }
                            Piece::Arrow(q, heading) => {
                                let half = DVec2::from_angle(heading) * 1.2;
                                p.line_segment([at(q - half), at(q + half)], (1.5, AMBER));
                            }
                        }
                    }
                    for (pick, color) in [(0usize, Color32::WHITE), (1, BLUE), (2, BLUE)] {
                        let line = self.trail.points.iter().map(|q| {
                            at(match pick {
                                0 => q.0,
                                i => q.1[i - 1],
                            })
                        });
                        p.add(Paint::line(line.collect(), egui::Stroke::new(1.5, color)));
                    }
                    let body = bus.corners().map(at).to_vec();
                    let fill = Color32::from_rgba_unmultiplied(0xe9, 0xef, 0xf3, 90);
                    p.add(Paint::convex_polygon(body, fill, (1.5, TEXT)));
                    let nose = [bus.at(0.0, bus.half), bus.at(0.0, -bus.half)].map(at);
                    p.line_segment(nose, (3.0, AMBER));
                    for w in bus.front_wheels().into_iter().chain(bus.rear_wheels()) {
                        p.circle_filled(at(w), 2.0, theme::INK);
                    }
                });
            });
    }

    fn card(&self, ctx: &Context, s: &Scene<'_>) -> Option<Choice> {
        let mut choice = None;
        let after = self.next();
        egui::Area::new(Id::unique("lesson done"))
            .anchor(Align2::CENTER_CENTER, vec2(0.0, -60.0))
            .show(ctx, |ui| {
                theme::glass().inner_margin(24).show(ui, |ui| {
                    ui.set_width(460.0);
                    ui.horizontal(|ui| {
                        check(ui, GREEN);
                        theme::title(ui, "Lesson complete");
                    });
                    ui.label(RichText::new(self.lesson().learned).size(17.0));
                    ui.add_space(10.0);
                    let [again, next, _] = &s.names;
                    let named = |says: &str, key: &Option<String>| match key {
                        Some(k) => format!("{says}  ({k})"),
                        None => says.to_owned(),
                    };
                    ui.horizontal(|ui| {
                        if let Some(i) = after {
                            let title = super::LESSONS[i].title;
                            if theme::primary(ui, &named(title, next), true) {
                                choice = Some(Choice::Next);
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if self.practices() && theme::secondary(ui, &named("Do it again", again)) {
                            choice = Some(Choice::Again);
                        }
                        let (says, then) = match after {
                            Some(_) => ("All lessons", Choice::Lessons),
                            None => ("Keep driving", Choice::Next),
                        };
                        if theme::secondary(ui, says) {
                            choice = Some(then);
                        }
                    });
                });
            });
        choice
    }

    /// Whatever keeps the bus from moving, in the words of the game's hints.
    pub fn learn_block(&mut self, sim: &Sim, bindings: &crate::input::Bindings) {
        self.blocked = hud::go(sim, bindings);
    }
}

const ORANGE: Color32 = Color32::from_rgb(0xff, 0x7a, 0x2a);
const BLUE: Color32 = Color32::from_rgb(0x5a, 0xb0, 0xff);

/// A wedge with its tip at `at`.
fn pointer(p: &egui::Painter, at: Pos2, way: egui::Vec2, color: Color32) {
    let side = vec2(-way.y, way.x);
    let shape = vec![
        at,
        at - way * 26.0 + side * 15.0,
        at - way * 26.0 - side * 15.0,
    ];
    let edge = egui::Stroke::new(2.0, theme::INK);
    p.add(Paint::convex_polygon(shape, color, edge));
}
