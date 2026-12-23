//! Dashboard displays.

use crate::Device;
use crate::gfx::{BLACK, Image, Painter, Rgb, Scene, WHITE, area, bold, regular, rgb};
use crate::input::{DeviceInput, clock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Telltale {
    LeftTurn,
    RightTurn,
    HighBeam,
    ParkingBrake,
    LowAir,
    DoorOpen,
    Kneeling,
    RampOut,
    StopRequested,
    WheelSlip,
    Retarder,
    HotMotor,
    CheckVehicle,
    StopVehicle,
}

impl Telltale {
    fn label(self) -> &'static str {
        match self {
            Self::LeftTurn | Self::RightTurn => "",
            Self::HighBeam => "HIGH BEAM",
            Self::ParkingBrake => "PARK BRAKE",
            Self::LowAir => "LOW AIR",
            Self::DoorOpen => "DOOR OPEN",
            Self::Kneeling => "KNEEL",
            Self::RampOut => "RAMP",
            Self::StopRequested => "STOP REQ",
            Self::WheelSlip => "WHEEL SLIP",
            Self::Retarder => "RETARDER",
            Self::HotMotor => "HOT MOTOR",
            Self::CheckVehicle => "CHECK",
            Self::StopVehicle => "STOP",
        }
    }

    fn color(self) -> Rgb {
        match self {
            Self::LeftTurn | Self::RightTurn | Self::Retarder => rgb(0x30d050),
            Self::HighBeam => rgb(0x4080ff),
            Self::ParkingBrake | Self::LowAir | Self::HotMotor | Self::StopVehicle => rgb(0xf03028),
            _ => rgb(0xffb020),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClusterInput {
    /// As the shifter shows the gear, e.g., `D`, `N`, `R`, or `3`.
    pub gear: char,
    /// Pascals above the atmosphere.
    pub air_primary: f32,
    pub air_secondary: f32,
    /// Battery charge or fuel, from 0 to 1.
    pub energy: f32,
    /// Watts from the battery, negative while charging.
    pub power: f32,
    /// Meters.
    pub odometer: f64,
    /// Degrees Celsius.
    pub outside: Option<f32>,
    pub telltales: Vec<Telltale>,
}

impl Default for ClusterInput {
    fn default() -> Self {
        Self {
            gear: 'N',
            air_primary: 830_000.0,
            air_secondary: 830_000.0,
            energy: 1.0,
            power: 0.0,
            odometer: 0.0,
            outside: None,
            telltales: Vec::new(),
        }
    }
}

const MPH: f32 = 0.447_04;
const PSI: f32 = 6_894.76;

/// Digital instrument cluster of the battery buses.
#[derive(Debug, Default)]
pub struct Cluster {
    scene: Option<Scene>,
    ambient: f32,
    painter: Painter,
}

impl Cluster {
    pub const SIZE: (u32, u32) = (800, 300);
}

/// A dial from the lower left clockwise to the lower right.
fn dial(
    s: &mut Scene,
    (cx, cy): (f32, f32),
    r: f32,
    marks: &[(f32, &str)],
    value: f32,
    needle: Rgb,
) {
    let at = |t: f32, r: f32| {
        let a = (135.0 + 270.0 * t).to_radians();
        (cx + r * a.cos(), cy + r * a.sin())
    };
    let arc = |from: f32, to: f32| -> Vec<(f32, f32)> {
        (0..=48)
            .map(|i| at(from + (to - from) * i as f32 / 48.0, r))
            .collect()
    };
    let value = value.clamp(0.0, 1.0);
    s.line(arc(0.0, 1.0), 9.0, rgb(0x28323c));
    if value > 0.005 {
        s.line(arc(0.0, value), 9.0, needle);
    }
    for &(t, label) in marks {
        s.line(vec![at(t, r - 14.0), at(t, r - 6.0)], 2.0, WHITE);
        let (x, y) = at(t, r - 28.0);
        s.text(x, y + 5.0, regular(14).center().color(WHITE), label);
    }
}

impl Device for Cluster {
    fn size(&self) -> (u32, u32) {
        Self::SIZE
    }

    fn update(&mut self, input: &DeviceInput, _dt: f32) {
        self.ambient = input.ambient_light;
        if !input.ignition {
            self.scene = None;
            return;
        }
        let c = &input.cluster;
        let mut s = Scene::new(rgb(0x05080c));
        let teal = rgb(0x30b8d8);

        let mph = input.speed.abs() / MPH;
        dial(
            &mut s,
            (400.0, 158.0),
            126.0,
            &[
                (0.0, "0"),
                (0.125, "10"),
                (0.25, "20"),
                (0.375, "30"),
                (0.5, "40"),
                (0.625, "50"),
                (0.75, "60"),
                (0.875, "70"),
                (1.0, "80"),
            ],
            mph / 80.0,
            teal,
        );
        s.text(
            400.0,
            172.0,
            bold(76).center().color(WHITE),
            format!("{mph:.0}"),
        );
        s.text(400.0, 198.0, regular(18).center().color(WHITE), "mph");
        s.text(
            400.0,
            252.0,
            bold(40).center().color(rgb(0x50e070)),
            c.gear.to_string(),
        );

        let kw = c.power / 1000.0;
        dial(
            &mut s,
            (150.0, 158.0),
            100.0,
            &[
                (0.0, "-150"),
                (1.0 / 3.0, "0"),
                (2.0 / 3.0, "150"),
                (1.0, "300"),
            ],
            (kw + 150.0) / 450.0,
            if kw < 0.0 { rgb(0x40d060) } else { teal },
        );
        s.text(
            150.0,
            166.0,
            bold(34).center().color(WHITE),
            format!("{kw:.0}"),
        );
        s.text(150.0, 188.0, regular(16).center().color(WHITE), "kW");

        let low = c.energy < 0.2;
        let color = if low { rgb(0xf03028) } else { rgb(0x40d060) };
        let battery = area(586.0, 76.0, 706.0, 112.0);
        s.panel(battery, 3.0, rgb(0x14181c), Some((WHITE, 2.0)));
        s.rect(area(706.0, 86.0, 712.0, 102.0), WHITE);
        let fill = 114.0 * c.energy.clamp(0.0, 1.0);
        s.rect(area(589.0, 79.0, 589.0 + fill, 109.0), color);
        s.text(
            776.0,
            103.0,
            bold(24).right().color(WHITE),
            format!("{:.0}%", c.energy * 100.0),
        );
        for (i, (label, pressure)) in [("AIR 1", c.air_primary), ("AIR 2", c.air_secondary)]
            .into_iter()
            .enumerate()
        {
            let y = 140.0 + 44.0 * i as f32;
            let psi = pressure / PSI;
            let color = if psi < 70.0 { rgb(0xf03028) } else { teal };
            s.text(586.0, y + 14.0, regular(16).color(WHITE), label);
            s.rect(area(640.0, y, 730.0, y + 16.0), rgb(0x28323c));
            let w = 90.0 * (psi / 150.0).clamp(0.0, 1.0);
            s.rect(area(640.0, y, 640.0 + w, y + 16.0), color);
            s.text(
                776.0,
                y + 15.0,
                bold(18).right().color(WHITE),
                format!("{psi:.0}"),
            );
        }
        s.text(
            776.0,
            244.0,
            regular(18).right().color(WHITE),
            format!("{:.1} mi", c.odometer / 1609.344),
        );
        if let Some(t) = c.outside {
            s.text(
                586.0,
                244.0,
                regular(18).color(WHITE),
                format!("{:.0} °F", t * 1.8 + 32.0),
            );
        }
        s.text(
            776.0,
            30.0,
            regular(20).right().color(WHITE),
            clock(input.now()).replace('a', " AM").replace('p', " PM"),
        );

        for (side, x, dx) in [
            (Telltale::LeftTurn, 262.0, -1.0),
            (Telltale::RightTurn, 538.0, 1.0),
        ] {
            let on = c.telltales.contains(&side);
            let color = if on { side.color() } else { rgb(0x14201a) };
            s.triangle((x, 32.0), 16.0, (dx, 0.0), color);
        }
        let shown = c.telltales.iter().filter(|t| !t.label().is_empty());
        for (i, t) in shown.take(7).enumerate() {
            let x = 12.0 + 112.0 * i as f32;
            let a = area(x, 272.0, x + 106.0, 294.0);
            s.panel(a, 3.0, t.color(), None);
            s.text_in(a.inset(3.0), bold(14).center().color(BLACK), t.label());
        }
        self.scene = Some(s);
    }

    fn draw(&mut self, image: &mut Image) -> bool {
        let scene = self.scene.clone().unwrap_or(Scene::new(BLACK));
        self.painter.draw(scene, image)
    }

    fn luminance(&self) -> f32 {
        if self.scene.is_some() {
            40.0 + 560.0 * self.ambient.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

/// The gear display of the push-button shifter.
#[derive(Debug, Default)]
pub struct ShiftSelector {
    gear: Option<char>,
    ambient: f32,
    painter: Painter,
}

impl ShiftSelector {
    pub const SIZE: (u32, u32) = (64, 64);
}

impl Device for ShiftSelector {
    fn size(&self) -> (u32, u32) {
        Self::SIZE
    }

    fn update(&mut self, input: &DeviceInput, _dt: f32) {
        self.ambient = input.ambient_light;
        self.gear = input.ignition.then_some(input.cluster.gear);
    }

    fn draw(&mut self, image: &mut Image) -> bool {
        let mut s = Scene::new(rgb(0x100804));
        if let Some(gear) = self.gear {
            let style = bold(52).center().color(rgb(0xff5020));
            s.text(32.0, 51.0, style, gear.to_string());
        }
        self.painter.draw(s, image)
    }

    fn luminance(&self) -> f32 {
        if self.gear.is_some() {
            50.0 + 250.0 * self.ambient.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}
