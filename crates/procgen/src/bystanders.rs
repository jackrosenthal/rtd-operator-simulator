//! People who belong to a place rather than to a trip, e.g., clerks and those who
//! wait on a bench.

use glam::DVec3;

use crate::kit::Rng;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Sells tickets, 8 to 5 on workdays.
    Clerk,
    Officer,
    /// Sits on a bench.
    Sitter,
    /// In a line, with this many people ahead.
    Queue(u32),
}

#[derive(Clone, Copy, Debug)]
pub struct Bystander {
    pub role: Role,
    /// On the floor, below the hips of those who sit.
    pub pos: DVec3,
    /// Radians counterclockwise from east.
    pub heading: f64,
    /// The people of one line share a seed.
    pub seed: u64,
}

/// Minutes for which a line and the people on the benches stay the same.
const SPELL: i64 = 7;
/// Longest line.
pub const QUEUE: u32 = 5;

impl Bystander {
    /// Whether the person is there.  `minute` counts from 1970 in local time.
    pub fn here(&self, workday: bool, minute: i64) -> bool {
        let hour = minute.rem_euclid(1440) as f32 / 60.0;
        // The station closes from 12:30 to 4:30.
        if (0.5..4.5).contains(&hour) {
            return false;
        }
        let luck = || Rng::new(self.seed ^ (minute / SPELL) as u64).unit();
        match self.role {
            Role::Clerk => workday && (8.0..17.0).contains(&hour),
            Role::Officer => true,
            Role::Sitter => luck() < bustle(workday, hour) * 0.8,
            Role::Queue(ahead) => {
                (ahead as f32) < luck() * bustle(workday, hour) * (QUEUE + 1) as f32 - 0.4
            }
        }
    }
}

/// How busy a station is, from 0 to 1.
fn bustle(workday: bool, hour: f32) -> f32 {
    match hour {
        6.5..9.0 | 15.5..18.5 if workday => 1.0,
        9.0..22.0 => 0.5,
        _ => 0.2,
    }
}
