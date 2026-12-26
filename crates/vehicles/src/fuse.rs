//! Fewer draw calls for parts that never move.

use std::collections::{BTreeMap, HashSet};

use glam::Affine3A;
use rtd_render::{MaterialId, MeshData};

use crate::animate::Input;
use crate::model::{Level, VehicleModel};
use crate::palette::Mat;

const GLASS: [Mat; 5] = [
    Mat::Glass,
    Mat::Windshield,
    Mat::ShadeBand,
    Mat::Clear,
    Mat::Lens,
];

/// Moves the meshes of fixed parts into the parts that carry them, and uses
/// fewer materials at the coarser levels.  Nodes keep their indexes and names.
///
/// Glass stays apart, since the renderer sorts panes by node.  At the far
/// level, doors and trucks count as fixed, so only the joint moves.
pub fn fuse(m: &mut VehicleModel) {
    let painted: HashSet<usize> = m.painted.iter().copied().collect();
    let mut apart = painted.clone();
    apart.extend(m.screens.iter().flat_map(|s| &s.also));
    apart.extend(m.screens.iter().map(|s| s.node));
    apart.extend(m.mirrors.iter().map(|x| x.node));
    apart.extend(
        (0..m.nodes.len())
            .filter(|&i| m.nodes[i].name.starts_with("lamp.") || glazed(&m.nodes[i].meshes)),
    );
    let mut moving: HashSet<usize> = m.drives.iter().map(|d| d.node).collect();
    moving.extend(m.controls.iter().map(|c| c.node));
    moving.extend(m.wipers.iter().map(|w| w.node));
    let mut jointed: HashSet<usize> = m
        .drives
        .iter()
        .filter(|d| d.input == Input::Articulation)
        .map(|d| d.node)
        .collect();
    // The sections change detail at different distances, so a stand-in for the
    // folds in one of them could leave half of the joint open.
    let bellows = (0..m.nodes.len()).filter(|&i| m.nodes[i].name.starts_with("bellows."));
    let bellows: Vec<usize> = bellows.collect();
    moving.extend(&bellows);
    jointed.extend(&bellows);

    let old: Vec<Vec<(Level, MeshData)>> = m
        .nodes
        .iter_mut()
        .map(|n| std::mem::take(&mut n.meshes))
        .collect();
    let rest: Vec<Affine3A> = (0..m.nodes.len()).map(|i| m.rest(i)).collect();
    for level in Level::ALL {
        let mut groups: BTreeMap<(usize, bool), Vec<usize>> = BTreeMap::new();
        for i in (0..old.len()).filter(|&i| !old[i].is_empty()) {
            let paint = painted.contains(&i);
            let at = if level == Level::Far {
                carrier(m, i, &jointed, &HashSet::new())
            } else if apart.contains(&i) {
                i
            } else {
                carrier(m, i, &moving, &apart)
            };
            groups.entry((at, paint)).or_default().push(i);
        }
        for ((at, paint), parts) in groups {
            let has = |i: usize| old[i].iter().find(|(l, _)| *l == level).map(|(_, m)| m);
            // Paint goes to a node which already takes the livery.
            let size = |i: &usize| has(*i).map_or(0, |m| m.indices.len());
            let Some(largest) = parts.iter().copied().max_by_key(size) else {
                continue;
            };
            if has(largest).is_none() {
                continue;
            }
            let target = if paint { largest } else { at };
            let mut whole = MeshData::new();
            for i in parts {
                // Seen from closer than the finest level, a part keeps that
                // level, except for stand-ins that only show from afar.
                let finest = old[i]
                    .first()
                    .filter(|(l, _)| *l > level && *l <= Level::Near)
                    .map(|(_, m)| m);
                if let Some(mesh) = has(i).or(finest) {
                    whole.append(mesh, rest[target].inverse() * rest[i]);
                }
            }
            for s in &mut whole.sections {
                s.material = plainer(s.material, level);
            }
            m.extend(target, level, whole);
        }
    }
}

/// Nearest node above `i`, or `i`, that moves or has a parent in `apart`.
fn carrier(
    m: &VehicleModel,
    mut i: usize,
    moving: &HashSet<usize>,
    apart: &HashSet<usize>,
) -> usize {
    while !moving.contains(&i)
        && let Some(p) = m.nodes[i].parent.filter(|p| !apart.contains(p))
    {
        i = p;
    }
    i
}

/// Stand-in for a material whose finish does not show at `level`.
fn plainer(id: MaterialId, level: Level) -> MaterialId {
    let is = |m: Mat| id.0 == m as u32;
    let mat = if level >= Level::Near && is(Mat::Rubber) || level >= Level::Mid && is(Mat::Matte) {
        Mat::Satin
    } else if level >= Level::Near && (is(Mat::Chrome) || is(Mat::Alloy)) {
        Mat::Steel
    } else {
        return id;
    };
    MaterialId(mat as u32)
}

fn glazed(meshes: &[(Level, MeshData)]) -> bool {
    meshes
        .iter()
        .flat_map(|(_, m)| &m.sections)
        .any(|s| GLASS.iter().any(|g| *g as u32 == s.material.0))
}
