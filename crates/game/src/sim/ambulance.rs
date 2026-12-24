//! The ambulance for a customer hurt or ill aboard.

use glam::DVec3;
use rtd_ops::input::{Event, RiderEvent, RiderEventKind};
use rtd_traffic::{Activity, Kind};

use super::{PLAYER, Sim};

pub(super) struct Ambulance {
    /// When to look for a way next.
    due: f64,
    sent: Option<DVec3>,
    here: bool,
}

/// The crew stays with the bus for up to this many seconds.
const STAY: f64 = 1200.0;

impl Sim {
    pub(super) fn await_ambulance(&mut self) {
        let patient = self.riders.aboard(PLAYER).find(|r| r.help_called());
        let Some(rider) = patient.map(|r| r.id.0) else {
            self.ambulance = None;
            return;
        };
        let time = self.time;
        // Four to eight minutes from the call.  Assumed.
        let wait = 240.0 + (rider * 37 % 240) as f64;
        let speed = self.speed();
        let bus = self.player.lead().position;
        let a = self.ambulance.get_or_insert(Ambulance {
            due: time + wait,
            sent: None,
            here: false,
        });
        let (Some(street), Some(world)) = (&mut self.street, &self.world) else {
            return;
        };
        if speed.abs() > 0.2 {
            return;
        }
        let Some(to) = a.sent.filter(|to| to.distance(bus) < 60.0) else {
            if time >= a.due {
                a.here = false;
                a.due = time + 15.0;
                let found = street.traffic.send_ambulance(world, bus, STAY);
                a.sent = found.then_some(bus);
            }
            return;
        };
        let here = street.traffic.vehicles().iter().any(|v| {
            v.kind == Kind::Ambulance
                && v.activity == Activity::Standing
                && v.front().distance(to) < 110.0
        });
        if !here {
            return;
        }
        if !a.here {
            a.here = true;
            self.events.push(Event::Rider(RiderEvent {
                rider,
                kind: RiderEventKind::AmbulanceHere,
            }));
        }
        self.riders.paramedics(PLAYER);
    }
}
