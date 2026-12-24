//! The next turn, in the words of RTD's written directions where a page
//! matches the way.

use rtd_core::world::RoadGraph;
use rtd_schedule::directions::{Way, WrittenTurn};
use rtd_world::Turn;

use super::course::{Course, angle_between};

/// How far the course may pass from a written turn's intersection.
const NEAR: f64 = 35.0;
/// A mapped turn this close to a written one is the same turn.
const SAME: f64 = 70.0;

#[derive(Clone, Debug)]
pub struct Step {
    /// Meters along the leg.
    pub dist: f64,
    pub way: Way,
    /// Street turned onto, or empty.
    pub onto: String,
}

/// Every turn of a course.  Uses the list of `written` which fits best, and the
/// map for what the list leaves out.
pub fn along<'a>(
    course: &Course,
    roads: Option<&RoadGraph>,
    written: impl Iterator<Item = &'a [WrittenTurn]>,
) -> Vec<Step> {
    let mapped = mapped(course, roads);
    let mut steps = written
        .filter_map(|w| place(course, w))
        .max_by_key(Vec::len)
        .unwrap_or_default();
    for s in &mut steps {
        let turn = mapped.iter().find(|m| (m.dist - s.dist).abs() < SAME);
        match (turn.map(|m| m.way), s.way) {
            (Some(Way::Left), Way::Right | Way::BearRight) => s.way = Way::Left,
            (Some(Way::Right), Way::Left | Way::BearLeft) => s.way = Way::Right,
            _ => {}
        }
        s.dist = turn.map_or(s.dist, |m| m.dist);
    }
    for m in mapped {
        if steps.iter().all(|s| (s.dist - m.dist).abs() >= SAME) {
            steps.push(m);
        }
    }
    steps.sort_by(|a, b| a.dist.total_cmp(&b.dist));
    steps
}

/// The turns of a written list along the course, or `None` when under two
/// thirds lie there in order.
fn place(course: &Course, written: &[WrittenTurn]) -> Option<Vec<Step>> {
    let mut from = 0.0;
    let mut steps = Vec::new();
    let mut known = 0;
    for w in written.iter().filter(|w| !w.gone && !w.alternate) {
        let (Some(way), Some(p)) = (w.way(), w.place()) else {
            continue;
        };
        known += 1;
        let (dist, left) = course.path.project(p, from..course.length());
        if left.abs() > NEAR || course.at(dist).0.truncate().distance(p) > NEAR {
            continue;
        }
        from = dist;
        steps.push(Step {
            dist,
            way,
            onto: plain(&w.text).to_owned(),
        });
    }
    (steps.len() * 3 >= known * 2 && !steps.is_empty()).then_some(steps)
}

/// Leaves out marks such as `(R)` before a street's name.
fn plain(text: &str) -> &str {
    ["(R)", "(L)", "(C)"]
        .iter()
        .find_map(|mark| text.strip_prefix(mark))
        .unwrap_or(text)
        .trim()
}

fn mapped(course: &Course, roads: Option<&RoadGraph>) -> Vec<Step> {
    let name = |dist: f64| -> Option<String> {
        let roads = roads?;
        let edge = course.path.leg_at(dist)?.edge?;
        let name = roads.edges[edge as usize].name?;
        Some(roads.names[name as usize].clone())
    };
    let corners = course
        .path
        .controls
        .iter()
        .map(|c| (c.dist, c.exit, course.turn(c)));
    let circles = course.roundabouts.iter().map(|&(from, to)| {
        let across = angle_between(course.at(to + 8.0).1, course.at(from - 8.0).1);
        (from, to, Turn::from_angle(across))
    });
    let mut steps: Vec<Step> = corners
        .chain(circles)
        .filter_map(|(dist, exit, turn)| {
            let way = match turn {
                Turn::Left => Way::Left,
                Turn::Right => Way::Right,
                Turn::Through | Turn::UTurn => return None,
            };
            Some(Step {
                dist,
                way,
                onto: name(exit + 12.0).unwrap_or_default(),
            })
        })
        .collect();
    steps.sort_by(|a, b| a.dist.total_cmp(&b.dist));
    steps
}
