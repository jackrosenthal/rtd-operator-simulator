//! Graphics, controls, sound, and rules of play.

use egui::{RichText, ScrollArea, Slider, Ui, vec2};

use super::screens::{heading, page};
use super::theme::{self, AMBER, RAISED};
use crate::config::{Config, Preset, Units};
use crate::input::{Axis, Bindings, Button, Captured, Command, Input, Travel};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Play,
    Graphics,
    Controls,
    Sound,
}

#[derive(Default)]
pub struct SettingsScreen {
    /// Graphics adapters to choose from.
    adapters: Vec<String>,
    pub tab: Tab,
    waiting: Option<Waiting>,
}

#[derive(Clone, Copy, PartialEq)]
enum Waiting {
    Command(Command),
    Axis(Axis),
}

fn switch(ui: &mut Ui, label: &str, on: &mut bool, help: &str) {
    theme::field(ui, label, |ui| {
        theme::toggle(ui, on);
        ui.add_space(8.0);
        ui.label(theme::muted(help).size(14.0));
    });
}

fn slide(ui: &mut Ui, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>) {
    theme::field(ui, label, |ui| {
        ui.spacing_mut().slider_width = 220.0;
        ui.add(Slider::new(value, range).fixed_decimals(2));
    });
}

impl SettingsScreen {
    pub fn new(adapters: Vec<String>) -> Self {
        Self {
            adapters,
            ..Self::default()
        }
    }

    /// Returns true when the player goes back.
    pub fn show(&mut self, ui: &mut Ui, config: &mut Config, input: &mut Input) -> bool {
        page(ui, 940.0, |ui| {
            let listening = self.waiting.is_some();
            let back = heading(ui, "Settings");
            theme::segmented(
                ui,
                &mut self.tab,
                [
                    (Tab::Play, "Play"),
                    (Tab::Graphics, "Graphics"),
                    (Tab::Controls, "Controls"),
                    (Tab::Sound, "Sound"),
                ],
            );
            ui.add_space(12.0);
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| match self.tab {
                    Tab::Play => play(ui, config),
                    Tab::Graphics => graphics(ui, config, &self.adapters),
                    Tab::Controls => self.controls(ui, config, input),
                    Tab::Sound => sound(ui, config),
                });
            back && !listening
        })
    }

    fn controls(&mut self, ui: &mut Ui, config: &mut Config, input: &mut Input) {
        if let Some(waiting) = self.waiting {
            let escape = Some(Captured::Button(crate::input::Button::Key(
                winit::keyboard::KeyCode::Escape,
            )));
            let caught = input.take_captured();
            if caught == escape {
                self.waiting = None;
            } else if let Some(c) = caught {
                match (waiting, c) {
                    (Waiting::Command(k), Captured::Button(b)) => config.bindings.bind(k, b),
                    (Waiting::Axis(a), Captured::Travel(t)) => {
                        config.bindings.axes.insert(a, vec![t]);
                    }
                    _ => {}
                }
                self.waiting = None;
            }
        }
        let found = input.controllers();
        ui.label(theme::muted(if found.is_empty() {
            "No controller or steering wheel is connected.".to_owned()
        } else {
            format!("Connected: {}", found.join(", "))
        }));
        if input.may_sleep() {
            ui.label(theme::muted(
                "If the Steam Controller moves the mouse instead, hold its Menu button \
                 for a second.",
            ));
        }
        ui.horizontal(|ui| {
            if theme::secondary(ui, "Reset to defaults") {
                config.bindings = Bindings::default();
            }
        });
        theme::section(ui, "Wheels, pedals, and sticks");
        for axis in Axis::ALL {
            theme::field(ui, axis.label(), |ui| {
                let now = config
                    .bindings
                    .axes
                    .get(&axis)
                    .and_then(|l| l.first())
                    .map_or("Not set".to_owned(), Travel::label);
                self.entry(ui, input, Waiting::Axis(axis), &now, "Move it all the way");
                let value = input.axis(config, axis);
                let (rect, _) = ui.allocate_exact_size(vec2(140.0, 8.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 2.0, RAISED);
                let x = if axis.signed() {
                    rect.center().x + value * rect.width() / 2.0
                } else {
                    rect.left() + value * rect.width()
                };
                ui.painter()
                    .circle_filled(egui::pos2(x, rect.center().y), 6.0, AMBER);
            });
        }
        let s = &mut config.steering;
        slide(ui, "Steering curve", &mut s.curve, 1.0..=3.0);
        slide(ui, "Dead zone", &mut s.deadzone, 0.0..=0.3);
        slide(
            ui,
            "Mouse steering speed",
            &mut s.mouse_sensitivity,
            0.2..=3.0,
        );
        slide(ui, "Look speed", &mut s.look_sensitivity, 0.2..=3.0);
        let train = Bindings {
            rail: true,
            ..config.bindings.clone()
        };
        for (group, commands) in Command::GROUPS {
            theme::section(ui, group);
            for &c in *commands {
                theme::field(ui, c.label(), |ui| {
                    let bound = config.bindings.buttons.get(&c).into_iter().flatten();
                    let bound: Vec<Button> = bound.copied().collect();
                    let on_train: Vec<Button> = train.of(c).collect();
                    let more = on_train.iter().filter(|b| !bound.contains(b));
                    let names: Vec<String> = bound
                        .iter()
                        .map(|b| match on_train.contains(b) {
                            true => b.label(),
                            false => format!("{} on a bus", b.label()),
                        })
                        .chain(more.map(|b| format!("{} on a train", b.label())))
                        .collect();
                    let now = if names.is_empty() {
                        "Not set".to_owned()
                    } else {
                        names.join(" or ")
                    };
                    self.entry(
                        ui,
                        input,
                        Waiting::Command(c),
                        &now,
                        "Press a key or button",
                    );
                    if !bound.is_empty() && ui.small_button("Clear").clicked() {
                        config.bindings.buttons.insert(c, Vec::new());
                    }
                });
            }
        }
    }

    fn entry(&mut self, ui: &mut Ui, input: &mut Input, what: Waiting, now: &str, ask: &str) {
        let on = self.waiting == Some(what);
        let text = RichText::new(if on { ask } else { now })
            .font(theme::strong(15.0))
            .color(if on { AMBER } else { theme::TEXT });
        let button = egui::Button::new(text)
            .fill(RAISED)
            .min_size(vec2(210.0, 28.0));
        if ui.add(button).clicked() {
            self.waiting = Some(what);
            input.listen();
        }
    }
}

fn play(ui: &mut Ui, config: &mut Config) {
    let p = &mut config.play;
    theme::field(ui, "Units", |ui| {
        theme::segmented(
            ui,
            &mut p.units,
            [
                (Units::Imperial, "Miles and Fahrenheit"),
                (Units::Metric, "Kilometers and Celsius"),
            ],
        );
    });
    switch(
        ui,
        "Trip info",
        &mut p.hud,
        "Shows the next stop, the schedule, and your speed",
    );
    switch(
        ui,
        "Hints",
        &mut p.hints,
        "Shows what to do next, and which key to press",
    );
    switch(
        ui,
        "Riders' thoughts",
        &mut p.thoughts,
        "Shows what riders think.  Turn off for more realism",
    );
    slide(ui, "Incidents and breakdowns", &mut p.incidents, 0.0..=4.0);
    slide(ui, "Ridership", &mut p.ridership, 0.0..=2.0);
    slide(ui, "Traffic", &mut p.traffic, 0.0..=2.0);
    ui.label(theme::muted("1.00 is closest to real life.").size(14.0));
    theme::section(ui, "Assists");
    let a = &mut config.assists;
    switch(
        ui,
        "Steering",
        &mut a.steering,
        "Keeps keyboard steering gentle at speed",
    );
    switch(
        ui,
        "Interlock",
        &mut a.interlock,
        "Taps the brake for you after the doors close",
    );
    switch(
        ui,
        "Deadman",
        &mut a.deadman,
        "Holds down the deadman for you on trains",
    );
    switch(
        ui,
        "Turn signals",
        &mut a.signals,
        "Switches the signal off after a turn",
    );
    switch(
        ui,
        "Baggage",
        &mut a.baggage,
        "Loads the bags for you, in the same time",
    );
    switch(
        ui,
        "Transfers",
        &mut a.transfers,
        "Prints the right ticket for each rider who pays",
    );
}

fn graphics(ui: &mut Ui, config: &mut Config, adapters: &[String]) {
    let g = &mut config.graphics;
    if adapters.len() > 1 {
        theme::field(ui, "Graphics card", |ui| {
            let choices = adapters.iter().map(|a| (Some(a.clone()), a.as_str()));
            egui::ComboBox::from_id_salt("adapter")
                .width(320.0)
                .selected_text(g.adapter.as_deref().unwrap_or("Automatic"))
                .show_ui(ui, |ui| {
                    for (value, label) in std::iter::once((None, "Automatic")).chain(choices) {
                        ui.selectable_value(&mut g.adapter, value, label);
                    }
                });
            ui.label(theme::muted("Restart the game to switch").size(14.0));
        });
    }
    theme::field(ui, "Quality", |ui| {
        let before = g.preset;
        theme::segmented(ui, &mut g.preset, Preset::ALL);
        if g.preset != before {
            g.render_scale = None;
        }
    });
    theme::field(ui, "Resolution scale", |ui| {
        let mut auto = g.render_scale.is_none();
        if theme::toggle(ui, &mut auto).changed() {
            g.render_scale = (!auto).then_some(1.0);
        }
        ui.label(theme::muted("Automatic"));
        if let Some(s) = &mut g.render_scale {
            ui.add(Slider::new(s, 0.4..=1.0));
        }
    });
    theme::field(ui, "View distance", |ui| {
        ui.spacing_mut().slider_width = 220.0;
        ui.add(
            Slider::new(&mut g.view_distance, 800.0..=6000.0)
                .step_by(100.0)
                .suffix(" m"),
        );
    });
    slide(ui, "Field of view", &mut g.field_of_view, 35.0..=90.0);
    theme::field(ui, "Frame rate limit", |ui| {
        theme::segmented(
            ui,
            &mut g.frame_limit,
            [(30, "30"), (60, "60"), (120, "120"), (0, "Unlimited")],
        );
    });
    switch(
        ui,
        "Live mirrors",
        &mut g.mirrors,
        "Shows live traffic in the mirrors.  Turn off for a higher frame rate",
    );
    switch(ui, "Motion blur", &mut g.motion_blur, "");
    if g.preset == Preset::Ultra {
        let note = "Needs a graphics card with ray tracing";
        switch(ui, "Ray-traced reflections", &mut g.ray_reflections, note);
        switch(ui, "Ray-traced sun shadows", &mut g.ray_sun_shadows, note);
        switch(ui, "Ray-traced lamp shadows", &mut g.ray_lamp_shadows, note);
        switch(ui, "Ray-traced bounced light", &mut g.ray_bounces, note);
    }
    switch(
        ui,
        "Live background",
        &mut g.live_menu,
        "Shows the city moving behind the menu",
    );
    switch(ui, "Vertical sync", &mut g.vsync, "");
    switch(ui, "Full screen", &mut g.fullscreen, "");
    slide(ui, "Text size", &mut g.ui_scale, 0.75..=2.0);
}

fn sound(ui: &mut Ui, config: &mut Config) {
    let s = &mut config.sound;
    slide(ui, "Master volume", &mut s.master, 0.0..=1.0);
    slide(ui, "Vehicle", &mut s.vehicle, 0.0..=1.0);
    slide(ui, "Streets and weather", &mut s.world, 0.0..=1.0);
    slide(ui, "Voices", &mut s.voices, 0.0..=1.0);
}
