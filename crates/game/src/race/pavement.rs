//! The height of the street along a course.

use std::sync::Arc;

use glam::{DVec2, DVec3, Vec2};
use rtd_race::course::Course;
use rtd_world::World;

/// Meters between two rows.
const STEP: f32 = 2.0;
/// Shares of the way from the middle to the edge, right to left.
const ACROSS: [f32; 5] = [-1.0, -0.5, 0.0, 0.5, 1.0];

pub struct Pavement {
    pub course: Arc<Course>,
    step: f32,
    rows: Vec<[f32; 5]>,
}

impl Pavement {
    /// Measures the loaded streets.
    pub fn survey(world: &World, course: Arc<Course>) -> Option<Self> {
        let count = (course.length / STEP).round() as usize;
        let step = course.length / count as f32;
        let mut near = world.horizon_height(course.origin)?;
        let mut rows = Vec::with_capacity(count);
        for i in 0..count {
            let s = course.station(i as f32 * step);
            let height = |share: f32, near: f64, reach: f64| {
                // The edge itself may lie on the curb.
                let edge = if share < 0.0 { s.right } else { s.left } - 0.3;
                let p = course.origin + s.at(share * edge).as_dvec2();
                Some(world.ground_within(p, near, reach)?.z)
            };
            near = height(0.0, near, 4.0).unwrap_or(near);
            rows.push(ACROSS.map(|k| height(k, near, 1.0).unwrap_or(near) as f32));
        }
        Some(Self { course, step, rows })
    }

    pub fn height(&self, along: f32, offset: f32) -> f32 {
        let s = self.course.station(along);
        let edge = if offset < 0.0 { s.right } else { s.left };
        let u = (offset / edge).clamp(-1.0, 1.0) * 2.0 + 2.0;
        let k = (u as usize).min(3);
        let across = |row: &[f32; 5]| row[k] + (row[k + 1] - row[k]) * (u - k as f32);
        let x = along.rem_euclid(self.course.length) / self.step;
        let i = x as usize % self.rows.len();
        let (a, b) = (&self.rows[i], &self.rows[(i + 1) % self.rows.len()]);
        across(a) + (across(b) - across(a)) * x.fract()
    }

    /// A place on the street, `offset` meters to the left of the middle.
    pub fn at(&self, along: f32, offset: f32) -> DVec3 {
        let p = self.course.station(along).at(offset);
        self.world(p, self.height(along, offset))
    }

    /// Height below `p`, which is near `along`.
    pub fn under(&self, p: Vec2, along: f32) -> f32 {
        let (along, offset) = self.course.locate(p, along);
        self.height(along, offset)
    }

    pub fn world(&self, p: Vec2, z: f32) -> DVec3 {
        self.plan(p).extend(f64::from(z))
    }

    pub fn plan(&self, p: Vec2) -> DVec2 {
        self.course.origin + p.as_dvec2()
    }
}
