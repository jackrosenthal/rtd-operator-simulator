//! Choosing a date, a route, and one piece of real work.

use std::sync::Arc;

use egui::{Color32, RichText, ScrollArea, Sense, Stroke, Ui, vec2};
use jiff::civil::Date;
use jiff::{Span, ToSpan};
use rtd_core::network::{Mode, PatternIx, RouteIx};
use rtd_core::time::ServiceTime;
use rtd_core::vehicle::VehicleClass;
use rtd_passengers::TripPlan;
use rtd_schedule::{Day, DayType, GarageIx, Piece, TripQuery, VehicleIx};

use super::map::RouteMap;
use super::theme::{AMBER, LINE, MUTED, RAISED, TEXT};
use super::{screens, theme};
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
    pattern: PatternIx,
    piece: Piece,
    pieces: usize,
    riders: TripPlan,
    map: RouteMap,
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
    begin: Begin,
    weather: weather::Choice,
    /// The player looks for a trip to ride along on.
    riding: bool,
    /// Where a rider gets on.
    stop: usize,
}

pub enum Outcome {
    Stay,
    Back,
    /// With the schedule's vehicle; the player picks one next.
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
            begin: Begin::FirstStop,
            weather: weather::Choice::Climate,
            riding: false,
            stop: 0,
        };
        out.set_date(catalog, date);
        out
    }

    /// For somebody who rides along.
    pub fn ride(catalog: &Catalog, today: Date) -> Self {
        Self {
            riding: true,
            ..Self::new(catalog, today)
        }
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

    /// The day, and the vehicle of the trip which the player looks at.
    pub fn chosen(&self) -> Option<(Arc<Day>, VehicleIx)> {
        Some((self.day.clone()?, self.detail.as_ref()?.vehicle))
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
        let running = day.routes(self.garage);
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
                // The night before belongs to the date before.
                after: Some(ServiceTime(0)),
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
        // The same stop on another trip of the pattern.
        self.stop = match &self.detail {
            Some(d) if d.pattern == net.trips[v.trips[trip].ix()].pattern => self.stop,
            _ => 0,
        };
        self.detail = Some(Detail {
            vehicle,
            trip,
            pattern: net.trips[v.trips[trip].ix()].pattern,
            pieces: pieces.len(),
            piece,
            riders,
            map,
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
                    theme::title(
                        ui,
                        if self.riding {
                            "Ride Along"
                        } else {
                            "Pick a Route"
                        },
                    );
                    ui.add_space(24.0);
                    self.date_picker(ui, catalog);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let escape = screens::escape(ui) && !egui::Popup::is_any_open(ui.ctx());
                        if ui.button("Back").clicked() || escape {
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
            |g: Option<GarageIx>| g.map_or("All garages", |g| garages[g.0 as usize].name.as_str());
        if !self.riding {
            egui::ComboBox::from_id_salt("garage")
                .selected_text(name(self.garage))
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    let all = (0..garages.len() as u16).map(|i| Some(GarageIx(i)));
                    for g in std::iter::once(None).chain(all) {
                        changed |= ui.selectable_value(&mut self.garage, g, name(g)).changed();
                    }
                });
        }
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
                        theme::line(
                            ui,
                            rect,
                            badge.right_center() + vec2(12.0, 0.0),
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
                (None, "Both directions"),
                (Some(0), "One way"),
                (Some(1), "Other way"),
            ],
        ) {
            self.refresh(catalog);
        }
        if self.rows.is_empty() {
            theme::note(ui, "No trips on this day.");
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
                    let left = rect.left_center() + vec2(112.0, -9.0);
                    theme::line(ui, rect, left, &r.headsign, theme::body(15.0), TEXT);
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
                ui.label(theme::muted("Pick a departure to see the trip.").size(18.0));
            });
            return None;
        };
        let net = &catalog.schedule.net;
        let curated = &catalog.schedule.curated;
        let v = day.vehicle(d.vehicle);
        let kind = v.equipment.spec.map(|s| &curated.specs[s.0 as usize]);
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
            theme::stat(ui, format!("{most:.0}"), "on board at the busiest");
        });

        ScrollArea::vertical()
            .id_salt("details")
            .auto_shrink([false, false])
            .max_height((ui.available_height() - 62.0).max(60.0))
            .show(ui, |ui| {
                if self.riding {
                    theme::field(ui, "Vehicle", |ui| {
                        ui.label(kind.map_or("Unknown", |s| mode_name(s.class)))
                    });
                    sky(ui, &mut self.weather);
                    theme::field(ui, "Get on", |ui| {
                        // Nobody gets on at the end of the line.
                        let stops = &line.pattern.stops[..line.pattern.stops.len() - 1];
                        let label = |i: usize| {
                            let name = &net.stops[stops[i].stop.ix()].name;
                            format!("{}  {name}", clock(line.departure(i)))
                        };
                        egui::ComboBox::from_id_salt("stop")
                            .width(360.0)
                            .selected_text(label(self.stop))
                            .show_ui(ui, |ui| {
                                for i in (0..stops.len()).filter(|&i| stops[i].pickup) {
                                    ui.selectable_value(&mut self.stop, i, label(i));
                                }
                            });
                    });
                    return;
                }
                let garage = v
                    .garage
                    .map_or("an unknown garage", |g| &curated.garages[g.0 as usize].name);
                let block = &net.blocks[v.block.ix()].label;
                theme::field(ui, "Block", |ui| {
                    ui.label(format!(
                        "{block}, {} trips, {} to {}",
                        d.piece.trips.len(),
                        clock(d.piece.start),
                        clock(d.piece.end)
                    ))
                });
                if d.pieces > 1 {
                    theme::field(ui, "", |ui| {
                        theme::note(ui, "Long blocks are split between operators.");
                    });
                }
                theme::field(ui, "Garage", |ui| ui.label(garage));
                theme::field(ui, "Vehicle", |ui| {
                    ui.label(kind.map_or_else(
                        || "Unknown".into(),
                        |s| format!("{} {}", s.manufacturer, s.model),
                    ))
                });
                sky(ui, &mut self.weather);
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
                        theme::note(ui, "No riders and no schedule.  Just drive.");
                    });
                }
            });
        ui.add_space(6.0);
        let go = if self.riding {
            "Get on"
        } else if v.mode == Mode::Bus {
            "Pick your bus"
        } else {
            "Pick your train"
        };
        theme::primary(ui, go, kind.is_some()).then(|| Job {
            date: day.date,
            block: v.block,
            block_date: v.date,
            trip: d.trip,
            stop: self.stop,
            begin: self.begin,
            spec: v.equipment.spec,
            livery: None,
            numbers: Vec::new(),
            weather: self.weather,
            seed: crate::job::seed_for(day.date, v.block),
        })
    }
}

fn sky(ui: &mut Ui, weather: &mut weather::Choice) {
    let name = |w: weather::Choice| {
        let known = weather::Choice::ALL.iter().find(|k| k.0 == w);
        known.map_or("", |k| k.1)
    };
    theme::field(ui, "Weather", |ui| {
        egui::ComboBox::from_id_salt("weather")
            .width(260.0)
            .selected_text(name(*weather))
            .show_ui(ui, |ui| {
                for (w, label) in weather::Choice::ALL {
                    ui.selectable_value(weather, w, label);
                }
            });
    });
}

/// A selectable line, painted by `paint`.
pub(super) fn row(ui: &mut Ui, height: f32, on: bool, paint: impl FnOnce(&Ui, egui::Rect)) -> bool {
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
