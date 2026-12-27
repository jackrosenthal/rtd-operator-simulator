//! Choosing where and when to fly the drone, and the display in the air.

use egui::{
    Align2, Color32, ComboBox, Context, Id, Rect, RichText, ScrollArea, Sense, Shape, Slider,
    Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use glam::DVec2;
use jiff::ToSpan;
use jiff::civil::Date;
use rtd_core::network::{Mode, Network};

use super::theme::{self, AMBER, INK, LINE, MUTED, TEXT};
use super::{hud, map, screens, work};
use crate::config::Units;
use crate::data::Catalog;
use crate::explore::board::Board;
use crate::explore::places::{self, Corner, Entry, Place};
use crate::explore::{LENS, Light, Plan};
use crate::input::Device;
use crate::show::shots::moment;
use crate::weather;

/// Width over height of the pictures of the places.
const ASPECT: f32 = 16.0 / 9.0;
/// Meters across the map around a stop.
const AROUND: f32 = 7000.0;

#[derive(Clone, Copy, PartialEq)]
enum Pick {
    /// Where the drone is.
    Here,
    Place(usize),
    Corner(usize),
}

/// The path of a route, with the color for trains.
struct Line {
    path: Vec<[f32; 2]>,
    color: Option<Color32>,
}

pub struct StartPage {
    places: Vec<Entry>,
    /// By place, once asked for.
    pictures: Vec<Option<Option<TextureHandle>>>,
    corners: Vec<Corner>,
    lines: Vec<Line>,
    search: String,
    found: Vec<usize>,
    pick: Pick,
    /// East and north of the drone in flight.
    here: DVec2,
    date: Date,
    /// Minutes since midnight.
    minute: f64,
    weather: weather::Choice,
    dates: (Date, Date),
}

pub enum Outcome {
    Stay,
    Back,
    Fly(Plan),
}

impl StartPage {
    pub fn new(catalog: &Catalog, today: Date) -> Self {
        let net = &catalog.schedule.net;
        let places = places::list(None).unwrap_or_else(|e| {
            tracing::error!("no places to fly to: {e:#}");
            Vec::new()
        });
        let dates = catalog.schedule.dates().unwrap_or((today, today));
        let date = today.clamp(dates.0, dates.1);
        let mut out = Self {
            pictures: places.iter().map(|_| None).collect(),
            places,
            corners: places::corners(net),
            lines: lines(net),
            search: String::new(),
            found: Vec::new(),
            pick: Pick::Place(0),
            here: DVec2::ZERO,
            date,
            minute: 0.0,
            weather: weather::Choice::Climate,
            dates,
        };
        out.set_time("sunset-90");
        out
    }

    /// Shows what a flight has now, with the drone at `here`.
    pub fn resume(&mut self, plan: &Plan, now: f64, here: DVec2) {
        self.here = here;
        let days = (now / 86_400.0).floor();
        self.date = plan
            .date
            .checked_add((days as i64).days())
            .unwrap_or(plan.date);
        self.minute = ((now - days * 86_400.0) / 60.0).floor();
        self.weather = plan.weather;
        self.pick = Pick::Here;
    }

    fn set_time(&mut self, text: &str) {
        if let Ok(t) = moment(text, self.date) {
            self.minute = (t / 60.0).round();
        }
    }

    pub fn plan(&self) -> Plan {
        Plan {
            place: match self.pick {
                Pick::Here => None,
                Pick::Place(i) => self.places.get(i).map(Place::from),
                Pick::Corner(i) => Some(self.corners[i].place()),
            },
            date: self.date,
            time: self.minute * 60.0,
            weather: self.weather,
        }
    }

    /// `flying` while a flight waits behind the page.
    pub fn show(&mut self, ui: &mut Ui, flying: bool) -> Outcome {
        if !flying && self.pick == Pick::Here {
            self.pick = Pick::Place(0);
        }
        let mut outcome = Outcome::Stay;
        screens::page(ui, 1180.0, |ui| {
            let popup = egui::Popup::is_any_open(ui.ctx());
            if screens::heading(ui, "Explore") && !popup {
                outcome = Outcome::Back;
            }
            let (width, height) = (ui.available_width(), ui.available_height());
            let list = (width * 0.33).min(380.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 24.0;
                let column = |ui: &mut Ui, width: f32, add: &mut dyn FnMut(&mut Ui)| {
                    ui.allocate_ui_with_layout(
                        vec2(width, height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(width);
                            add(ui);
                        },
                    );
                };
                column(ui, list, &mut |ui| self.list(ui, flying));
                column(ui, width - list - 24.0, &mut |ui| {
                    if self.details(ui, flying) {
                        outcome = Outcome::Fly(self.plan());
                    }
                });
            });
        });
        outcome
    }

    /// The places, or what the search found.
    fn list(&mut self, ui: &mut Ui, flying: bool) {
        let field = egui::TextEdit::singleline(&mut self.search)
            .hint_text("Find a stop or a station")
            .desired_width(f32::INFINITY)
            .margin(vec2(10.0, 7.0));
        if ui.add(field).changed() {
            self.found = places::search(&self.corners, &self.search);
            if let Some(&first) = self.found.first() {
                self.pick = Pick::Corner(first);
            }
        }
        ui.add_space(6.0);
        let mut pick = None;
        let searching = !self.search.trim().is_empty();
        if searching && self.found.is_empty() {
            theme::note(ui, "No stop has this name.");
            return;
        }
        ScrollArea::vertical()
            .id_salt(("explore", searching))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut entry = |ui: &mut Ui, to: Pick, name: &str, detail: &str| {
                    let on = self.pick == to;
                    let height = if detail.is_empty() { 46.0 } else { 56.0 };
                    let chosen = work::row(ui, height, on, |ui, rect| {
                        let left = rect.left_center() + vec2(14.0, 0.0);
                        let color = if on { Color32::WHITE } else { TEXT };
                        if detail.is_empty() {
                            theme::line(ui, rect, left, name, theme::condensed(22.0), color);
                        } else {
                            let up = left - vec2(0.0, 10.0);
                            theme::line(ui, rect, up, name, theme::strong(16.0), color);
                            let down = left + vec2(0.0, 12.0);
                            theme::line(ui, rect, down, detail, theme::body(13.0), MUTED);
                        }
                    });
                    if chosen {
                        pick = Some(to);
                    }
                };
                if searching {
                    for &i in &self.found {
                        let c = &self.corners[i];
                        entry(ui, Pick::Corner(i), &c.name, &routes(c));
                    }
                    return;
                }
                if flying {
                    entry(ui, Pick::Here, "Stay here", "");
                }
                for (i, p) in self.places.iter().enumerate() {
                    entry(ui, Pick::Place(i), &p.name, "");
                }
            });
        self.pick = pick.unwrap_or(self.pick);
    }

    /// Returns true to take off.
    fn details(&mut self, ui: &mut Ui, flying: bool) -> bool {
        ui.spacing_mut().item_spacing.x = 8.0;
        let below = 290.0;
        let space = vec2(
            ui.available_width(),
            (ui.available_height() - below).max(120.0),
        );
        let size = vec2(space.x.min(space.y * ASPECT), space.y.min(space.x / ASPECT));
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let name = match self.pick {
            Pick::Here => {
                self.chart(ui, rect, self.here);
                "Stay here".to_owned()
            }
            Pick::Place(i) if i < self.places.len() => {
                match self.picture(ui.ctx(), i) {
                    Some(id) => {
                        let all = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                        ui.painter().image(id, rect, all, Color32::WHITE);
                    }
                    None => self.chart(ui, rect, Place::from(&self.places[i]).look.truncate()),
                }
                self.places[i].name.clone()
            }
            Pick::Place(_) => String::new(),
            Pick::Corner(i) => {
                self.chart(ui, rect, self.corners[i].at);
                self.corners[i].name.clone()
            }
        };
        let frame = Stroke::new(1.0, LINE);
        ui.painter()
            .rect_stroke(rect, 0.0, frame, StrokeKind::Inside);
        ui.label(
            RichText::new(name)
                .font(theme::condensed(30.0))
                .color(Color32::WHITE),
        );
        theme::field(ui, "Date", |ui| self.date_field(ui));
        theme::field(ui, "Time", |ui| {
            let slider = Slider::new(&mut self.minute, 0.0..=1439.0)
                .step_by(5.0)
                .show_value(false);
            ui.add(slider);
            let text = plain_clock(self.minute * 60.0);
            let (rect, _) = ui.allocate_exact_size(vec2(84.0, 30.0), Sense::hover());
            let font = theme::strong(17.0);
            theme::line(ui, rect, rect.left_center(), &text, font, Color32::WHITE);
        });
        theme::field(ui, "", |ui| {
            for (name, time) in [
                ("Sunrise", "sunrise+20"),
                ("Noon", "12:00"),
                ("Sunset", "sunset-20"),
                ("Night", "sunset+90"),
            ] {
                if ui.button(name).clicked() {
                    self.set_time(time);
                }
            }
        });
        theme::field(ui, "Weather", |ui| sky(ui, &mut self.weather));
        ui.add_space(4.0);
        theme::primary(ui, if flying { "Go" } else { "Fly" }, true)
    }

    fn date_field(&mut self, ui: &mut Ui) {
        let mut date = self.date;
        if ui.button("‹").clicked() {
            date = date.checked_sub(1.day()).unwrap_or(date);
        }
        let text = date.strftime("%A, %B %-d, %Y").to_string();
        ui.menu_button(RichText::new(text).font(theme::strong(16.0)), |ui| {
            work::calendar(ui, &mut date);
        });
        if ui.button("›").clicked() {
            date = date.checked_add(1.day()).unwrap_or(date);
        }
        self.date = date.clamp(self.dates.0, self.dates.1);
    }

    fn picture(&mut self, ctx: &Context, i: usize) -> Option<egui::TextureId> {
        let id = &self.places[i].id;
        let load = || {
            let bytes = rtd_core::assets::bytes(&format!("menu/places/{id}.jpg")).ok()?;
            let picture = image::load_from_memory(&bytes).ok()?.into_rgba8();
            let size = [picture.width() as usize, picture.height() as usize];
            let picture = egui::ColorImage::from_rgba_unmultiplied(size, &picture);
            Some(ctx.load_texture(id, picture, TextureOptions::LINEAR))
        };
        let texture = self.pictures[i].get_or_insert_with(load);
        texture.as_ref().map(TextureHandle::id)
    }

    /// RTD's network around a point.
    fn chart(&self, ui: &Ui, rect: Rect, middle: DVec2) {
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, INK);
        let scale = rect.width() / AROUND;
        let middle = middle.as_vec2();
        let at = |q: &[f32; 2]| rect.center() + vec2(q[0] - middle.x, middle.y - q[1]) * scale;
        let edge = rect.expand(40.0);
        let draw = |line: &Line, stroke: Stroke| {
            let points: Vec<_> = line.path.iter().map(at).collect();
            // Only the parts in sight.
            for run in points.split(|q| !edge.contains(*q)) {
                if run.len() > 1 {
                    p.add(Shape::line(run.to_vec(), stroke));
                }
            }
        };
        for l in self.lines.iter().filter(|l| l.color.is_none()) {
            draw(l, Stroke::new(2.0, LINE));
        }
        for l in &self.lines {
            if let Some(c) = l.color {
                draw(l, Stroke::new(3.0, c));
            }
        }
        p.circle(rect.center(), 7.0, AMBER, Stroke::new(3.0, INK));
    }
}

/// The longest pattern of each route.
fn lines(net: &Network) -> Vec<Line> {
    let mut best: Vec<Option<usize>> = vec![None; net.routes.len()];
    for (i, p) in net.patterns.iter().enumerate() {
        let stops = |i: usize| net.patterns[i].stops.len();
        let slot = &mut best[p.route.ix()];
        if slot.is_none_or(|b| stops(b) < p.stops.len()) {
            *slot = Some(i);
        }
    }
    let best = best.into_iter().enumerate();
    best.filter_map(|(r, p)| {
        let route = &net.routes[r];
        let [red, green, blue] = route.color.map(|c| c.max(60));
        Some(Line {
            path: map::trace(net, &net.patterns[p?], 40.0),
            color: (route.mode != Mode::Bus).then(|| Color32::from_rgb(red, green, blue)),
        })
    })
    .collect()
}

fn routes(c: &Corner) -> String {
    /// Names on one line of the list.
    const FIT: usize = 9;
    let what = if c.routes.len() == 1 {
        "Route"
    } else {
        "Routes"
    };
    let more = if c.routes.len() > FIT { ", …" } else { "" };
    let names: Vec<&str> = c.routes.iter().take(FIT).map(String::as_str).collect();
    format!("{what} {}{more}", names.join(", "))
}

fn sky(ui: &mut Ui, weather: &mut weather::Choice) {
    let label = weather::Choice::ALL.iter().find(|w| w.0 == *weather);
    ComboBox::from_id_salt("sky")
        .width(260.0)
        .height(400.0)
        .selected_text(label.map_or("", |w| w.1))
        .show_ui(ui, |ui| {
            for (w, label) in weather::Choice::ALL {
                ui.selectable_value(weather, w, label);
            }
        });
}

/// Without the seconds.
fn plain_clock(t: f64) -> String {
    let m = (t / 60.0).floor() as i64;
    let half = if m % 1440 < 720 { "am" } else { "pm" };
    format!("{}:{:02} {half}", (m / 60 + 11) % 12 + 1, m % 60)
}

/// What the display in the air shows.
pub struct Readout {
    /// Seconds of the service day.
    pub time: f64,
    pub date: Date,
    pub sky: &'static str,
    pub celsius: f32,
    /// Meters above the ground, and meters per second.
    pub height: f64,
    pub speed: f64,
    /// How much faster than normal the clock runs, if so.
    pub pace: Option<f64>,
    pub device: Device,
    /// Names of the buttons for the menu, for the display, and for a picture.
    pub menu: Option<String>,
    pub hide: Option<String>,
    pub picture: Option<String>,
    pub message: Option<String>,
}

fn glass(ctx: &Context, name: &str, anchor: Align2, offset: egui::Vec2, add: impl FnOnce(&mut Ui)) {
    egui::Area::new(Id::unique(name))
        .anchor(anchor, offset)
        .interactable(false)
        .show(ctx, |ui| {
            theme::glass().show(ui, add);
        });
}

/// `cover` darkens the picture from 0 to 1.
pub fn display(ctx: &Context, r: &Readout, units: Units, shown: bool, controls: bool, cover: f32) {
    if cover > 0.0 {
        let layer = egui::LayerId::background();
        let dark = INK.gamma_multiply(cover);
        ctx.layer_painter(layer)
            .rect_filled(ctx.content_rect(), 0.0, dark);
    }
    if let Some(m) = &r.message {
        glass(
            ctx,
            "drone-message",
            Align2::RIGHT_TOP,
            vec2(-16.0, 16.0),
            |ui| {
                ui.set_max_width(420.0);
                ui.label(RichText::new(m).size(15.0));
            },
        );
    }
    if !shown {
        return;
    }
    glass(ctx, "drone", Align2::LEFT_BOTTOM, vec2(12.0, -10.0), |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let clock = RichText::new(hud::clock(r.time)).font(theme::condensed(26.0));
        ui.horizontal(|ui| {
            ui.label(clock.color(Color32::WHITE));
            if let Some(pace) = r.pace {
                let text = RichText::new(format!("{pace:.0}×"));
                ui.label(text.font(theme::condensed(26.0)).color(AMBER));
            }
        });
        let date = r.date.strftime("%A, %B %-d, %Y");
        ui.label(theme::muted(date.to_string()).size(14.0));
        let sky = format!("{}, {}", r.sky, units.temperature(r.celsius));
        ui.label(theme::muted(sky).size(14.0));
        let (height, speed) = (units.distance(r.height), units.speed(r.speed));
        ui.label(RichText::new(format!("{height} up, {speed}")).size(15.0));
    });
    if controls {
        let offset = vec2(-12.0, -10.0);
        glass(ctx, "drone-controls", Align2::RIGHT_BOTTOM, offset, |ui| {
            egui::Grid::new("drone-keys")
                .spacing(vec2(16.0, 3.0))
                .show(ui, |ui| {
                    for (key, what) in keys(r) {
                        ui.label(RichText::new(key).font(theme::strong(14.0)).color(AMBER));
                        ui.label(RichText::new(what).size(14.0));
                        ui.end_row();
                    }
                });
        });
    }
}

/// The next departures from the stop below.
pub fn departures(ctx: &Context, b: &Board, net: &Network) {
    glass(
        ctx,
        "drone-departures",
        Align2::LEFT_TOP,
        vec2(12.0, 12.0),
        |ui| {
            ui.set_width(380.0);
            let title = RichText::new(&b.name).font(theme::condensed(22.0));
            ui.label(title.color(Color32::WHITE));
            if b.rows.is_empty() {
                theme::note(ui, "No departures in the next two hours");
            }
            for row in &b.rows {
                ui.horizontal(|ui| {
                    theme::route_badge(ui, &net.routes[row.route.ix()], 22.0);
                    let (left, width) = (ui.cursor().left(), ui.available_width());
                    let (rect, _) = ui.allocate_exact_size(vec2(width, 22.0), Sense::hover());
                    let clip = rect.with_max_x(left + width - 118.0);
                    let font = theme::body(15.0);
                    theme::line(ui, clip, clip.left_center(), &row.headsign, font, TEXT);
                    let p = ui.painter();
                    if let Some(gate) = &row.gate {
                        let at = pos2(clip.right() + 22.0, rect.center().y);
                        p.text(at, Align2::CENTER_CENTER, gate, theme::strong(14.0), MUTED);
                    }
                    // Two minutes make a bus late in the eyes of a rider.
                    let color = if row.late >= 120.0 {
                        AMBER
                    } else {
                        Color32::WHITE
                    };
                    let wait = match (row.wait / 60.0) as u32 {
                        0 => "Now".to_owned(),
                        m => format!("{m} min"),
                    };
                    let at = rect.right_center();
                    p.text(at, Align2::RIGHT_CENTER, wait, theme::strong(15.0), color);
                });
            }
        },
    );
}

fn keys(r: &Readout) -> Vec<(String, &'static str)> {
    let fixed: &[(&str, &str)] = if r.device == Device::Keyboard {
        &[
            ("W A S D", "Fly"),
            ("E, Q", "Climb, sink"),
            ("Arrows, or right mouse button", "Look around"),
            ("Shift, Ctrl", "Faster, slower"),
            ("Mouse wheel", "Zoom"),
            ("Comma, period", "Slower, faster clock"),
            ("T", "Departures"),
            ("P", "Freeze the moment for a picture"),
            ("H", "Hide the controls"),
        ]
    } else {
        &[
            ("Left stick", "Fly"),
            ("Right, left trigger", "Climb, sink"),
            ("Right stick", "Look around"),
            ("Right, left bumper", "Faster, slower"),
            ("D-pad up, down", "Zoom"),
            ("D-pad left, right", "Slower, faster clock"),
            ("View", "Departures"),
            ("X", "Freeze the moment for a picture"),
            ("Y", "Hide the controls"),
        ]
    };
    let mut all: Vec<_> = fixed.iter().map(|&(k, w)| (k.to_owned(), w)).collect();
    let bound = [
        (&r.hide, "Hide the display"),
        (&r.picture, "Save a picture"),
        (&r.menu, "Menu"),
    ];
    all.extend(bound.into_iter().filter_map(|(k, w)| Some((k.clone()?, w))));
    all
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StillChoice {
    Save,
    Continue,
}

/// The light and the lens for a picture of a moment which stands still.
pub fn still(ctx: &Context, light: &mut Light, zoom: &mut f64) -> Option<StillChoice> {
    const DAY: f64 = 86_400.0;
    const MINUTES: f64 = DAY / 60.0 - 1.0;
    let mut out = None;
    egui::Area::new(Id::unique("still"))
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -10.0))
        .show(ctx, |ui| {
            theme::glass().show(ui, |ui| {
                ui.set_width(480.0);
                ui.spacing_mut().slider_width = 230.0;
                theme::field(ui, "Time of day", |ui| {
                    let start = (light.time / DAY).floor() * DAY;
                    let mut minute = ((light.time - start) / 60.0).min(MINUTES);
                    let slider = Slider::new(&mut minute, 0.0..=MINUTES).show_value(false);
                    if ui.add(slider).changed() {
                        light.time = start + minute * 60.0;
                    }
                    ui.label(RichText::new(plain_clock(light.time)).font(theme::strong(15.0)));
                });
                theme::field(ui, "Weather", |ui| sky(ui, &mut light.weather));
                theme::field(ui, "Zoom", |ui| {
                    let slider = Slider::new(zoom, 1.0..=LENS).logarithmic(true);
                    ui.add(slider.show_value(false));
                    ui.label(RichText::new(format!("{zoom:.1}×")).font(theme::strong(15.0)));
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if theme::primary(ui, "Save the picture", true) {
                        out = Some(StillChoice::Save);
                    }
                    if theme::primary(ui, "Continue", true) {
                        out = Some(StillChoice::Continue);
                    }
                });
            });
        });
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuChoice {
    Continue,
    Change,
    Settings,
    Quit,
}

/// The menu over a flight which waits.
pub fn menu(ui: &mut Ui) -> Option<MenuChoice> {
    let full = ui.max_rect();
    ui.painter()
        .rect_filled(full, 0.0, Color32::from_rgba_unmultiplied(8, 11, 14, 170));
    let rect = Rect::from_min_max(
        full.min + vec2(full.width() * 0.09, full.height() * 0.18),
        full.max,
    );
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let ui = &mut ui;
    theme::title(ui, "Explore");
    ui.add_space(16.0);
    let mut out = None;
    for (label, c) in [
        ("Continue", MenuChoice::Continue),
        ("Place, time, and weather", MenuChoice::Change),
        ("Settings", MenuChoice::Settings),
        ("Main menu", MenuChoice::Quit),
    ] {
        if theme::menu_entry(ui, label, true) {
            out = Some(c);
        }
    }
    out
}
