//! A scripted player who takes the lessons with keys and mouse, and writes a
//! picture of every step.  Reacts as late as a person, to measure how the
//! controls feel.

use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use egui::{Event, PointerButton, Pos2, RawInput, pos2, vec2};
use glam::{DVec2, Vec2, dvec2};
use rtd_core::vehicle::Gear;
use rtd_ops::input::RailAspect;
use rtd_render::{Capture, Gpu};
use winit::keyboard::KeyCode;

use super::lessons::{self, Craft, LESSONS, Task};
use super::lot::Footprint;
use super::{Training, lot};
use crate::app::Game;
use crate::config::Config;
use crate::input::{Button, Command};
use crate::sim::autopilot::Autopilot;
use crate::sim::leg::Line;
use crate::ui::hud::Panel;
use crate::view::camera::Mode;

/// Seconds per frame.
const DT: f64 = 1.0 / 30.0;
/// Seconds of play after which a step counts as stuck.  The computer driver of
/// the trip passes stops where nobody waits.
const STUCK: f64 = 1200.0;
/// From the front to the rear axle, and between the axles.
const REAR: f64 = 9.33;
const BASE: f64 = 7.09;
/// Largest angle of the front wheels, in radians.
const LOCK: f64 = 0.64;

struct Look {
    bus: Footprint,
    speed: f64,
    steering: f64,
}

struct Player {
    game: Game,
    capture: Capture,
    gpu: Gpu,
    folder: PathBuf,
    held: BTreeSet<Command>,
    presses: usize,
    /// What the player saw, oldest first.
    seen: VecDeque<Look>,
    /// Frames until the player reacts.
    late: usize,
    /// For steps which take a sequence of keys.
    phase: usize,
    pause: f64,
    size: (u32, u32),
}

pub fn run(
    config: Config,
    dir: PathBuf,
    folder: &Path,
    lessons: &[usize],
    size: (u32, u32),
    reaction: f64,
) -> Result<()> {
    crate::files::protect();
    std::fs::create_dir_all(folder)?;
    let game = Game::new(Gpu::headless(&config.flags.gpu)?, config, dir);
    let gpu = game.gpu();
    let mut p = Player {
        game,
        capture: Capture::new(&gpu, size.0, size.1),
        gpu,
        folder: folder.to_owned(),
        held: BTreeSet::new(),
        presses: 0,
        seen: VecDeque::new(),
        late: (reaction / DT).round() as usize,
        phase: 0,
        pause: 0.0,
        size,
    };
    for name in [
        "welcome",
        "learn",
        "lessons",
        "lessons-light-rail",
        "lessons-commuter-rail",
    ] {
        p.game.open(name, "", None)?;
        p.shoot(name)?;
    }
    let all: Vec<usize> = (1..=LESSONS.len()).collect();
    for &n in if lessons.is_empty() { &all } else { lessons } {
        ensure!((1..=LESSONS.len()).contains(&n), "there is no lesson {n}");
        p.lesson(n - 1)?;
    }
    Ok(())
}

impl Player {
    fn frame(&mut self, events: Vec<Event>) {
        let raw = RawInput {
            events,
            ..RawInput::default()
        };
        self.game.frame(DT, raw, Vec2::ZERO, self.capture.target());
    }

    fn shoot(&mut self, name: &str) -> Result<()> {
        self.game.settle();
        for _ in 0..3 {
            self.frame(Vec::new());
        }
        let path = self.folder.join(format!("{name}.png"));
        self.capture.save_png(&self.gpu, &path)?;
        Ok(())
    }

    fn training(&mut self) -> Option<&mut Training> {
        self.game.play_mut()?.training.as_mut()
    }

    fn key(&mut self, c: Command, down: bool) {
        if down == self.held.contains(&c) {
            return;
        }
        if down {
            self.held.insert(c);
            self.presses += 1;
        } else {
            self.held.remove(&c);
        }
        let bound = self.game.config.bindings.buttons.get(&c);
        let code = bound.into_iter().flatten().find_map(|b| match b {
            Button::Key(k) => Some(*k),
            _ => None,
        });
        self.game.input.key(code.unwrap_or(KeyCode::F24), down);
    }

    fn release(&mut self) {
        if let Some(p) = self.game.play_mut()
            && p.sim.autopilot.take().is_some()
        {
            // The computer driver serves the stop as soon as the bus stands.
            let c = &mut p.sim.controls;
            c.doors_open.fill(false);
            (c.kneel, c.ramp) = (false, false);
        }
        for c in std::mem::take(&mut self.held) {
            self.held.insert(c);
            self.key(c, false);
        }
    }

    /// Presses a key for one frame, every half second.
    fn tap(&mut self, c: Command) {
        if self.held.contains(&c) {
            self.key(c, false);
            self.pause = 0.5;
        } else if self.pause <= 0.0 {
            self.key(c, true);
        }
    }

    fn lesson(&mut self, i: usize) -> Result<()> {
        let lesson = &LESSONS[i];
        println!("{}. {}", i + 1, lesson.title);
        self.game.learn(i);
        while self.game.busy() {
            self.frame(Vec::new());
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut last = None;
        let (mut time, mut tries, mut shot) = (0.0, 0, false);
        loop {
            if self.game.play_mut().is_some_and(|p| !p.sim.settled()) {
                // The train jumped, and the ground there has yet to load.
                self.frame(Vec::new());
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            let t = self.training().context("the lesson ended early")?;
            let step = t.step;
            if last != Some(step) {
                if let Some(before) = last {
                    if !shot {
                        // Quick steps end before their picture.
                        println!("     no picture of step {}", before + 1);
                    }
                    println!(
                        "  {:>2}  {time:>5.1} s  {:>3} presses  {tries} missed  {}",
                        before + 1,
                        self.presses,
                        LESSONS[i].steps[before].text
                    );
                }
                self.release();
                (time, shot) = (0.0, false);
                self.presses = 0;
                self.phase = 0;
                self.pause = 0.9;
                self.seen.clear();
                last = Some(step);
            }
            let Some(s) = lesson.steps.get(step) else {
                break;
            };
            let t = self.training().context("the lesson ended early")?;
            let drives = s.task.end().is_some();
            let gone = t.bus.zip(t.target()).map(|(b, g)| b.front.distance(g));
            let ripe = match gone {
                Some(d) if drives => d < 22.0,
                // The head has turned to the mirror by then.
                _ if matches!(s.task, Task::Mirror(_)) => time > 1.4,
                _ => time > 0.5,
            };
            if ripe && !shot {
                shot = true;
                let name = format!("{}-{:02}-{}", i + 1, step + 1, lesson.id);
                self.shoot(&name)?;
                if drives || s.spot == Some("ramp") {
                    // From behind, at the right.
                    let rig = &mut self.game.view_mut().rig;
                    rig.mode = Mode::Follow;
                    rig.turn(-0.7, 0.0);
                    self.shoot(&format!("{name}-outside"))?;
                    let rig = &mut self.game.view_mut().rig;
                    rig.turn(0.7, 0.0);
                    rig.mode = Mode::Seat;
                }
            }
            if self.training().is_some_and(|t| t.memo.missed) && drives {
                tries += 1;
                println!("     missed step {} after {time:.0} s", step + 1);
                if tries > 3 {
                    self.shoot(&format!("{}-{:02}-stuck", i + 1, step + 1))?;
                    anyhow::bail!("four tries were not enough");
                }
                self.release();
                self.game
                    .play_mut()
                    .context("no play")?
                    .choose(super::panel::Choice::Again);
                self.seen.clear();
                self.game.tick(DT, Vec2::ZERO);
                continue;
            }
            if time > STUCK {
                self.shoot(&format!("{}-{:02}-stuck", i + 1, step + 1))?;
                anyhow::bail!("stuck at step {}: {}", step + 1, s.text);
            }
            time += DT;
            self.pause -= DT;
            let mouse = self.play(&s.task, i, step)?;
            self.game.tick(DT, mouse);
        }
        self.shoot(&format!("{}-done", i + 1))
    }

    /// Does what the step asks for, and returns the motion of the mouse.
    fn play(&mut self, task: &Task, lesson: usize, step: usize) -> Result<Vec2> {
        let wait = self.pause > 0.0 && self.phase == 0 && self.held.is_empty();
        if wait {
            return Ok(Vec2::ZERO);
        }
        match *task {
            Task::LookAround => {
                self.phase += 1;
                let way = if self.phase < 40 { 1.0 } else { -1.0 };
                return Ok(Vec2::new(way * 14.0, 0.0));
            }
            Task::See(_) => return Ok(self.look_at()),
            Task::Mirror(m) => {
                use crate::view::camera::Look as L;
                self.key(
                    match m {
                        L::LeftMirror => Command::GlanceLeft,
                        L::RightMirror => Command::GlanceRight,
                        L::Interior => Command::GlanceInterior,
                    },
                    true,
                );
            }
            Task::Press(c, _) => self.tap(c),
            Task::Gates(gates) => {
                let path: Vec<DVec2> = match LESSONS[lesson].steps[step].start {
                    Some((lot::Pose(_, v, _), _)) if gates[0].heading != 0.0 => {
                        lessons::turn(v.signum())
                            .into_iter()
                            .map(|p| p.0)
                            .chain([gates[0].at, dvec2(gates[0].at.x, -v.signum() * 30.0)])
                            .collect()
                    }
                    _ => {
                        let last = gates[gates.len() - 1].at;
                        let ends = gates.iter().map(|g| g.at);
                        ends.chain([last + DVec2::X * 30.0]).collect()
                    }
                };
                self.drive(&path, None, false);
            }
            Task::Stop(g) => {
                let back = LESSONS[lesson].steps[step].backward;
                let path = [dvec2(g.at.x - 15.0, g.at.y), g.at, g.at + DVec2::X * 30.0];
                self.drive(&path, Some(g.at.x), back);
            }
            Task::Curb => {
                let v = lessons::BERTH.1;
                let path = [
                    dvec2(57.0, -15.2),
                    dvec2(70.0, -16.6),
                    dvec2(82.0, v + 0.05),
                    dvec2(130.0, v),
                ];
                self.drive(&path, Some(lessons::BERTH.0), false);
            }
            Task::Halt(at, _) => self.roll(Some(at)),
            Task::Pass(_) => self.roll(None),
            Task::Blasts(pattern) => self.blow(pattern),
            Task::Wait(_) => self.key(Command::Hurry, true),
            // The way to the next stop is beyond this player.
            Task::Until(_) if LESSONS[lesson].trip() && travels(lesson, step) => {
                if let Some(p) = self.game.play_mut()
                    && p.sim.autopilot.is_none()
                {
                    p.sim.autopilot = Some(Box::new(Autopilot::taking_over(&p.sim)));
                }
            }
            Task::Until(_) => self.follow(lesson, step)?,
        }
        Ok(Vec2::ZERO)
    }

    /// Uses the keys which the step shows, held keys first.
    fn follow(&mut self, lesson: usize, step: usize) -> Result<()> {
        let s = &LESSONS[lesson].steps[step];
        if s.cues.is_empty() {
            let open = |p: &mut crate::play::Play| p.panel == Panel::Terminal;
            return match self.game.play_mut().is_some_and(open) {
                true => self.touch(step),
                false => Ok(()),
            };
        }
        let commands = s.cues.iter().filter_map(|c| match c.what {
            super::cues::What::Do(d) => Some((d, c.hold)),
            super::cues::What::Look => None,
        });
        let mut commands: Vec<_> = commands.collect();
        if LESSONS[lesson].craft != Craft::Bus {
            // The handle of a train goes one way at a time.
            let first = commands.iter().find(|c| HANDLE.contains(&c.0)).copied();
            commands.retain(|c| !HANDLE.contains(&c.0) || Some(*c) == first);
        }
        for &(c, _) in commands.iter().filter(|c| c.1) {
            self.key(c, true);
        }
        let taps: Vec<_> = commands.iter().filter(|c| !c.1).map(|c| c.0).collect();
        // Each key once, half a second apart.
        if let Some(&c) = taps.get(self.phase / 2) {
            if self.held.contains(&c) {
                self.key(c, false);
                self.phase += 1;
                self.pause = 0.5;
            } else if self.pause <= 0.0 {
                self.key(c, true);
                self.phase += 1;
            }
        }
        Ok(())
    }

    /// Moves the mouse until the view centers on what the step names.
    fn look_at(&mut self) -> Vec2 {
        let Some(p) = self.game.play_mut() else {
            return Vec2::ZERO;
        };
        let Some(name) = p.training.as_ref().and_then(|t| t.sought()) else {
            return Vec2::ZERO;
        };
        let (position, turned) = p.sim.poses(p.f)[0];
        let Some(camera) = self.game.camera() else {
            return Vec2::ZERO;
        };
        let at = self.game.view_mut().cab().and_then(|c| c.place(name));
        let Some(at) = at else { return Vec2::ZERO };
        let at = position + turned * at.as_dvec3();
        let v = camera.rotation.inverse() * (at - camera.position).as_vec3();
        let left = v.y.atan2(v.x.max(0.01));
        let up = v.z.atan2(v.x.hypot(v.y));
        // At most 25 pixels per frame, as a hand moves.
        (Vec2::new(-left, -up) / 0.0025 * 0.2).clamp_length_max(25.0)
    }

    /// Clicks through the terminal of the lesson about logging on.
    fn touch(&mut self, step: usize) -> Result<()> {
        if self.pause > 0.0 {
            return Ok(());
        }
        self.pause = 0.7;
        // Places on the terminal's 640 by 480 pixels, and below.
        let pad = |d: char| -> (f32, f32) {
            let n = d.to_digit(10).unwrap_or(0) as f32;
            if d == '0' {
                (410.0, 324.0)
            } else {
                let (row, column) = (((n - 1.0) / 3.0).floor(), (n - 1.0) % 3.0);
                (344.0 + 66.0 * column, 130.0 + 64.6 * row)
            }
        };
        let (left, middle) = ((135.0, 445.0), (261.0, 445.0));
        let places: Vec<(f32, f32)> = match step {
            1 => "21070".chars().map(pad).chain([(196.0, 445.0)]).collect(),
            3 => vec![middle],
            2 | 4 | 5 => vec![left],
            6 => vec![(90.0, 518.0)],
            9 => vec![(196.0, 445.0)],
            _ => vec![(575.0, 518.0)],
        };
        let Some(&(x, y)) = places.get(self.phase) else {
            self.phase = 0;
            return Ok(());
        };
        self.phase += 1;
        let area = self
            .game
            .ctx
            .memory(|m| m.area_rect(egui::Id::unique("terminal")))
            .context("the terminal is closed")?;
        let scale = (area.width() - 32.0) / 640.0;
        let at = area.min + vec2(16.0, 16.0) + vec2(x, y) * scale;
        self.click(at);
        Ok(())
    }

    fn click(&mut self, at: Pos2) {
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![button(true)]);
        self.frame(Vec::new());
        self.frame(vec![button(false)]);
        self.frame(vec![Event::PointerMoved(pos2(0.0, self.size.1 as f32))]);
    }

    /// Sounds the horn in long and short blasts.
    fn blow(&mut self, pattern: &[bool]) {
        if self.pause > 0.0 {
            return;
        }
        let Some(&long) = pattern.get(self.phase / 2) else {
            self.phase = 0;
            return;
        };
        let sounds = self.phase.is_multiple_of(2);
        self.key(Command::Horn, sounds);
        self.pause = match (sounds, long) {
            (false, _) => 0.5,
            (true, true) => 1.2,
            (true, false) => 0.3,
        };
        self.phase += 1;
    }

    /// Drives a train at the limit, and stops with the front at `stop` meters
    /// along the practice track.
    fn roll(&mut self, stop: Option<f64>) {
        /// Braking in m/s² for a limit, and for a stop.
        const SLOWS: f64 = 0.7;
        const STOPS: f64 = 0.35;
        let Some(p) = self.game.play_mut() else {
            return;
        };
        let sim = &p.sim;
        let (Line::Rail(track), Some(t)) = (&sim.leg.line, &p.training) else {
            return;
        };
        let mut top = track.speed_ahead(sim.dist, SLOWS) - 0.5;
        top = top.min(t.cap().unwrap_or(f64::INFINITY) - 0.5);
        let signal = sim.around.rail.as_ref().and_then(|r| r.signal);
        let red = signal.filter(|s| s.aspect == RailAspect::Stop);
        let red = red.map(|s| f64::from(s.distance) - 5.0);
        let post = stop.zip(t.bus).map(|(s, b)| s - b.front.x);
        let left = [red, post].into_iter().flatten().reduce(f64::min);
        if let Some(left) = left {
            top = top.min(match left {
                l if l < 0.3 => -1.0,
                l => (2.0 * STOPS * (l - 0.5).max(0.0)).sqrt().max(0.35),
            });
        }
        let want = ((top - sim.speed()) * 0.9).clamp(-0.9, 1.0) as f32;
        let off = want - sim.controls.master;
        self.key(Command::Accelerate, off > 0.08);
        self.key(Command::Brake, off < -0.08);
    }

    /// Steers toward a point ahead on the path with short presses, and stops
    /// with the front at `stop`.
    fn drive(&mut self, path: &[DVec2], stop: Option<f64>, back: bool) {
        let Some(p) = self.game.play_mut() else {
            return;
        };
        let sim = &p.sim;
        if back && sim.controls.gear != Gear::Reverse {
            return;
        }
        let now = Look {
            bus: Footprint::new(&sim.spec, sim.player.lead()),
            speed: sim.speed(),
            steering: f64::from(sim.controls.steering),
        };
        let cap = p.training.as_ref().and_then(|t| t.cap()).unwrap_or(5.0);
        self.seen.push_back(now);
        if self.seen.len() <= self.late {
            return;
        }
        let Some(l) = self.seen.pop_front() else {
            return;
        };
        let rear = l.bus.at(REAR, 0.0);
        let ahead = if back { -9.0 } else { REAR + 4.0 };
        let goal = if back {
            dvec2(l.bus.front.x - REAR + ahead, path[1].y)
        } else {
            along(path, l.bus.front, ahead - REAR)
        };
        let to = goal - rear;
        let turn = l.bus.ahead.perp_dot(to) / to.length();
        let angle = (2.0 * BASE * turn / to.length()).atan();
        let want = (-angle / LOCK).clamp(-1.0, 1.0);
        let off = want - l.steering;
        // Straightening happens by itself while the bus rolls.
        let relax = want.abs() < l.steering.abs() && want * l.steering >= 0.0 && off.abs() < 0.35;
        self.key(Command::SteerRight, off > 0.06 && !relax);
        self.key(Command::SteerLeft, off < -0.06 && !relax);
        let left = stop.map(|s| (s - l.bus.front.x) * if back { -1.0 } else { 1.0 });
        let speed = l.speed.abs();
        // Service braking, with room for the reaction.
        let slow = left.is_some_and(|d| d < speed * speed / 1.7 + speed * 0.4 + 0.1);
        let top = if back { 1.0 } else { cap - 0.3 };
        self.key(Command::Brake, slow);
        self.key(Command::Accelerate, !slow && speed < top);
    }
}

/// What moves the handle of a train.
const HANDLE: [Command; 3] = [Command::Accelerate, Command::Coast, Command::Brake];

/// Whether a step of a trip goes from one stop to the next.
fn travels(lesson: usize, step: usize) -> bool {
    let cues = LESSONS[lesson].steps[step].cues;
    let uses = |c| cues.iter().any(|q| q.what == super::cues::What::Do(c));
    uses(Command::Accelerate) && uses(Command::Brake)
}

/// The point `reach` meters farther along the path than the point closest to
/// `from`.
fn along(path: &[DVec2], from: DVec2, reach: f64) -> DVec2 {
    let mut best = (f64::INFINITY, 0, 0.0);
    for (i, w) in path.windows(2).enumerate() {
        let d = w[1] - w[0];
        let f = ((from - w[0]).dot(d) / d.length_squared()).clamp(0.0, 1.0);
        let gap = (w[0] + d * f).distance(from);
        if gap < best.0 {
            best = (gap, i, f * d.length());
        }
    }
    let mut left = best.2 + reach;
    for w in path[best.1..].windows(2) {
        let long = w[0].distance(w[1]);
        if left < long {
            return w[0].lerp(w[1], left / long);
        }
        left -= long;
    }
    path[path.len() - 1]
}
