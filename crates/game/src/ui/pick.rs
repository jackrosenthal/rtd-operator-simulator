//! Choosing a vehicle and a livery, with the vehicle live behind the choices.

use std::sync::Arc;

use egui::{
    Align, Align2, Color32, Key, Layout, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, Vec2, pos2, vec2,
};
use rtd_core::network::{Mode, RouteIx};
use rtd_core::vehicle::{MobilityAid, VehicleSpec};
use rtd_schedule::{Confidence, Day, SpecIx, VehicleIx};
use rtd_vehicles::{Identity, Livery};

use super::screens;
use super::theme::{self, AMBER, INK, LINE, MUTED, PANEL, RAISED, TEXT};
use super::thumbs::Thumbs;
use super::work::mode_name;
use crate::config::{Pick, Units};
use crate::data::Catalog;
use crate::fleet;
use crate::input::Device;
use crate::job::{Begin, Job};
use crate::show::garage::{Garage, Subject};
use crate::show::orbit::{Angle, Frame};
use crate::sim::is_rail;
use crate::view::exhibit::{Outfit, Tries};

/// Buttons of a gamepad which the screen uses.
pub const PADS: [gilrs::Button; 10] = {
    use gilrs::Button::*;
    [
        DPadUp,
        DPadDown,
        DPadLeft,
        DPadRight,
        South,
        East,
        West,
        North,
        LeftTrigger,
        RightTrigger,
    ]
};

/// Sides of the pictures.
const SHAPE: f32 = 16.0 / 9.0;

struct Kind {
    ix: SpecIx,
    spec: Arc<VehicleSpec>,
    /// How sure we are that the type runs on the route, if at all.
    sure: Option<Confidence>,
    /// With the fleet number of each car.
    liveries: Vec<(Livery, Vec<u32>)>,
}

impl Kind {
    /// The name, and what tells the type from others of the same name.
    fn names(&self) -> (&str, &str) {
        let name = self.spec.name.as_str();
        name.split_once(" (")
            .map_or((name, ""), |(a, b)| (a, b.trim_end_matches(')')))
    }

    fn position(&self, livery: &str) -> Option<usize> {
        self.liveries.iter().position(|l| l.0.id == livery)
    }
}

/// Sticks and buttons of a gamepad in one frame.
#[derive(Default)]
pub struct Pad {
    pub pressed: Vec<gilrs::Button>,
    /// Radians by which the stick turned the picture.
    pub turn: [f32; 2],
    /// Scale of the distance.
    pub zoom: f32,
}

pub struct PickScreen {
    job: Job,
    pub day: Arc<Day>,
    pub vehicle: VehicleIx,
    route: RouteIx,
    headsign: String,
    garage: Option<String>,
    rail: bool,
    kinds: Vec<Kind>,
    /// The kind, and the livery of that kind.
    chosen: (usize, usize),
    /// What the schedule's vehicle is.
    usual: (usize, usize),
    /// The livery under the pointer.
    hovered: Option<usize>,
    /// Scrolls the lists to the choice.
    reveal: bool,
    thumbs: Thumbs,
    pub frame: Frame,
    pub pad: Pad,
}

pub enum Outcome {
    Stay,
    Back,
    Drive(Box<Job>),
}

impl PickScreen {
    /// `kept` holds what the player drove on the route before.  `None` when no
    /// vehicle can do the work.
    pub fn new(
        catalog: &Catalog,
        day: Arc<Day>,
        job: Job,
        kept: impl FnOnce(&str) -> Option<Pick>,
    ) -> Option<Self> {
        let vehicle = day.find(job.block, job.block_date)?;
        let v = day.vehicle(vehicle);
        let net = &catalog.schedule.net;
        let curated = &catalog.schedule.curated;
        let pattern = &net.patterns[net.trips[v.trips.get(job.trip)?.ix()].pattern.ix()];
        let route = &net.routes[pattern.route.ix()];
        let kinds: Vec<Kind> = fleet::kinds(&day, vehicle, route)
            .into_iter()
            .map(|(ix, sure)| {
                let spec = Arc::new(curated.specs[ix.0 as usize].clone());
                let worn = Livery::all(&spec.id).into_iter().map(|l| {
                    let mut numbers = fleet::numbers(&day, vehicle, ix, Some(l.id));
                    if numbers.is_empty() {
                        numbers.push(Identity::first(&spec).number);
                    }
                    (l, numbers)
                });
                Kind {
                    ix,
                    liveries: worn.collect(),
                    spec,
                    sure,
                }
            })
            .collect();
        let first = kinds.first()?;
        let worn = fleet::worn(&day, vehicle).and_then(|l| first.position(&l));
        let usual = (0, worn.unwrap_or(0));
        let kept = kept(&route.short_name).and_then(|p| {
            let k = kinds.iter().position(|k| k.spec.id == p.vehicle)?;
            Some((k, kinds[k].position(&p.livery)?))
        });
        Some(Self {
            route: pattern.route,
            headsign: pattern.headsign.clone(),
            garage: v.garage.map(|g| curated.garages[g.0 as usize].id.clone()),
            rail: v.mode != Mode::Bus,
            chosen: kept.unwrap_or(usual),
            usual,
            kinds,
            hovered: None,
            reveal: true,
            thumbs: Thumbs::default(),
            frame: Frame {
                aspect: f64::from(SHAPE),
                free: [-1.0, -1.0, 1.0, 1.0],
            },
            pad: Pad::default(),
            job,
            day,
            vehicle,
        })
    }

    /// The route's short name, and what to remember for the route: `None` for
    /// the schedule's vehicle.
    pub fn kept(&self, catalog: &Catalog) -> (String, Option<Pick>) {
        let route = &catalog.schedule.net.routes[self.route.ix()];
        let kind = self.kind();
        let pick = (self.chosen != self.usual).then(|| Pick {
            vehicle: kind.spec.id.clone(),
            livery: kind.liveries[self.chosen.1].0.id.to_owned(),
        });
        (route.short_name.clone(), pick)
    }

    /// Picks a type and a livery by their ids, for pictures.
    pub fn choose(&mut self, vehicle: &str, livery: Option<&str>) {
        if let Some(k) = self.kinds.iter().position(|k| k.spec.id == vehicle) {
            self.pick_kind(k);
        }
        if let Some(l) = livery.and_then(|l| self.kind().position(l)) {
            self.chosen.1 = l;
        }
    }

    /// The ids of the chosen type and livery.
    pub fn choice(&self) -> (String, String) {
        let kind = self.kind();
        let livery = kind.liveries[self.chosen.1].0.id;
        (kind.spec.id.clone(), livery.to_owned())
    }

    /// The ids of each type and livery on offer.
    pub fn choices(&self) -> Vec<(String, String)> {
        let each = |k: &Kind| {
            let id = k.spec.id.clone();
            let ids = k.liveries.iter().map(|l| l.0.id.to_owned());
            ids.map(move |l| (id.clone(), l)).collect::<Vec<_>>()
        };
        self.kinds.iter().flat_map(each).collect()
    }

    fn kind(&self) -> &Kind {
        &self.kinds[self.chosen.0]
    }

    /// The livery to show, which the pointer may only pass over.
    fn livery(&self) -> usize {
        self.hovered
            .filter(|&l| l < self.kind().liveries.len())
            .unwrap_or(self.chosen.1)
    }

    fn outfit(&self, kind: usize, livery: usize) -> Outfit {
        let k = &self.kinds[kind];
        let (l, numbers) = &k.liveries[livery];
        Outfit {
            spec: k.spec.clone(),
            livery: l.id.to_owned(),
            numbers: numbers.clone(),
        }
    }

    pub fn subject(&self, catalog: &Catalog) -> Subject {
        let (k, l) = (self.chosen.0, self.livery());
        let count = self.kind().liveries.len();
        let mut next: Vec<Outfit> = (1..count)
            .map(|step| self.outfit(k, (l + step) % count))
            .collect();
        let others = (0..self.kinds.len()).filter(|&o| o != k && self.kinds[o].sure.is_some());
        next.extend(others.map(|o| self.outfit(o, self.livery_for(o))));
        Subject {
            outfit: self.outfit(k, l),
            next,
            sign: Some((
                catalog.schedule.net.routes[self.route.ix()]
                    .short_name
                    .clone(),
                self.headsign.clone(),
            )),
        }
    }

    /// The livery with which a type appears.
    fn livery_for(&self, kind: usize) -> usize {
        if kind == self.usual.0 {
            return self.usual.1;
        }
        let now = self.kind().liveries[self.chosen.1].0;
        self.kinds[kind].position(now.id).unwrap_or(0)
    }

    fn pick_kind(&mut self, kind: usize) {
        if kind != self.chosen.0 {
            self.chosen = (kind, self.livery_for(kind));
            self.hovered = None;
        }
    }

    fn step_kind(&mut self, step: i32) {
        let to = self.chosen.0 as i32 + step;
        self.pick_kind(to.clamp(0, self.kinds.len() as i32 - 1) as usize);
        self.reveal = true;
    }

    fn step_livery(&mut self, step: i32) {
        let count = self.kind().liveries.len() as i32;
        self.chosen.1 = (self.chosen.1 as i32 + step).rem_euclid(count) as usize;
        self.hovered = None;
        self.reveal = true;
    }

    fn drive(&self) -> Outcome {
        let kind = self.kind();
        let (livery, numbers) = &kind.liveries[self.chosen.1];
        Outcome::Drive(Box::new(Job {
            spec: Some(kind.ix),
            livery: Some(livery.id.to_owned()),
            numbers: numbers.clone(),
            ..self.job.clone()
        }))
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        catalog: &Catalog,
        mut garage: Option<&mut Garage>,
        units: Units,
        device: Device,
    ) -> Outcome {
        self.thumbs.begin();
        let full = ui.max_rect();
        let roomy = full.width() > 1150.0;
        let side = (full.width() * 0.2).clamp(176.0, 290.0);
        let bar = if full.height() > 640.0 { 158.0 } else { 128.0 };
        let bottom = Rect::from_min_max(pos2(full.left(), full.bottom() - bar), full.max);
        let column = Rect::from_min_max(
            pos2(full.right() - side, full.top()),
            pos2(full.right(), bottom.top()),
        );
        let top = if roomy { 86.0 } else { 76.0 };
        let facts = if roomy { 268.0 } else { 0.0 };
        // Low windows show the buttons above the liveries.
        let tries = if roomy { 0.0 } else { 44.0 };
        let free = Rect::from_min_max(
            pos2(full.left() + facts, full.top() + top),
            pos2(column.left(), bottom.top() - tries),
        );
        let ndc = |p: egui::Pos2| {
            [
                f64::from((p.x - full.left()) / full.width()) * 2.0 - 1.0,
                1.0 - f64::from((p.y - full.top()) / full.height()) * 2.0,
            ]
        };
        let ([l, t], [r, b]) = (ndc(free.min), ndc(free.max));
        self.frame = Frame {
            aspect: f64::from(full.width() / full.height().max(1.0)),
            free: [l, b, r, t],
        };

        self.background(ui, full, free, garage.as_deref_mut());
        let mut outcome = self.keys(ui, garage.as_deref_mut());
        shade(
            ui,
            Rect::from_min_max(full.min, pos2(column.left(), full.top() + top)),
        );
        ui.painter().rect_filled(column, 0.0, veil());
        ui.painter().rect_filled(bottom, 0.0, veil());
        theme::stripes(ui, full);

        let header = Rect::from_min_max(
            full.min + vec2(28.0, 12.0),
            pos2(column.left() - 12.0, full.top() + top),
        );
        ui.scope_builder(UiBuilder::new().max_rect(header), |ui| {
            self.header(ui, catalog, garage.as_deref_mut());
        });
        let inner = column.shrink2(vec2(10.0, 10.0));
        ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| self.vehicles(ui));
        let start = if self.job.begin == Begin::Free {
            "Drive"
        } else {
            "Start shift"
        };
        let button = Rect::from_center_size(
            pos2(column.center().x, bottom.center().y - 6.0),
            vec2(side, 48.0),
        );
        let middle = Layout::top_down(Align::Center);
        ui.scope_builder(UiBuilder::new().max_rect(button).layout(middle), |ui| {
            if theme::primary(ui, start, true) {
                outcome = self.drive();
            }
        });
        let strip = Rect::from_min_max(
            bottom.min + vec2(28.0, 10.0),
            pos2(column.left() - 8.0, full.bottom() - 18.0),
        );
        ui.scope_builder(UiBuilder::new().max_rect(strip), |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(74.0);
                    ui.add_space(((strip.height() - 48.0) / 2.0).max(0.0));
                    if theme::secondary(ui, "Back") {
                        outcome = Outcome::Back;
                    }
                });
                self.liveries(ui);
            });
        });
        if roomy {
            let card = Rect::from_min_max(
                pos2(full.left() + 28.0, full.top() + top),
                pos2(full.left() + facts, bottom.top() - 14.0),
            );
            ui.scope_builder(UiBuilder::new().max_rect(card), |ui| {
                theme::glass().show(ui, |ui| {
                    ui.set_width(facts - 28.0 - 28.0);
                    self.facts(ui, catalog, units);
                    ui.add_space(6.0);
                    self.tries(ui, garage);
                });
            });
        } else {
            let row = Rect::from_min_max(
                pos2(full.left() + 28.0, bottom.top() - tries),
                pos2(column.left() - 8.0, bottom.top()),
            );
            ui.scope_builder(UiBuilder::new().max_rect(row), |ui| self.tries(ui, garage));
        }
        if device == Device::Pad {
            hint(ui, free);
        }
        self.pad = Pad::default();
        self.reveal = false;
        outcome
    }

    /// The vehicle in the yard, or a picture until the yard is there.
    fn background(&mut self, ui: &mut Ui, full: Rect, free: Rect, garage: Option<&mut Garage>) {
        let id = ui.scope_id().with("scene");
        let drag = ui.interact(full, id, Sense::click_and_drag());
        let cover = match garage {
            Some(g) if g.ready() => {
                // A drag over the window turns the vehicle halfway around.
                let scale = std::f32::consts::PI / full.width().max(1.0) * 1.4;
                let d = drag.drag_delta() * scale;
                let turn = [d.x + self.pad.turn[0], d.y + self.pad.turn[1]];
                if turn != [0.0; 2] {
                    g.orbit.turn(turn[0].into(), turn[1].into());
                }
                let mut zoom = 1.0;
                let over = drag.hovered() && drag.hover_pos().is_some_and(|p| free.contains(p));
                if over {
                    let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
                    zoom = (-scroll * 0.003).exp() / pinch;
                }
                if self.pad.zoom > 0.0 {
                    zoom *= self.pad.zoom;
                }
                if (zoom - 1.0).abs() > 1e-4 {
                    g.orbit.zoom(zoom.into());
                }
                if over {
                    let grab = if drag.dragged() {
                        egui::CursorIcon::Grabbing
                    } else {
                        egui::CursorIcon::Grab
                    };
                    ui.ctx().set_cursor_icon(grab);
                }
                g.cover
            }
            _ => 1.0,
        };
        if cover <= 0.0 {
            return;
        }
        let loading = cover >= 1.0;
        ui.painter()
            .rect_filled(full, 0.0, INK.gamma_multiply(cover));
        if !loading {
            return;
        }
        let kind = &self.kinds[self.chosen.0];
        let livery = &kind.liveries[self.livery()].0;
        let width = (free.width() * 0.8).min(free.height() * 0.8 * SHAPE);
        let rect = Rect::from_center_size(free.center(), vec2(width, width / SHAPE));
        if let Some(t) = self.thumbs.get(ui.ctx(), &kind.spec.id, livery.id) {
            picture(ui, rect, &t, Color32::from_gray(200));
        }
    }

    fn keys(&mut self, ui: &mut Ui, garage: Option<&mut Garage>) -> Outcome {
        use gilrs::Button as B;
        let pads = std::mem::take(&mut self.pad.pressed);
        let pad = |b: B| pads.contains(&b);
        let free = ui.memory(|m| m.focused().is_none());
        let key = |k: Key| free && ui.input(|i| i.key_pressed(k));
        let step = |back: bool, on: bool| i32::from(on) - i32::from(back);
        let across = step(
            key(Key::ArrowLeft) || pad(B::DPadLeft),
            key(Key::ArrowRight) || pad(B::DPadRight),
        );
        let down = step(
            key(Key::ArrowUp) || pad(B::DPadUp),
            key(Key::ArrowDown) || pad(B::DPadDown),
        );
        if across != 0 {
            self.step_livery(across);
        }
        if down != 0 {
            self.step_kind(down);
        }
        if let Some(g) = garage {
            let digits = [
                Key::Num1,
                Key::Num2,
                Key::Num3,
                Key::Num4,
                Key::Num5,
                Key::Num6,
            ];
            for (k, (angle, _)) in digits.into_iter().zip(Angle::ALL) {
                if key(k) {
                    g.orbit.view(angle);
                }
            }
            let around = step(pad(B::LeftTrigger), pad(B::RightTrigger));
            if around != 0 {
                g.orbit.view(g.orbit.angle.next(around));
            }
            let t = &mut g.exhibit.tries;
            t.doors ^= pad(B::West);
            t.lights ^= pad(B::North);
        }
        let open = egui::Popup::is_any_open(ui.ctx());
        if !open && screens::pressed(ui, Key::Escape) || pad(B::East) {
            Outcome::Back
        } else if free && screens::pressed(ui, Key::Enter) || pad(B::South) {
            self.drive()
        } else {
            Outcome::Stay
        }
    }

    fn header(&self, ui: &mut Ui, catalog: &Catalog, garage: Option<&mut Garage>) {
        let route = &catalog.schedule.net.routes[self.route.ix()];
        ui.horizontal(|ui| {
            let title = if self.rail {
                "Pick Your Train"
            } else {
                "Pick Your Bus"
            };
            theme::title(ui, title);
            ui.add_space(8.0);
            theme::route_badge(ui, route, 30.0);
            let left = ui.available_rect_before_wrap();
            let room = left.width() > 470.0;
            if room || garage.is_none() {
                let end = Rect::from_min_max(left.min, pos2(left.left() + 200.0, left.bottom()));
                theme::line(
                    ui,
                    end,
                    left.left_center(),
                    &self.headsign,
                    theme::strong(17.0),
                    TEXT,
                );
            }
            let Some(g) = garage.filter(|g| g.ready()) else {
                return;
            };
            let mut angle = g.orbit.angle;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if room {
                    // The layout runs from the right.
                    let mut all = Angle::ALL;
                    all.reverse();
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (a, label) in all {
                        if chip(ui, label, a == angle) {
                            g.orbit.view(a);
                        }
                    }
                } else {
                    let label = Angle::ALL.iter().find(|a| a.0 == angle);
                    egui::ComboBox::from_id_salt("angle")
                        .selected_text(label.map_or("", |a| a.1))
                        .show_ui(ui, |ui| {
                            for (a, label) in Angle::ALL {
                                if ui.selectable_value(&mut angle, a, label).clicked() {
                                    g.orbit.view(a);
                                }
                            }
                        });
                }
            });
        });
    }

    fn vehicles(&mut self, ui: &mut Ui) {
        let mut pick = None;
        ScrollArea::vertical()
            .id_salt("vehicles")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                let route = self.kinds.iter().filter(|k| k.sure.is_some()).count();
                theme::section(ui, "On this route");
                for k in 0..self.kinds.len() {
                    if k == route {
                        ui.add_space(8.0);
                        theme::section(
                            ui,
                            if self.rail {
                                "Other trains"
                            } else {
                                "Other buses"
                            },
                        );
                        theme::note(ui, "These do not run on this route.");
                    }
                    if self.vehicle_card(ui, k) {
                        pick = Some(k);
                    }
                }
            });
        if let Some(k) = pick {
            self.pick_kind(k);
        }
    }

    fn vehicle_card(&mut self, ui: &mut Ui, k: usize) -> bool {
        let livery = if k == self.chosen.0 {
            self.livery()
        } else {
            self.livery_for(k)
        };
        let kind = &self.kinds[k];
        let livery = kind.liveries[livery].0;
        let thumb = self.thumbs.get(ui.ctx(), &kind.spec.id, livery.id);
        let (name, series) = kind.names();
        let below = if k == self.usual.0 {
            "On today's schedule"
        } else {
            series
        };
        let width = ui.available_width();
        card(
            ui,
            vec2(width, width / SHAPE + 44.0),
            thumb,
            [name, below],
            k == self.chosen.0,
            self.reveal,
        )
        .0
    }

    fn liveries(&mut self, ui: &mut Ui) {
        let height = ui.available_height();
        let size = vec2((height - 44.0 - 8.0) * SHAPE, height - 8.0);
        let (mut pick, mut hovered) = (None, None);
        ui.style_mut().always_scroll_the_only_direction = true;
        ScrollArea::horizontal()
            .id_salt("liveries")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    for l in 0..self.kind().liveries.len() {
                        let kind = &self.kinds[self.chosen.0];
                        let livery = kind.liveries[l].0;
                        let thumb = self.thumbs.get(ui.ctx(), &kind.spec.id, livery.id);
                        let below = match livery.label {
                            Some(label) => label,
                            None if (self.chosen.0, l) == self.usual => "On today's schedule",
                            None => "",
                        };
                        let on = l == self.chosen.1;
                        let (clicked, over) =
                            card(ui, size, thumb, [livery.name, below], on, self.reveal);
                        if clicked {
                            pick = Some(l);
                        }
                        if over {
                            hovered = Some(l);
                        }
                    }
                });
            });
        self.hovered = hovered;
        if let Some(l) = pick {
            self.chosen.1 = l;
        }
    }

    fn facts(&self, ui: &mut Ui, catalog: &Catalog, units: Units) {
        ui.spacing_mut().item_spacing.y = 3.0;
        let kind = self.kind();
        let s = &kind.spec;
        let (livery, numbers) = &kind.liveries[self.livery()];
        ui.label(
            RichText::new(format!("{} {}", s.manufacturer, s.model))
                .font(theme::condensed(24.0))
                .color(Color32::WHITE),
        );
        let mut lines = Vec::new();
        // Some specs say "various".
        if s.model_years.starts_with(|c: char| c.is_ascii_digit()) {
            lines.push(format!(
                "{}, {}",
                mode_name(s.class),
                s.model_years.replace('-', "–")
            ));
        } else {
            lines.push(mode_name(s.class).to_owned());
        }
        let long = match units {
            Units::Imperial => format!("{:.0} ft", s.length * 3.280_84),
            Units::Metric => format!("{:.1} m", s.length),
        };
        lines.push(match numbers.len() {
            1 => format!("{long} long, {} seats", s.seats),
            n => format!("{n} cars, each {long} long with {} seats", s.seats),
        });
        let all: Vec<String> = numbers.iter().map(u32::to_string).collect();
        let what = match (is_rail(s.class), all.len()) {
            (true, 1) => "Car",
            (true, _) => "Cars",
            _ => "Bus",
        };
        lines.push(format!("{what} {}", all.join(", ")));
        let garages = &catalog.schedule.curated.garages;
        if let Some(g) = self
            .garage
            .as_ref()
            .and_then(|id| garages.iter().find(|g| g.id == *id))
        {
            lines.push(g.name.clone());
        }
        for l in lines {
            ui.label(RichText::new(l).font(theme::body(15.0)).color(TEXT));
        }
        theme::note(
            ui,
            match kind.sure {
                Some(Confidence::Confirmed) => "This vehicle runs on this route.",
                Some(Confidence::Inferred) => "Based on vehicles seen on this route.",
                Some(Confidence::Assumed) => {
                    "A good guess: no source says which vehicles run here."
                }
                None => "This vehicle does not run on this route.",
            },
        );
        ui.add_space(6.0);
        let label = livery.label.map(|l| format!(", {}", l.to_lowercase()));
        ui.label(
            RichText::new(format!("{}{}", livery.name, label.unwrap_or_default()))
                .font(theme::strong(15.0))
                .color(AMBER),
        );
        if let Some(n) = livery.note {
            theme::note(ui, n);
        }
    }

    /// Buttons for the parts which the vehicle has.
    fn tries(&self, ui: &mut Ui, garage: Option<&mut Garage>) {
        let Some(g) = garage.filter(|g| g.ready()) else {
            return;
        };
        let spec = &self.kind().spec;
        let has = Tries::of(spec);
        let lift = |d: &rtd_core::vehicle::Door| d.mobility_aid == Some(MobilityAid::Lift);
        let aid = if spec.doors.iter().any(lift) {
            "Lift"
        } else {
            "Ramp"
        };
        let t = &mut g.exhibit.tries;
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        ui.horizontal_wrapped(|ui| {
            for (there, on, label) in [
                (has.doors, &mut t.doors, "Doors"),
                (has.ramp, &mut t.ramp, aid),
                (has.kneel, &mut t.kneel, "Kneel"),
                (has.lights, &mut t.lights, "Lights"),
                (has.bays, &mut t.bays, "Luggage bays"),
            ] {
                if there && chip(ui, label, *on) {
                    *on = !*on;
                }
            }
        });
    }
}

/// The dark behind lists, through which the yard shows a little.
fn veil() -> Color32 {
    Color32::from_rgba_unmultiplied(PANEL.r(), PANEL.g(), PANEL.b(), 232)
}

/// Darkens the sky behind the header, and fades out downward.
fn shade(ui: &Ui, rect: Rect) {
    let mut fade = egui::Mesh::default();
    for (y, alpha) in [(rect.top(), 0.8), (rect.bottom(), 0.0)] {
        for x in [rect.left(), rect.right()] {
            fade.colored_vertex(pos2(x, y), INK.gamma_multiply(alpha));
        }
    }
    fade.add_triangle(0, 1, 2);
    fade.add_triangle(1, 2, 3);
    ui.painter().add(fade);
}

fn chip(ui: &mut Ui, label: &str, on: bool) -> bool {
    let text = RichText::new(label)
        .font(theme::strong(14.0))
        .color(if on { INK } else { TEXT });
    let fill = if on {
        AMBER
    } else {
        RAISED.gamma_multiply(0.92)
    };
    let button = egui::Button::new(text)
        .fill(fill)
        .min_size(vec2(44.0, 30.0));
    ui.add(button).clicked()
}

fn picture(ui: &Ui, rect: Rect, texture: &egui::TextureHandle, tint: Color32) {
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    ui.painter().image(texture.id(), rect, whole, tint);
}

/// A picture with two lines of text.  Returns whether the player clicked, and
/// whether the pointer is over the card.
pub fn card(
    ui: &mut Ui,
    size: Vec2,
    thumb: Option<egui::TextureHandle>,
    [name, below]: [&str; 2],
    on: bool,
    reveal: bool,
) -> (bool, bool) {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name.to_owned()));
    if on && reveal {
        response.scroll_to_me(Some(Align::Center));
    }
    if !ui.is_rect_visible(rect) {
        return (response.clicked(), false);
    }
    let lit = response.hovered() || response.has_focus();
    let top = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - 44.0));
    ui.painter()
        .rect_filled(rect, 3.0, if on { RAISED } else { PANEL });
    match thumb {
        Some(t) => {
            let gray = if on || lit { 255 } else { 215 };
            picture(ui, top, &t, Color32::from_gray(gray));
        }
        None => {
            ui.painter().rect_filled(top, 0.0, RAISED);
        }
    }
    let left = rect.left() + 9.0;
    let color = if on { Color32::WHITE } else { TEXT };
    let lines = if below.is_empty() { 22.0 } else { 30.0 };
    theme::line(
        ui,
        rect,
        pos2(left, rect.bottom() - lines),
        name,
        theme::strong(14.0),
        color,
    );
    theme::line(
        ui,
        rect,
        pos2(left, rect.bottom() - 13.0),
        below,
        theme::body(12.5),
        MUTED,
    );
    let border = match (on, lit) {
        (true, _) => Stroke::new(2.5, AMBER),
        (_, true) => Stroke::new(1.5, AMBER),
        _ => Stroke::new(1.0, LINE),
    };
    ui.painter()
        .rect_stroke(rect, 3.0, border, StrokeKind::Inside);
    (response.clicked(), response.hovered())
}

fn hint(ui: &Ui, free: Rect) {
    let text = "D-pad: vehicle and livery    LB, RB: view    X: doors    Y: lights    A: start";
    ui.painter().text(
        free.center_bottom() - vec2(0.0, 12.0),
        Align2::CENTER_BOTTOM,
        text,
        theme::body(14.0),
        TEXT,
    );
}
