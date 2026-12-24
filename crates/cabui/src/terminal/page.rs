//! Layouts, from the screenshots in RTD's Trailblazer.

use super::{Action, Canned, Overlay, Screen, Tab, Terminal};
use crate::event::Request;
use crate::gfx::{Area, BLACK, Rgb, Scene, WHITE, area, bold, regular, rgb};
use crate::input::{DeviceInput, FareLevel, Maneuver, PrinterState, Ribbon, Turn, clock, dollars};
use crate::signs;

const APP: Rgb = rgb(0xa0d878);
const PANEL: Rgb = rgb(0xe0e0d8);
const BAR: Rgb = rgb(0x484848);
const PALE: Rgb = rgb(0xf6f0a8);
const GREEN: Rgb = rgb(0x5cb860);
const RED: Rgb = rgb(0xe04828);
const CURRENT: Rgb = rgb(0x808078);
const DISABLED: Rgb = rgb(0x88a878);
const DIM: Rgb = rgb(0x505850);
const GOOD: Rgb = rgb(0x40c040);
const BAD: Rgb = rgb(0xe83838);
const WARN: Rgb = rgb(0xf0d840);
const SELECTED: Rgb = rgb(0x303848);

const APPLICATION: Area = area(0.0, 30.0, 520.0, 480.0);
/// The action row.
const ROW: [Area; 4] = [
    area(16.0, 415.0, 125.0, 476.0),
    area(142.0, 415.0, 251.0, 476.0),
    area(268.0, 415.0, 377.0, 476.0),
    area(394.0, 415.0, 503.0, 476.0),
];
/// The action row of screens with three buttons.
const ROW3: [Area; 3] = [
    area(81.0, 415.0, 190.0, 476.0),
    area(207.0, 415.0, 316.0, 476.0),
    area(333.0, 415.0, 442.0, 476.0),
];

#[derive(Debug)]
pub struct Page {
    pub scene: Scene,
    buttons: Vec<(Area, Action)>,
    pressed: Option<Action>,
}

/// Rows with a selection, and scroll arrows to the right.
struct List<'a> {
    area: Area,
    visible: usize,
    rows: &'a [(String, Option<Rgb>)],
    /// The row which the top line shows, negative for blank lines above.
    top: isize,
    selected: Option<usize>,
}

impl Page {
    pub fn blank() -> Self {
        Self {
            scene: Scene::new(BLACK),
            buttons: Vec::new(),
            pressed: None,
        }
    }

    pub fn boot(progress: f32) -> Self {
        let mut page = Self::blank();
        if progress > 0.15 {
            let s = &mut page.scene;
            s.text(320.0, 220.0, bold(72).center().color(rgb(0x78b820)), "init");
            s.text(
                320.0,
                270.0,
                regular(20).center().color(WHITE),
                "COPILOTpc2",
            );
            let bar = area(200.0, 320.0, 440.0, 336.0);
            s.panel(bar, 0.0, BLACK, Some((WHITE, 1.0)));
            let w = ((progress - 0.15) / 0.85 * 24.0).floor() * 10.0;
            s.rect(Area { w, ..bar }.inset(2.0), rgb(0x78b820));
        }
        page
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Action> {
        // Later buttons cover earlier ones.
        self.buttons
            .iter()
            .rev()
            .find(|(a, _)| a.contains(x, y))
            .map(|&(_, action)| action)
    }

    /// Middle of the nearest button in a direction, or of a first button.
    pub fn next_button(&self, from: Option<(f32, f32)>, dx: f32, dy: f32) -> Option<(f32, f32)> {
        let centers = || self.buttons.iter().map(|(a, _)| a.center());
        let Some((x, y)) = from.filter(|&(x, y)| self.hit(x, y).is_some()) else {
            let first = self
                .buttons
                .iter()
                .find(|(_, action)| matches!(action, Action::Print(_)))
                .or(self.buttons.first())?;
            return Some(first.0.center());
        };
        centers()
            .filter_map(|(bx, by)| {
                let along = (bx - x) * dx + (by - y) * dy;
                let across = ((bx - x) * dy - (by - y) * dx).abs();
                (along > 4.0).then_some((along + 2.0 * across, (bx, by)))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, center)| center)
            .or(Some((x, y)))
    }

    /// The scene, with an outline around the button at the cursor.
    pub fn scene_with(&self, cursor: Option<(f32, f32)>) -> Scene {
        let mut scene = self.scene.clone();
        let button =
            cursor.and_then(|(x, y)| self.buttons.iter().rev().find(|(a, _)| a.contains(x, y)));
        if let Some(&(a, _)) = button {
            outline(&mut scene, a);
        }
        scene
    }

    pub fn offers(&self, action: Action) -> bool {
        self.buttons.iter().any(|&(_, a)| a == action)
    }

    pub fn build(t: &Terminal, input: &DeviceInput) -> Self {
        let mut p = Self {
            scene: Scene::new(APP),
            buttons: Vec::new(),
            pressed: t.press.map(|p| p.action),
        };
        match &t.session.screen {
            Screen::OperatorId { entry } => p.operator_id(t, input, entry),
            Screen::ConfirmOperator(o) => p.question(
                "Operator ID",
                "Is this name and number correct ?",
                &[&o.name, &o.employee],
                &[("Yes", Action::Confirm), ("No", Action::Back)],
            ),
            Screen::Status => p.status_check(input),
            Screen::SystemLog => p.system_log(t, input),
            Screen::BlockNumber {
                route,
                block,
                on_block,
                waiting,
            } => p.block_number(t, input, [route, block], *on_block, waiting.is_some()),
            Screen::ConfirmBlock(b) => p.question(
                "Block Login",
                "Is this route/block correct ?",
                &[&input.blocks.get(*b).map_or(String::new(), |b| b.label())],
                &[
                    ("Accept", Action::Confirm),
                    ("Block Login", Action::BlockLogin),
                    ("Operator Login", Action::Login),
                ],
            ),
            Screen::Trips { block, selected } => p.trips(input, *block, *selected),
            Screen::Home => p.home(t, input),
            Screen::Stop(stop) => p.stop(t, input, *stop),
            Screen::Navigation => p.navigation(input),
            Screen::Messages {
                menu,
                selected,
                code,
            } => p.messages(t, *menu, *selected, code),
            Screen::SmartMedia { top } => p.smart_media(t, input, *top),
            Screen::Fares { level } => p.fares(t, *level),
            Screen::Print => p.print(t, input),
            Screen::Settings => p.settings(t),
            Screen::Printer => p.printer(input),
        }
        if let Some(overlay) = t.session.overlay {
            p.overlay(t, overlay);
        }
        p.navigation_bar(t);
        p.status_bar(t, input);
        if let Some((text, _)) = &t.session.notice {
            let box_ = area(50.0, 190.0, 470.0, 290.0);
            p.scene.panel(box_, 4.0, WHITE, Some((RED, 3.0)));
            let style = bold(18).center();
            let lines = style.wrap(text, 390.0);
            p.scene.lines_in(box_.inset(12.0), style, &lines, 24.0);
        }
        p
    }

    fn button(&mut self, a: Area, label: &str, color: Rgb, action: Option<Action>) {
        self.button_sized(a, label, color, action, 17);
    }

    fn button_sized(
        &mut self,
        a: Area,
        label: &str,
        color: Rgb,
        action: Option<Action>,
        size: u16,
    ) {
        let (color, text) = match action {
            Some(_) => (color, BLACK),
            None => (DISABLED, DIM),
        };
        let down = action.is_some() && action == self.pressed;
        let (top, bottom) = if down {
            (color.shade(-0.35), color.shade(-0.2))
        } else {
            (color.shade(0.25), color.shade(-0.12))
        };
        let edge = color.shade(-0.45);
        self.scene.gradient(a, 10.0, top, bottom, Some((edge, 1.5)));
        let style = bold(size).center().color(text);
        let inner = a.inset(5.0);
        let lines = if style.width(label) <= inner.w {
            vec![label.to_owned()]
        } else {
            style.wrap(label, inner.w)
        };
        self.scene
            .lines_in(inner, style, &lines, f32::from(size) + 3.0);
        if let Some(action) = action {
            self.buttons.push((a, action));
        }
    }

    fn title(&mut self, text: &str) {
        self.scene.text(20.0, 72.0, bold(28), text);
    }

    fn field(&mut self, a: Area, text: &str, active: bool) {
        let fill = if active { WHITE } else { rgb(0xc8c8c0) };
        self.scene.panel(a, 0.0, fill, Some((BLACK, 1.5)));
        let shown = if active {
            format!("{text}|")
        } else {
            text.to_owned()
        };
        let inner = Area {
            x: a.x + 8.0,
            w: a.w - 12.0,
            ..a
        };
        self.scene.text_in(inner, bold(28), &shown);
    }

    fn keypad(&mut self) {
        let xs = [344.0, 410.0, 476.0];
        let ys = [130.0, 194.0, 259.0, 324.0];
        let key = |col: usize, row: usize| Area {
            x: xs[col] - 29.5,
            y: ys[row] - 29.0,
            w: 59.0,
            h: 58.0,
        };
        for d in 1..=9u8 {
            let i = usize::from(d - 1);
            let a = key(i % 3, i / 3);
            self.button_sized(a, &d.to_string(), PALE, Some(Action::Digit(d)), 24);
        }
        self.button_sized(key(0, 3), "<", RED, Some(Action::Erase), 24);
        self.button_sized(key(1, 3), "0", PALE, Some(Action::Digit(0)), 24);
        self.button_sized(key(2, 3), "<<", RED, Some(Action::Clear), 24);
    }

    fn arrow(&mut self, center: (f32, f32), double: bool, by: i32) {
        let a = Area {
            x: center.0 - 29.0,
            y: center.1 - 29.0,
            w: 58.0,
            h: 58.0,
        };
        self.button(a, "", PALE, Some(Action::Scroll(by)));
        let up = (0.0, by.signum() as f32);
        let (x, y) = center;
        if double {
            self.scene.triangle((x, y - 9.0), 9.0, up, BLACK);
            self.scene.triangle((x, y + 9.0), 9.0, up, BLACK);
        } else {
            self.scene.triangle((x, y), 12.0, up, BLACK);
        }
    }

    fn arrows(&mut self, x: f32, ys: [f32; 4]) {
        self.arrow((x, ys[0]), true, -6);
        self.arrow((x, ys[1]), false, -1);
        self.arrow((x, ys[2]), false, 1);
        self.arrow((x, ys[3]), true, 6);
    }

    fn list(&mut self, l: List, select: bool) {
        self.scene
            .panel(l.area, 0.0, PANEL, Some((rgb(0x606860), 2.0)));
        let inner = l.area.inset(2.0);
        let h = inner.h / l.visible as f32;
        for line in 0..l.visible {
            let Ok(i) = usize::try_from(l.top + line as isize) else {
                continue;
            };
            let Some((text, ribbon)) = l.rows.get(i) else {
                continue;
            };
            let row = Area {
                y: (inner.y + h * line as f32).round(),
                h: h.round(),
                ..inner
            };
            let selected = l.selected == Some(i);
            if selected {
                self.scene.rect(row, SELECTED);
            } else if let Some(color) = ribbon {
                self.scene.rect(
                    Area {
                        h: row.h - 1.0,
                        ..row
                    },
                    *color,
                );
            }
            let style = bold(17).color(if selected { WHITE } else { BLACK });
            for (i, part) in text.split('\t').enumerate() {
                let x = [8.0, 72.0, 318.0][i.min(2)];
                let last = text.matches('\t').count() == i;
                let cell = Area {
                    x: row.x + x,
                    w: if last {
                        row.w - x - 4.0
                    } else {
                        [58.0, 240.0][i.min(1)]
                    },
                    ..row
                };
                self.scene.text_in(cell, style, part);
            }
            if select {
                self.buttons.push((row, Action::Select(i)));
            }
        }
    }

    fn status_bar(&mut self, t: &Terminal, input: &DeviceInput) {
        let s = &mut self.scene;
        let pale = rgb(0xe8e8dc);
        s.rect(area(0.0, 0.0, 640.0, 30.0), pale);
        let date = input.date();
        let stamp = format!(
            "{:02}/{:02}/{:02} {}",
            date.month(),
            date.day(),
            date.year() % 100,
            clock(input.now())
        );
        s.text_in(area(4.0, 0.0, 127.0, 30.0), bold(15), &stamp);

        let radio = &input.radio;
        let light = |ok| if ok { GOOD } else { BAD };
        let satellites = radio.satellites.map_or("0".to_owned(), |n| n.to_string());
        let mut cells = vec![
            (satellites, light(radio.satellites.is_some())),
            ("D".to_owned(), light(radio.data)),
            ("V".to_owned(), light(radio.voice)),
        ];
        if radio.wlan {
            cells.push(("W".to_owned(), GOOD));
        }
        for (i, (text, color)) in cells.iter().enumerate() {
            let x = 132.0 + 21.0 * i as f32;
            let a = area(x, 1.0, x + 19.0, 29.0);
            s.rect(a, *color);
            s.text_in(a.inset(1.0), bold(14).center(), text);
        }
        let status = if radio.call {
            Some(("Single Call", GOOD))
        } else {
            t.session
                .sent
                .as_ref()
                .map(|s| (s.label.as_str(), light(s.received.is_some())))
        };
        if let Some((text, color)) = status {
            let a = area(217.0, 1.0, 320.0, 29.0);
            s.rect(a, color);
            s.text_in(a, bold(16).center(), text);
        }
        for x in [130.0, 321.5, 422.5, 520.0] {
            s.rect(area(x, 0.0, x + 1.5, 30.0), BLACK);
        }
        if let Some(b) = t.session.block.and_then(|(b, _)| input.blocks.get(b)) {
            s.text_in(area(324.0, 0.0, 421.0, 30.0), bold(17).center(), &b.label());
        }
        let operator = t
            .session
            .operator
            .as_ref()
            .map_or("0", |o| o.employee.as_str());
        s.text_in(
            area(425.0, 0.0, 519.0, 30.0),
            regular(17).center(),
            &format!("O{operator}"),
        );
        if let (Some(progress), Some(_)) = (&input.progress, t.session.block) {
            let a = area(521.5, 0.0, 640.0, 30.0);
            let (text, color) = deviation(progress.deviation.filter(|_| !progress.off_route));
            s.rect(a, color);
            s.text_in(a, bold(22).center(), &text);
        }
        s.rect(area(0.0, 29.0, 640.0, 30.0), rgb(0x707868));
    }

    fn navigation_bar(&mut self, t: &Terminal) {
        self.scene.rect(area(520.0, 30.0, 640.0, 480.0), BAR);
        let blocked = matches!(t.session.overlay, Some(Overlay::Message(_)));
        let unread = t.unread();
        let messages = match unread {
            0 => "Messages".to_owned(),
            1 => "1 New Message!".to_owned(),
            n => format!("{n} New Messages!"),
        };
        let screen = &t.session.screen;
        let items = [
            (
                50.0,
                111.0,
                "Login",
                Action::Login,
                matches!(
                    screen,
                    Screen::OperatorId { .. }
                        | Screen::ConfirmOperator(_)
                        | Screen::Status
                        | Screen::BlockNumber { .. }
                        | Screen::ConfirmBlock(_)
                        | Screen::Trips { .. }
                ),
            ),
            (
                120.0,
                181.0,
                "Home",
                Action::Home,
                matches!(screen, Screen::Home | Screen::Stop(_) | Screen::Navigation),
            ),
            (
                190.0,
                252.0,
                messages.as_str(),
                Action::Messages,
                matches!(screen, Screen::Messages { .. }),
            ),
            (
                262.0,
                321.0,
                "SmartMedia",
                Action::SmartMedia,
                matches!(
                    screen,
                    Screen::SmartMedia { .. } | Screen::Fares { .. } | Screen::Print
                ),
            ),
            (
                331.0,
                391.0,
                "Settings",
                Action::Settings,
                matches!(
                    screen,
                    Screen::Settings | Screen::Printer | Screen::SystemLog
                ),
            ),
        ];
        for (y0, y1, label, action, current) in items {
            let a = area(526.0, y0, 634.0, y1);
            if current && !(action == Action::Messages && unread > 0) {
                self.blocked(a, label);
                if !blocked {
                    self.buttons.push((a, action));
                }
            } else if blocked {
                self.blocked(a, label);
            } else {
                self.button(a, label, PALE, Some(action));
            }
            if action == Action::Messages && unread > 0 && !blocked {
                outline(&mut self.scene, a);
            }
        }
        let urgent = area(526.0, 401.0, 634.0, 462.0);
        if blocked {
            self.blocked(urgent, "Emergency");
        } else {
            self.button(urgent, "PRTT", RED, Some(Action::PriorityRequest));
        }
    }

    /// A gray navigation button, for the current screen or while a message
    /// covers the screen.
    fn blocked(&mut self, a: Area, label: &str) {
        self.scene
            .panel(a, 10.0, CURRENT, Some((CURRENT.shade(-0.3), 1.5)));
        let style = bold(17).center().color(rgb(0x202020));
        let lines = if style.width(label) <= a.w - 8.0 {
            vec![label.to_owned()]
        } else {
            style.wrap(label, a.w - 8.0)
        };
        self.scene.lines_in(a.inset(4.0), style, &lines, 20.0);
    }

    fn operator_id(&mut self, t: &Terminal, input: &DeviceInput, entry: &str) {
        let on = t.session.operator.is_some();
        self.title("Operator ID");
        self.scene.text(
            505.0,
            64.0,
            bold(14).right(),
            format!("Vehicle No. {}", input.vehicle),
        );
        self.scene.text(18.0, 131.0, bold(24), "Number:");
        self.field(area(149.0, 98.0, 291.0, 150.0), entry, true);
        let warning = area(21.0, 165.0, 291.0, 372.0);
        self.scene.panel(warning, 0.0, PANEL, Some((BLACK, 1.5)));
        let style = bold(16).center();
        let lines = style.wrap(
            "WARNING - The navigation system is for operator assistance only.  Operators should \
             use directions found in the current Trailblazer and use their best judgment with \
             regard to conflicting navigation instructions.",
            250.0,
        );
        self.scene.lines_in(warning, style, &lines, 21.0);
        self.keypad();
        self.button(ROW[0], "RTT", GREEN, Some(Action::TalkRequest));
        self.button(
            ROW[1],
            "Login",
            GREEN,
            (!entry.is_empty()).then_some(Action::Confirm),
        );
        self.button(ROW[2], "Logoff", RED, on.then_some(Action::Logoff));
        self.button(
            ROW[3],
            "Block Login",
            PALE,
            on.then_some(Action::BlockLogin),
        );
    }

    fn question(
        &mut self,
        title: &str,
        question: &str,
        values: &[&str],
        answers: &[(&str, Action)],
    ) {
        self.scene.text(260.0, 72.0, bold(28).center(), title);
        self.scene.text(260.0, 225.0, bold(22).center(), question);
        for (i, value) in values.iter().enumerate() {
            let y = 262.0 + 40.0 * i as f32;
            self.scene
                .text_in(area(10.0, y, 510.0, y + 40.0), bold(28).center(), value);
        }
        for (i, &(label, action)) in answers.iter().enumerate() {
            let color = if i == 0 { GREEN } else { PALE };
            self.button(ROW3[i], label, color, Some(action));
        }
    }

    fn status_check(&mut self, input: &DeviceInput) {
        self.scene
            .text(260.0, 72.0, bold(28).center(), "Status Check");
        let printer = input.printer != PrinterState::Disconnected;
        let rows = [
            ("GPS", input.radio.satellites.is_some()),
            ("Data radio", input.radio.data),
            ("Voice radio", input.radio.voice),
            ("Ticket printer", printer),
            ("Vehicle systems", input.faults.is_empty()),
        ];
        for (i, (name, ok)) in rows.into_iter().enumerate() {
            let y = 140.0 + 46.0 * i as f32;
            self.scene.text(90.0, y, bold(22), name);
            let a = area(320.0, y - 27.0, 430.0, y + 9.0);
            self.scene
                .panel(a, 0.0, if ok { GOOD } else { BAD }, Some((BLACK, 1.0)));
            let text = if ok { "OK" } else { "Error" };
            self.scene.text_in(a, bold(20).center(), text);
        }
        self.button(ROW3[1], "OK", GREEN, Some(Action::Confirm));
    }

    fn system_log(&mut self, t: &Terminal, input: &DeviceInput) {
        self.title("System Log");
        let mut rows: Vec<_> = input
            .faults
            .iter()
            .map(|f| (f.clone(), Some(rgb(0xf0a090))))
            .collect();
        if rows.is_empty() {
            rows.push(("No errors".to_owned(), None));
        }
        self.list(
            List {
                area: area(11.0, 92.0, 509.0, 400.0),
                visible: 8,
                rows: &rows,
                top: 0,
                selected: None,
            },
            false,
        );
        if t.session.operator.is_some() && t.session.block.is_none() {
            self.button(ROW3[0], "OK", GREEN, Some(Action::Confirm));
        }
        self.button(ROW3[1], "Back", PALE, Some(Action::Back));
    }

    fn block_number(
        &mut self,
        t: &Terminal,
        input: &DeviceInput,
        [route, block]: [&String; 2],
        on_block: bool,
        waiting: bool,
    ) {
        self.title("Block Number");
        let route_field = area(149.0, 100.0, 290.0, 148.0);
        let block_field = area(149.0, 157.0, 290.0, 207.0);
        self.scene.text(20.0, 132.0, bold(24), "Route:");
        self.scene.text(20.0, 190.0, bold(24), "Block:");
        self.field(route_field, route, !on_block);
        self.field(block_field, block, on_block);
        self.buttons.extend([
            (route_field, Action::Field { block: false }),
            (block_field, Action::Field { block: true }),
        ]);
        let note = area(19.0, 225.0, 290.0, 394.0);
        self.scene.panel(note, 0.0, PANEL, Some((BLACK, 1.5)));
        let style = bold(18).center();
        let text = if waiting {
            "Please wait for automatic route/block assignment!"
        } else if input.assigned_block.is_none() {
            "No automatic assignment.  Enter the route and block."
        } else {
            "Enter the route and block."
        };
        self.scene
            .lines_in(note, style, &style.wrap(text, 240.0), 26.0);
        self.keypad();
        self.button(
            ROW3[0],
            "OK",
            GREEN,
            (!route.is_empty()).then_some(Action::Confirm),
        );
        let active = t.session.block.is_some();
        self.button(ROW3[1], "Logoff", RED, active.then_some(Action::Logoff));
        self.button(ROW3[2], "Back", PALE, Some(Action::Back));
    }

    fn trips(&mut self, input: &DeviceInput, block: usize, selected: usize) {
        let Some(block) = input.blocks.get(block) else {
            return;
        };
        self.title(&format!("Trips on {}", block.label()));
        let rows: Vec<_> = block
            .trips
            .iter()
            .map(|t| {
                let start = t.start().map_or(String::new(), clock);
                (format!("{start}\t{} {}", t.route, t.headsign), None)
            })
            .collect();
        self.list(
            List {
                area: area(11.0, 92.0, 441.0, 406.0),
                visible: 8,
                rows: &rows,
                top: selected as isize - 3,
                selected: Some(selected),
            },
            true,
        );
        self.arrows(480.0, [137.0, 206.0, 287.0, 358.0]);
        self.button(ROW3[0], "OK", GREEN, Some(Action::Confirm));
        self.button(ROW3[1], "Back", PALE, Some(Action::Back));
    }

    fn home(&mut self, t: &Terminal, input: &DeviceInput) {
        let edge = Some((rgb(0x606860), 2.0));
        let banner = area(9.0, 35.0, 508.0, 94.0);
        self.scene.panel(banner, 0.0, PANEL, edge);
        let next = area(27.0, 106.0, 395.0, 182.0);
        self.scene.panel(next, 0.0, PANEL, edge);
        let list = area(27.0, 193.0, 395.0, 352.0);
        self.scene.panel(list, 0.0, PANEL, None);
        self.scene
            .line(vec![(15.0, 197.0), (15.0, 340.0)], 5.0, rgb(0x505850));
        self.scene
            .triangle((15.0, 342.0), 9.0, (0.0, 1.0), rgb(0x505850));

        let current = t.trip(input);
        let trip = current.map(|(b, i)| &input.blocks[b].trips[i]);
        let progress = input.progress.as_ref().filter(|_| trip.is_some());
        if let Some(trip) = trip {
            let text = signs::pages(&trip.route, &trip.headsign)
                .into_iter()
                .map(|p| format!("{} {}", p.route, p.text))
                .collect::<Vec<_>>()
                .join("  ");
            self.scene
                .text_in(banner.inset(8.0), bold(25).center(), &text);

            let at = progress.map_or(Some(0), |p| p.next_stop);
            if let Some(at) = at.filter(|&i| i < trip.stops.len()) {
                let off = progress.is_some_and(|p| p.off_route);
                let (text, color) = if off {
                    ("Off Route", RED.shade(-0.2))
                } else {
                    (trip.stops[at].name.as_str(), rgb(0x1c3c70))
                };
                let style = bold(26).center().color(color);
                self.scene.text_in(next.inset(8.0), style, text);
                for (line, i) in (at + 1..trip.stops.len()).take(4).enumerate() {
                    let stop = &trip.stops[i];
                    let y = 193.0 + 39.75 * line as f32;
                    let row = area(28.0, y, 394.0, y + 39.75);
                    if !stop.transfers.is_empty() {
                        self.scene.circle((38.0, y + 20.0), 6.5, rgb(0x2858a0));
                        self.buttons.push((row, Action::Stop(i)));
                    }
                    let name = if stop.timepoint {
                        format!("{} {}", clock(stop.arrival), stop.name)
                    } else {
                        stop.name.clone()
                    };
                    self.scene
                        .text_in(area(50.0, y, 392.0, y + 39.75), bold(17), &name);
                }
            }
            if let Some(p) = progress.filter(|p| p.next_stop.is_some() && !p.off_route) {
                let text = format!("{} =", feet(p.distance));
                self.scene.text(399.0, 379.0, bold(17).right(), text);
            }
        }
        if input.stop_requested && current.is_some() {
            let a = area(403.0, 108.0, 504.0, 179.0);
            self.scene.panel(a, 0.0, BAD, Some((BLACK, 1.5)));
            self.scene
                .lines_in(a, bold(17).center(), &["Stop", "requested"], 21.0);
        }
        self.button(
            area(403.0, 191.0, 508.0, 251.0),
            "Alternate Route",
            GREEN,
            None,
        );
        self.button(
            area(403.0, 258.0, 508.0, 320.0),
            "No Footnotes",
            GREEN,
            None,
        );
        let audible = if t.audible { GREEN } else { CURRENT };
        self.button(
            area(403.0, 326.0, 508.0, 388.0),
            "Audible Messages",
            audible,
            Some(Action::Audible),
        );
        let out = if t.session.out_of_bus {
            WARN
        } else {
            rgb(0xa09888)
        };
        self.button_sized(
            area(40.0, 359.0, 95.0, 409.0),
            "Out Of Bus",
            out,
            current.map(|_| Action::OutOfBus),
            13,
        );
        self.button(ROW[0], "RTT", GREEN, Some(Action::TalkRequest));

        let maneuver = progress.and_then(|p| p.maneuver.as_ref());
        let road = area(135.0, 357.0, 253.0, 478.0);
        self.road(road, maneuver.map_or(Turn::Straight, |m| m.turn));
        self.buttons.push((road, Action::Navigation));
        let panel = area(258.0, 390.0, 514.0, 475.0);
        self.scene.panel(panel, 0.0, PANEL, None);
        if let Some(progress) = progress {
            let text = directions(maneuver, progress.off_route);
            let style = bold(17).center();
            let lines = style.wrap(&text, 246.0);
            self.scene
                .lines_in(panel.inset(4.0), style, &lines[..lines.len().min(3)], 23.0);
        }
    }

    /// White road and black arrow on gray.
    fn road(&mut self, a: Area, turn: Turn) {
        self.scene.panel(a, 0.0, rgb(0x707070), None);
        let (cx, _) = a.center();
        let k = a.h / 121.0;
        let (bottom, top) = (a.y + a.h - 2.0, a.y + 22.0 * k);
        let mid = a.y + 62.0 * k;
        let (points, tip): (Vec<(f32, f32)>, _) = match turn {
            Turn::Straight | Turn::Arrive => (vec![(cx, bottom), (cx, top)], (0.0, -1.0)),
            Turn::KeepLeft | Turn::KeepRight => {
                let s = if turn == Turn::KeepLeft { -1.0 } else { 1.0 };
                (
                    vec![
                        (cx, bottom),
                        (cx, mid + 14.0 * k),
                        (cx + s * 20.0 * k, mid - 14.0 * k),
                        (cx + s * 20.0 * k, top),
                    ],
                    (0.0, -1.0),
                )
            }
            Turn::Left | Turn::Right => {
                let s = if turn == Turn::Left { -1.0 } else { 1.0 };
                (
                    vec![(cx, bottom), (cx, mid), (cx + s * 36.0 * k, mid)],
                    (s, 0.0),
                )
            }
            Turn::Around => (
                vec![
                    (cx + 18.0 * k, bottom),
                    (cx + 18.0 * k, top + 6.0 * k),
                    (cx - 18.0 * k, top + 6.0 * k),
                    (cx - 18.0 * k, mid + 18.0 * k),
                ],
                (0.0, 1.0),
            ),
        };
        self.scene.line(points.clone(), 30.0 * k, WHITE);
        self.scene.line(points.clone(), 11.0 * k, BLACK);
        let end = points[points.len() - 1];
        if turn == Turn::Arrive {
            self.scene.circle((end.0, end.1 + 4.0 * k), 11.0 * k, BLACK);
            self.scene.circle((end.0, end.1 + 4.0 * k), 5.0 * k, WHITE);
        } else {
            self.scene.triangle(end, 16.0 * k, tip, BLACK);
        }
    }

    fn stop(&mut self, t: &Terminal, input: &DeviceInput, stop: usize) {
        let stop = t
            .trip(input)
            .and_then(|(b, i)| input.blocks[b].trips[i].stops.get(stop));
        if let Some(stop) = stop {
            self.scene
                .text_in(area(20.0, 40.0, 505.0, 84.0), bold(28), &stop.name);
            self.scene.text(
                20.0,
                112.0,
                regular(18),
                format!("Arrives {}    Connecting routes:", clock(stop.arrival)),
            );
            let panel = area(11.0, 126.0, 509.0, 400.0);
            self.scene
                .panel(panel, 0.0, PANEL, Some((rgb(0x606860), 2.0)));
            for (i, route) in stop.transfers.iter().take(20).enumerate() {
                let (x, y) = (24.0 + 96.0 * (i % 5) as f32, 140.0 + 64.0 * (i / 5) as f32);
                let a = area(x, y, x + 88.0, y + 52.0);
                self.scene.panel(a, 6.0, WHITE, Some((BLACK, 1.5)));
                self.scene.text_in(a.inset(4.0), bold(24).center(), route);
            }
        }
        self.button(ROW3[1], "Back", PALE, Some(Action::Back));
    }

    fn navigation(&mut self, input: &DeviceInput) {
        let progress = input.progress.as_ref();
        let maneuver = progress.and_then(|p| p.maneuver.as_ref());
        self.road(
            area(11.0, 40.0, 509.0, 306.0),
            maneuver.map_or(Turn::Straight, |m| m.turn),
        );
        let panel = area(11.0, 306.0, 509.0, 406.0);
        self.scene.panel(panel, 0.0, PANEL, None);
        if let Some(p) = progress {
            let style = bold(24).center();
            let text = directions(maneuver, p.off_route);
            self.scene
                .lines_in(panel, style, &style.wrap(&text, 480.0), 32.0);
        }
        self.button(ROW3[1], "Back", PALE, Some(Action::Back));
    }

    fn messages(&mut self, t: &Terminal, menu: Option<usize>, selected: usize, code: &str) {
        let read = area(73.0, 32.0, 185.0, 91.0);
        let unread = t.unread();
        let label = match unread {
            0 => "Read Messages".to_owned(),
            1 => "1 New Message!".to_owned(),
            n => format!("{n} New Messages!"),
        };
        let any = !t.session.inbox.is_empty();
        self.button(read, &label, PALE, any.then_some(Action::ReadMessages));
        if unread > 0 {
            outline(&mut self.scene, read);
        }
        self.field(area(319.0, 41.0, 498.0, 92.0), code, true);
        let rows: Vec<_> = match menu {
            None => Canned::MENUS
                .iter()
                .map(|(name, _)| (format!("> {name}"), None))
                .collect(),
            Some(m) => Canned::MENUS[m].1.iter().map(|c| (c.row(), None)).collect(),
        };
        self.list(
            List {
                area: area(5.0, 92.0, 239.0, 406.0),
                visible: 8,
                rows: &rows,
                top: selected as isize - 3,
                selected: Some(selected),
            },
            true,
        );
        self.arrows(275.0, [137.0, 206.0, 287.0, 358.0]);
        self.keypad();
        self.button(ROW[0], "RTT", GREEN, Some(Action::TalkRequest));
        let opens = menu.is_none() && code.is_empty();
        self.button(ROW[1], "OK", GREEN, opens.then_some(Action::Confirm));
        self.button(ROW[2], "Send", GREEN, (!opens).then_some(Action::Confirm));
        self.button(ROW[3], "Back", PALE, Some(Action::Back));
    }

    fn smart_media(&mut self, t: &Terminal, input: &DeviceInput, top: usize) {
        let header = area(11.0, 34.0, 520.0, 106.0);
        self.scene
            .panel(header, 0.0, PANEL, Some((rgb(0x606860), 2.0)));
        let route = t
            .trip(input)
            .map_or("", |(b, i)| input.blocks[b].trips[i].route.as_str());
        let (level, fare) = level(input.fare_level);
        let now = clock(input.now());
        let time = format!(
            "{}{}M",
            &now[..5],
            if now.ends_with('a') { 'A' } else { 'P' }
        );
        self.scene
            .text(22.0, 80.0, bold(24), format!("{level} {time}"));
        self.scene
            .text(425.0, 80.0, bold(24).right(), format!("FARE {fare}"));
        self.scene.text(510.0, 80.0, bold(24).right(), route);
        for (x, text) in [(19.0, "Time"), (84.0, "Transaction"), (330.0, "Paid")] {
            self.scene.text(x, 142.0, bold(18), text);
        }
        let rows: Vec<_> = t
            .session
            .taps
            .iter()
            .map(|tap| {
                let color = match tap.ribbon {
                    Ribbon::Green => rgb(0x90e070),
                    Ribbon::Yellow => rgb(0xf4e060),
                    Ribbon::Red => rgb(0xf07860),
                };
                (
                    format!("{}\t{}\t{}", clock(tap.time), tap.text, tap.paid),
                    Some(color),
                )
            })
            .collect();
        self.list(
            List {
                area: area(11.0, 152.0, 441.0, 394.0),
                visible: 6,
                rows: &rows,
                top: top as isize,
                selected: None,
            },
            false,
        );
        self.arrows(485.0, [147.0, 212.0, 282.0, 352.0]);
        let status = if input.radio.data {
            "Status: connected"
        } else {
            "Status: offline"
        };
        self.scene.text(12.0, 409.0, regular(12), status);
        self.button(ROW[0], "Fares", GREEN, Some(Action::Fares));
        self.button(ROW[2], "Printer", GREEN, Some(Action::Passes));
        if t.session.fare_locked {
            self.scene.text_in(ROW[3], bold(15).center(), "Fare locked");
        }
    }

    fn fares(&mut self, t: &Terminal, chosen: FareLevel) {
        self.scene.text(20.0, 82.0, bold(17), "To Dispatch:");
        self.button(
            area(143.0, 45.0, 251.0, 105.0),
            "PRTT: Fare Dispute",
            RED,
            Some(Action::Send(Canned::FareDispute)),
        );
        self.button(
            area(268.0, 45.0, 378.0, 105.0),
            "Fare Unpaid",
            RED,
            Some(Action::Send(Canned::FareUnpaid)),
        );
        let left = area(58.0, 131.0, 203.0, 367.0);
        let right = area(225.0, 131.0, 465.0, 367.0);
        self.list(
            List {
                area: left,
                visible: 6,
                rows: &[("Change Fare".to_owned(), None)],
                top: 0,
                selected: Some(0),
            },
            false,
        );
        self.scene
            .panel(right, 0.0, PANEL, Some((rgb(0x606860), 2.0)));
        for (i, l) in [FareLevel::Local, FareLevel::Airport]
            .into_iter()
            .enumerate()
        {
            let y = 133.0 + 39.0 * i as f32;
            let row = area(227.0, y, 463.0, y + 39.0);
            let (name, fare) = level(l);
            let color = if l == chosen {
                self.scene.rect(row, SELECTED);
                WHITE
            } else {
                BLACK
            };
            let style = bold(17).color(color);
            self.scene.text(row.x + 8.0, y + 26.0, style, name);
            self.scene
                .text(row.x + 228.0, y + 26.0, style.right(), fare);
            self.buttons.push((row, Action::Level(l)));
        }
        for (x, by) in [(491.0, -1), (491.0, 1), (32.0, -1), (32.0, 1)] {
            let y = if by < 0 { 193.0 } else { 267.0 };
            let a = area(x - 23.0, y - 29.0, x + 23.0, y + 29.0);
            let active = x > 100.0;
            self.button(a, "", PALE, active.then_some(Action::Scroll(by)));
            let color = if active { BLACK } else { DIM };
            self.scene.triangle((x, y), 12.0, (0.0, by as f32), color);
        }
        self.button(ROW3[0], "OK", GREEN, Some(Action::Confirm));
        self.button(ROW3[1], "Back", PALE, Some(Action::Back));
        let lock = if t.session.fare_locked {
            "Unlock Fare"
        } else {
            "Lock Fare"
        };
        self.button(ROW3[2], lock, GREEN, Some(Action::LockFare));
    }

    fn print(&mut self, t: &Terminal, input: &DeviceInput) {
        let desk = &t.session.passes;
        let trip = t.trip(input).map(|(b, i)| &input.blocks[b].trips[i]);
        if let Some(trip) = trip {
            let place = signs::pages(&trip.route, &trip.headsign)
                .into_iter()
                .next()
                .map_or(String::new(), |p| p.text);
            self.scene.text_in(
                area(20.0, 34.0, 236.0, 62.0),
                bold(15),
                &format!("Route {} {place}", trip.route),
            );
        }
        let date = input.date();
        self.scene.text(
            420.0,
            54.0,
            bold(15).right(),
            format!("Day code ({}):", date.strftime("%b-%d-%y")),
        );
        let code = day_code(input);
        self.scene.text(441.0, 58.0, bold(24), code);
        self.scene.text(224.0, 108.0, bold(22).right(), "Quantity:");
        self.scene.rect(area(234.0, 80.0, 270.0, 122.0), SELECTED);
        self.scene.text(
            252.0,
            111.0,
            bold(28).center().color(WHITE),
            desk.quantity.to_string(),
        );
        self.button_sized(
            area(280.0, 72.0, 338.0, 130.0),
            "+",
            PALE,
            Some(Action::Quantity(1)),
            24,
        );
        self.button_sized(
            area(350.0, 72.0, 409.0, 130.0),
            "-",
            PALE,
            Some(Action::Quantity(-1)),
            24,
        );
        let field = area(42.0, 135.0, 476.0, 175.0);
        let warning = input.printer == PrinterState::PaperLow;
        self.scene.panel(
            field,
            0.0,
            if warning { WARN } else { PANEL },
            Some((BLACK, 1.5)),
        );
        let text = if warning && desk.message.is_empty() {
            "Paper Running Low"
        } else {
            &desk.message
        };
        self.scene
            .text_in(field.inset(6.0), bold(20).center(), text);

        let xs = [(11.0, 120.0), (140.0, 249.0), (270.0, 379.0)];
        let ys = [(181.0, 239.0), (251.0, 310.0), (320.0, 380.0)];
        for (cell, pass) in desk.tab.passes().iter().enumerate() {
            let ((x0, x1), (y0, y1)) = (xs[cell % 3], ys[cell / 3]);
            let label = match pass {
                Some(p) if p.cents > 0 => format!("{}\n{}", p.label, dollars(p.cents)),
                Some(p) => p.label.clone(),
                None => String::new(),
            };
            let a = area(x0, y0, x1, y1);
            let action = (pass.is_some() && trip.is_some()).then_some(Action::Print(cell));
            match label.split_once('\n') {
                Some((name, price)) => {
                    self.button(a, "", GREEN, action);
                    let color = if action.is_some() { BLACK } else { DIM };
                    self.scene
                        .lines_in(a, bold(17).center().color(color), &[name, price], 21.0);
                }
                None => self.button(a, &label, GREEN, action),
            }
        }
        for (tab, label, y0, y1) in [
            (Tab::Local, "Local/ Regional", 181.0, 231.0),
            (Tab::Airport, "Airport Screen", 231.0, 281.0),
        ] {
            let color = if desk.tab == tab { GREEN } else { CURRENT };
            self.button(
                area(399.0, y0, 499.0, y1),
                label,
                color,
                Some(Action::Tab(tab)),
            );
        }
        self.button(ROW[0], "Back", PALE, Some(Action::Back));
        self.button(
            ROW[1],
            "Cancel Ticket(s)",
            RED,
            desk.printed.map(|_| Action::CancelPasses),
        );
        self.button(
            ROW[2],
            "Fare Unpaid",
            RED,
            Some(Action::Send(Canned::FareUnpaid)),
        );
        self.button(
            ROW[3],
            "Fare Dispute",
            RED,
            Some(Action::Send(Canned::FareDispute)),
        );
    }

    fn settings(&mut self, t: &Terminal) {
        self.title("Settings");
        self.button(
            area(40.0, 110.0, 240.0, 170.0),
            "Printer",
            GREEN,
            Some(Action::Printer),
        );
        self.button(
            area(280.0, 110.0, 480.0, 170.0),
            "System Log",
            GREEN,
            Some(Action::SystemLog),
        );
        self.scene.text(40.0, 245.0, bold(22), "Brightness");
        self.button_sized(
            area(200.0, 208.0, 259.0, 266.0),
            "-",
            PALE,
            Some(Action::Brightness(-1)),
            24,
        );
        self.button_sized(
            area(421.0, 208.0, 480.0, 266.0),
            "+",
            PALE,
            Some(Action::Brightness(1)),
            24,
        );
        for i in 0..10u8 {
            let x = 268.0 + 14.6 * f32::from(i);
            let color = if i < t.brightness { SELECTED } else { PANEL };
            self.scene.rect(area(x, 218.0, x + 11.0, 256.0), color);
        }
        self.button(ROW3[1], "Back", PALE, Some(Action::Back));
    }

    fn printer(&mut self, input: &DeviceInput) {
        self.scene.rect(APPLICATION, rgb(0x707870));
        self.scene
            .text(20.0, 72.0, bold(28).color(WHITE), "Printer:");
        for (i, (label, action)) in [
            ("Unlock Paper Box", Action::UnlockPaper),
            ("Realign Paper", Action::RealignPaper),
            ("Test Print", Action::TestPrint),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 95.0 + 70.0 * i as f32;
            self.button(area(40.0, y, 240.0, y + 60.0), label, PALE, Some(action));
        }
        let connected = input.printer != PrinterState::Disconnected;
        let connection = if connected { "OK" } else { "Error" };
        let status = match input.printer {
            PrinterState::Ready => "OK",
            PrinterState::PaperLow => "Paper Running Low",
            PrinterState::PaperOut => "Paper Out",
            PrinterState::PaperJam => "Paper Jam",
            PrinterState::Disconnected => "Unknown",
        };
        let style = bold(20).color(WHITE);
        self.scene.text(
            40.0,
            340.0,
            style,
            format!("Connection to printer: {connection}"),
        );
        self.scene
            .text(40.0, 375.0, style, format!("Current status: {status}"));
        self.button(ROW3[1], "Back", PALE, Some(Action::Back));
    }

    fn overlay(&mut self, t: &Terminal, overlay: Overlay) {
        self.buttons.clear();
        self.scene.rect(APPLICATION, APP);
        match overlay {
            Overlay::TalkRequest => self.question(
                "Request to Talk",
                "Send a request to talk ?",
                &[],
                &[("Yes", Action::Confirm), ("No", Action::Back)],
            ),
            Overlay::PriorityRequest => {
                self.scene
                    .text(260.0, 72.0, bold(28).center(), "Priority Request to Talk");
                for (i, (label, request)) in [
                    ("Fire", Request::Fire),
                    ("Police", Request::Police),
                    ("Medical", Request::Medical),
                    ("Other Emergency", Request::OtherEmergency),
                ]
                .into_iter()
                .enumerate()
                {
                    let (x, y) = (
                        30.0 + 240.0 * (i % 2) as f32,
                        110.0 + 145.0 * (i / 2) as f32,
                    );
                    self.button_sized(
                        area(x, y, x + 220.0, y + 125.0),
                        label,
                        RED,
                        Some(Action::Request(request)),
                        24,
                    );
                }
                self.button(ROW3[1], "Back", PALE, Some(Action::Back));
            }
            Overlay::Message(i) => {
                let message = &t.session.inbox[i];
                let title = if message.priority {
                    "Service Message"
                } else {
                    "New Message"
                };
                self.scene.text(260.0, 72.0, bold(28).center(), title);
                let panel = area(7.0, 89.0, 515.0, 406.0);
                self.scene.panel(panel, 0.0, PANEL, Some((BLACK, 2.0)));
                let style = bold(24);
                let text = format!("{} {}", clock(message.time), message.text);
                for (i, line) in style.fill(&text, 480.0).iter().take(9).enumerate() {
                    self.scene
                        .text(20.0, 124.0 + 32.0 * i as f32, style, line.as_str());
                }
                if message.priority && !message.read {
                    let ok = area(205.0, 418.0, 314.0, 474.0);
                    self.button(ok, "OK", GREEN, Some(Action::Confirm));
                } else {
                    self.button(ROW[1], "OK", GREEN, Some(Action::Confirm));
                    self.button(ROW[2], "Cancel", PALE, Some(Action::Back));
                }
            }
        }
    }
}

fn level(level: FareLevel) -> (&'static str, String) {
    let label = match level {
        FareLevel::Local => "3 3-hr",
        FareLevel::Airport => "A Day",
    };
    let cents = [Tab::Local, Tab::Airport]
        .iter()
        .flat_map(|t| t.passes())
        .flatten()
        .find(|p| p.label == label)
        .map_or(0, |p| p.cents);
    let name = match level {
        FareLevel::Local => "Local",
        FareLevel::Airport => "Airport",
    };
    (name, dollars(cents).replace('$', "$ "))
}

/// Two letters which change at midnight.
pub(crate) fn day_code(input: &DeviceInput) -> String {
    if !input.radio.data {
        return "XX".to_owned();
    }
    let days = input.date().duration_since(jiff::civil::date(2020, 1, 1));
    // A step coprime to 26² visits each pair before repeating.
    let n = (days.as_hours() / 24 * 389).rem_euclid(676);
    [n / 26, n % 26]
        .iter()
        .map(|&i| char::from(b'A' + i as u8))
        .collect()
}

/// Quarter minutes, e.g., `L3¾`.
pub(super) fn deviation(seconds: Option<f64>) -> (String, Rgb) {
    let Some(seconds) = seconds else {
        return ("---".to_owned(), rgb(0xc0c0b8));
    };
    let quarters = (seconds / 15.0).round() as i64;
    let side = if quarters < 0 { 'E' } else { 'L' };
    let (whole, part) = (quarters.abs() / 4, quarters.unsigned_abs() % 4);
    let part = ["", "¼", "½", "¾"][part as usize];
    let whole = if whole == 0 && !part.is_empty() {
        String::new()
    } else {
        whole.to_string()
    };
    let color = match quarters {
        ..0 => BAD,
        0..=4 => rgb(0x78c850),
        _ => WARN,
    };
    (format!("{side}{whole}{part}"), color)
}

fn feet(meters: f64) -> String {
    let feet = meters / 0.3048;
    if feet.abs() < 1000.0 {
        format!("{feet:.0} ft")
    } else {
        format!("{:.1} mi", feet / 5280.0)
    }
}

fn directions(maneuver: Option<&Maneuver>, off_route: bool) -> String {
    if off_route {
        return "Return to route".to_owned();
    }
    let Some(m) = maneuver else {
        return "Continue on route".to_owned();
    };
    let yards = m.distance / 0.9144;
    let distance = if yards < 176.0 {
        format!("{:.0} yd", (yards / 10.0).round() * 10.0)
    } else {
        format!("{:.1} mi", yards / 1760.0)
    };
    let verb = match m.turn {
        Turn::Arrive => return format!("Approaching destination in {distance}"),
        Turn::Straight => "continue",
        Turn::KeepLeft => "keep left",
        Turn::KeepRight => "keep right",
        Turn::Left => "turn left",
        Turn::Right => "turn right",
        Turn::Around => "make a U-turn",
    };
    match &m.onto {
        Some(onto) => format!("In {distance} {verb} onto {onto}"),
        None => format!("In {distance} {verb}"),
    }
}

fn outline(scene: &mut Scene, a: Area) {
    for d in [1.5, 3.0] {
        let a = a.inset(d);
        scene.line(
            vec![
                (a.x + 8.0, a.y),
                (a.x + a.w - 8.0, a.y),
                (a.x + a.w, a.y + 8.0),
                (a.x + a.w, a.y + a.h - 8.0),
                (a.x + a.w - 8.0, a.y + a.h),
                (a.x + 8.0, a.y + a.h),
                (a.x, a.y + a.h - 8.0),
                (a.x, a.y + 8.0),
                (a.x + 8.0, a.y),
            ],
            3.0,
            BLACK,
        );
    }
}
