//! How a source sounds from where the listener is: outside, in the cabin, or
//! at the controls.

use glam::DVec3;

use crate::dsp::{db, lerp};
use crate::source::Path;
use crate::{Place, VehicleId};

/// Where a source is mounted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mount {
    /// Inside the cabin: speakers, alarms, rattles.
    Interior,
    /// Outside, but bolted to the frame, which carries sound inside: the
    /// engine, axles, and compressor.
    Frame,
    /// Outside, and reaching the cabin mostly through the air: horns, bells,
    /// tires.
    Exterior,
    /// Not on a vehicle.
    World,
}

/// The body between the inside and the outside of a vehicle.
#[derive(Clone, Copy, Debug, Default)]
pub struct Shell {
    /// Area of open doors and windows, 0 to 1.
    pub open: f32,
}

/// `offset` runs from the listener to the source.  `shell` is the listener's
/// vehicle, or the source's when the listener is outside.
pub fn path(
    offset: DVec3,
    mount: Mount,
    source: Option<VehicleId>,
    place: Place,
    shell: Shell,
) -> Path {
    let distance = offset.length() as f32;
    let same = source.is_some() && source == place.vehicle();
    let spread = 1.0 / distance.max(1.0);
    // Air and ground swallow high frequencies with distance.
    let far = 20_000.0 / (1.0 + (distance / 70.0).powf(1.2));
    let open_air = Path {
        distance,
        gain: spread,
        low_pass: far.max(350.0),
        high_pass: 15.0,
    };
    // Sound fills a room, and falls slowly along the cabin.
    let room = distance.max(1.0).powf(-0.35) * 0.8;

    match (place, mount) {
        (Place::Exterior, Mount::Interior) => Path {
            gain: spread * db(lerp(-26.0, -8.0, shell.open)),
            low_pass: lerp(900.0, 6000.0, shell.open).min(far),
            ..open_air
        },
        (Place::Exterior, _) => open_air,
        (_, Mount::Interior) if same => Path {
            gain: room.max(spread),
            low_pass: 14_000.0,
            ..open_air
        },
        (_, Mount::Frame) if same => Path {
            // The floor and bulkheads pass the low end.
            gain: room * db(lerp(-13.0, -7.0, shell.open)),
            low_pass: lerp(1150.0, 4200.0, shell.open),
            ..open_air
        },
        (_, Mount::Exterior) if same => Path {
            gain: spread.max(room * 0.6) * db(lerp(-20.0, -10.0, shell.open)),
            low_pass: lerp(1500.0, 7000.0, shell.open),
            ..open_air
        },
        (_, Mount::Interior) => Path {
            gain: spread * db(-40.0),
            low_pass: 700.0,
            ..open_air
        },
        _ => Path {
            gain: spread * db(lerp(-21.0, -8.0, shell.open)),
            low_pass: lerp(1700.0, 8000.0, shell.open).min(far),
            ..open_air
        },
    }
}
