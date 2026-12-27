//! What a rider sees over the picture, and the pause menu of a ride.

use egui::{
    Align, Align2, Color32, Context, CursorIcon, Id, Layout, Rect, RichText, Sense, Ui, vec2,
};

use super::hud::area;
use super::theme::{self, AMBER, TEXT};
use crate::config::Config;
use crate::input::Command;
use crate::ride::Ride;
use crate::sim::{PLAYER, Sim};
use crate::training::panel::cue;

/// The time of day without seconds.
pub fn clock(t: f64) -> String {
    let m = (t / 60.0).floor().rem_euclid(1440.0) as i32;
    let half = if m < 720 { "am" } else { "pm" };
    format!("{}:{:02} {half}", (m / 60 + 11) % 12 + 1, m % 60)
}

/// Returns what the player clicked.
pub fn overlay(ctx: &Context, sim: &Sim, ride: &Ride, config: &Config) -> Option<Command> {
    let units = config.play.units;
    area(ctx, "clock", Align2::RIGHT_TOP, vec2(-16.0, 16.0), |ui| {
        ui.set_max_width(170.0);
        ui.with_layout(Layout::top_down(Align::RIGHT), |ui| {
            let time = RichText::new(clock(sim.time)).font(theme::condensed(26.0));
            ui.label(time.color(Color32::WHITE));
            let degrees = units.temperature(sim.weather.temperature(sim.time));
            let sky = sim.weather.describe(sim.time).to_lowercase();
            ui.label(theme::muted(format!("{degrees}, {sky}")).size(13.0));
        });
    });
    if ride.end.is_none() {
        stop(ctx, sim, ride);
    }
    let shown = ride.end.is_some() || ride.outside() || config.play.hints;
    (shown && !ride.caps.is_empty())
        .then(|| choices(ctx, sim, ride))
        .flatten()
}

/// The route and the stop, or where the player got off.
fn stop(ctx: &Context, sim: &Sim, ride: &Ride) {
    let Some(t) = sim.ops.tracker().filter(|_| !ride.outside()) else {
        return;
    };
    let cabin = sim.riders.cabin(PLAYER);
    let here = cabin.and_then(|c| c.berthed);
    let Some(name) = here.or(t.next_stop()).and_then(|i| t.trip.stops.get(i)) else {
        return;
    };
    area(ctx, "next", Align2::CENTER_TOP, vec2(0.0, 16.0), |ui| {
        ui.horizontal(|ui| {
            let mut routes = sim.schedule.net.routes.iter();
            if let Some(r) = routes.find(|r| r.short_name == t.trip.route) {
                theme::route_badge(ui, r, 34.0);
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let says = if here.is_some() { "At" } else { "Next stop" };
                ui.horizontal(|ui| {
                    ui.label(theme::muted(says).size(14.0));
                    if cabin.is_some_and(|c| c.stop_requested) {
                        let asked = RichText::new("STOP REQUESTED").font(theme::strong(14.0));
                        ui.label(asked.color(AMBER));
                    }
                });
                let name = RichText::new(&name.name).font(theme::condensed(24.0));
                ui.label(name.color(Color32::WHITE));
            });
        });
    });
}

fn choices(ctx: &Context, sim: &Sim, ride: &Ride) -> Option<Command> {
    let mut clicked = None;
    let place = egui::Area::new(Id::unique("ride")).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -16.0));
    let add = |ui: &mut Ui| {
        let heading = |ui: &mut Ui, title: &str, text: &str| {
            let title = RichText::new(title).font(theme::condensed(28.0));
            ui.label(title.color(Color32::WHITE));
            ui.label(RichText::new(text).size(16.0).color(TEXT));
            ui.add_space(6.0);
        };
        if let Some(e) = &ride.end {
            heading(ui, e.title, &e.text);
        } else if ride.outside()
            && let Some(n) = &ride.next
        {
            let route = sim.ops.tracker().map_or("", |t| &t.trip.route);
            let next = format!("The next {route} leaves here at {}.", clock(n.leaves));
            heading(ui, "You got off", &next);
        }
        ui.spacing_mut().interact_size.y = 35.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            for (command, cap) in &ride.caps {
                let spot = ui.scope(|ui| cue(ui, cap)).response.rect;
                let id = Id::unique(("ride", cap.says));
                let button = ui.interact(spot, id, Sense::click());
                if button.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    clicked = Some(*command);
                }
            }
        });
    };
    place.show(ctx, |ui| theme::glass().show(ui, add));
    clicked
}

/// Marks a seat which the player can take.
pub fn seat(ctx: &Context, at: egui::Pos2) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Background,
        Id::unique("seat"),
    ));
    painter.circle_filled(at, 5.0, AMBER);
    painter.circle_stroke(at, 14.0, (2.0, AMBER));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paused {
    Continue,
    Another,
    Settings,
    Quit,
}

pub fn pause(ui: &mut Ui, place: &str) -> Option<Paused> {
    let full = ui.max_rect();
    ui.painter()
        .rect_filled(full, 0.0, Color32::from_rgba_unmultiplied(8, 11, 14, 215));
    let corner = full.min + vec2(full.width() * 0.09, full.height() * 0.18);
    let rect = Rect::from_min_max(corner, full.max);
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let ui = &mut ui;
    theme::title(ui, "Paused");
    ui.label(theme::muted(place));
    ui.add_space(16.0);
    let mut out = None;
    for (label, c) in [
        ("Continue", Paused::Continue),
        ("Choose another ride", Paused::Another),
        ("Settings", Paused::Settings),
        ("End the ride", Paused::Quit),
    ] {
        if theme::menu_entry(ui, label, true) {
            out = Some(c);
        }
    }
    out
}
