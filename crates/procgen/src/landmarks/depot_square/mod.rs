//! Depot Square in Boulder: the hotel, the apartments around the garage, the
//! entrance to the bus station, the old depot, and the plaza between them.
//!
//! All plans count meters east and north of the corner where the apartments,
//! the alley, and the plaza meet.  [`crate::stations::junction`] draws the
//! station below the ground from the same corner.

mod depot;
mod homes;
mod hotel;
pub(crate) mod lobby;
pub(crate) mod plaza;

use glam::Vec2;

use super::stage::Stage;
use crate::kit::Frame;

pub fn draw(s: &mut Stage) {
    match s.entry.id.as_str() {
        "depot-square-hotel" => hotel::draw(s),
        "depot-square-apartments" => {
            homes::draw(s);
            lobby::draw(s);
        }
        "depot-square-depot" => depot::draw(s),
        _ => plaza::draw(s),
    }
}

/// Wall between two corners, on the right-hand side of the way from `a` to
/// `z`, and its length.
fn wall(a: [f32; 2], z: [f32; 2]) -> (Frame, f32) {
    let [a, z] = [a, z].map(Vec2::from);
    (Frame::wall(a.extend(0.0), z.extend(0.0)), a.distance(z))
}

fn ring(points: &[[f32; 2]]) -> Vec<Vec2> {
    points.iter().map(|p| Vec2::from(*p)).collect()
}
