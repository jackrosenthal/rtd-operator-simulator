//! Full-screen menus apart from work and settings.

use egui::{Align, Color32, Layout, Rect, RichText, ScrollArea, Ui, pos2, vec2};
use rtd_ops::career::{Career, Standing};
use rtd_ops::debrief::Debrief;
use rtd_ops::rules::Severity;

use super::hud::plain;
use super::logo;
use super::poster;
use super::theme::{self, AMBER, GREEN, MUTED, RED, TEXT};
use crate::data::Missing;
use crate::scenario::{self, Scenario};

/// Centers a column of a menu, and draws the backdrop.
pub fn page<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let full = ui.max_rect();
    theme::backdrop(ui, full);
    let width = width.min(full.width() - 32.0);
    let left = full.center().x - width / 2.0;
    let rect = Rect::from_min_max(
        pos2(left, full.top() + 28.0),
        pos2(left + width, full.bottom() - 28.0),
    );
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    add(&mut child)
}

/// A new press of Escape, without the repeats of a held key.
pub fn escape(ui: &Ui) -> bool {
    pressed(ui, egui::Key::Escape)
}

/// A new press of a key, without the repeats of a held one.
pub fn pressed(ui: &Ui, wanted: egui::Key) -> bool {
    let new = |e: &egui::Event| {
        matches!(
            e,
            egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                ..
            } if *key == wanted
        )
    };
    ui.input(|i| i.events.iter().any(new))
}

/// The title with a way back.
pub fn heading(ui: &mut Ui, text: &str) -> bool {
    let mut back = false;
    ui.horizontal(|ui| {
        theme::title(ui, text);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            back = theme::secondary(ui, "Back");
        });
    });
    ui.add_space(10.0);
    back || escape(ui)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleChoice {
    Resume,
    Work,
    Suggested,
    Tutorial,
    Extras,
    Career,
    Settings,
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtrasChoice {
    Explore,
    Race,
    Ride,
}

/// The entries of the extras, each with a line about what the player does there.
const EXTRAS: &[(&str, &str, ExtrasChoice)] = &[
    (
        "Explore",
        "Fly a drone over the city, on any day and in any weather.",
        ExtrasChoice::Explore,
    ),
    (
        "Bus Race",
        "Race buses through the city, alone or on your local network.",
        ExtrasChoice::Race,
    ),
    (
        "Ride Along",
        "Sit in any seat while the computer drives.",
        ExtrasChoice::Ride,
    ),
];

/// The picture behind the title, the welcome, the lessons, and the extras.
pub struct Scenic<'a> {
    /// 0 shows the picture, and 1 hides it.
    pub cover: f32,
    pub caption: &'a str,
    /// Drawn here; otherwise, the renderer drew the picture already.
    pub still: Option<egui::TextureId>,
    /// A [`super::poster`] in front of the picture, with the opacity.
    pub poster: Option<(egui::TextureId, f32)>,
}

/// Like [`page`] in front of the city, with the column on the left.
pub fn aside<R>(ui: &mut Ui, width: f32, scenic: &Scenic<'_>, add: impl FnOnce(&mut Ui) -> R) -> R {
    let full = ui.max_rect();
    let left = (full.width() * 0.09).max(24.0);
    let width = width.min(full.width() - left - 24.0);
    behind(ui, scenic, (left + width) / full.width() / 0.34);
    let rect = Rect::from_min_max(
        full.min + vec2(left, 28.0),
        pos2(full.left() + left + width, full.bottom() - 28.0),
    );
    add(&mut ui.new_child(egui::UiBuilder::new().max_rect(rect)))
}

/// Draws the city.  A `reach` above 1 widens the dark side, for columns wider
/// than the title's.
pub fn behind(ui: &Ui, scenic: &Scenic<'_>, reach: f32) {
    let full = ui.max_rect();
    shade(ui, full, scenic, reach);
    theme::stripes(ui, full);
}

/// Darkens a picture so that the menu and the caption stay readable.
fn shade(ui: &Ui, full: Rect, s: &Scenic<'_>, reach: f32) {
    let p = ui.painter();
    if let Some(id) = s.still {
        let all = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        p.image(id, full, all, Color32::WHITE);
    }
    if let Some((id, opacity)) = s.poster {
        let tint = Color32::WHITE.gamma_multiply(opacity);
        p.image(id, full, poster::crop(full.size()), tint);
    }
    let mut fade = egui::Mesh::default();
    let mut band = |a: Rect, across: bool, stops: &[(f32, f32)]| {
        let first = fade.vertices.len() as u32;
        for (i, &(at, dark)) in stops.iter().enumerate() {
            let c = theme::INK.gamma_multiply(dark);
            let ends = if across {
                let x = a.left() + a.width() * at;
                [pos2(x, a.top()), pos2(x, a.bottom())]
            } else {
                let y = a.top() + a.height() * at;
                [pos2(a.left(), y), pos2(a.right(), y)]
            };
            for e in ends {
                fade.colored_vertex(e, c);
            }
            if i > 0 {
                let k = first + 2 * i as u32;
                fade.add_triangle(k - 2, k - 1, k);
                fade.add_triangle(k - 1, k, k + 1);
            }
        }
    };
    // The title's few, large words need less than a page of text, and the
    // picture shows best beside them.
    let stops = if reach > 1.0 {
        [
            (0.0, 0.86),
            (0.16, 0.8),
            (0.28, 0.62),
            (0.38, 0.38),
            (0.47, 0.17),
            (0.55, 0.05),
            (0.62, 0.0),
        ]
    } else {
        [
            (0.0, 0.64),
            (0.12, 0.58),
            (0.2, 0.45),
            (0.27, 0.27),
            (0.33, 0.11),
            (0.37, 0.03),
            (0.4, 0.0),
        ]
    };
    let mut side = full;
    side.set_width(full.width() * reach.max(1.0));
    // Eased, since a straight ramp shows an edge.
    band(side, true, &stops);
    let mut foot = full;
    foot.min.y = full.bottom() - 110.0;
    band(foot, false, &[(0.0, 0.0), (0.45, 0.16), (1.0, 0.5)]);
    p.add(egui::Shape::mesh(fade));
    p.rect_filled(full, 0.0, theme::INK.gamma_multiply(s.cover));
    let at = full.right_bottom() - vec2(28.0, 32.0);
    let color = TEXT.gamma_multiply(0.92 * (1.0 - s.cover));
    p.text(
        at,
        egui::Align2::RIGHT_BOTTOM,
        s.caption,
        theme::strong(16.0),
        color,
    );
}

/// `ready` once the schedule is there.
pub fn title(
    ui: &mut Ui,
    saved: Option<&str>,
    date: &str,
    ready: bool,
    scenic: &Scenic<'_>,
) -> Option<TitleChoice> {
    let full = ui.max_rect();
    behind(ui, scenic, 1.0);
    let mut choice = None;
    let left = (full.width() * 0.09).max(24.0);
    let rect = Rect::from_min_max(
        full.min + vec2(left, (full.height() * 0.1).max(16.0)),
        full.max - vec2(24.0, 24.0),
    );
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let ui = &mut ui;
    logo::title(ui, date, TEXT);
    ui.add_space(18.0);
    ui.spacing_mut().item_spacing.y = 0.0;
    if let Some(s) = saved {
        if theme::menu_entry(ui, "Resume Shift", ready) {
            choice = Some(TitleChoice::Resume);
        }
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            ui.label(theme::muted(s).size(14.0));
        });
    }
    for (label, c, needs) in [
        ("Pick a Route", TitleChoice::Work, true),
        ("Scenarios", TitleChoice::Suggested, true),
        ("Learn to Drive", TitleChoice::Tutorial, true),
        ("Extras", TitleChoice::Extras, true),
        ("Career", TitleChoice::Career, false),
        ("Settings", TitleChoice::Settings, false),
        ("Quit", TitleChoice::Quit, false),
    ] {
        if theme::menu_entry(ui, label, ready || !needs) {
            choice = Some(c);
        }
    }
    if !ready {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(theme::muted("Loading the schedule"));
        });
    }
    choice
}

/// Explains how to build the packs.  Returns true to look again.
pub fn missing(ui: &mut Ui, m: &Missing) -> (bool, bool) {
    page(ui, 760.0, |ui| {
        ui.add_space(30.0);
        theme::title(
            ui,
            if m.outdated {
                "The data packs need a rebuild"
            } else {
                "The game needs data packs"
            },
        );
        ui.add_space(8.0);
        ui.label(if m.outdated {
            "This version of the game cannot read the packs on this computer.  Run this command \
             in the project directory, and then try again."
        } else {
            "RTD's schedule and the map of the region come from public sources.  The pipeline \
             downloads a few gigabytes, and then compiles the packs.  Run this command in the \
             project directory:"
        });
        ui.add_space(12.0);
        theme::panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(m.command())
                        .font(theme::strong(16.0))
                        .color(AMBER),
                );
                if ui.button("Copy").clicked() {
                    ui.ctx().copy_text(m.command().into());
                }
            });
        });
        ui.add_space(12.0);
        ui.label(theme::muted(format!(
            "Packs belong in {}.",
            m.dir.display()
        )));
        ui.label(theme::muted(format!("Details: {}", m.reason)).size(13.0));
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            let again = theme::primary(ui, "Try again", true);
            (again, theme::secondary(ui, "Quit"))
        })
        .inner
    })
}

/// Returns true once the player leaves the page.
pub fn suggested(ui: &mut Ui) -> (bool, Option<&'static Scenario>) {
    let mut pick = None;
    let back = page(ui, 980.0, |ui| {
        let back = heading(ui, "Scenarios");
        ScrollArea::vertical().show(ui, |ui| {
            for s in scenario::ALL {
                theme::panel().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width() - 150.0);
                            ui.label(
                                RichText::new(s.name)
                                    .font(theme::condensed(28.0))
                                    .color(Color32::WHITE),
                            );
                            ui.label(theme::muted(s.when));
                            ui.add_space(4.0);
                            ui.label(s.story);
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::primary(ui, "Drive", true) {
                                pick = Some(s);
                            }
                        });
                    });
                });
                ui.add_space(10.0);
            }
        });
        back
    });
    (back, pick)
}

/// Returns true once the player leaves the page.
pub fn extras(ui: &mut Ui, scenic: &Scenic<'_>) -> (bool, Option<ExtrasChoice>) {
    let mut pick = None;
    let back = aside(ui, 460.0, scenic, |ui| {
        let back = heading(ui, "Extras");
        for &(name, line, choice) in EXTRAS {
            if theme::menu_entry(ui, name, true) {
                pick = Some(choice);
            }
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                ui.label(RichText::new(line).color(TEXT).size(16.0));
            });
            ui.add_space(12.0);
        }
        back
    });
    (back, pick)
}

pub fn loading(ui: &mut Ui, what: &str, detail: &str, progress: Option<f32>) {
    let full = ui.max_rect();
    theme::backdrop(ui, full);
    let p = ui.painter();
    let c = full.center();
    p.text(
        c - vec2(0.0, 46.0),
        egui::Align2::CENTER_CENTER,
        what,
        theme::condensed(40.0),
        Color32::WHITE,
    );
    p.text(
        c - vec2(0.0, 8.0),
        egui::Align2::CENTER_CENTER,
        detail,
        theme::body(16.0),
        MUTED,
    );
    let bar = Rect::from_center_size(c + vec2(0.0, 26.0), vec2(320.0, 4.0));
    p.rect_filled(bar, 2.0, theme::RAISED);
    let (from, to) = match progress {
        Some(f) => (0.0, f.clamp(0.0, 1.0)),
        None => {
            let t = (ui.input(|i| i.time) * 0.7).fract() as f32;
            ((t * 1.3 - 0.3).max(0.0), (t * 1.3).min(1.0))
        }
    };
    let lit = Rect::from_min_max(
        pos2(bar.left() + bar.width() * from, bar.top()),
        pos2(bar.left() + bar.width() * to, bar.bottom()),
    );
    p.rect_filled(lit, 2.0, AMBER);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseChoice {
    Continue,
    Settings,
    Skip,
    EndShift,
}

pub fn pause(ui: &mut Ui, place: &str, skip: &str) -> Option<PauseChoice> {
    let full = ui.max_rect();
    ui.painter()
        .rect_filled(full, 0.0, Color32::from_rgba_unmultiplied(8, 11, 14, 215));
    let rect = Rect::from_min_max(
        full.min + vec2(full.width() * 0.09, full.height() * 0.18),
        full.max,
    );
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let ui = &mut ui;
    theme::title(ui, "Paused");
    ui.label(theme::muted(place));
    ui.add_space(16.0);
    let mut out = None;
    for (label, c) in [
        ("Continue", PauseChoice::Continue),
        (skip, PauseChoice::Skip),
        ("Settings", PauseChoice::Settings),
        ("End the shift", PauseChoice::EndShift),
    ] {
        if theme::menu_entry(ui, label, true) {
            out = Some(c);
        }
    }
    out
}

fn standing(s: Standing) -> (&'static str, Color32) {
    match s {
        Standing::Good => ("In good standing", GREEN),
        Standing::Jeopardy => ("Job in jeopardy", AMBER),
        Standing::Termination => ("Facing termination", RED),
    }
}

fn percent(a: u32, b: u32) -> String {
    if b == 0 {
        "–".into()
    } else {
        format!("{:.0}%", f64::from(a) / f64::from(b) * 100.0)
    }
}

fn charge(ui: &mut Ui, c: &rtd_ops::career::Charge) {
    ui.horizontal(|ui| {
        let color = if c.severity == Severity::Advice {
            MUTED
        } else {
            RED
        };
        let points = if c.points == 0 {
            "Advice".to_owned()
        } else {
            format!("{} pt", c.points)
        };
        ui.allocate_ui(vec2(64.0, 22.0), |ui| {
            ui.set_min_width(64.0);
            ui.label(RichText::new(points).font(theme::strong(14.0)).color(color));
        });
        let times = if c.times > 1 {
            format!("  × {}", c.times)
        } else {
            String::new()
        };
        ui.label(format!("{}{times}", c.title));
    });
}

/// Returns true when the player is done reading.
pub fn debrief(ui: &mut Ui, d: &Debrief) -> bool {
    page(ui, 1040.0, |ui| {
        let r = &d.record;
        ui.horizontal(|ui| {
            theme::title(ui, "End of shift");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (text, color) = standing(d.standing);
                ui.label(RichText::new(text).font(theme::strong(17.0)).color(color));
            });
        });
        ui.label(theme::muted(format!(
            "{}, vehicle {}{}",
            r.date.strftime("%A, %B %-d, %Y"),
            r.vehicle,
            match r.routes.len() {
                0 => String::new(),
                1 => format!(", route {}", r.routes[0]),
                _ => format!(", routes {}", r.routes.join(", ")),
            },
        )));
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 34.0;
            theme::stat(ui, percent(r.on_time, r.departures), "on time");
            theme::stat(ui, r.departures.to_string(), "timepoint departures");
            let boarded: u32 = d.trips.iter().map(|t| t.tally.boarded).sum();
            theme::stat(ui, boarded.to_string(), "customers boarded");
            let miles: f64 = d.trips.iter().map(|t| t.tally.miles).sum();
            theme::stat(ui, format!("{:.1}", miles.abs()), "miles in service");
            theme::stat(ui, d.points.to_string(), "points on record");
        });
        ui.add_space(14.0);
        let height = (ui.available_height() - 66.0).max(80.0);
        ScrollArea::vertical().max_height(height).show(ui, |ui| {
            ui.columns(2, |c| {
                let ui = &mut c[0];
                theme::section(ui, "Against the rules");
                if r.charges.is_empty() {
                    ui.label(theme::muted("No points this shift."));
                }
                for x in &r.charges {
                    charge(ui, x);
                }
                if !d.advice.is_empty() {
                    theme::section(ui, "Advice");
                    for x in &d.advice {
                        charge(ui, x);
                    }
                }
                let ui = &mut c[1];
                theme::section(ui, "Done well");
                if d.commendations.is_empty() {
                    ui.label(theme::muted("No commendations this shift."));
                }
                for x in &d.commendations {
                    ui.label(RichText::new(&x.title).color(GREEN));
                }
                if !d.comments.is_empty() {
                    theme::section(ui, "Customer comments");
                    for (text, good) in &d.comments {
                        let color = if *good { GREEN } else { TEXT };
                        ui.label(RichText::new(format!("“{text}”")).color(color));
                    }
                }
                theme::section(ui, "Trips");
                for t in &d.trips {
                    let worst = t.tally.worst_deviation / 60.0;
                    ui.label(format!(
                        "{}  {} to {}, worst {worst:+.0} min",
                        plain(&t.start.to_string()),
                        t.route,
                        t.headsign
                    ));
                }
            });
            ui.add_space(8.0);
            theme::section(ui, "The shift");
            for line in &d.narrative {
                ui.label(theme::muted(plain(line)).size(15.0));
            }
        });
        ui.add_space(8.0);
        theme::primary(ui, "Finish", true)
    })
}

/// Returns true when the player goes back.
pub fn career(ui: &mut Ui, career: &Career) -> bool {
    page(ui, 900.0, |ui| {
        let back = heading(ui, "Career");
        if career.shifts.is_empty() {
            ui.label("Finish your first shift to see your record here.");
            return back;
        }
        let sum = |f: fn(&rtd_ops::career::ShiftRecord) -> u32| career.shifts.iter().map(f).sum();
        let (departures, on_time): (u32, u32) = (sum(|s| s.departures), sum(|s| s.on_time));
        let praise: u32 = sum(|s| s.commendations);
        let complaints: u32 = sum(|s| s.complaints);
        let hours: f64 = career.shifts.iter().map(|s| s.hours).sum();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 34.0;
            theme::stat(ui, career.shifts.len().to_string(), "shifts");
            theme::stat(ui, format!("{hours:.1}"), "hours");
            theme::stat(ui, percent(on_time, departures), "on time");
            theme::stat(ui, praise.to_string(), "commendations");
            theme::stat(ui, complaints.to_string(), "complaints");
        });
        ui.add_space(14.0);
        ScrollArea::vertical().show(ui, |ui| {
            for s in career.shifts.iter().rev() {
                theme::panel().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(s.date.strftime("%b %-d, %Y").to_string())
                                .font(theme::strong(16.0)),
                        );
                        ui.label(theme::muted(format!(
                            "{} {}, {} trips, {} on time",
                            if s.routes.len() == 1 {
                                "Route"
                            } else {
                                "Routes"
                            },
                            s.routes.join(", "),
                            s.trips,
                            percent(s.on_time, s.departures)
                        )));
                    });
                    for c in &s.charges {
                        charge(ui, c);
                    }
                });
                ui.add_space(6.0);
            }
        });
        back
    })
}
