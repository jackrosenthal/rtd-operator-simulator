//! Tickets of the bus printer, from the samples in RTD's Operators Guide.

use rtd_core::time::ServiceTime;

use crate::Device;
use crate::gfx::{Area, BLACK, Image, Mark, Painter, Rgb, Scene, area, bold, mono, regular, rgb};
use crate::input::{DeviceInput, TicketFace, TicketKind};
use crate::terminal::day_code;

pub const SIZE: (u32, u32) = (396, 306);

const PAPER: Rgb = rgb(0xdedfdc);
const PALE: Rgb = rgb(0xc6c8c6);
const INK: Rgb = rgb(0x1c1c20);
/// The service day ends at 2:59 a.m.
const DAY_ENDS: i32 = 26 * 3600 + 59 * 60;

/// What the paper at the printer shows.
#[derive(Debug, Default)]
pub struct PaperTicket {
    painter: Painter,
    scene: Option<Scene>,
    face: Option<TicketFace>,
    ambient: f32,
}

impl Device for PaperTicket {
    fn size(&self) -> (u32, u32) {
        SIZE
    }

    fn update(&mut self, input: &DeviceInput, _dt: f32) {
        self.ambient = input.ambient_light;
        if self.face != input.ticket {
            self.face = input.ticket.clone();
            self.scene = self.face.as_ref().map(|f| print(f, input));
        }
    }

    fn draw(&mut self, image: &mut Image) -> bool {
        match &self.scene {
            Some(s) => self.painter.draw(s.clone(), image),
            None => false,
        }
    }

    /// Paper in the light of the cab.
    fn luminance(&self) -> f32 {
        5.0 + 420.0 * self.ambient.clamp(0.0, 1.0)
    }
}

/// `11:36AM`, and `Dec-31-24`.
fn stamp(input: &DeviceInput, t: ServiceTime) -> (String, String) {
    let m = t.0.div_euclid(60);
    let (h, m) = (m.div_euclid(60), m.rem_euclid(60));
    let half = if h.rem_euclid(24) < 12 { "AM" } else { "PM" };
    let day = jiff::Span::new().days(i64::from(h.div_euclid(24)));
    let date = input
        .service_date
        .checked_add(day)
        .unwrap_or(input.service_date);
    (
        format!("{}:{m:02}{half}", (h + 11).rem_euclid(12) + 1),
        date.strftime("%b-%d-%y").to_string(),
    )
}

fn print(face: &TicketFace, input: &DeviceInput) -> Scene {
    let mut s = Scene::new(PAPER);
    // Pale logos in the paper.
    for (x, y, r) in [
        (68.0, 12.0, 14.0),
        (50.0, 92.0, 38.0),
        (190.0, 88.0, 28.0),
        (132.0, 194.0, 44.0),
        (252.0, 66.0, 34.0),
        (318.0, 100.0, 30.0),
        (244.0, 250.0, 38.0),
        (68.0, 282.0, 16.0),
        (190.0, 280.0, 26.0),
    ] {
        s.circle((x, y), r, PALE);
        let k = r * 0.62;
        s.logo(
            Mark::Current,
            area(x - k, y - k * 0.45, x + k, y + k * 0.45),
            PAPER,
        );
    }
    // Logos up the edge, beside the foil.
    for k in 0..5 {
        let y = 4.0 + 66.0 * k as f32;
        s.panel(
            area(331.0, y, 357.0, y + 56.0),
            4.0,
            rgb(0xb8bab8),
            Some((INK, 1.5)),
        );
        s.logo(Mark::Current, area(334.0, y + 4.0, 354.0, y + 52.0), INK);
    }
    let foil = [0x8b9098, 0xe8edf4, 0xa9b0bc, 0xf6f8fa, 0x7c828c];
    for (i, color) in foil.iter().enumerate() {
        let x = 362.0 + 7.0 * i as f32;
        let wave = |y: f32| x + 4.0 * (y / 31.0 + i as f32 * 0.7).sin();
        let edge = |d: f32| (0..=18).map(move |k| (wave(17.0 * k as f32) + d, 17.0 * k as f32));
        let mut points: Vec<(f32, f32)> = edge(0.0).collect();
        points.extend(edge(9.0).rev());
        s.polygon(points, rgb(*color));
    }

    let sold = ServiceTime(input.time as i32);
    let (time, date) = match face.kind {
        TicketKind::Test => stamp(input, sold),
        TicketKind::ThreeHour | TicketKind::DiscountThreeHour | TicketKind::Coupon => {
            stamp(input, sold.pass_expiry())
        }
        _ => stamp(input, ServiceTime(DAY_ENDS)),
    };
    let ink = |style: crate::gfx::Style| style.color(INK);
    s.text(40.0, 94.0, ink(mono(34)), time);
    s.text(326.0, 80.0, ink(mono(20)).right(), date);
    s.polygon(vec![(158.0, 96.0), (190.0, 84.0), (222.0, 96.0)], INK);
    let expires = match face.kind {
        TicketKind::Test => "PRINTED",
        _ => "EXPIRES",
    };
    s.text(190.0, 114.0, ink(regular(16)).center(), expires);
    let (lines, mark, unit): (&[&str], &str, &str) = match face.kind {
        TicketKind::ThreeHour => (&["3-HOUR PASS", "NO AIRPORT"], "3", "HOUR"),
        TicketKind::DiscountThreeHour => (
            &["DISCOUNT", "3-HOUR PASS", "INCL.", "AIRPORT"],
            "D3",
            "HOUR",
        ),
        TicketKind::Day => (&["DAY PASS", "NO AIRPORT"], "D", "DAY"),
        TicketKind::DiscountDay => (&["DISCOUNT", "DAY PASS", "INCL.", "AIRPORT"], "DD", "DAY"),
        TicketKind::AirportDay => (&["AIRPORT", "DAY PASS"], "A", "DAY"),
        TicketKind::Coupon => (&["FREE RIDE", "COUPON", "INCL.", "AIRPORT"], "A", "HOUR"),
        TicketKind::Test => (&["PRINTER", "MALFUNCTION &", "TEST TICKET"], "A", "AIRPORT"),
    };
    let mut y = 185.0 - 23.0 * (lines.len() as f32 - 2.0) * 0.6;
    for line in lines {
        s.text(12.0, y, ink(bold(21)), *line);
        y += 24.0;
    }
    s.circle((246.0, 188.0), 55.0, INK);
    s.circle((246.0, 188.0), 48.0, PAPER);
    s.text(246.0, 198.0, bold(46).center().color(BLACK), mark);
    s.text(246.0, 218.0, ink(regular(15)).center(), unit);
    s.text(12.0, 280.0, ink(mono(17)), format!("Route {}", face.route));
    let numbers = format!("{}   {}", input.vehicle, face.operator);
    s.text(18.0, 302.0, ink(mono(14)), numbers);
    let code: Area = area(256.0, 248.0, 322.0, 292.0);
    if face.kind != TicketKind::Test {
        s.text_in(code, ink(regular(40)), &day_code(input));
    }
    s
}
