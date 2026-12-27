//! Pages and display of a bus race.

use egui::{Align2, Color32, Pos2, Rect, RichText, ScrollArea, Stroke, Ui, pos2, vec2};
use rtd_race::SEATS;
use rtd_race::client::Run;
use rtd_race::course::Course;
use rtd_race::find::Found;
use rtd_race::race::{MOST_LAPS, Pickup};
use rtd_race::wire::{Hour, NAME, Refusal, Settings, Sky, clean};
use rtd_vehicles::Livery;

use super::screens::{Scenic, aside, heading};
use super::theme::{self, AMBER, GREEN, MUTED, RED, TEXT};
use crate::input::Device;
use crate::play::project;
use crate::race::{BusRace, Page};
use crate::view::circuit::charge;

/// What the player does on a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    Back,
    /// Saves what the player typed or picked.
    Keep,
}

const MPH: f32 = 2.236_94;
/// Seconds without a race on the list until the page explains why.
const SILENCE: f32 = 6.0;
/// Meters within which other buses carry names.
const NEAR: f64 = 90.0;

pub fn menu(ui: &mut Ui, race: &mut BusRace, scenic: &Scenic<'_>) -> Option<Go> {
    if race.client.as_ref().is_some_and(|c| c.lobby.is_some()) {
        return aside(ui, 640.0, scenic, |ui| lobby(ui, race));
    }
    aside(ui, 520.0, scenic, |ui| {
        let title = match race.page {
            Page::Front => "Bus Race",
            Page::Host => "Host a Race",
            Page::Join => "Join a Race",
        };
        let mut go = heading(ui, title).then_some(Go::Back);
        match race.page {
            Page::Front => front(ui, race),
            Page::Host => hosting(ui, race),
            Page::Join => joining(ui, race),
        }
        if let Some(t) = &race.trouble {
            ui.add_space(10.0);
            ui.label(RichText::new(t).color(RED));
        }
        if race.waiting() {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(theme::muted("Connecting"));
            });
            go = go.or(Some(Go::Keep));
        }
        go
    })
}

fn typed(ui: &mut Ui, text: &mut String, hint: &'static str, most: usize) -> egui::Response {
    ui.add(
        egui::TextEdit::singleline(text)
            .hint_text(hint)
            .char_limit(most)
            .desired_width(260.0)
            .margin(vec2(10.0, 7.0)),
    )
}

fn front(ui: &mut Ui, race: &mut BusRace) {
    theme::field(ui, "Your name", |ui| {
        typed(ui, &mut race.name, "", NAME);
    });
    ui.add_space(10.0);
    let ready = !race.waiting();
    let mut entry = |label: &str, line: &str| {
        let clicked = theme::menu_entry(ui, label, ready);
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            ui.label(theme::muted(line).size(15.0));
        });
        ui.add_space(12.0);
        clicked
    };
    let alone = entry("Race Alone", "Against computer drivers.");
    let hosts = entry("Host a Race", "For others on your local network.");
    let joins = entry("Join a Race", "On your local network.");
    if alone || hosts || joins {
        race.trouble = None;
    }
    if alone {
        race.race_alone();
    } else if hosts {
        race.page = Page::Host;
    } else if joins {
        race.page = Page::Join;
    }
}

fn hosting(ui: &mut Ui, race: &mut BusRace) {
    theme::field(ui, "Name of the race", |ui| {
        typed(ui, &mut race.race_name, "Bus Race", NAME);
    });
    theme::field(ui, "Players", |ui| {
        let counts = (2..=SEATS).map(|n| (n, n.to_string()));
        theme::segmented(ui, &mut race.seats, counts);
    });
    ui.add_space(12.0);
    if theme::primary(ui, "Open the Lobby", !race.waiting()) {
        race.trouble = None;
        race.host();
    }
}

fn joining(ui: &mut Ui, race: &mut BusRace) {
    let found = race.found();
    let free = !race.waiting();
    let mut to = None;
    for f in &found {
        let problem = race.fits(f);
        if listed(ui, f, problem, free) {
            to = Some(f.address);
        }
        ui.add_space(6.0);
    }
    if found.is_empty() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Looking for races on your local network");
        });
        if race.searched() > SILENCE {
            ui.add_space(6.0);
            theme::note(
                ui,
                format!(
                    "No race found yet.  Both computers must be on the same network, and a \
                     firewall on either one may block the game.  Bus Race uses UDP port {}, and \
                     UDP port 5353 for this list.  You can also type the host's address, which \
                     the host's lobby shows.",
                    rtd_race::net::PORT
                ),
            );
        }
    }
    ui.add_space(14.0);
    theme::section(ui, "Address of the host");
    ui.horizontal(|ui| {
        let r = typed(ui, &mut race.address, "192.168.1.20", 64);
        let entered = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let can = free && !race.address.trim().is_empty();
        if theme::primary(ui, "Join", can) || entered && can {
            race.join_typed();
        }
    });
    if let Some(to) = to {
        race.join(to);
    }
}

/// A race on the list.  Returns whether the player joins.
fn listed(ui: &mut Ui, f: &Found, problem: Option<Refusal>, free: bool) -> bool {
    let mut joins = false;
    theme::glass().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 120.0);
                let name = RichText::new(clean(&f.name)).font(theme::condensed(26.0));
                ui.label(name.color(Color32::WHITE));
                let players = format!("{} of {} players", f.players, f.seats);
                let state = match problem {
                    Some(Refusal::Map) => "different map",
                    Some(_) => "different version of the game",
                    None if f.racing => "racing now",
                    None => "in the lobby",
                };
                ui.label(theme::muted(format!("{players}, {state}")).size(14.0));
            });
            let open = free && problem.is_none() && f.players < f.seats;
            joins = theme::primary(ui, "Join", open);
        });
    });
    joins
}

fn lobby(ui: &mut Ui, race: &mut BusRace) -> Option<Go> {
    let client = race.client.as_ref()?;
    let lobby = client.lobby.clone()?;
    let (host, seat) = (client.host(), client.seat.map(usize::from));
    let alone = race.alone();
    let title = if alone { "Race Alone" } else { &lobby.name };
    let mut go = heading(ui, title).then_some(Go::Back);
    if let Some((here, port)) = &race.open {
        let usual = *port == rtd_race::net::PORT;
        let at = |ip: &std::net::IpAddr| match usual {
            true => ip.to_string(),
            false => format!("{ip}:{port}"),
        };
        let at: Vec<String> = here.iter().map(at).collect();
        ui.label(theme::muted(match at.is_empty() {
            true => "This computer is on no local network.".to_owned(),
            false => format!(
                "Others find this race on the list, or at {}.",
                at.join(" or ")
            ),
        }));
        ui.add_space(4.0);
    }
    let height = (ui.available_height() - 66.0).max(120.0);
    ScrollArea::vertical().max_height(height).show(ui, |ui| {
        let mut chosen = lobby.settings.clone();
        ui.add_enabled_ui(host && !lobby.racing, |ui| settings(ui, race, &mut chosen));
        if let Some(c) = race.client.as_ref().filter(|_| chosen != lobby.settings) {
            c.set(chosen);
        }
        ui.add_space(8.0);
        if ride(ui, race) {
            if let Some(c) = &race.client {
                c.ride(race.ride.clone());
            }
            go = go.or(Some(Go::Keep));
        }
        if alone {
            return;
        }
        theme::section(ui, "Players");
        for (i, p) in lobby.players.iter().enumerate() {
            let Some(p) = p else { continue };
            ui.horizontal(|ui| {
                let color = if seat == Some(i) { AMBER } else { TEXT };
                let name = RichText::new(&p.name)
                    .font(theme::strong(17.0))
                    .color(color);
                ui.label(name);
                if let Some(m) = race.roster.get(p.ride.bus) {
                    ui.label(theme::muted(&m.spec.name).size(14.0));
                }
                if i == 0 {
                    ui.label(theme::muted("Host").size(14.0));
                } else if p.ready {
                    ui.label(RichText::new("Ready").size(14.0).color(GREEN));
                }
            });
        }
    });
    ui.add_space(8.0);
    let client = race.client.as_ref()?;
    let me = seat.and_then(|s| lobby.players.get(s)?.as_ref());
    if host {
        let mut guests = lobby.players.iter().skip(1).flatten();
        let ready = guests.all(|p| p.ready);
        let label = if ready {
            "Start"
        } else {
            "Start Without Waiting"
        };
        if theme::primary(ui, label, !lobby.racing) {
            client.start();
            go = go.or(Some(Go::Keep));
        }
    } else if lobby.racing {
        ui.label("The others still race.  You join the next race.");
    } else if let Some(p) = me {
        ui.horizontal(|ui| {
            let label = if p.ready { "Not Ready" } else { "Ready" };
            if theme::primary(ui, label, true) {
                client.ready(!p.ready);
            }
            if p.ready {
                ui.label(theme::muted("Waiting for the host to start"));
            }
        });
    }
    go
}

fn settings(ui: &mut Ui, race: &BusRace, s: &mut Settings) {
    let course = race.courses.get(usize::from(s.course));
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width(ui.available_width() - 150.0);
            let all = race.courses.iter().enumerate();
            theme::field(ui, "Course", |ui| {
                theme::segmented(ui, &mut s.course, all.map(|(i, c)| (i as u8, &*c.name)));
            });
            theme::field(ui, "Laps", |ui| {
                let laps = (1..=MOST_LAPS).map(|n| (n, n.to_string()));
                theme::segmented(ui, &mut s.laps, laps);
            });
            theme::field(ui, "Time", |ui| {
                let hours = [
                    (Hour::Day, "Day"),
                    (Hour::Evening, "Evening"),
                    (Hour::Night, "Night"),
                ];
                theme::segmented(ui, &mut s.hour, hours);
            });
            theme::field(ui, "Weather", |ui| {
                let skies = [
                    (Sky::Clear, "Clear"),
                    (Sky::Rain, "Rain"),
                    (Sky::Snow, "Snow"),
                ];
                theme::segmented(ui, &mut s.sky, skies);
            });
            theme::field(ui, "Pickups", |ui| theme::toggle(ui, &mut s.pickups));
            theme::field(ui, "Computer drivers", |ui| theme::toggle(ui, &mut s.fill));
        });
        if let Some(c) = course {
            let (rect, _) = ui.allocate_exact_size(vec2(140.0, 170.0), egui::Sense::hover());
            let map = Map::new(c, rect.shrink(8.0));
            map.draw(ui.painter(), c);
            let miles = format!("{:.1} mi", c.length / 1609.34);
            ui.painter().text(
                rect.center_bottom(),
                Align2::CENTER_BOTTOM,
                miles,
                theme::body(14.0),
                MUTED,
            );
        }
    });
}

/// Returns whether the player picked another bus or livery.
fn ride(ui: &mut Ui, race: &mut BusRace) -> bool {
    let before = race.ride.clone();
    theme::section(ui, "Your bus");
    let Some(spec) = race.roster.get(race.ride.bus).map(|m| m.spec.clone()) else {
        return false;
    };
    theme::field(ui, "Bus", |ui| {
        egui::ComboBox::from_id_salt("race bus")
            .selected_text(&spec.name)
            .width(330.0)
            .show_ui(ui, |ui| {
                for (i, m) in race.roster.models().iter().enumerate() {
                    ui.selectable_value(&mut race.ride.bus, i as u8, &m.spec.name);
                }
            });
    });
    let liveries = Livery::all(&spec.id);
    let worn = liveries.iter().find(|l| l.id == race.ride.livery);
    let worn = worn.or(liveries.first());
    if let Some(worn) = worn {
        theme::field(ui, "Livery", |ui| {
            egui::ComboBox::from_id_salt("race livery")
                .selected_text(worn.name)
                .width(330.0)
                .show_ui(ui, |ui| {
                    for l in &liveries {
                        let id = l.id.to_owned();
                        ui.selectable_value(&mut race.ride.livery, id, l.name);
                    }
                });
        });
        if let Some(t) = race.thumbs.get(ui.ctx(), &spec.id, worn.id) {
            ui.add(egui::Image::new(&t).fit_to_exact_size(vec2(213.0, 120.0)));
        }
    }
    if race.ride.bus != before.bus {
        race.ride.livery.clear();
    }
    race.ride != before
}

/// Draws the display of a race, the results, and the menu.
pub fn race(ui: &mut Ui, race: &mut BusRace, device: Device) {
    let full = ui.max_rect();
    let Some(arena) = &race.arena else {
        super::screens::loading(ui, "Bus Race", "", None);
        return;
    };
    let host = race.client.as_ref().is_some_and(|c| c.host());
    let Some(run) = race.client.as_ref().and_then(|c| c.run.as_ref()) else {
        return;
    };
    if !arena.drawn() || !arena.clear() {
        let c = &run.track.course;
        super::screens::loading(ui, &c.name, &c.place, Some(arena.progress()));
        return;
    }
    let p = ui.painter().clone();
    let done = run
        .me
        .is_none_or(|m| run.now.finish(&run.track, m).is_some());
    if let Some(camera) = &arena.camera {
        names(&p, full, run, camera);
    }
    if done && run.me.is_some() || run.now.ended.is_some() {
        results(ui, race, host);
        return;
    }
    standing(&p, full, run);
    map(&p, full, run);
    if let Some(me) = run.me {
        dash(&p, full, run, me);
        if run.now.time() < 6.0 {
            hints(&p, full, run, device);
        }
    }
    signals(&p, full, run);
    if !run.going() {
        shadowed(
            &p,
            full.center_top() + vec2(0.0, full.height() * 0.3),
            Align2::CENTER_CENTER,
            "Waiting for the others",
            30.0,
            TEXT,
        );
    }
    let cover = arena.cover();
    if cover > 0.0 {
        p.rect_filled(full, 0.0, theme::INK.gamma_multiply(cover));
    }
    if race.paused {
        paused(ui, race, host);
    }
}

/// Text which stays readable over any street.  Returns where the text is.
fn shadowed(
    p: &egui::Painter,
    at: Pos2,
    align: Align2,
    text: &str,
    size: f32,
    color: Color32,
) -> Rect {
    let font = theme::condensed(size);
    let dark = Color32::from_black_alpha(190).gamma_multiply(f32::from(color.a()) / 255.0);
    let off = (size * 0.05).max(1.5);
    p.text(at + vec2(off, off), align, text, font.clone(), dark);
    p.text(at, align, text, font, color)
}

fn plate(p: &egui::Painter, rect: Rect) {
    p.rect_filled(rect, 4.0, Color32::from_rgba_unmultiplied(10, 14, 18, 150));
}

/// Names above the other buses.  A name in the way of a closer bus's name moves
/// up.
fn names(p: &egui::Painter, full: Rect, run: &Run, camera: &rtd_render::Camera) {
    const SIZE: f32 = 18.0;
    const ROWS: usize = 4;
    let origin = run.track.course.origin;
    let others = (0..run.load.grid.len()).filter(|&i| run.me != Some(i));
    let mut near: Vec<(f64, usize, Pos2)> = others
        .filter_map(|i| {
            let bus = run.shown(i);
            let at = (origin + bus.position.as_dvec2()).extend(camera.position.z - 0.2);
            let far = camera.position.distance(at);
            Some((far, i, project(camera, full, at).filter(|_| far <= NEAR)?))
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut taken: Vec<Rect> = Vec::new();
    for (far, i, at) in near {
        let entry = &run.load.grid[i];
        let font = theme::condensed(SIZE);
        let size = p.layout_no_wrap(entry.name.clone(), font, TEXT).size();
        let room = |row: usize| {
            let at = at - vec2(0.0, size.y * row as f32);
            Align2::CENTER_BOTTOM.anchor_size(at, size)
        };
        let free = |r: &Rect| {
            !taken
                .iter()
                .any(|t| t.expand2(vec2(6.0, 0.0)).intersects(r.shrink(1.0)))
        };
        let Some(rect) = (0..ROWS).map(room).find(free) else {
            continue;
        };
        taken.push(rect);
        let clear = (1.0 - far / NEAR).clamp(0.0, 1.0) as f32;
        let color = if entry.seat.is_some() { AMBER } else { TEXT };
        let color = color.gamma_multiply((clear * 3.0).min(1.0));
        shadowed(
            p,
            rect.center_bottom(),
            Align2::CENTER_BOTTOM,
            &entry.name,
            SIZE,
            color,
        );
    }
}

fn ordinal(n: usize) -> String {
    let end = match n {
        1 => "st",
        2 => "nd",
        3 => "rd",
        _ => "th",
    };
    format!("{n}{end}")
}

fn clock(seconds: f32) -> String {
    let tenths = (seconds.max(0.0) * 100.0) as u32;
    let (whole, rest) = (tenths / 100, tenths % 100);
    format!("{}:{:02}.{rest:02}", whole / 60, whole % 60)
}

/// The order of the buses, the player's place, and the times.
fn standing(p: &egui::Painter, full: Rect, run: &Run) {
    let order = run.now.order(&run.track);
    let left = full.left_top() + vec2(28.0, 22.0);
    if let Some(me) = run.me {
        let place = order.iter().position(|&i| i == me).map_or(1, |k| k + 1);
        let color = if place == 1 { AMBER } else { Color32::WHITE };
        shadowed(p, left, Align2::LEFT_TOP, &ordinal(place), 76.0, color);
        let racer = &run.now.racers[me];
        let lap = (racer.laps.len() + 1).min(usize::from(run.track.laps));
        let text = format!("Lap {lap} of {}", run.track.laps);
        let at = left + vec2(2.0, 80.0);
        shadowed(p, at, Align2::LEFT_TOP, &text, 30.0, TEXT);
        let time = run.now.time();
        let right = full.right_top() + vec2(-28.0, 22.0);
        shadowed(
            p,
            right,
            Align2::RIGHT_TOP,
            &clock(time),
            40.0,
            Color32::WHITE,
        );
        let mut last = 0.0;
        for (k, &t) in racer.laps.iter().enumerate() {
            let line = format!("Lap {}   {}", k + 1, clock(t - last));
            let at = right + vec2(0.0, 46.0 + 24.0 * k as f32);
            shadowed(p, at, Align2::RIGHT_TOP, &line, 22.0, TEXT);
            last = t;
        }
    }
    for (k, &i) in order.iter().enumerate() {
        let entry = &run.load.grid[i];
        let color = if run.me == Some(i) { AMBER } else { TEXT };
        let at = left + vec2(2.0, 128.0 + 24.0 * k as f32);
        let line = format!("{}  {}", k + 1, entry.name);
        shadowed(p, at, Align2::LEFT_TOP, &line, 20.0, color);
    }
}

/// Fits a course into a rectangle, with north up.
struct Map {
    middle: glam::Vec2,
    scale: f32,
    center: Pos2,
}

impl Map {
    fn new(course: &Course, rect: Rect) -> Self {
        let all = || (0..(course.length / 8.0) as usize).map(|i| course.station(i as f32 * 8.0));
        let low = all().map(|s| s.middle).reduce(glam::Vec2::min);
        let high = all().map(|s| s.middle).reduce(glam::Vec2::max);
        let (low, high) = (low.unwrap_or_default(), high.unwrap_or_default());
        let size = (high - low).max(glam::Vec2::ONE);
        Self {
            middle: (low + high) / 2.0,
            scale: (rect.width() / size.x).min(rect.height() / size.y),
            center: rect.center(),
        }
    }

    fn at(&self, p: glam::Vec2) -> Pos2 {
        let d = (p - self.middle) * self.scale;
        self.center + vec2(d.x, -d.y)
    }

    fn draw(&self, p: &egui::Painter, course: &Course) {
        let count = (course.length / 8.0) as usize;
        let line: Vec<Pos2> = (0..count)
            .map(|i| self.at(course.station(i as f32 * 8.0).middle))
            .collect();
        let line = |width, color| egui::Shape::closed_line(line.clone(), Stroke::new(width, color));
        p.add(line(9.0, Color32::from_black_alpha(170)));
        p.add(line(5.0, Color32::from_gray(225)));
        let s = course.station(0.0);
        let across = s.side() * 11.0 / self.scale;
        let ends = [self.at(s.middle + across), self.at(s.middle - across)];
        p.line_segment(ends, Stroke::new(3.0, AMBER));
    }
}

fn map(p: &egui::Painter, full: Rect, run: &Run) {
    let rect = Rect::from_min_size(full.right_bottom() - vec2(232.0, 232.0), vec2(204.0, 204.0));
    let map = Map::new(&run.track.course, rect.shrink(12.0));
    map.draw(p, &run.track.course);
    let order = run.now.order(&run.track);
    // The player's bus on top of the others.
    let rest = order.iter().rev().filter(|&&i| run.me != Some(i));
    for &i in rest.chain(run.me.iter()) {
        let at = map.at(run.shown(i).position);
        let (size, color) = match run.me == Some(i) {
            true => (8.0, AMBER),
            false if run.load.grid[i].seat.is_some() => (6.0, GREEN),
            false => (5.0, Color32::from_rgb(0x4d, 0x8f, 0xd6)),
        };
        p.circle(at, size, color, Stroke::new(2.0, theme::INK));
    }
}

/// Speed, the charge of a slide, and the pickup.
fn dash(p: &egui::Painter, full: Rect, run: &Run, me: usize) {
    let racer = &run.now.racers[me];
    let bus = &racer.bus;
    let base = full.left_bottom() + vec2(28.0, -28.0);
    let speed = format!("{:.0}", (bus.speed().abs() * MPH).round());
    let speed = shadowed(p, base, Align2::LEFT_BOTTOM, &speed, 64.0, Color32::WHITE);
    let at = pos2(speed.right() + 10.0, base.y - 10.0);
    shadowed(p, at, Align2::LEFT_BOTTOM, "mph", 22.0, TEXT);
    if let Some(pickup) = racer.pickup {
        let rect = Rect::from_min_size(base + vec2(0.0, -146.0), vec2(230.0, 62.0));
        plate(p, rect);
        let bar = Rect::from_min_size(rect.min, vec2(5.0, rect.height()));
        p.rect_filled(bar, 2.0, AMBER);
        let left = rect.left_center() + vec2(20.0, 0.0);
        shadowed(
            p,
            left,
            Align2::LEFT_BOTTOM,
            pickup.name(),
            28.0,
            Color32::WHITE,
        );
        let far = pickup == Pickup::Transfer && run.now.transfer(&run.track, me).is_none();
        let line = match pickup {
            Pickup::GreenWave => "A boost",
            Pickup::Horn => "Pushes the buses nearby aside",
            Pickup::RoadWork => "Leaves three cones behind you",
            Pickup::Transfer if far => "No bus close enough ahead",
            Pickup::Transfer => "Trades places with the bus ahead",
        };
        let at = left + vec2(0.0, 4.0);
        p.text(at, Align2::LEFT_TOP, line, theme::body(14.0), MUTED);
    }
    let bar = Rect::from_center_size(full.center_bottom() - vec2(0.0, 44.0), vec2(260.0, 10.0));
    if bus.slide != 0 {
        plate(p, bar.expand(4.0));
        let colors = [MUTED, Color32::from_rgb(0x5a, 0xb4, 0xff), AMBER, RED];
        let mut lit = bar;
        lit.set_width(bar.width() * charge(bus));
        p.rect_filled(lit, 2.0, colors[bus.level().min(3)]);
        for s in &rtd_race::bus::LEVELS[..2] {
            let x = bar.left() + bar.width() * s / rtd_race::bus::LEVELS[2];
            let ends = [pos2(x, bar.top()), pos2(x, bar.bottom())];
            p.line_segment(ends, Stroke::new(2.0, theme::INK));
        }
    } else if bus.boost > 0.0 {
        let at = bar.center();
        shadowed(p, at, Align2::CENTER_CENTER, "Boost", 28.0, AMBER);
    }
}

fn hints(p: &egui::Painter, full: Rect, run: &Run, device: Device) {
    let pad = device != Device::Keyboard;
    let mut keys = match pad {
        true => vec![
            ("RB", "Slide"),
            ("Y", "Return to the street"),
            ("B", "Look back"),
        ],
        false => vec![
            ("Arrows", "Drive"),
            ("Space", "Slide"),
            ("R", "Return to the street"),
            ("C", "Look back"),
        ],
    };
    if run.track.pickups {
        keys.insert(
            keys.len() - 2,
            (if pad { "LB" } else { "E" }, "Use a pickup"),
        );
    }
    let text: Vec<String> = keys
        .iter()
        .map(|(k, what)| format!("{k}: {what}"))
        .collect();
    let at = full.center_bottom() - vec2(0.0, 74.0);
    shadowed(
        p,
        at,
        Align2::CENTER_BOTTOM,
        &text.join("     "),
        20.0,
        TEXT,
    );
}

/// The countdown, and what the player must know at once.
fn signals(p: &egui::Painter, full: Rect, run: &Run) {
    let at = full.center_top() + vec2(0.0, full.height() * 0.3);
    let time = run.now.time();
    let big = |text: &str, color| shadowed(p, at, Align2::CENTER_CENTER, text, 150.0, color);
    if (-3.0..0.0).contains(&time) {
        big(&format!("{:.0}", (-time).ceil()), Color32::WHITE);
        return;
    }
    if (0.0..1.0).contains(&time) {
        big("Go", GREEN.gamma_multiply(((1.0 - time) * 2.0).min(1.0)));
        return;
    }
    let Some(me) = run.me else { return };
    let racer = &run.now.racers[me];
    if racer.wrong > 1.0 {
        if (time * 2.0).fract() < 0.7 {
            shadowed(p, at, Align2::CENTER_CENTER, "Wrong Way", 64.0, RED);
        }
        return;
    }
    let last = racer.laps.len() + 1 == usize::from(run.track.laps) && run.track.laps > 1;
    if let Some(&t) = racer.laps.last().filter(|&&t| last && time - t < 2.5) {
        let color = AMBER.gamma_multiply((2.5 - (time - t)).min(1.0));
        shadowed(p, at, Align2::CENTER_CENTER, "Last Lap", 64.0, color);
    }
}

fn results(ui: &mut Ui, race: &mut BusRace, host: bool) {
    let Some(client) = &race.client else { return };
    let Some(run) = &client.run else { return };
    let gone = client.end.is_some();
    let full = ui.max_rect();
    let order = run.now.order(&run.track);
    let ended = run.now.ended;
    let place = run.me.and_then(|m| order.iter().position(|&i| i == m));
    let done = run
        .me
        .is_some_and(|m| run.now.finish(&run.track, m).is_some());
    let title = match place {
        Some(k) if done => format!("You finished {}", ordinal(k + 1)),
        _ => "Results".to_owned(),
    };
    let rect = Rect::from_min_size(
        full.min + vec2((full.width() * 0.05).max(16.0), full.height() * 0.1),
        vec2(600.0_f32.min(full.width() - 32.0), full.height() * 0.8),
    );
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let (mut again, mut leave) = (false, false);
    theme::glass().show(&mut ui, |ui| {
        ui.set_width(ui.available_width());
        theme::title(ui, &title);
        ui.add_space(8.0);
        let first = order.first().and_then(|&i| run.now.finish(&run.track, i));
        egui::Grid::new("race results")
            .num_columns(4)
            .spacing(vec2(26.0, 8.0))
            .show(ui, |ui| {
                for head in ["", "Driver", "Time", "Best lap"] {
                    ui.label(theme::muted(head).size(14.0));
                }
                ui.end_row();
                for (k, &i) in order.iter().enumerate() {
                    let entry = &run.load.grid[i];
                    let color = if run.me == Some(i) { AMBER } else { TEXT };
                    let cell = |ui: &mut Ui, text: String| {
                        ui.label(RichText::new(text).font(theme::strong(18.0)).color(color));
                    };
                    cell(ui, (k + 1).to_string());
                    cell(ui, entry.name.clone());
                    let laps = &run.now.racers[i].laps;
                    let time = run.now.finish(&run.track, i);
                    cell(
                        ui,
                        match (time, first) {
                            (Some(t), Some(f)) if k > 0 => format!("+{:.2}", t - f),
                            (Some(t), _) => clock(t),
                            (None, _) if ended.is_some() => "–".to_owned(),
                            (None, _) => "Racing".to_owned(),
                        },
                    );
                    let starts = std::iter::once(&0.0).chain(laps);
                    let best = laps.iter().zip(starts).map(|(end, start)| end - start);
                    let best = best.reduce(f32::min);
                    cell(ui, best.map_or("–".to_owned(), clock));
                    ui.end_row();
                }
            });
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if host {
                again = theme::primary(ui, "Race Again", true);
            } else if ended.is_some() {
                let line = if gone {
                    "The host left"
                } else {
                    "Waiting for the host"
                };
                ui.label(theme::muted(line));
            }
            leave = theme::secondary(ui, "Leave");
        });
    });
    if again && let Some(c) = &race.client {
        c.again();
    }
    if leave {
        race.leave();
    }
}

fn paused(ui: &mut Ui, race: &mut BusRace, host: bool) {
    let full = ui.max_rect();
    ui.painter()
        .rect_filled(full, 0.0, Color32::from_rgba_unmultiplied(8, 11, 14, 190));
    let rect = Rect::from_min_max(
        full.min + vec2(full.width() * 0.09, full.height() * 0.18),
        full.max,
    );
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let ui = &mut ui;
    if race.alone() {
        theme::title(ui, "Paused");
    } else {
        theme::title(ui, "Bus Race");
        ui.label(theme::muted("The race goes on."));
    }
    ui.add_space(16.0);
    if theme::menu_entry(ui, "Continue", true) {
        race.pause(false);
    }
    if host && theme::menu_entry(ui, "Back to the Lobby", true) {
        race.pause(false);
        if let Some(c) = &race.client {
            c.again();
        }
    }
    if theme::menu_entry(ui, "Leave", true) {
        race.leave();
    }
}
