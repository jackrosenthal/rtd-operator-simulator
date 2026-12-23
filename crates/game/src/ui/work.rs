//! Choosing a date, a route, and one piece of real work.

use std::sync::Arc;

use egui::{Color32, RichText, ScrollArea, Sense, Stroke, Ui, vec2};
use jiff::civil::Date;
use jiff::{Span, ToSpan};
use rtd_core::network::{Mode, RouteIx};
use rtd_core::time::ServiceTime;
use rtd_core::vehicle::VehicleClass;
use rtd_passengers::TripPlan;
use rtd_schedule::{Confidence, Day, DayType, GarageIx, Piece, SpecIx, TripQuery, VehicleIx};
use rtd_vehicles::Scheme;

use super::map::RouteMap;
use super::theme::{self, AMBER, LINE, MUTED, RAISED, TEXT};
use crate::data::{Catalog, Pending};
use crate::job::{Begin, Job};
use crate::weather;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    All,
    Bus,
    Rail,
}

/// One line of the departure list.
struct Row {
    vehicle: VehicleIx,
    /// Position in the vehicle's trips.
    trip: usize,
    start: ServiceTime,
    end: ServiceTime,
    headsign: String,
}

struct Detail {
    vehicle: VehicleIx,
    trip: usize,
    piece: Piece,
    pieces: usize,
    riders: TripPlan,
    map: RouteMap,
    specs: Vec<(SpecIx, Confidence)>,
}

pub struct WorkScreen {
    pub date: Date,
    day: Option<Arc<Day>>,
    loading: Option<Pending<Day>>,
    search: String,
    shown: Shown,
    garage: Option<GarageIx>,
    route: Option<RouteIx>,
    direction: Option<u8>,
    routes: Vec<RouteIx>,
    rows: Vec<Row>,
    scroll: bool,
    detail: Option<Detail>,
    spec: Option<SpecIx>,
    livery: Option<&'static str>,
    begin: Begin,
    weather: weather::Choice,
}

pub enum Outcome {
    Stay,
    Back,
    Drive(Box<Job>),
}

fn clock(t: ServiceTime) -> String {
    let m = t.0.div_euclid(60).rem_euclid(1440);
    let (h, half) = (m / 60, if m < 720 { "am" } else { "pm" });
    format!("{}:{:02} {half}", (h + 11) % 12 + 1, m % 60)
}

pub fn mode_name(class: VehicleClass) -> &'static str {
    match class {
        VehicleClass::TransitBus => "40-foot bus",
        VehicleClass::ArticulatedBus => "60-foot articulated bus",
        VehicleClass::Coach => "Intercity coach",
        VehicleClass::ShuttleBus => "Shuttle bus",
        VehicleClass::Cutaway => "Cutaway",
        VehicleClass::LightRail => "Light rail train",
        VehicleClass::CommuterRail => "Commuter rail train",
    }
}

impl WorkScreen {
    pub fn new(catalog: &Catalog, today: Date) -> Self {
        let date = catalog
            .schedule
            .dates()
            .map_or(today, |(a, b)| today.clamp(a, b));
        let mut out = Self {
            date,
            day: None,
            loading: None,
            search: String::new(),
            shown: Shown::All,
            garage: None,
            route: None,
            direction: None,
            routes: Vec::new(),
            rows: Vec::new(),
            scroll: false,
            detail: None,
            spec: None,
            livery: None,
            begin: Begin::FirstStop,
            weather: weather::Choice::Climate,
        };
        out.set_date(catalog, date);
        out
    }

    fn set_date(&mut self, catalog: &Catalog, date: Date) {
        self.date = date;
        let schedule = catalog.schedule.clone();
        self.loading = Some(Pending::spawn(move || schedule.day(date)));
    }

    /// For headless captures: waits for the date, and picks a route's trip.
    pub fn preselect(&mut self, catalog: &Catalog, route: &str, after: ServiceTime) {
        while self.loading.is_some() {
            self.poll(catalog);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        self.route = catalog.schedule.find_routes(route).first().copied();
        self.refresh(catalog);
        if let Some(r) = self.rows.iter().find(|r| r.start >= after) {
            let (v, t) = (r.vehicle, r.trip);
            self.select(catalog, v, t);
            self.scroll = true;
        }
    }

    fn poll(&mut self, catalog: &Catalog) {
        if let Some(day) = self.loading.as_ref().and_then(Pending::poll).flatten() {
            self.day = Some(Arc::new(day));
            self.loading = None;
            self.detail = None;
            self.refresh(catalog);
        }
    }

    /// Rebuilds the lists after a filter changed.
    fn refresh(&mut self, catalog: &Catalog) {
        let Some(day) = &self.day else { return };
        let net = &catalog.schedule.net;
        let running = day.routes();
        let mode = |r: RouteIx| net.routes[r.ix()].mode;
        let mut routes = if self.search.trim().is_empty() {
            running.clone()
        } else {
            catalog.schedule.find_routes(&self.search)
        };
        routes.retain(|r| {
            running.contains(r)
                && match self.shown {
                    Shown::All => true,
                    Shown::Bus => mode(*r) == Mode::Bus,
                    Shown::Rail => mode(*r) != Mode::Bus,
                }
                && self.garage.is_none_or(|g| {
                    let id = &net.routes[r.ix()].id;
                    catalog
                        .schedule
                        .curated
                        .routes
                        .get(id)
                        .is_some_and(|a| a.garage == Some(g))
                })
        });
        if self.search.trim().is_empty() {
            routes.sort_by_key(|r| {
                let route = &net.routes[r.ix()];
                let digits: String = route
                    .short_name
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                (
                    route.mode == Mode::Bus,
                    digits.parse::<u32>().unwrap_or(u32::MAX),
                    route.short_name.clone(),
                )
            });
        }
        self.routes = routes;
        if self.route.is_none_or(|r| !running.contains(&r)) {
            self.route = self.routes.first().copied();
        }
        self.rows = day
            .find_trips(&TripQuery {
                route: self.route,
                direction: self.direction,
                garage: self.garage,
                ..Default::default()
            })
            .into_iter()
            .map(|h| {
                let line = day.timeline(h.vehicle, h.index);
                Row {
                    vehicle: h.vehicle,
                    trip: h.index,
                    start: h.start,
                    end: line.end(),
                    headsign: line.pattern.headsign.clone(),
                }
            })
            .collect();
    }

    fn select(&mut self, catalog: &Catalog, vehicle: VehicleIx, trip: usize) {
        let Some(day) = &self.day else { return };
        let net = &catalog.schedule.net;
        let v = day.vehicle(vehicle);
        let pieces = day.pieces(vehicle);
        let Some(piece) = pieces.iter().find(|p| p.trips.contains(&trip)).cloned() else {
            return;
        };
        let riders =
            TripPlan::from_network(net, catalog.ridership.as_deref(), v.trips[trip], |_| None);
        let pattern = &net.patterns[net.trips[v.trips[trip].ix()].pattern.ix()];
        let map = RouteMap::new(net, pattern);
        let route = &net.routes[pattern.route.ix()];
        let mut specs = Vec::new();
        if let Some(a) = catalog.schedule.curated.routes.get(&route.id) {
            specs.extend(a.vehicles.iter().map(|&s| (s, a.confidence)));
            specs.extend(a.alternates.iter().map(|&s| (s, a.confidence)));
        }
        if let Some(s) = v.equipment.spec
            && !specs.iter().any(|x| x.0 == s)
        {
            specs.insert(0, (s, v.equipment.confidence));
        }
        self.spec = v.equipment.spec;
        self.detail = Some(Detail {
            vehicle,
            trip,
            pieces: pieces.len(),
            piece,
            riders,
            map,
            specs,
        });
    }

    pub fn show(&mut self, ui: &mut Ui, catalog: &Catalog) -> Outcome {
        self.poll(catalog);
        let mut outcome = Outcome::Stay;
        theme::backdrop(ui, ui.max_rect());
        egui::Frame::new()
            .inner_margin(egui::Margin {
                left: 36,
                right: 36,
                top: 22,
                bottom: 30,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    theme::title(ui, "Choose work");
                    ui.add_space(24.0);
                    self.date_picker(ui, catalog);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Back").clicked() {
                            outcome = Outcome::Back;
                        }
                    });
                });
                ui.add_space(8.0);
                let height = ui.available_height();
                let total = ui.available_width();
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 18.0;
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
                    let (a, b) = ((total * 0.27).min(330.0), (total * 0.27).min(330.0));
                    column(ui, a, &mut |ui| self.route_list(ui, catalog));
                    column(ui, b, &mut |ui| self.departures(ui, catalog));
                    column(ui, total - a - b - 36.0, &mut |ui| {
                        if let Some(job) = self.details(ui, catalog) {
                            outcome = Outcome::Drive(Box::new(job));
                        }
                    });
                });
            });
        outcome
    }

    fn date_picker(&mut self, ui: &mut Ui, catalog: &Catalog) {
        let mut date = self.date;
        let step = |d: Date, s: Span| d.checked_add(s).unwrap_or(d);
        if ui.button("‹").clicked() {
            date = step(date, -(1.day()));
        }
        ui.menu_button(
            RichText::new(date.strftime("%A, %B %-d, %Y").to_string()).font(theme::strong(17.0)),
            |ui| {
                calendar(ui, &mut date);
            },
        );
        if ui.button("›").clicked() {
            date = step(date, 1.day());
        }
        if let Some((a, b)) = catalog.schedule.dates() {
            date = date.clamp(a, b);
        }
        if date != self.date {
            self.set_date(catalog, date);
        }
        if let Some(day) = &self.day {
            let kind = match day.day_type {
                Some(DayType::Weekday) => "Weekday schedule",
                Some(DayType::Saturday) => "Saturday schedule",
                Some(DayType::Sunday) => "Sunday schedule",
                None => "No service",
            };
            let holiday = if day.holiday { ", holiday" } else { "" };
            theme::note(ui, format!("{kind}{holiday}"));
        }
        if self.loading.is_some() {
            ui.spinner();
        }
    }

    fn route_list(&mut self, ui: &mut Ui, catalog: &Catalog) {
        let net = &catalog.schedule.net;
        let mut changed = theme::segmented(
            ui,
            &mut self.shown,
            [
                (Shown::All, "All"),
                (Shown::Bus, "Bus"),
                (Shown::Rail, "Rail"),
            ],
        );
        let garages = &catalog.schedule.curated.garages;
        let name =
            |g: Option<GarageIx>| g.map_or("Every garage", |g| garages[g.0 as usize].name.as_str());
        egui::ComboBox::from_id_salt("garage")
            .selected_text(name(self.garage))
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                let all = (0..garages.len() as u16).map(|i| Some(GarageIx(i)));
                for g in std::iter::once(None).chain(all) {
                    changed |= ui.selectable_value(&mut self.garage, g, name(g)).changed();
                }
            });
        changed |= ui
            .add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Find a route or a street")
                    .desired_width(f32::INFINITY)
                    .margin(vec2(10.0, 7.0)),
            )
            .changed();
        if changed {
            self.refresh(catalog);
        }
        let mut pick = None;
        ScrollArea::vertical()
            .id_salt("routes")
            .auto_shrink([false, false])
            .show_rows(ui, 44.0, self.routes.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for &r in &self.routes[range] {
                    let route = &net.routes[r.ix()];
                    let on = self.route == Some(r);
                    if row(ui, 52.0, on, |ui, rect| {
                        let badge = egui::Rect::from_min_size(
                            rect.min + vec2(10.0, 11.0),
                            vec2(
                                if route.short_name.len() > 4 {
                                    84.0
                                } else {
                                    56.0
                                },
                                30.0,
                            ),
                        );
                        theme::paint_badge(ui, badge, route);
                        ui.painter().with_clip_rect(rect).text(
                            badge.right_center() + vec2(12.0, 0.0),
                            egui::Align2::LEFT_CENTER,
                            &route.long_name,
                            theme::body(15.0),
                            if on { Color32::WHITE } else { TEXT },
                        );
                    }) {
                        pick = Some(r);
                    }
                }
            });
        if let Some(r) = pick {
            self.route = Some(r);
            self.direction = None;
            self.detail = None;
            self.refresh(catalog);
            self.scroll = true;
        }
    }

    fn departures(&mut self, ui: &mut Ui, catalog: &Catalog) {
        if theme::segmented(
            ui,
            &mut self.direction,
            [
                (None, "Both ways"),
                (Some(0), "One way"),
                (Some(1), "Other way"),
            ],
        ) {
            self.refresh(catalog);
        }
        if self.rows.is_empty() {
            theme::note(ui, "No trips on this date.");
            return;
        }
        let chosen = self.detail.as_ref().map(|d| (d.vehicle, d.trip));
        let height = 52.0;
        let mut area = ScrollArea::vertical()
            .id_salt("departures")
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.scroll) {
            let at = self
                .rows
                .iter()
                .position(|r| Some((r.vehicle, r.trip)) == chosen)
                .unwrap_or_else(|| {
                    let eight = ServiceTime::hms(8, 0, 0);
                    self.rows.partition_point(|r| r.start < eight)
                });
            area = area.vertical_scroll_offset((at as f32 - 2.0).max(0.0) * height);
        }
        let mut pick = None;
        area.show_rows(ui, height, self.rows.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for r in &self.rows[range] {
                let on = chosen == Some((r.vehicle, r.trip));
                if row(ui, height, on, |ui, rect| {
                    let p = ui.painter().with_clip_rect(rect);
                    p.text(
                        rect.left_center() + vec2(12.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        clock(r.start),
                        theme::condensed(24.0),
                        if on { AMBER } else { Color32::WHITE },
                    );
                    p.text(
                        rect.left_center() + vec2(112.0, -9.0),
                        egui::Align2::LEFT_CENTER,
                        &r.headsign,
                        theme::body(15.0),
                        TEXT,
                    );
                    p.text(
                        rect.left_center() + vec2(112.0, 10.0),
                        egui::Align2::LEFT_CENTER,
                        format!("{} min", (r.end - r.start) / 60),
                        theme::body(13.0),
                        MUTED,
                    );
                }) {
                    pick = Some((r.vehicle, r.trip));
                }
            }
        });
        if let Some((v, t)) = pick {
            self.select(catalog, v, t);
        }
    }

    fn details(&mut self, ui: &mut Ui, catalog: &Catalog) -> Option<Job> {
        let (Some(day), Some(d)) = (&self.day, &mut self.detail) else {
            ui.centered_and_justified(|ui| {
                ui.label(theme::muted("Pick a departure to see the work.").size(18.0));
            });
            return None;
        };
        let net = &catalog.schedule.net;
        let curated = &catalog.schedule.curated;
        let v = day.vehicle(d.vehicle);
        let line = day.timeline(d.vehicle, d.trip);
        let route = &net.routes[line.pattern.route.ix()];
        ui.horizontal(|ui| {
            theme::route_badge(ui, route, 40.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(
                    RichText::new(&line.pattern.headsign)
                        .font(theme::condensed(28.0))
                        .color(Color32::WHITE),
                );
                theme::note(ui, &route.long_name);
            });
        });
        let map = (ui.available_height() * 0.36).clamp(120.0, 360.0);
        d.map.show(ui, vec2(ui.available_width(), map), route.color);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 34.0;
            let total: f32 = d.riders.stops.iter().map(|s| s.boardings).sum();
            let most = d.riders.stops.iter().map(|s| s.load).fold(0.0, f32::max);
            theme::stat(ui, clock(line.start()), "leaves");
            theme::stat(ui, clock(line.end()), "arrives");
            theme::stat(ui, line.pattern.stops.len().to_string(), "stops");
            theme::stat(ui, format!("{total:.0}"), "riders, on average");
            theme::stat(ui, format!("{most:.0}"), "aboard at the busiest");
        });

        ScrollArea::vertical()
            .id_salt("details")
            .auto_shrink([false, false])
            .max_height((ui.available_height() - 62.0).max(60.0))
            .show(ui, |ui| {
                let garage = v
                    .garage
                    .map_or("an unknown garage", |g| &curated.garages[g.0 as usize].name);
                let block = &net.blocks[v.block.ix()].label;
                theme::field(ui, "Work", |ui| {
                    ui.label(format!(
                        "Block {block}, {} trips, {} to {}",
                        d.piece.trips.len(),
                        clock(d.piece.start),
                        clock(d.piece.end)
                    ))
                });
                if d.pieces > 1 {
                    theme::field(ui, "", |ui| {
                        theme::note(ui, "The game divides long blocks among operators.");
                    });
                }
                theme::field(ui, "Garage", |ui| ui.label(garage));
                theme::field(ui, "Vehicle", |ui| {
                    if d.specs.is_empty() {
                        ui.label("Unknown");
                    }
                    let mut chosen = self.spec;
                    let label = |s: SpecIx| {
                        let spec = &curated.specs[s.0 as usize];
                        format!("{} {}", spec.manufacturer, spec.model)
                    };
                    egui::ComboBox::from_id_salt("vehicle")
                        .width(260.0)
                        .selected_text(chosen.map_or_else(String::new, label))
                        .show_ui(ui, |ui| {
                            for (s, _) in &d.specs {
                                ui.selectable_value(&mut chosen, Some(*s), label(*s));
                            }
                        });
                    self.spec = chosen;
                });
                if let Some((s, c)) = d.specs.iter().find(|s| Some(s.0) == self.spec) {
                    let class = mode_name(curated.specs[s.0 as usize].class);
                    let text = match c {
                        Confidence::Confirmed => "RTD runs the vehicle type on the route.",
                        Confidence::Inferred => "Inferred from vehicles seen on the route.",
                        Confidence::Assumed => {
                            "A plausible guess: no source says which vehicles the route uses."
                        }
                    };
                    theme::field(ui, "", |ui| theme::note(ui, format!("{class}.  {text}")));
                }
                let retired = self
                    .spec
                    .map(|s| Scheme::retired(&curated.specs[s.0 as usize].id))
                    .unwrap_or_default();
                self.livery = self.livery.filter(|l| retired.contains(l));
                if !retired.is_empty() {
                    theme::field(ui, "Livery", |ui| {
                        egui::ComboBox::from_id_salt("livery")
                            .width(260.0)
                            .selected_text(livery_name(self.livery))
                            .show_ui(ui, |ui| {
                                for l in std::iter::once(None).chain(retired.into_iter().map(Some))
                                {
                                    ui.selectable_value(&mut self.livery, l, livery_name(l));
                                }
                            });
                    });
                }
                theme::field(ui, "Weather", |ui| {
                    egui::ComboBox::from_id_salt("weather")
                        .width(260.0)
                        .selected_text(
                            weather::Choice::ALL
                                .iter()
                                .find(|w| w.0 == self.weather)
                                .map_or("", |w| w.1),
                        )
                        .show_ui(ui, |ui| {
                            for (w, label) in weather::Choice::ALL {
                                ui.selectable_value(&mut self.weather, w, label);
                            }
                        });
                });
                theme::field(ui, "Start", |ui| {
                    let report = if d.piece.relieves {
                        "At the relief point"
                    } else {
                        "At the garage"
                    };
                    theme::segmented(
                        ui,
                        &mut self.begin,
                        [
                            (Begin::Report, report),
                            (Begin::FirstStop, "At the first stop"),
                            (Begin::Free, "Free drive"),
                        ],
                    )
                });
                if self.begin == Begin::Free {
                    theme::field(ui, "", |ui| {
                        theme::note(ui, "No riders, no duties, and no schedule to keep.");
                    });
                }
            });
        ui.add_space(6.0);
        let go = theme::primary(
            ui,
            if self.begin == Begin::Free {
                "Drive"
            } else {
                "Start work"
            },
            self.spec.is_some(),
        );
        go.then(|| Job {
            date: day.date,
            block: v.block,
            block_date: v.date,
            trip: d.trip,
            stop: 0,
            begin: self.begin,
            spec: self.spec,
            livery: self.livery.map(str::to_owned),
            weather: self.weather,
            seed: crate::job::seed_for(day.date, v.block),
        })
    }
}

/// Retired liveries belong to Boulder's named routes, e.g., `boulder-bolt`.
fn livery_name(id: Option<&str>) -> String {
    id.map_or_else(
        || "Current".into(),
        |id| {
            let name = id.trim_start_matches("boulder-").to_uppercase();
            format!("{name}, retired")
        },
    )
}

/// A selectable line, painted by `paint`.
fn row(ui: &mut Ui, height: f32, on: bool, paint: impl FnOnce(&Ui, egui::Rect)) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    if on || response.hovered() || response.has_focus() {
        ui.painter().rect_filled(
            rect,
            2.0,
            if on {
                RAISED
            } else {
                RAISED.gamma_multiply(0.55)
            },
        );
    }
    if on {
        let bar = egui::Rect::from_min_size(rect.min, vec2(3.0, height));
        ui.painter().rect_filled(bar, 0.0, AMBER);
    }
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        Stroke::new(1.0, LINE.gamma_multiply(0.6)),
    );
    paint(ui, rect);
    response.clicked()
}

/// One month of days.
pub fn calendar(ui: &mut Ui, date: &mut Date) {
    ui.set_width(290.0);
    ui.horizontal(|ui| {
        if ui.button("‹").clicked() {
            *date = date.checked_sub(1.month()).unwrap_or(*date);
        }
        ui.label(RichText::new(date.strftime("%B %Y").to_string()).font(theme::condensed(22.0)));
        if ui.button("›").clicked() {
            *date = date.checked_add(1.month()).unwrap_or(*date);
        }
    });
    let first = date.first_of_month();
    let lead = first.weekday().to_sunday_zero_offset() as usize;
    egui::Grid::new("days")
        .spacing(vec2(4.0, 4.0))
        .show(ui, |ui| {
            for d in ["S", "M", "T", "W", "T", "F", "S"] {
                ui.label(theme::muted(d));
            }
            ui.end_row();
            for _ in 0..lead {
                ui.label("");
            }
            for day in 1..=date.days_in_month() {
                let Ok(d) = Date::new(date.year(), date.month(), day) else {
                    continue;
                };
                let on = d == *date;
                let text = RichText::new(day.to_string()).color(if on { theme::INK } else { TEXT });
                let button = egui::Button::new(text)
                    .fill(if on { AMBER } else { RAISED })
                    .min_size(vec2(34.0, 28.0));
                if ui.add(button).clicked() {
                    *date = d;
                }
                if (lead + day as usize).is_multiple_of(7) {
                    ui.end_row();
                }
            }
        });
}
