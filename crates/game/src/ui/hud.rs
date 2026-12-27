//! What the player sees over the running game.

use egui::{Align, Align2, Color32, Context, Id, Layout, RichText, Ui, vec2};
use rtd_core::vehicle::{Blinker, Gear, MobilityAid};
use rtd_ops::dispatch::{Canned, Message, Topic};
use rtd_ops::fares::FareState;
use rtd_ops::input::{Action, PlatformSide, RoadSurface, Sign};
use rtd_ops::output::{NoticeKind, Phase, Status};
use rtd_passengers::{
    Awaiting, FareMedia, Fullness, Listener, Manner, OperatorAction, Question, RiderId, Tone,
};
use rtd_schedule::directions::Way;
use rtd_traffic::{Aspect, BusAspect};

use super::theme::{self, AMBER, GREEN, MUTED, RED, TEXT};
use crate::config::Config;
use crate::devices::{Devices, Screen};
use crate::input::{Bindings, Command};
use crate::sim::leg::{LegKind, Line};
use crate::sim::printer::{Change, Fault, TestTicket};
use crate::sim::{PLAYER, Sim, shoulder};

/// Panels over the picture which take the mouse.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Panel {
    #[default]
    None,
    Terminal,
    Riders,
    Duties,
}

const CHAINS: &str = "Put the chains on";

/// A passing message.
pub struct Toast {
    pub text: String,
    pub color: Color32,
    pub until: f64,
}

pub fn toast(kind: &NoticeKind, text: &str, now: f64) -> Option<Toast> {
    let (color, seconds) = match kind {
        NoticeKind::Violation(_) => (RED, 8.0),
        NoticeKind::Warning { .. } | NoticeKind::LeftRoute | NoticeKind::Refused => (AMBER, 6.0),
        NoticeKind::Commendation => (GREEN, 7.0),
        NoticeKind::Received(_) => (Color32::from_rgb(0x8f, 0xc4, 0xff), 9.0),
        NoticeKind::Arrived { .. } | NoticeKind::Departed { .. } | NoticeKind::Sent => return None,
        _ => (TEXT, 6.0),
    };
    Some(Toast {
        text: text.to_owned(),
        color,
        until: now + seconds,
    })
}

pub fn area(
    ctx: &Context,
    name: &str,
    anchor: Align2,
    offset: egui::Vec2,
    add: impl FnOnce(&mut Ui),
) {
    egui::Area::new(Id::unique(name))
        .anchor(anchor, offset)
        .interactable(false)
        .show(ctx, |ui| {
            theme::glass().show(ui, add);
        });
}

pub fn clock(t: f64) -> String {
    let m = (t / 60.0).floor().rem_euclid(1440.0) as i32;
    let half = if m < 720 { "am" } else { "pm" };
    let s = t.rem_euclid(60.0) as i32;
    format!("{}:{:02}:{s:02} {half}", (m / 60 + 11) % 12 + 1, m % 60)
}

/// Turns times such as 17:40:00 into 5:40 pm.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (i, word) in text.split(' ').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let end = word.trim_end_matches(['.', ',', ';']);
        let parts: Vec<Option<f64>> = end.split(':').map(|p| p.parse().ok()).collect();
        match parts[..] {
            [Some(h), Some(m), Some(_)] => {
                let time = clock(h * 3600.0 + m * 60.0);
                out.push_str(&time.replacen(":00 ", " ", 1));
                out.push_str(&word[end.len()..]);
            }
            _ => out.push_str(word),
        }
    }
    out
}

fn deviation(seconds: f64) -> (String, Color32) {
    let m = (seconds / 60.0).round();
    match m {
        _ if seconds < -60.0 => (format!("{:.0} min early", -m), RED),
        _ if m <= 0.0 => ("On time".into(), GREEN),
        // RTD counts five minutes late as on time.
        _ if m <= 5.0 => (format!("On time, +{m:.0} min"), GREEN),
        _ => (format!("{m:.0} min late"), AMBER),
    }
}

fn lamp(ui: &mut Ui, label: &str, color: Color32) {
    let text = RichText::new(label).font(theme::strong(12.5));
    egui::Frame::new()
        .fill(color)
        .corner_radius(3)
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| ui.label(text.color(theme::INK)));
}

/// A turn signal, which points left at -1 and right at 1.
fn arrow(ui: &mut Ui, side: f32, on: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(24.0, 20.0), egui::Sense::hover());
    let (c, x) = (rect.center(), 7.0 * side);
    let color = if on { GREEN } else { theme::LINE };
    let tip = vec![c + vec2(x, 0.0), c + vec2(-x, -7.0), c + vec2(-x, 7.0)];
    let shape = egui::Shape::convex_polygon(tip, color, egui::Stroke::NONE);
    ui.painter().add(shape);
}

/// `training` leaves the top middle to the instructions, and hides how late
/// the bus is.
pub fn overlay(ctx: &Context, sim: &Sim, config: &Config, status: &Status, training: bool) {
    let units = config.play.units;
    // One low line, so that the dash stays in view.
    area(ctx, "speed", Align2::LEFT_BOTTOM, vec2(12.0, -10.0), |ui| {
        let c = &sim.controls;
        let state = sim.player.lead();
        let blink = (sim.time * 1.5).fract() < 0.5;
        ui.spacing_mut().item_spacing.y = 4.0;
        let row = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let hazard = c.blinker == Blinker::Hazard;
            arrow(ui, -1.0, blink && (hazard || c.blinker == Blinker::Left));
            let speed = units.speed(sim.speed().abs());
            let (number, unit) = speed.split_once(' ').unwrap_or((&speed, ""));
            let number = RichText::new(number).font(theme::condensed(30.0));
            ui.label(number.color(Color32::WHITE));
            ui.label(theme::muted(unit).size(14.0));
            let limit = sim.leg.line.limit(sim.dist).filter(|_| !sim.in_lot());
            let limit = match sim.shoulder {
                Some(s) if s.on => limit.map(|l| l.min(shoulder::OPEN as f32)),
                _ => limit,
            };
            if let Some(l) = limit {
                let over = sim.speed() > f64::from(l) + 1.3;
                let text = format!("Limit {}", units.speed(f64::from(l)));
                let color = if over { RED } else { MUTED };
                ui.label(RichText::new(text).size(14.0).color(color));
            }
            let gear = match c.gear {
                Gear::Reverse => "R",
                Gear::Neutral => "N",
                Gear::Drive => "D",
            };
            lamp(ui, gear, TEXT);
            let bus = !sim.rail();
            for (label, on, color) in [
                ("PARK", c.parking_brake, RED),
                ("DOORS", state.doors.iter().any(|&d| d > 0.02), AMBER),
                ("INTERLOCK", bus && state.interlock, AMBER),
                ("KNEEL", bus && state.kneel > 0.05, AMBER),
                ("RAMP", bus && state.ramp > 0.02, AMBER),
            ] {
                if on {
                    lamp(ui, label, color);
                }
            }
            arrow(ui, 1.0, blink && (hazard || c.blinker == Blinker::Right));
        });
        let wide = row.response.rect.width();
        let bar = |ui: &mut Ui, value: f32, color: Color32| {
            let (rect, _) = ui.allocate_exact_size(vec2(wide, 3.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 1.0, theme::RAISED);
            let mut lit = rect;
            lit.set_width(rect.width() * value.clamp(0.0, 1.0));
            ui.painter().rect_filled(lit, 1.0, color);
        };
        let (power, brake) = if sim.rail() {
            (c.master.max(0.0), (-c.master).max(0.0))
        } else {
            (c.throttle, c.brake)
        };
        bar(ui, power, GREEN);
        bar(ui, brake, RED);
    });

    if sim.practicing() {
        return;
    }
    let top = if training { 140.0 } else { 16.0 };
    area(ctx, "clock", Align2::RIGHT_TOP, vec2(-16.0, top), |ui| {
        ui.set_max_width(170.0);
        ui.with_layout(Layout::top_down(Align::RIGHT), |ui| {
            ui.label(
                RichText::new(clock(sim.time))
                    .font(theme::condensed(26.0))
                    .color(Color32::WHITE),
            );
            let degrees = units.temperature(sim.weather.temperature(sim.time));
            let sky = sim.weather.describe(sim.time);
            ui.label(theme::muted(format!("{degrees}, {}", sky.to_lowercase())).size(13.0));
            if let Some(t) = &status.trip
                && !(sim.free() || training)
                && matches!(status.phase, Phase::InService { .. })
            {
                let (text, color) = deviation(t.deviation);
                ui.label(RichText::new(text).font(theme::strong(16.0)).color(color));
            }
        });
    });

    let Some(t) = status.trip.as_ref().filter(|_| !sim.free()) else {
        return;
    };
    let Some(next) = t.next.first() else { return };
    let (corner, inset) = if training {
        (Align2::RIGHT_TOP, -16.0)
    } else {
        (Align2::CENTER_TOP, 0.0)
    };
    area(ctx, "next", corner, vec2(inset, 16.0), |ui| {
        ui.horizontal(|ui| {
            if let Some(r) = sim
                .schedule
                .net
                .routes
                .iter()
                .find(|r| r.short_name == t.route)
            {
                theme::route_badge(ui, r, 34.0);
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(
                    RichText::new(&next.name)
                        .font(theme::condensed(24.0))
                        .color(Color32::WHITE),
                );
                let mut line = match sim.leg.kind {
                    LegKind::Trip(_) => units.distance(next.distance),
                    _ => format!(
                        "{} to the first stop",
                        units.distance(sim.leg.line.length() - sim.dist)
                    ),
                };
                if next.timepoint {
                    line = format!("{line}   timepoint {}", clock(next.scheduled));
                }
                ui.horizontal(|ui| {
                    ui.label(theme::muted(line).size(14.0));
                    if t.stop_requested {
                        ui.label(
                            RichText::new("STOP REQUESTED")
                                .font(theme::strong(14.0))
                                .color(RED),
                        );
                    }
                    if sim.riders.cabin(PLAYER).is_some_and(|c| c.plate_requested) {
                        ui.label(
                            RichText::new("BRIDGE PLATE REQUESTED")
                                .font(theme::strong(14.0))
                                .color(RED),
                        );
                    }
                });
                if let Some(text) = turn(sim, units) {
                    ui.label(RichText::new(text).size(15.0).color(TEXT));
                }
            });
        });
    });
}

/// The next turn, from half a mile before.
fn turn(sim: &Sim, units: crate::config::Units) -> Option<String> {
    let step = sim.turns.iter().find(|s| s.dist > sim.dist)?;
    let left = step.dist - sim.dist;
    if left > 800.0 {
        return None;
    }
    let way = match step.way {
        Way::Left => "turn left",
        Way::Right => "turn right",
        Way::Straight => "go straight",
        Way::BearLeft => "bear left",
        Way::BearRight => "bear right",
    };
    let onto = match step.onto.as_str() {
        "" => String::new(),
        street => format!(": {street}"),
    };
    Some(format!("In {}, {way}{onto}", units.distance(left)))
}

/// How to serve a rider who waits for a ticket.
pub fn ticket(sim: &Sim, b: &Bindings) -> Option<String> {
    let k = |c| key(b, c);
    let p = &sim.printer;
    let terminal = k(Command::Terminal);
    if sim.automatic_tickets || p.busy() || p.slot.is_some() {
        return None;
    }
    if p.change.is_some() {
        return Some(format!("The printer is open.  Press {terminal} to go on."));
    }
    let a = sim.riders.awaiting_ticket(PLAYER)?;
    let who = waiting(sim, &a);
    if !p.works() {
        return Some(format!(
            "{who} and waits, but the printer is down.  Press {terminal}."
        ));
    }
    if !a.paid {
        return Some(format!("{who} and wants a ticket.  Press {terminal}."));
    }
    if p.returned.is_some() {
        return Some(format!(
            "{who}, and gave the wrong ticket back.  Press {terminal}, touch Cancel Ticket(s), and print another."
        ));
    }
    Some(format!(
        "{who}.  Print a 3-hour pass with {}, discount {}, day {}, or airport {}.  Press {terminal} for the rest.",
        k(Command::PrintThreeHour),
        k(Command::PrintDiscount),
        k(Command::PrintDay),
        k(Command::PrintAirport),
    ))
}

/// The rider at the farebox, and what went in.
fn waiting(sim: &Sim, a: &Awaiting) -> String {
    let who = sim
        .riders
        .rider(a.rider)
        .map_or("The customer".to_owned(), |r| customer(&r.person));
    let paid = match a.media {
        _ if !a.paid => "did not pay".to_owned(),
        FareMedia::TicketBook => "put in a 10-ride ticket".to_owned(),
        FareMedia::Coupon => "put in a free ride coupon".to_owned(),
        _ => format!("paid ${}.{:02}", a.cents / 100, a.cents % 100),
    };
    format!("{who} {paid}")
}

fn key(b: &Bindings, c: Command) -> String {
    b.hint(c).unwrap_or_else(|| c.label().to_owned())
}

/// Which key closes a door which is open.
fn close(sim: &Sim, b: &Bindings) -> Option<String> {
    let door = sim.controls.doors_open.iter().position(|&open| open)?;
    let (what, command) = match door {
        _ if sim.rail() => ("Close the doors", Command::FrontDoor),
        0 => ("Close the front door", Command::FrontDoor),
        _ if lift(sim) => ("Stow the lift", Command::Ramp),
        _ => ("Close the rear door", Command::RearDoor),
    };
    Some(format!("{what} with {}.", key(b, command)))
}

/// Which key opens the doors beside the platform at a stop of the trip.
fn open_doors(sim: &Sim, stop: Option<usize>) -> Command {
    let left = |s| sim.platform_side(s) == PlatformSide::Left;
    match sim.rail() && stop.is_some_and(left) {
        true => Command::RearDoor,
        false => Command::FrontDoor,
    }
}

fn lift(sim: &Sim) -> bool {
    let mut aids = sim.spec.doors.iter().map(|d| d.mobility_aid);
    aids.any(|a| a == Some(MobilityAid::Lift))
}

/// What to do on or beside a bus shoulder of US 36.
fn shoulder(sim: &Sim, b: &Bindings) -> Option<String> {
    const SLOW: f64 = 11.0;
    let s = sim.shoulder?;
    let c = &sim.controls;
    let icy = matches!(
        sim.around.surface,
        RoadSurface::PackedSnow | RoadSurface::Ice
    );
    let feet = |m: f64| (m / 0.3048 / 100.0).round().max(1.0) * 100.0;
    if !s.on {
        let slow = s.traffic.is_some_and(|v| v < SLOW) && s.remains > 600.0;
        return (slow && !icy).then(|| {
            "Traffic is slow.  Buses may use the shoulder, with the four-way flashers on, \
             at up to 35 mph.  Be ready to yield at the ramps."
                .into()
        });
    }
    if s.remains < 400.0 {
        return Some(format!(
            "The shoulder ends in {:.0} feet.  Signal left with {}, and move over into a gap.",
            feet(s.remains),
            key(b, Command::SignalLeft)
        ));
    }
    if icy || s.traffic.is_some_and(|v| v > shoulder::OPEN) {
        return Some(format!(
            "The shoulder is closed to buses now.  Signal left with {}, and move over.",
            key(b, Command::SignalLeft)
        ));
    }
    if c.blinker != Blinker::Hazard {
        let k = key(b, Command::Hazards);
        return Some(format!("Switch on the four-way flashers with {k}."));
    }
    s.ramp.filter(|&r| r < 250.0).map(|r| {
        if r > 0.0 {
            format!("A ramp in {:.0} feet.  Be ready to yield.", feet(r))
        } else {
            "Yield to drivers on the ramp.".into()
        }
    })
}

/// What to do short of the sign of a stop which another bus serves.
fn shared_stop(sim: &Sim) -> Option<String> {
    let i = sim.ops.tracker()?.serving()?;
    let s = sim.around.next_stop.filter(|s| s.stop == i)?;
    let short = sim.trip_plan()?.stops[i].dist - sim.dist;
    if sim.rail() || short < 6.0 || sim.riders.at_doors(PLAYER).next().is_some() {
        return None;
    }
    if s.bus_ahead {
        return Some("Another bus serves the stop.  Wait until that bus leaves.".into());
    }
    if s.visually_impaired_waiting {
        return Some(
            "A customer at the sign cannot see the bus.  Pull forward, and stop a second time."
                .into(),
        );
    }
    (s.waiting > 0).then(|| "Customers wait at the sign.  Pull forward, and stop again.".into())
}

/// What a bus priority signal tells a bus which waits there.
fn bus_signal(sim: &Sim) -> Option<String> {
    let light = sim.street.as_ref()?.light?;
    let waits = sim.speed().abs() < 0.2 && (0.0..25.0).contains(&(light.line - sim.dist));
    let open = sim.player.lead().doors.iter().any(|&d| d > 0.02);
    match light.bus.filter(|_| waits && !open)? {
        BusAspect::Go => Some("The bar is vertical.  Check the intersection, and go first.".into()),
        BusAspect::Stop => (light.aspect == Aspect::Red)
            .then(|| "Bus priority signal: go when the white bar turns vertical.".into()),
    }
}

/// The one thing to do next.
pub fn hint(sim: &Sim, status: &Status, b: &Bindings) -> Option<String> {
    if sim.free() {
        return (sim.speed().abs() < 0.2).then(|| go(sim, b)).flatten();
    }
    let state = sim.player.lead();
    let c = &sim.controls;
    let open = state.doors.iter().any(|&d| d > 0.02);
    let k = |c| key(b, c);
    let duty = status.duties.iter().find(|d| !d.done);
    if sim.riders.plate_wanted(PLAYER) && sim.beside_plate().is_some() {
        let set = match c.parking_brake {
            true => String::new(),
            false => format!("Set the parking brake with {}.  ", k(Command::ParkingBrake)),
        };
        return Some(format!(
            "A customer needs the bridge plate at the front door.  {set}Leave the seat with {}.",
            k(Command::Walk)
        ));
    }
    if status.at_accident || status.trouble.is_some() || status.reflectors_out {
        let d = duty?;
        let hurry = k(Command::Hurry);
        return Some(match d.text.starts_with("Wait") {
            true => format!("{}.  Hold {hurry} to let time pass quickly.", d.text),
            false => format!("{}.", d.text),
        });
    }
    if sim.enforcer.penalty {
        let stopped = sim.speed().abs() < 0.1;
        return Some(match stopped {
            true => "Train control stopped the train.  Pull the handle to brake to recover.".into(),
            false => "Penalty brake: train control stops the train.".into(),
        });
    }
    if let Some(left) = sim.enforcer.warning() {
        return Some(format!(
            "Slow down within {left:.0} s, or train control stops the train."
        ));
    }
    if let Some(h) = ticket(sim, b) {
        return Some(h);
    }
    /// Meters before the yard.
    const SOON: f64 = 80.0;
    if status.phase == Phase::PullIn
        && let Line::Road(course) = &sim.leg.line
        && let (Some([from, _]), Some(yard)) = (course.yard(), &sim.yard)
        && sim.dist > from - SOON
    {
        return Some(format!(
            "Park at the front of lane {}, and set the parking brake.",
            yard.lane
        ));
    }
    let boarding = sim.riders.awaited(PLAYER) > 0;
    Some(match status.phase {
        Phase::Report | Phase::PreTrip | Phase::TakeOver | Phase::PostTrip | Phase::HandOver => {
            let d = duty?;
            format!(
                "{}.  Press {} for your duties, or {} to skip ahead.",
                d.text,
                k(Command::Duties),
                k(Command::Skip)
            )
        }
        Phase::Layover { trip }
            if matches!(sim.leg.kind, LegKind::Trip(_)) && sim.speed().abs() < 0.2 =>
        {
            let start = f64::from(sim.ops.trip_plan(trip).start().0);
            let left = start - sim.time;
            if left > 150.0 {
                let restroom = sim.restroom(trip).map_or(String::new(), |r| {
                    let hours = r.hours.as_ref().map_or(String::new(), |h| format!(", {h}"));
                    format!("  Restroom: {}{hours}.", r.name)
                });
                format!(
                    "Layover until {}.{restroom}  Press {} to skip ahead.",
                    clock(start),
                    k(Command::Skip)
                )
            } else if left > 8.0 && !open {
                format!(
                    "Open the doors with {}, and let people board.",
                    k(open_doors(sim, Some(0)))
                )
            } else if left > 8.0 {
                format!("Leave at {}.", clock(start))
            } else if open && !boarding {
                format!("Time to go.  {}", close(sim, b)?)
            } else {
                go(sim, b)?
            }
        }
        _ => {
            if let Some(h) = shoulder(sim, b)
                .or_else(|| shared_stop(sim))
                .or_else(|| bus_signal(sim))
            {
                return Some(h);
            }
            let stopped = sim.speed().abs() < 0.2;
            let near = status
                .trip
                .as_ref()
                .and_then(|t| t.next.first())
                .is_some_and(|n| n.distance.abs() < 12.0);
            let fullness = sim.riders.fullness(PLAYER);
            let tracker = sim.ops.tracker();
            let stop = tracker.and_then(|t| t.next_stop());
            let waits = tracker.zip(stop).filter(|_| sim.rail());
            // The handle of a train stays in coast or in braking at a stop.
            let serves = match waits {
                Some((t, s)) => t.records[s].doors_opened.is_none(),
                None => c.brake > 0.05 && !state.interlock,
            };
            let leaves = waits.filter(|(t, s)| s + 1 < t.trip.stops.len());
            let leaves = leaves.map(|(t, s)| f64::from(t.trip.stops[s].departure.0));
            if open && sim.riders.bike_door_wanted(PLAYER) {
                format!(
                    "A customer has a bike.  Open the rear door with {}.",
                    k(Command::RearDoor)
                )
            } else if open
                && fullness == Some(Fullness::Blocked)
                && sim.riders.at_doors(PLAYER).next().is_some()
            {
                format!(
                    "Standees block the front.  Press {}, and ask them to move back.",
                    k(Command::Riders)
                )
            } else if !open
                && !sim.rail()
                && fullness == Some(Fullness::Full)
                && status.sign != Sign::BusFull
            {
                format!(
                    "The bus is full.  Press {}, and show “Sorry Bus Full”.  Drive past a stop unless someone rings, or a customer with a mobility aid or a visual impairment waits.",
                    k(Command::Terminal)
                )
            } else if let Some(at) = leaves.filter(|at| open && !boarding && at - sim.time > 8.0) {
                format!("Leave at {}.", clock(at))
            } else if open && !boarding && stopped {
                close(sim, b)?
            } else if open {
                return None;
            } else if stopped && near && serves {
                format!("Open the doors with {}.", k(open_doors(sim, stop)))
            } else if stopped {
                go(sim, b)?
            } else {
                return None;
            }
        }
    })
}

/// What keeps the vehicle from moving.
pub fn go(sim: &Sim, b: &Bindings) -> Option<String> {
    let c = &sim.controls;
    let k = |c| key(b, c);
    if !sim.engine_on {
        return Some(format!("Start the engine with {}.", k(Command::Engine)));
    }
    if c.ramp && sim.rail() {
        return Some(format!(
            "Leave the seat with {}, and fold the bridge plate away.",
            k(Command::Walk)
        ));
    }
    if c.ramp {
        let what = if lift(sim) {
            "Stow the lift"
        } else {
            "Bring the ramp in"
        };
        return Some(format!("{what} with {}.", k(Command::Ramp)));
    }
    if let Some(h) = close(sim, b) {
        return Some(h);
    }
    if c.kneel {
        return Some(format!("Raise the bus with {}.", k(Command::Kneel)));
    }
    if sim.rail() && sim.player.lead().interlock {
        return Some("Wait for the doors to close.".into());
    }
    if sim.player.lead().interlock {
        return Some(format!(
            "Press the brake, {}, to release the interlock.",
            k(Command::Brake)
        ));
    }
    if c.gear != Gear::Drive {
        let what = match sim.rail() {
            true => "Set the reverser to forward",
            false => "Hold the brake, and select Drive",
        };
        return Some(format!("{what} with {}.", k(Command::GearDrive)));
    }
    c.parking_brake.then(|| {
        format!(
            "Release the parking brake with {}.",
            k(Command::ParkingBrake)
        )
    })
}

/// Where the open panel lies.
fn covered(ctx: &Context, panel: Panel) -> Option<egui::Rect> {
    let name = match panel {
        Panel::None => return None,
        Panel::Terminal => "terminal",
        Panel::Riders => "riders",
        Panel::Duties => "duties",
    };
    ctx.memory(|m| m.area_rect(Id::unique(name)))
}

/// `top` is where the toasts begin, in points.
pub fn messages(
    ctx: &Context,
    toasts: &[Toast],
    hint: Option<&str>,
    now: f64,
    top: f32,
    panel: Panel,
) {
    if let Some(h) = hint {
        area(ctx, "hint", Align2::CENTER_BOTTOM, vec2(0.0, -16.0), |ui| {
            ui.set_max_width(560.0);
            ui.label(RichText::new(h).size(16.0));
        });
    }
    let live: Vec<&Toast> = toasts.iter().filter(|t| t.until > now).collect();
    if live.is_empty() {
        return;
    }
    let screen = ctx.content_rect();
    let right = covered(ctx, panel)
        .filter(|r| r.center().x > screen.center().x)
        .map_or(16.0, |r| screen.right() - r.left() + 8.0);
    egui::Area::new(Id::unique("toasts"))
        .anchor(Align2::RIGHT_TOP, vec2(-right, top))
        .interactable(false)
        .show(ctx, |ui| {
            ui.set_max_width(330.0);
            for t in live.iter().rev().take(4).rev() {
                theme::glass().show(ui, |ui| {
                    ui.set_width(300.0);
                    let fade = ((t.until - now) as f32).clamp(0.0, 1.0);
                    let color = t.color.gamma_multiply(fade);
                    ui.label(RichText::new(plain(&t.text)).size(15.0).color(color));
                });
                ui.add_space(4.0);
            }
        });
}

/// Names a switch under the pointer.
pub fn switch(ctx: &Context, b: &Bindings, command: Option<Command>, name: &str, at: egui::Pos2) {
    let painter = ctx.layer_painter(egui::LayerId::background());
    painter.circle_stroke(at, 13.0, (2.0, AMBER));
    let text = match command.and_then(|c| b.hint(c)) {
        Some(k) => format!("{name}  ({k})"),
        None => name.to_owned(),
    };
    bubble(&painter, at - vec2(0.0, 12.0), &text, TEXT);
}

/// What the key does for the operator on foot, or how far the work is.
pub fn prompt(ctx: &Context, b: &Bindings, text: &str, other: Option<&str>, done: Option<f32>) {
    area(
        ctx,
        "prompt",
        Align2::CENTER_CENTER,
        vec2(0.0, 90.0),
        |ui| {
            let choices = [
                Some((Command::FrontDoor, text)),
                other.map(|o| (Command::RearDoor, o)),
            ];
            for (command, text) in choices.into_iter().flatten() {
                ui.horizontal(|ui| {
                    if done.is_none() {
                        ui.label(
                            RichText::new(key(b, command))
                                .font(theme::strong(16.0))
                                .color(AMBER),
                        );
                    }
                    ui.label(RichText::new(text).font(theme::strong(16.0)));
                });
            }
            if let Some(d) = done {
                let (rect, _) = ui.allocate_exact_size(vec2(180.0, 5.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 2.0, theme::RAISED);
                let mut lit = rect;
                lit.set_width(rect.width() * d);
                ui.painter().rect_filled(lit, 2.0, AMBER);
            }
        },
    );
}

/// Words spoken aloud, beside the speaker's place in the picture, and clear
/// of the open panel.
pub fn speech(
    ctx: &Context,
    sim: &Sim,
    panel: Panel,
    place: impl Fn(RiderId) -> Option<egui::Pos2>,
) {
    let painter = ctx.layer_painter(egui::LayerId::background());
    let mut screen = ctx.content_rect();
    if let Some(r) = covered(ctx, panel) {
        if r.center().x > screen.center().x {
            screen.max.x = r.left();
        } else {
            screen.min.x = r.right();
        }
    }
    // Half of the widest bubble.
    let (from, to) = (screen.left() + 145.0, screen.right() - 145.0);
    let mut lines = 0;
    for s in sim.said.iter().rev() {
        let age = sim.time - s.time;
        let long = 2.5 + s.speech.text.len() as f64 * 0.05;
        let heard = !matches!(s.speech.manner, Manner::Murmur);
        if age > long || !heard || lines >= 4 {
            continue;
        }
        let to_me = matches!(s.speech.to, Listener::Operator | Listener::Everyone);
        let text = match &s.speech.gloss {
            Some(g) => format!("{}\n({g})", s.speech.text),
            None => s.speech.text.clone(),
        };
        let at = place(s.rider)
            .filter(|p| screen.shrink(60.0).contains(*p))
            .unwrap_or(egui::pos2(
                screen.center().x,
                screen.bottom() - 120.0 - 40.0 * lines as f32,
            ));
        let at = egui::pos2(at.x.min(to).max(from), at.y);
        lines += 1;
        bubble(
            &painter,
            at,
            &text,
            if to_me { Color32::WHITE } else { MUTED },
        );
    }
}

pub fn thoughts(ctx: &Context, sim: &Sim, place: impl Fn(RiderId) -> Option<egui::Pos2>) {
    let painter = ctx.layer_painter(egui::LayerId::background());
    for r in sim.riders.riders() {
        let (Some(t), Some(at)) = (r.mind.thoughts().next_back(), place(r.id)) else {
            continue;
        };
        let text = format!("{}: {}", r.person.given_name, t.text);
        bubble(&painter, at, &text, Color32::from_rgb(0xc9, 0xd8, 0xe8));
    }
}

fn bubble(painter: &egui::Painter, at: egui::Pos2, text: &str, color: Color32) {
    let galley = painter.layout(text.to_owned(), theme::body(15.0), color, 260.0);
    let size = galley.size();
    let min = at - vec2(size.x / 2.0, size.y + 12.0);
    let rect = egui::Rect::from_min_size(min, size);
    painter.rect_filled(
        rect.expand2(vec2(9.0, 6.0)),
        4.0,
        Color32::from_rgba_unmultiplied(10, 14, 18, 190),
    );
    painter.galley(rect.min, galley, color);
}

fn side(ctx: &Context, name: &str, title: &str, open: &mut Panel, add: impl FnOnce(&mut Ui)) {
    egui::Area::new(Id::unique(name))
        .anchor(Align2::RIGHT_CENTER, vec2(-16.0, 20.0))
        .show(ctx, |ui| {
            theme::glass().show(ui, |ui| {
                ui.set_width(360.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(title)
                            .font(theme::condensed(26.0))
                            .color(Color32::WHITE),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            *open = Panel::None;
                        }
                    });
                });
                let tall = (ctx.content_rect().height() - 190.0).max(160.0);
                egui::ScrollArea::vertical().max_height(tall).show(ui, add);
            });
        });
}

/// The operator terminal, and below, the switches of the destination sign.
pub fn terminal(
    ctx: &Context,
    sim: &mut Sim,
    status: &Status,
    devices: &mut Devices,
    left: bool,
    open: &mut Panel,
) {
    let mut act = None;
    let room = ctx.content_rect().size() - vec2(60.0, 190.0);
    let wide = room.x.min(room.y * 4.0 / 3.0).clamp(280.0, 560.0);
    // On the left, above the speed.
    let (corner, inset) = match left {
        true => (Align2::LEFT_BOTTOM, vec2(16.0, -72.0)),
        false => (Align2::RIGHT_BOTTOM, vec2(-16.0, -16.0)),
    };
    egui::Area::new(Id::unique("terminal"))
        .anchor(corner, inset)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(Color32::from_rgb(24, 26, 28))
                .stroke(egui::Stroke::new(1.5, Color32::from_rgb(58, 62, 66)))
                .corner_radius(12.0)
                .inner_margin(egui::Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(wide);
                    screen(ui, devices, Screen::Terminal, wide);
                    ui.add_space(8.0);
                    printer(ui, sim);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(theme::muted("Sign"));
                        if let Some(t) = &status.trip {
                            let mut button = ui.button("Next trip");
                            let directions = &sim.schedule.curated.directions;
                            if let Some(s) = directions.sign_code(&t.route, &t.headsign) {
                                button = button.on_hover_text(format!("DEST A {}", s.code));
                            }
                            if button.clicked() {
                                act = Some(Action::SetSign(Sign::Trip {
                                    route: t.route.clone(),
                                    headsign: t.headsign.clone(),
                                }));
                            }
                        }
                        for (label, sign) in [
                            ("Garage", Sign::Garage),
                            ("Bus full", Sign::BusFull),
                            ("Drop off only", Sign::DropOffOnly),
                        ] {
                            if ui.button(label).clicked() {
                                act = Some(Action::SetSign(sign));
                            }
                        }
                        if !sim.rail() && !status.farebox_on && ui.button("Set farebox").clicked() {
                            act = Some(Action::ProgramFarebox);
                        }
                        if ui.button("Close").clicked() {
                            *open = Panel::None;
                        }
                    });
                });
        });
    if let Some(a) = act {
        sim.act(a);
    }
}

/// The rider at the farebox, and the paper of the printer.
fn printer(ui: &mut Ui, sim: &mut Sim) {
    let time = sim.time;
    if !sim.prints_tickets() {
        return;
    }
    if let Some(a) = sim.riders.awaiting_ticket(PLAYER) {
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{}.", waiting(sim, &a)));
            let offer = match sim.printer.works() {
                true => "No ticket",
                false if sim.printer.test == TestTicket::Kept && a.paid => "Give the test ticket",
                false => "“The printer is down”",
            };
            if ui.button(offer).clicked() {
                sim.no_ticket();
            }
        });
    }
    let p = &mut sim.printer;
    if let Some(change) = p.change {
        ui.horizontal_wrapped(|ui| {
            ui.label(theme::muted("Printer"));
            ui.label(change.next().0);
            if let Some(left) = p.locks_in(time) {
                ui.label(theme::muted(format!("Locks in {left:.0} s")));
            }
            ui.add_enabled_ui(!p.at_work(), |ui| {
                if ui.button("Do").clicked() {
                    p.go_on(time);
                }
                if change > Change::Unlocked
                    && change < Change::Guided
                    && ui.button("Close the lid now").clicked()
                {
                    p.close();
                }
            });
        });
        return;
    }
    let trouble = match p.fault {
        Some(Fault::Jam) => "The paper jammed.",
        Some(Fault::Offline) => "The terminal lost the printer.",
        None if p.low() && p.spare => "The paper runs low.  Change the roll while parked.",
        None if p.low() => "The paper runs low, and the spare roll is used up.",
        None => return,
    };
    let told = p.reported();
    ui.horizontal_wrapped(|ui| {
        ui.label(theme::muted("Printer"));
        ui.label(RichText::new(trouble).color(AMBER));
        if told {
            ui.label(theme::muted("Dispatch knows."));
        } else if ui.button("Tell dispatch").clicked() {
            sim.report_printer();
        }
    });
}

/// A device's screen, which passes touches and typed digits on.
fn screen(ui: &mut Ui, devices: &mut Devices, which: Screen, wide: f32) {
    let Some(picture) = devices.picture(which) else {
        return;
    };
    let (w, h) = (picture.image.width(), picture.image.height());
    let id = Id::unique(("screen", which));
    let held: Option<(u64, egui::TextureHandle)> = ui.data(|d| d.get_temp(id));
    let texture = match held {
        Some((v, t)) if v == picture.version => t,
        held => {
            let image = egui::ColorImage::from_rgba_premultiplied(
                [w as usize, h as usize],
                picture.image.data(),
            );
            let options = egui::TextureOptions::LINEAR;
            let texture = match held {
                Some((_, mut t)) => {
                    t.set(image, options);
                    t
                }
                None => ui.ctx().load_texture("screen", image, options),
            };
            ui.data_mut(|d| d.insert_temp(id, (picture.version, texture.clone())));
            texture
        }
    };
    let size = vec2(wide, wide * h as f32 / w as f32);
    let image = egui::Image::new((texture.id(), size)).sense(egui::Sense::drag());
    let response = ui.add(image);
    if response.drag_started()
        && let Some(p) = response.interact_pointer_pos()
    {
        let at = (p - response.rect.min) / size;
        devices.touch(which, at.x * w as f32, at.y * h as f32);
    }
    if response.drag_stopped() {
        devices.release(which);
    }
}

/// Quick answers to the people in reach.
pub fn riders(ctx: &Context, sim: &mut Sim, status: &Status, open: &mut Panel) {
    let mut say = None;
    let mut act = None;
    let name = |sim: &Sim, r: RiderId| {
        sim.riders
            .rider(r)
            .map_or("Rider".to_owned(), |r| describe(&r.person))
    };
    side(ctx, "riders", "Riders", open, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (label, action) in [
                ("Greet", OperatorAction::Greet { tone: Tone::Warm }),
                ("“Hold on, please”", OperatorAction::HoldOn),
                (
                    "“Please move back”",
                    OperatorAction::AskToMove {
                        rider: None,
                        tone: Tone::Neutral,
                    },
                ),
                ("Apologize", OperatorAction::Apologize),
            ] {
                if ui.button(label).clicked() {
                    say = Some(action);
                }
            }
        });
        for f in &status.fares {
            ui.separator();
            let rider = RiderId(f.rider);
            ui.label(RichText::new(name(sim, rider)).font(theme::strong(15.0)));
            ui.label(theme::muted(match f.state {
                FareState::Paid | FareState::Exempt => "Fare settled",
                _ => "Fare not paid",
            }));
            if let Some(s) = &f.script {
                ui.label(format!("“{s}”"));
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("State the fare").clicked() {
                    act = Some(Action::StateFare(f.rider));
                    say = Some(OperatorAction::InsistOnFare {
                        rider,
                        tone: Tone::Neutral,
                    });
                }
                if ui.button("Let it go").clicked() {
                    act = Some(Action::Send(Message::Canned(Canned::FareUnpaid)));
                    say = Some(OperatorAction::WaiveFare {
                        rider,
                        tone: Tone::Warm,
                    });
                }
            });
        }
        let asked: Vec<_> = sim
            .said
            .iter()
            .filter(|s| s.speech.question.is_some())
            .cloned()
            .collect();
        for s in asked.iter().rev() {
            ui.separator();
            ui.label(RichText::new(name(sim, s.rider)).font(theme::strong(15.0)));
            ui.label(format!("“{}”", s.speech.text));
            ui.horizontal_wrapped(|ui| {
                for (label, tone) in [("Answer kindly", Tone::Warm), ("Answer", Tone::Neutral)] {
                    if ui.button(label).clicked() {
                        say = Some(OperatorAction::Answer {
                            rider: s.rider,
                            tone,
                        });
                    }
                }
                let refuse = match s.speech.question {
                    Some(Question::StrollerOpen { .. }) => "“Please fold the stroller”",
                    Some(Question::PetAboard) => "“Pets ride in a closed carrier”",
                    _ => "Refuse",
                };
                if ui.button(refuse).clicked() {
                    say = Some(OperatorAction::Refuse { rider: s.rider });
                }
                if s.speech.question == Some(Question::LetMeOffHere)
                    && ui.button("Let them off here").clicked()
                {
                    act = Some(Action::ReleaseCustomer(s.rider.0));
                }
            });
        }
        let refused: Vec<(RiderId, String)> = status
            .trip
            .iter()
            .filter(|_| !sim.rail() && sim.speed().abs() < 0.1)
            .filter_map(|_| sim.standing_at())
            .flat_map(|stop| sim.riders.waiting(stop))
            .filter(|r| r.journey.vehicle == Some(PLAYER) && r.person.takes_area() && !r.arriving())
            .map(|r| (r.id, describe(&r.person)))
            .collect();
        for (id, who) in refused {
            ui.separator();
            ui.label(RichText::new(who).font(theme::strong(15.0)));
            ui.label(theme::muted("If the customer cannot board"));
            ui.horizontal_wrapped(|ui| {
                if ui.button("Send message 12").clicked() {
                    act = Some(Action::Send(Message::Canned(Canned::AdaPassUp)));
                }
                if ui.button("Give the form and a 3-hour pass").clicked() {
                    act = Some(Action::GivePassUpForm(id.0));
                }
            });
        }
        let dogs: Vec<(RiderId, String)> = sim
            .riders
            .aboard(PLAYER)
            .filter(|r| r.person.dog().is_some())
            .map(|r| (r.id, describe(&r.person)))
            .collect();
        for (rider, who) in dogs {
            ui.separator();
            ui.label(RichText::new(who).font(theme::strong(15.0)));
            ui.horizontal_wrapped(|ui| {
                if ui.button("“Is that a service animal?”").clicked() {
                    say = Some(OperatorAction::AskAboutAnimal { rider });
                }
                if ui.button("“Please control your animal”").clicked() {
                    say = Some(OperatorAction::ControlAnimal { rider });
                }
            });
        }
        let bother: Vec<(RiderId, String, bool)> = sim
            .riders
            .aboard(PLAYER)
            .filter(|r| r.eats() || r.loud())
            .map(|r| (r.id, describe(&r.person), r.eats()))
            .collect();
        for (rider, who, eats) in bother {
            let (does, words) = if eats {
                ("eating", "“Please put the food away”")
            } else {
                ("loud", "“Please turn it down”")
            };
            ui.separator();
            ui.label(RichText::new(format!("{who}, {does}")).font(theme::strong(15.0)));
            if ui.button(words).clicked() {
                say = Some(OperatorAction::Remind {
                    rider,
                    tone: Tone::Warm,
                });
            }
        }
        let care: Vec<(RiderId, String, bool)> = sim
            .riders
            .aboard(PLAYER)
            .filter(|r| {
                r.person.wheeled()
                    || r.person.condition.distress > 0.6
                    || r.hurt() && !r.help_called()
            })
            .map(|r| (r.id, describe(&r.person), r.person.wheeled()))
            .collect();
        for (id, who, wheeled) in care {
            ui.separator();
            ui.label(RichText::new(who).font(theme::strong(15.0)));
            ui.horizontal_wrapped(|ui| {
                if wheeled && ui.button("Offer securement").clicked() {
                    act = Some(Action::OfferSecurement(id.0));
                    say = Some(OperatorAction::Secure { rider: id });
                }
                if ui.button("“Are you all right?”").clicked() {
                    say = Some(OperatorAction::CheckOn { rider: id });
                }
                if ui.button("Calm them").clicked() {
                    say = Some(OperatorAction::Deescalate { rider: id });
                }
                if ui.button("Call for help").clicked() {
                    say = Some(OperatorAction::CallForHelp { rider: id });
                    act = Some(Action::Send(Message::PriorityRequest(Topic::Medical)));
                }
            });
        }
    });
    if let Some(a) = act {
        sim.act(a);
    }
    if let Some(s) = say {
        sim.talk(s);
    }
}

/// What an operator would notice, without a name.
/// Somebody whom the operator tells apart at a glance.
fn customer(p: &rtd_passengers::Person) -> String {
    use rtd_passengers::Headwear;
    let mark = match p.look.headwear {
        _ if p.wheeled() => " in the wheelchair",
        Headwear::Cap => " in the cap",
        Headwear::Beanie => " in the beanie",
        Headwear::SunHat => " in the sun hat",
        Headwear::CowboyHat => " in the cowboy hat",
        Headwear::HardHat => " in the hard hat",
        Headwear::BikeHelmet => " in the bike helmet",
        _ if p.look.glasses => " with the glasses",
        _ => "",
    };
    format!("Customer{mark}")
}

fn describe(p: &rtd_passengers::Person) -> String {
    use rtd_passengers::Headwear;
    let age = match p.age {
        0..13 => "Child",
        13..20 => "Teenager",
        20..40 => "Younger adult",
        40..65 => "Middle-aged adult",
        _ => "Older adult",
    };
    let hat = match p.look.headwear {
        Headwear::Cap => " in a cap",
        Headwear::Beanie => " in a beanie",
        Headwear::SunHat => " in a sun hat",
        Headwear::CowboyHat => " in a cowboy hat",
        Headwear::HardHat => " in a hard hat",
        Headwear::BikeHelmet => " in a bike helmet",
        _ if p.look.glasses => " with glasses",
        _ => "",
    };
    let aid = if p.wheeled() {
        ", using a wheelchair"
    } else if p.stroller() {
        ", with a stroller"
    } else if p.dog().is_some() {
        ", with a dog"
    } else {
        ""
    };
    format!("{age}{hat}{aid}")
}

/// Duties of the phase, each with a button that does the work.
pub fn duties(ctx: &Context, sim: &mut Sim, status: &Status, open: &mut Panel) {
    let mut act = Vec::new();
    let mut skip = false;
    let mut chains = false;
    side(ctx, "duties", "Duties", open, |ui| {
        if status.duties.is_empty() {
            ui.label(theme::muted(
                "Drive the route, and take care of the customers.",
            ));
        }
        for d in &status.duties {
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(vec2(12.0, 12.0), egui::Sense::hover());
                if d.done {
                    let points = [(1.0, 6.5), (4.5, 10.0), (11.0, 2.0)];
                    let points = points.map(|(x, y)| dot.min + vec2(x, y)).to_vec();
                    let stroke = egui::Stroke::new(2.0, GREEN);
                    ui.painter().add(egui::Shape::line(points, stroke));
                } else {
                    ui.painter().circle_filled(dot.center(), 3.5, AMBER);
                }
                ui.label(&d.text);
                if !d.done && d.text == CHAINS {
                    if ui.button("Do").clicked() {
                        chains = true;
                    }
                } else if !d.done
                    && let Some(a) = crate::sim::duty::action(sim, &d.text)
                {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Do").clicked() {
                            act.push(a);
                        }
                    });
                }
            });
        }
        if status.phase == Phase::PreTrip && !sim.rail() {
            inspection(ui, sim, &mut act);
        }
        ui.separator();
        if theme::secondary(ui, sim.skips()) {
            skip = true;
        }
    });
    for a in act {
        sim.act(a);
    }
    if chains {
        sim.switch_chains();
    }
    if skip {
        sim.skip();
    }
}

fn inspection(ui: &mut Ui, sim: &Sim, act: &mut Vec<Action>) {
    use rtd_ops::pretrip::ItemState;
    let list = &sim.ops.inspection;
    for section in &list.list.section {
        let done = section
            .item
            .iter()
            .filter(|i| list.is_checked(&i.id))
            .count();
        let title = format!("{}  {done}/{}", section.title, section.item.len());
        egui::CollapsingHeader::new(title)
            .id_salt(&section.id)
            .show(ui, |ui| {
                if ui.button("Check everything here").clicked() {
                    let open = section.item.iter().filter(|i| !list.is_checked(&i.id));
                    act.extend(open.map(|i| Action::Inspect(i.id.clone())));
                }
                for i in &section.item {
                    ui.horizontal(|ui| match list.state(&i.id) {
                        ItemState::Unchecked => {
                            if ui.button("Check").clicked() {
                                act.push(Action::Inspect(i.id.clone()));
                            }
                            let label = ui.label(&i.title);
                            if let Some(c) = &i.check {
                                label.on_hover_text(c);
                            }
                        }
                        ItemState::Defective => {
                            ui.label(RichText::new(&i.title).color(RED));
                            if ui.button("Write up").clicked() {
                                act.push(Action::ReportDefect(i.id.clone()));
                            }
                            if ui.button("Get it fixed").clicked() {
                                act.push(Action::ResolveDefect(i.id.clone()));
                            }
                        }
                        ItemState::Good => {
                            ui.label(RichText::new(&i.title).color(GREEN));
                        }
                        ItemState::Reported | ItemState::Resolved => {
                            ui.label(RichText::new(&i.title).color(AMBER));
                        }
                    });
                }
            });
    }
}
