//! The choice of a vehicle, the list of lessons, the welcome, and the pause menu
//! of the training.

use egui::{Align, Color32, Layout, Rect, RichText, ScrollArea, Ui, vec2};

use super::lessons::{Craft, LESSONS};
use crate::ui::pick::card;
use crate::ui::screens::{Scenic, aside, heading};
use crate::ui::theme::{self, GREEN};
use crate::ui::thumbs::{self, Thumbs};

fn done(finished: &[String], lesson: usize) -> bool {
    finished.iter().any(|f| f == LESSONS[lesson].id)
}

/// Returns whether the player leaves the page, and the vehicle chosen.
pub fn vehicles(
    ui: &mut Ui,
    finished: &[String],
    thumbs: &mut Thumbs,
    scenic: &Scenic<'_>,
) -> (bool, Option<Craft>) {
    const GAP: f32 = 14.0;
    let mut pick = None;
    let back = aside(ui, 860.0, scenic, |ui| {
        let back = heading(ui, "Learn to Drive");
        ui.label("What would you like to drive?  Each starts with the controls, one at a time.");
        ui.add_space(14.0);
        let many = Craft::ALL.len() as f32;
        let wide = (ui.available_width() - GAP * (many - 1.0)) / many;
        let high = wide * thumbs::SIZE.1 as f32 / thumbs::SIZE.0 as f32 + 44.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for craft in Craft::ALL {
                let all = craft.lessons().count();
                let learned = craft.lessons().filter(|&i| done(finished, i)).count();
                let count = match learned {
                    0 => format!("{all} lessons"),
                    n if n == all => format!("All {all} lessons done"),
                    n => format!("{n} of {all} lessons done"),
                };
                let (vehicle, livery) = craft.vehicle();
                let thumb = thumbs.get(ui.ctx(), vehicle, livery);
                ui.vertical(|ui| {
                    ui.set_width(wide);
                    let text = [craft.name(), &count];
                    if card(ui, vec2(wide, high), thumb, text, false, false).0 {
                        pick = Some(craft);
                    }
                    ui.label(theme::muted(craft.about()).size(15.0));
                });
            }
        });
        back
    });
    (back, pick)
}

/// Returns whether the player leaves the page, and the lesson chosen.
pub fn lessons(
    ui: &mut Ui,
    craft: Craft,
    finished: &[String],
    scenic: &Scenic<'_>,
) -> (bool, Option<usize>) {
    let mut pick = None;
    let done = |i: usize| done(finished, i);
    let next = craft.lessons().find(|&i| !done(i));
    let back = aside(ui, 860.0, scenic, |ui| {
        let back = heading(ui, &format!("Learn to Drive: {}", craft.name()));
        ui.label(match craft {
            Craft::Bus => {
                "Practice in an empty parking lot, where mistakes don't count.  Take the lessons \
                 in any order."
            }
            _ => {
                "Practice on an empty track, where mistakes don't count.  Take the lessons in any \
                 order."
            }
        });
        ui.add_space(10.0);
        ScrollArea::vertical().show(ui, |ui| {
            for (n, i) in craft.lessons().enumerate() {
                let l = &LESSONS[i];
                if l.trip() {
                    ui.add_space(4.0);
                    theme::section(ui, "On the road");
                } else if i > 0 && LESSONS[i - 1].map && !l.map {
                    ui.add_space(4.0);
                    theme::section(ui, "In service");
                }
                theme::panel()
                    .inner_margin(egui::Margin::symmetric(18, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            number(ui, n + 1, done(i));
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.set_width(ui.available_width() - 130.0);
                                ui.label(
                                    RichText::new(l.title)
                                        .font(theme::condensed(24.0))
                                        .color(Color32::WHITE),
                                );
                                let about = format!("{}  About {} minutes.", l.about, l.minutes);
                                ui.label(theme::muted(about).size(15.0));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let clicked = if next == Some(i) {
                                    theme::primary(ui, "Start", true)
                                } else {
                                    let says = if done(i) { "Replay" } else { "Start" };
                                    theme::secondary(ui, says)
                                };
                                if clicked {
                                    pick = Some(i);
                                }
                            });
                        });
                    });
                ui.add_space(6.0);
            }
        });
        back
    });
    (back, pick)
}

/// The number of a lesson, or a check mark once the lesson is done.
fn number(ui: &mut Ui, n: usize, done: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(36.0, 36.0), egui::Sense::hover());
    let c = rect.center();
    if done {
        ui.painter().circle_filled(c, 15.0, GREEN);
        let line = vec![
            c + vec2(-6.0, 0.0),
            c + vec2(-2.0, 5.0),
            c + vec2(7.0, -5.0),
        ];
        let stroke = egui::Stroke::new(3.0, theme::INK);
        ui.painter().add(egui::Shape::line(line, stroke));
    } else {
        ui.painter().circle_stroke(c, 15.0, (1.5, theme::MUTED));
        ui.painter().text(
            c,
            egui::Align2::CENTER_CENTER,
            n,
            theme::strong(16.0),
            theme::TEXT,
        );
    }
}

/// Offers the training on the first start.
pub fn welcome(ui: &mut Ui, scenic: &Scenic<'_>) -> Option<bool> {
    // The dark side reaches past the text, which has no cards behind.
    aside(ui, 640.0, scenic, |ui| {
        ui.set_max_width(520.0);
        ui.add_space((ui.available_height() * 0.2).min(140.0));
        theme::title(ui, "Welcome aboard");
        ui.add_space(6.0);
        ui.label(
            RichText::new(
                "New to driving a bus?  Learn the controls in an empty parking lot first, with no \
                 traffic, no riders, and no schedule.  Trains have lessons, too.",
            )
            .size(19.0),
        );
        ui.add_space(18.0);
        let mut out = None;
        ui.horizontal(|ui| {
            if theme::primary(ui, "Start training", true) {
                out = Some(true);
            }
            if theme::secondary(ui, "Not now") {
                out = Some(false);
            }
        });
        ui.add_space(10.0);
        ui.label(
            RichText::new(
                "The bus lessons take about 30 minutes.  You can find them later under “Learn to \
                 Drive”, beside the lessons for light rail and commuter rail.",
            )
            .size(14.0)
            .color(theme::TEXT),
        );
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            out = Some(false);
        }
        out
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paused {
    Continue,
    Again,
    Skip,
    Lessons,
    Settings,
    Quit,
}

pub fn pause(ui: &mut Ui, lesson: &str, practices: bool) -> Option<Paused> {
    let full = ui.max_rect();
    ui.painter()
        .rect_filled(full, 0.0, Color32::from_rgba_unmultiplied(8, 11, 14, 215));
    let rect = Rect::from_min_max(
        full.min + vec2(full.width() * 0.09, full.height() * 0.14),
        full.max,
    );
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let ui = &mut ui;
    theme::title(ui, "Paused");
    ui.label(theme::muted(lesson));
    ui.add_space(12.0);
    let mut out = None;
    for (label, c) in [
        ("Continue", Paused::Continue),
        ("Start this part again", Paused::Again),
        ("Skip this step", Paused::Skip),
        ("Choose a lesson", Paused::Lessons),
        ("Settings", Paused::Settings),
        ("Quit training", Paused::Quit),
    ] {
        if (practices || c != Paused::Again) && theme::menu_entry(ui, label, true) {
            out = Some(c);
        }
    }
    out
}
