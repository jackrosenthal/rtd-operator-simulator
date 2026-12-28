//! Names for every control and every physical input, and the default pairing.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use anyhow::{Context, bail};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
use winit::keyboard::KeyCode;

macro_rules! commands {
    ($($group:literal { $($name:ident $label:literal,)* })*) => {
        /// Something a button or a key does.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum Command { $($($name,)*)* }

        impl Command {
            /// For the settings screen, by group.
            pub const GROUPS: &[(&str, &[Command])] =
                &[$(($group, &[$(Command::$name),*])),*];

            pub fn label(self) -> &'static str {
                match self { $($(Command::$name => $label,)*)* }
            }
        }
    };
}

commands! {
    "Driving" {
        SteerLeft "Steer left",
        SteerRight "Steer right",
        Accelerate "Accelerator, or more power",
        Brake "Brake, or less power",
        ParkingBrake "Parking brake",
        EmergencyBrake "Emergency brake",
        GearDrive "Drive",
        GearNeutral "Neutral",
        GearReverse "Reverse",
        Engine "Start or stop the engine",
        MouseSteer "Steer with the mouse",
        Coast "Master controller to coast",
        Chains "Tire chains",
    }
    "Doors and access" {
        FrontDoor "Front door, or right doors of a train",
        RearDoor "Rear door, or left doors of a train",
        Kneel "Kneel",
        Ramp "Ramp or lift",
    }
    "Lights and signals" {
        SignalLeft "Left turn signal",
        SignalRight "Right turn signal",
        Hazards "Hazard lights",
        Headlights "Headlights",
        HighBeams "High beams",
        InteriorLights "Interior lights",
        Wipers "Windshield wipers",
        Horn "Horn",
        Bell "Bell",
    }
    "Riders and radio" {
        Riders "Talk to riders",
        Greet "Greet",
        Announce "Announce the stop",
        Terminal "Use the operator terminal",
        PrintThreeHour "Print a 3-hour pass",
        PrintDiscount "Print a discount 3-hour pass",
        PrintDay "Print a day pass",
        PrintAirport "Print an airport day pass",
        Duties "Duties",
        Walk "Leave the seat, or sit down",
        Skip "Skip this part",
        Hurry "Let time pass quickly while parked",
    }
    "Looking around" {
        GlanceLeft "Check the left mirror",
        GlanceRight "Check the right mirror",
        GlanceInterior "Check the interior mirror",
        LookLeft "Look left",
        LookRight "Look right",
        LookUp "Look up",
        LookDown "Look down",
        LookAhead "Look ahead",
        ZoomIn "Zoom in",
        ZoomOut "Zoom out",
        Camera "Next camera",
        CameraSeat "Operator's seat",
        CameraFollow "Follow camera",
        CameraFree "Free camera",
        CameraPassenger "Passenger's seat",
        CameraCurb "Curbside camera",
        MoveUp "Free camera up",
        MoveDown "Free camera down",
    }
    "Game" {
        Pause "Pause",
        Hud "Show or hide the display",
        Overlay "Frame time and memory",
        Autopilot "Let the computer drive",
        Screenshot "Save a screenshot",
    }
}

/// A control with a position instead of two states.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Axis {
    Steering,
    Accelerator,
    BrakePedal,
    /// Rail master controller.
    Master,
    LookX,
    LookY,
}

impl Axis {
    pub const ALL: [Axis; 6] = [
        Axis::Steering,
        Axis::Accelerator,
        Axis::BrakePedal,
        Axis::Master,
        Axis::LookX,
        Axis::LookY,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Axis::Steering => "Steering",
            Axis::Accelerator => "Accelerator pedal",
            Axis::BrakePedal => "Brake pedal",
            Axis::Master => "Master controller",
            Axis::LookX => "Look left and right",
            Axis::LookY => "Look up and down",
        }
    }

    /// Runs from -1 to 1, instead of 0 to 1.
    pub fn signed(self) -> bool {
        !matches!(self, Axis::Accelerator | Axis::BrakePedal)
    }
}

/// A key or a button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Button {
    Key(KeyCode),
    /// `gilrs` button code, for pads and for wheels alike.
    Pad(gilrs::Button),
    /// A button which only Valve's controllers have.
    Paddle(Paddle),
    /// A button which `gilrs` cannot name, by code.
    Raw(u32),
}

/// Buttons of Valve's controllers beyond those of other gamepads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Paddle {
    L4,
    R4,
    L5,
    R5,
    /// The left trackpad, pressed.
    LeftPad,
    RightPad,
    /// Quick access, with the three dots.
    Quick,
}

/// One end of an analog input's travel is `rest`, and the other is `full`, in
/// the device's units.  Pedals often rest at 1 or at -1, and a wheel at 0.
#[derive(Clone, Debug, PartialEq)]
pub struct Travel {
    pub source: Source,
    pub rest: f32,
    pub full: f32,
    /// Name of the only device to read, since pedals and a wheel on separate
    /// plugs often number their axes alike.
    pub device: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Pad(gilrs::Axis),
    /// A trigger, which `gilrs` reports as a button with a value.
    Trigger(gilrs::Button),
    Raw(u32),
}

impl Travel {
    pub fn new(source: Source, rest: f32, full: f32) -> Self {
        Self {
            source,
            rest,
            full,
            device: None,
        }
    }

    pub fn label(&self) -> String {
        match &self.device {
            Some(d) => format!("{}, {d}", self.source.label()),
            None => self.source.label(),
        }
    }

    /// 0 at rest, and 1 at full travel; -1 on the far side of the rest.
    pub fn value(&self, raw: f32) -> f32 {
        let span = self.full - self.rest;
        if span.abs() < 1e-3 {
            0.0
        } else {
            ((raw - self.rest) / span).clamp(-1.0, 1.0)
        }
    }
}

const PAD_BUTTONS: &[(&str, &str, gilrs::Button)] = {
    use gilrs::Button::*;
    &[
        ("south", "A", South),
        ("east", "B", East),
        ("west", "X", West),
        ("north", "Y", North),
        ("lb", "Left bumper", LeftTrigger),
        ("rb", "Right bumper", RightTrigger),
        ("lt", "Left trigger", LeftTrigger2),
        ("rt", "Right trigger", RightTrigger2),
        ("select", "Select", Select),
        ("start", "Start", Start),
        ("mode", "Guide", Mode),
        ("ls", "Left stick press", LeftThumb),
        ("rs", "Right stick press", RightThumb),
        ("up", "D-pad up", DPadUp),
        ("down", "D-pad down", DPadDown),
        ("left", "D-pad left", DPadLeft),
        ("right", "D-pad right", DPadRight),
    ]
};

const PADDLES: &[(&str, &str, Paddle)] = &[
    ("l4", "L4", Paddle::L4),
    ("r4", "R4", Paddle::R4),
    ("l5", "L5", Paddle::L5),
    ("r5", "R5", Paddle::R5),
    ("left-pad", "Left trackpad press", Paddle::LeftPad),
    ("right-pad", "Right trackpad press", Paddle::RightPad),
    ("quick", "Quick access", Paddle::Quick),
];

const PAD_AXES: &[(&str, &str, gilrs::Axis)] = {
    use gilrs::Axis::*;
    &[
        ("left-x", "Left stick X", LeftStickX),
        ("left-y", "Left stick Y", LeftStickY),
        ("left-z", "Left Z", LeftZ),
        ("right-x", "Right stick X", RightStickX),
        ("right-y", "Right stick Y", RightStickY),
        ("right-z", "Right Z", RightZ),
        ("dpad-x", "D-pad X", DPadX),
        ("dpad-y", "D-pad Y", DPadY),
    ]
};

impl Button {
    pub fn from_pad(button: gilrs::Button, code: u32) -> Self {
        if PAD_BUTTONS.iter().any(|b| b.2 == button) {
            Self::Pad(button)
        } else {
            Self::Raw(code)
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Key(k) => key_label(k),
            Self::Pad(b) => PAD_BUTTONS
                .iter()
                .find(|x| x.2 == b)
                .map_or_else(|| format!("{b:?}"), |x| x.1.into()),
            Self::Paddle(p) => PADDLES
                .iter()
                .find(|x| x.2 == p)
                .map_or_else(|| format!("{p:?}"), |x| x.1.into()),
            Self::Raw(code) => format!("Button {code:X}"),
        }
    }
}

impl Source {
    pub fn from_pad(axis: gilrs::Axis, code: u32) -> Self {
        if PAD_AXES.iter().any(|a| a.2 == axis) {
            Self::Pad(axis)
        } else {
            Self::Raw(code)
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Pad(a) => PAD_AXES
                .iter()
                .find(|x| x.2 == a)
                .map_or_else(|| format!("{a:?}"), |x| x.1.into()),
            Self::Trigger(b) => Button::Pad(b).label(),
            Self::Raw(code) => format!("Axis {code:X}"),
        }
    }
}

fn key_label(k: KeyCode) -> String {
    let name = format!("{k:?}");
    let short = match k {
        KeyCode::ArrowLeft => "Left",
        KeyCode::ArrowRight => "Right",
        KeyCode::ArrowUp => "Up",
        KeyCode::ArrowDown => "Down",
        KeyCode::ControlLeft => "Left Ctrl",
        KeyCode::ControlRight => "Right Ctrl",
        KeyCode::ShiftLeft => "Left Shift",
        KeyCode::ShiftRight => "Right Shift",
        KeyCode::AltLeft => "Left Alt",
        KeyCode::Escape => "Esc",
        KeyCode::Comma => "Comma",
        KeyCode::Period => "Period",
        KeyCode::Slash => "Slash",
        KeyCode::Semicolon => "Semicolon",
        KeyCode::Quote => "Quote",
        KeyCode::BracketLeft => "[",
        KeyCode::BracketRight => "]",
        KeyCode::Backslash => "\\",
        KeyCode::Minus => "-",
        KeyCode::Equal => "=",
        KeyCode::Backquote => "Backquote",
        _ => name
            .strip_prefix("Key")
            .or_else(|| name.strip_prefix("Digit"))
            .unwrap_or(&name),
    };
    short.to_owned()
}

impl fmt::Display for Button {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Key(k) => write!(f, "key:{k:?}"),
            Self::Pad(b) => {
                let name = PAD_BUTTONS.iter().find(|x| x.2 == *b).map_or("?", |x| x.0);
                write!(f, "pad:{name}")
            }
            Self::Paddle(p) => {
                let name = PADDLES.iter().find(|x| x.2 == *p).map_or("?", |x| x.0);
                write!(f, "steam:{name}")
            }
            Self::Raw(code) => write!(f, "raw:{code}"),
        }
    }
}

impl FromStr for Button {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> anyhow::Result<Self> {
        let (kind, name) = s.split_once(':').context("a button needs a kind")?;
        Ok(match kind {
            "key" => Self::Key(
                KeyCode::deserialize(
                    serde::de::value::StrDeserializer::<serde::de::value::Error>::new(name),
                )
                .with_context(|| format!("no key {name}"))?,
            ),
            "pad" => Self::Pad(
                PAD_BUTTONS
                    .iter()
                    .find(|x| x.0 == name)
                    .with_context(|| format!("no pad button {name}"))?
                    .2,
            ),
            "steam" => Self::Paddle(
                PADDLES
                    .iter()
                    .find(|x| x.0 == name)
                    .with_context(|| format!("no Steam button {name}"))?
                    .2,
            ),
            "raw" => Self::Raw(name.parse()?),
            _ => bail!("unknown button kind {kind}"),
        })
    }
}

impl fmt::Display for Travel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.source {
            Source::Pad(a) => {
                let name = PAD_AXES.iter().find(|x| x.2 == a).map_or("?", |x| x.0);
                write!(f, "axis:{name}")?;
            }
            Source::Trigger(b) => write!(f, "trigger:{}", {
                PAD_BUTTONS.iter().find(|x| x.2 == b).map_or("?", |x| x.0)
            })?,
            Source::Raw(code) => write!(f, "raw:{code}")?,
        }
        write!(f, ":{}:{}", self.rest, self.full)?;
        match &self.device {
            Some(d) => write!(f, ":{d}"),
            None => Ok(()),
        }
    }
}

impl FromStr for Travel {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> anyhow::Result<Self> {
        let parts: Vec<&str> = s.splitn(5, ':').collect();
        let [kind, name, rest, full, ref device @ ..] = parts[..] else {
            bail!("an axis reads kind:name:rest:full, and maybe :device");
        };
        let source = match kind {
            "axis" => Source::Pad(
                PAD_AXES
                    .iter()
                    .find(|x| x.0 == name)
                    .with_context(|| format!("no pad axis {name}"))?
                    .2,
            ),
            "trigger" => match format!("pad:{name}").parse()? {
                Button::Pad(b) => Source::Trigger(b),
                _ => unreachable!("the pad kind yields pad buttons"),
            },
            "raw" => Source::Raw(name.parse()?),
            _ => bail!("unknown axis kind {kind}"),
        };
        Ok(Self {
            device: device.first().map(|d| (*d).to_owned()),
            ..Self::new(source, rest.parse()?, full.parse()?)
        })
    }
}

macro_rules! serde_as_string {
    ($($t:ty),*) => {$(
        impl Serialize for $t {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.collect_str(self)
            }
        }
        impl<'de> Deserialize<'de> for $t {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                String::deserialize(d)?.parse().map_err(D::Error::custom)
            }
        }
    )*};
}
serde_as_string!(Button, Travel);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bindings {
    /// The file dates from after the paddles' default commands.
    #[serde(default)]
    pub paddles: bool,
    pub buttons: BTreeMap<Command, Vec<Button>>,
    pub axes: BTreeMap<Axis, Vec<Travel>>,
    /// The player drives a train.
    #[serde(skip)]
    pub rail: bool,
}

/// Commands which a gamepad's button gives up on a train, and what the button
/// does instead.
pub const ON_TRAINS: [(Command, Command); 3] = [
    (Command::Kneel, Command::Bell),
    (Command::SignalRight, Command::Coast),
    (Command::SignalLeft, Command::EmergencyBrake),
];

/// Default commands of the paddles: what a driver needs, and other buttons
/// lack the room for.  The first model of the controller has only L4 and R4.
const ON_PADDLES: [(Command, Paddle); 4] = [
    (Command::GlanceLeft, Paddle::L4),
    (Command::GlanceRight, Paddle::R4),
    (Command::GearReverse, Paddle::L5),
    (Command::Skip, Paddle::R5),
];

impl Default for Bindings {
    fn default() -> Self {
        use Command::*;
        use KeyCode as K;
        use gilrs::Button as P;
        let key = |c, k| (c, Button::Key(k));
        let pad = |c, b| (c, Button::Pad(b));
        let mut buttons: BTreeMap<Command, Vec<Button>> = BTreeMap::new();
        for (command, button) in [
            key(SteerLeft, K::KeyA),
            key(SteerRight, K::KeyD),
            key(Accelerate, K::KeyW),
            key(Brake, K::KeyS),
            key(ParkingBrake, K::Space),
            key(EmergencyBrake, K::Backspace),
            key(GearDrive, K::Digit3),
            key(GearNeutral, K::Digit2),
            key(GearReverse, K::Digit1),
            key(MouseSteer, K::KeyM),
            key(Engine, K::KeyV),
            key(Walk, K::KeyU),
            key(Coast, K::KeyX),
            key(Chains, K::Digit4),
            key(FrontDoor, K::KeyF),
            key(RearDoor, K::KeyG),
            key(Kneel, K::KeyK),
            key(Ramp, K::KeyJ),
            key(SignalLeft, K::KeyQ),
            key(SignalRight, K::KeyE),
            key(Hazards, K::KeyZ),
            key(Headlights, K::KeyL),
            key(HighBeams, K::KeyB),
            key(InteriorLights, K::KeyI),
            key(Wipers, K::KeyP),
            key(Horn, K::KeyH),
            key(Bell, K::KeyN),
            key(Riders, K::KeyR),
            key(Greet, K::KeyT),
            key(Announce, K::KeyY),
            key(Terminal, K::Tab),
            key(PrintThreeHour, K::Digit6),
            key(PrintDiscount, K::Digit7),
            key(PrintDay, K::Digit8),
            key(PrintAirport, K::Digit9),
            key(Duties, K::KeyO),
            key(Skip, K::Enter),
            key(Hurry, K::Digit5),
            key(GlanceLeft, K::Comma),
            key(GlanceRight, K::Period),
            key(GlanceInterior, K::Slash),
            key(LookLeft, K::ArrowLeft),
            key(LookRight, K::ArrowRight),
            key(LookUp, K::ArrowUp),
            key(LookDown, K::ArrowDown),
            key(LookAhead, K::Digit0),
            key(ZoomIn, K::Equal),
            key(ZoomOut, K::Minus),
            key(Camera, K::KeyC),
            key(CameraSeat, K::F1),
            key(CameraFollow, K::F2),
            key(CameraFree, K::F3),
            key(CameraPassenger, K::F4),
            key(CameraCurb, K::F5),
            key(MoveUp, K::BracketRight),
            key(MoveDown, K::BracketLeft),
            key(Pause, K::Escape),
            key(Hud, K::F8),
            key(Overlay, K::F9),
            key(Autopilot, K::F10),
            key(Screenshot, K::F12),
            pad(FrontDoor, P::South),
            pad(RearDoor, P::East),
            pad(Riders, P::West),
            pad(Horn, P::North),
            pad(SignalLeft, P::LeftTrigger),
            pad(SignalRight, P::RightTrigger),
            pad(ParkingBrake, P::DPadDown),
            pad(GearDrive, P::DPadUp),
            pad(Kneel, P::DPadLeft),
            pad(Ramp, P::DPadRight),
            pad(GlanceInterior, P::LeftThumb),
            pad(Camera, P::RightThumb),
            pad(Terminal, P::Select),
            pad(Pause, P::Start),
        ] {
            buttons.entry(command).or_default().push(button);
        }
        for (command, p) in ON_PADDLES {
            buttons.entry(command).or_default().push(Button::Paddle(p));
        }
        let stick = |a, full| Travel::new(Source::Pad(a), 0.0, full);
        let trigger = |b| Travel::new(Source::Trigger(b), 0.0, 1.0);
        let axes = [
            (Axis::Steering, stick(gilrs::Axis::LeftStickX, 1.0)),
            (Axis::Accelerator, trigger(P::RightTrigger2)),
            (Axis::BrakePedal, trigger(P::LeftTrigger2)),
            (Axis::LookX, stick(gilrs::Axis::RightStickX, 1.0)),
            (Axis::LookY, stick(gilrs::Axis::RightStickY, 1.0)),
        ]
        .into_iter()
        .map(|(a, t)| (a, vec![t]))
        .collect();
        Self {
            paddles: true,
            buttons,
            axes,
            rail: false,
        }
    }
}

impl Bindings {
    /// Gives commands which an older settings file lacks the default keys, as
    /// long as those are free.  Cleared commands stay in the file, empty.
    pub fn complete(&mut self) {
        let taken: Vec<Button> = self.buttons.values().flatten().copied().collect();
        for (command, mut keys) in Self::default().buttons {
            keys.retain(|k| !taken.contains(k));
            self.buttons.entry(command).or_insert(keys);
        }
        if !std::mem::replace(&mut self.paddles, true) {
            for (command, p) in ON_PADDLES {
                let list = self.buttons.entry(command).or_default();
                let button = Button::Paddle(p);
                if !list.contains(&button) {
                    list.push(button);
                }
            }
        }
    }

    /// The buttons which give a command in the vehicle which the player drives.
    pub fn of(&self, command: Command) -> impl Iterator<Item = Button> + '_ {
        let list = move |c| self.buttons.get(&c).into_iter().flatten().copied();
        let key = |b: &Button| matches!(b, Button::Key(_));
        // A button which the player chose for the train's command wins.
        let trade = ON_TRAINS
            .iter()
            .filter(|_| self.rail)
            .find(|t| (t.0 == command || t.1 == command) && list(t.1).all(|b| key(&b)));
        let gives = trade.is_some_and(|t| t.0 == command);
        let gains = trade.filter(|t| t.1 == command).map(|t| t.0);
        list(command)
            .filter(move |b| !gives || key(b))
            .chain(gains.into_iter().flat_map(list).filter(move |b| !key(b)))
    }

    /// The first key bound to a command, for hints.
    pub fn hint(&self, command: Command) -> Option<String> {
        self.of(command).next().map(Button::label)
    }

    /// Gives a button to a command, and takes the button from every other
    /// command.
    pub fn bind(&mut self, command: Command, button: Button) {
        for list in self.buttons.values_mut() {
            list.retain(|b| *b != button);
        }
        self.buttons.entry(command).or_default().push(button);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_survive_a_round_trip_and_never_clash() {
        let bindings = Bindings::default();
        let text = toml::to_string(&bindings).unwrap();
        assert_eq!(toml::from_str::<Bindings>(&text).unwrap(), bindings);
        let mut seen = std::collections::HashSet::new();
        for b in bindings.buttons.values().flatten() {
            assert!(seen.insert(*b), "{b} has two commands");
        }
    }

    #[test]
    fn an_older_file_gains_the_paddles_once() {
        let old = "[buttons]\nglance-left = [\"key:Comma\"]\n";
        let mut b: Bindings = toml::from_str(old).unwrap();
        b.complete();
        assert!(
            b.of(Command::GlanceLeft)
                .eq([Button::Key(KeyCode::Comma), Button::Paddle(Paddle::L4),])
        );
        b.buttons.insert(Command::GlanceLeft, Vec::new());
        let mut b: Bindings = toml::from_str(&toml::to_string(&b).unwrap()).unwrap();
        b.complete();
        assert_eq!(b.of(Command::GlanceLeft).count(), 0);
    }

    #[test]
    fn a_train_borrows_pad_buttons_which_only_a_bus_needs() {
        let pad = |b| vec![Button::Pad(b)];
        let on = |bindings: &Bindings, c| -> Vec<Button> {
            let all = bindings.of(c);
            all.filter(|b| !matches!(b, Button::Key(_))).collect()
        };
        let mut b = Bindings::default();
        assert_eq!(on(&b, Command::Bell), []);
        assert_eq!(on(&b, Command::Kneel), pad(gilrs::Button::DPadLeft));
        b.rail = true;
        assert_eq!(on(&b, Command::Bell), pad(gilrs::Button::DPadLeft));
        assert_eq!(on(&b, Command::Kneel), []);
        b.bind(Command::Bell, Button::Pad(gilrs::Button::LeftThumb));
        assert_eq!(on(&b, Command::Bell), pad(gilrs::Button::LeftThumb));
        assert_eq!(on(&b, Command::Kneel), pad(gilrs::Button::DPadLeft));
    }

    #[test]
    fn pedals_resting_at_full_scale_read_zero() {
        let pedal: Travel = "raw:5:1:-1".parse().unwrap();
        assert_eq!((pedal.value(1.0), pedal.value(-1.0)), (0.0, 1.0));
        assert_eq!(pedal.value(0.0), 0.5);
        let named: Travel = "axis:left-x:0:1:Pedals: USB".parse().unwrap();
        assert_eq!(named.device.as_deref(), Some("Pedals: USB"));
        assert_eq!(named.to_string().parse::<Travel>().unwrap(), named);
    }
}
