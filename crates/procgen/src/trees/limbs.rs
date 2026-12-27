//! Trunks and branches, by the space colonization algorithm of Runions, Lane,
//! and Prusinkiewicz (2007): branches grow toward points that fill the crown,
//! and use up the points which they reach.

use std::f32::consts::TAU;

use glam::Vec3;

use super::{FLARE, Habit};
use crate::kit::Rng;

/// Where a twig with leaves or buds sits.
pub struct Anchor {
    pub at: Vec3,
    pub dir: Vec3,
    pub size: f32,
}

pub struct Limb {
    pub path: Vec<Vec3>,
    /// At each point of the path.
    pub radii: Vec<f32>,
}

pub struct Skeleton {
    pub limbs: Vec<Limb>,
    pub anchors: Vec<Anchor>,
    /// Center and radius of the crown.
    pub crown: (Vec3, Vec3),
}

struct Node {
    at: Vec3,
    dir: Vec3,
    parent: usize,
}

const POINTS: usize = 900;
/// Thickness of a branch over that of its children, by the pipe model.
const PIPES: f32 = 1.0 / 2.0;

pub fn skeleton(h: &Habit, r: &mut Rng) -> Skeleton {
    // Twigs reach past the branches, out to the crown's height and radius.
    let fringe = h.card * 0.6;
    let (height, radius) = (h.height - fringe, h.height * h.spread - fringe);
    let bottom = h.height * h.fork;
    // No crown is as round as the outline of its species.
    let [lean, squash] = [r.range(0.0, TAU), r.range(0.86, 1.0)];
    let lobes = [r.range(0.0, TAU), r.range(0.0, TAU)];
    let edge = |t: f32, a: f32| {
        let lobe = 1.0 + 0.14 * (2.0 * a + lobes[0]).sin() + 0.1 * (3.0 * a + lobes[1]).sin();
        (h.profile)(t) * radius * lobe * (1.0 - (1.0 - squash) * (a - lean).cos().abs())
    };
    let mut points: Vec<Vec3> = Vec::with_capacity(POINTS);
    while points.len() < POINTS {
        let (t, a, q) = (r.unit(), r.range(0.0, TAU), r.unit().sqrt());
        let out = edge(t, a);
        // Volume, not height, decides where the points lie, and few twigs live
        // in the shade near the trunk.
        if r.unit() * radius > out || q < 0.2 && r.chance(0.6) {
            continue;
        }
        let p = Vec3::new(a.cos(), a.sin(), 0.0) * out * q;
        points.push(p + Vec3::Z * (bottom + (height - bottom) * t));
    }

    let step = height * 0.026;
    let (reach, taken) = (height * 0.2, step * 1.6);
    let mut nodes = vec![Node {
        at: Vec3::ZERO,
        dir: Vec3::Z,
        parent: 0,
    }];
    let mut bend = Vec3::ZERO;
    while nodes[nodes.len() - 1].at.z < bottom {
        let n = nodes.len() - 1;
        bend = (bend + Vec3::new(r.range(-0.05, 0.05), r.range(-0.05, 0.05), 0.0)) * 0.8;
        let dir = (Vec3::Z + bend).normalize();
        nodes.push(Node {
            at: nodes[n].at + dir * step,
            dir,
            parent: n,
        });
    }
    // Leaves reach farther than the branches.
    let street = nodes[nodes.len() - 1].at.x + 0.2;
    let allowed = |p: Vec3| h.open.is_none_or(|up| p.x < street || p.z > h.height * up);
    points.retain(|p| allowed(*p));
    // Nearest node to each point, and the square of the distance.
    let mut nearest = vec![(0usize, f32::MAX); points.len()];
    let mut fresh = 0;
    for _ in 0..140 {
        for (p, best) in points.iter().zip(&mut nearest) {
            for (i, n) in nodes.iter().enumerate().skip(fresh) {
                let d = n.at.distance_squared(*p);
                if d < best.1 {
                    *best = (i, d);
                }
            }
        }
        fresh = nodes.len();
        let mut i = 0;
        while i < points.len() {
            if nearest[i].1 < taken * taken {
                points.swap_remove(i);
                nearest.swap_remove(i);
            } else {
                i += 1;
            }
        }
        if points.is_empty() {
            break;
        }
        let mut pull: Vec<(usize, Vec3)> = Vec::new();
        let mut slot = vec![usize::MAX; nodes.len()];
        for (p, (n, d)) in points.iter().zip(&nearest) {
            if *d > reach * reach && nodes.len() > 40 {
                continue;
            }
            if slot[*n] == usize::MAX {
                slot[*n] = pull.len();
                pull.push((*n, Vec3::ZERO));
            }
            pull[slot[*n]].1 += (*p - nodes[*n].at).normalize_or_zero();
        }
        for (n, sum) in pull {
            let wild = Vec3::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0));
            let dir =
                sum.normalize_or_zero() + nodes[n].dir * 1.5 + wild * 0.3 + Vec3::Z * h.rise * 0.45;
            // Shoots seek the light outside, and do not turn back to the trunk or
            // arch over.
            let out = nodes[n].at.with_z(0.0);
            let away = out.normalize_or_zero() * (out.length() / radius * 6.0).min(1.0);
            let mut dir = dir - away * dir.dot(away).min(0.0);
            if dir.z < 0.0 {
                dir.z *= 0.3;
            }
            let dir = dir.normalize_or(Vec3::Z);
            let at = nodes[n].at + dir * step;
            // Opposite points would pull a node back and forth.
            let crowded = nodes
                .iter()
                .any(|m| m.parent == n && m.at.distance(at) < step * 0.4);
            if !crowded && at.z > bottom * h.droop && allowed(at) {
                nodes.push(Node { at, dir, parent: n });
            }
        }
        if nodes.len() == fresh {
            break;
        }
    }
    trace(h, &nodes, bottom, r)
}

/// Joins the nodes into limbs, each of which follows the thickest child.
fn trace(h: &Habit, nodes: &[Node], bottom: f32, r: &mut Rng) -> Skeleton {
    let (height, radius) = (h.height, h.height * h.spread);
    let mut tips = vec![0u32; nodes.len()];
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for i in (1..nodes.len()).rev() {
        if children[i].is_empty() {
            tips[i] = 1;
        }
        let parent = nodes[i].parent;
        children[parent].push(i);
        tips[parent] += tips[i];
    }
    let girth = height * h.girth;
    let thick = |i: usize| girth * (tips[i] as f32 / tips[0] as f32).powf(PIPES);
    let mut limbs = Vec::new();
    let mut anchors = Vec::new();
    let mut starts = vec![(0usize, 0usize)];
    while let Some((from, first)) = starts.pop() {
        let mut limb = Limb {
            path: vec![nodes[from].at],
            radii: vec![thick(first)],
        };
        let mut i = first;
        loop {
            if i != from {
                limb.path.push(nodes[i].at);
                limb.radii.push(thick(i));
            }
            // Twigs line the outer branches.
            if tips[i] <= 3 && i != 0 {
                let side = nodes[i].dir.any_orthonormal_vector();
                let (sin, cos) = r.range(0.0, TAU).sin_cos();
                let side = side * cos + nodes[i].dir.cross(side) * sin;
                let end = children[i].is_empty();
                let out = if end { 0.12 } else { r.range(0.5, 1.0) };
                let mut dir = (nodes[i].dir + side * out).normalize();
                if h.open.is_some_and(|up| nodes[i].at.z < height * up) {
                    dir.x = -dir.x.abs();
                }
                anchors.push(Anchor {
                    at: nodes[i].at,
                    dir,
                    size: if end { 1.0 } else { r.range(0.6, 0.95) },
                });
            }
            let Some(&next) = children[i].iter().max_by_key(|&&c| tips[c]) else {
                break;
            };
            starts.extend(children[i].iter().filter(|&&c| c != next).map(|&c| (i, c)));
            i = next;
        }
        // The tip ends in a point, and roots flare.
        if let Some(last) = limb.radii.last_mut() {
            *last *= 0.5;
        }
        if first == 0 && limb.path.len() > 1 {
            let k = FLARE / limb.path[0].distance(limb.path[1]);
            if k < 0.7 {
                limb.path.insert(1, limb.path[0].lerp(limb.path[1], k));
                limb.radii.insert(1, limb.radii[0]);
            }
            limb.radii[0] *= 1.35;
        }
        if limb.path.len() > 1 {
            limbs.push(limb);
        }
    }
    let half = (height - bottom) / 2.0;
    Skeleton {
        limbs,
        anchors,
        crown: (
            Vec3::new(0.0, 0.0, bottom + half),
            Vec3::new(radius, radius, half),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::super::Species;
    use super::*;

    /// Measured trees are scaled by the ratio of their crown to `spread`.
    #[test]
    fn crowns_are_as_wide_as_their_species() {
        for s in Species::ALL.into_iter().filter(|s| !s.evergreen()) {
            let h = s.habit();
            let mut mean = 0.0;
            for seed in 0..6 {
                let k = skeleton(&h, &mut Rng::new(seed));
                let reach = |a: &Anchor| (a.at + a.dir * h.card * a.size * 0.8).truncate();
                // Average of the farthest reach in each of eight directions.
                let sides = (0..8).map(|i| {
                    let d = glam::Vec2::from_angle(i as f32 * TAU / 8.0);
                    k.anchors
                        .iter()
                        .map(|a| reach(a).dot(d))
                        .fold(0.0, f32::max)
                });
                mean += sides.sum::<f32>() / 48.0;
            }
            let ratio = mean / (h.height * h.spread);
            assert!((0.9..1.1).contains(&ratio), "{s:?}: {ratio}");
        }
    }
}
