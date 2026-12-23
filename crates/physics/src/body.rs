//! Doors, ramp, and kneeling.

use rtd_core::vehicle::{Door, DoorKind};

use crate::approach;

/// Above this speed the door controls have no effect.
pub const DOOR_ENABLE_SPEED: f64 = 1.3;

#[derive(Clone, Copy, Debug)]
pub struct DoorLeaf {
    /// Actuator progress; the opening eases in and out.
    progress: f64,
    open_time: f64,
    close_time: f64,
}

impl DoorLeaf {
    pub fn new(door: &Door) -> Self {
        let (open_time, close_time) = match door.kind {
            DoorKind::Slide => (2.0, 2.8),
            DoorKind::Plug => (2.8, 3.2),
            DoorKind::SwingIn | DoorKind::SwingOut => (2.2, 2.8),
            DoorKind::Folding => (1.6, 2.0),
        };
        Self {
            progress: 0.0,
            open_time,
            close_time,
        }
    }

    pub fn step(&mut self, open: bool, dt: f64) -> f32 {
        let (target, time) = if open {
            (1.0, self.open_time)
        } else {
            (0.0, self.close_time)
        };
        self.progress = approach(self.progress, target, dt / time);
        self.opening()
    }

    pub fn opening(&self) -> f32 {
        crate::smoothstep(0.0, 1.0, self.progress) as f32
    }

    pub fn closed(&self) -> bool {
        self.progress <= 0.0
    }

    pub fn fully_open(&self) -> bool {
        self.progress >= 1.0
    }
}
