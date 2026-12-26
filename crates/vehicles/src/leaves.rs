//! One skinned mesh for doors, wheels, and the folds of bellows, with a bone
//! for each, in place of a draw for each.

use std::collections::HashMap;

use glam::Affine3A;
use rtd_render::{MeshData, Skin};

use crate::animate::Input;
use crate::model::{Level, VehicleModel, take};
use crate::palette::Mat;

/// Moving parts which share meshes.
#[derive(Clone, Debug)]
pub struct Leaves {
    /// Node whose motion each bone follows.
    pub bones: Vec<usize>,
    /// Nodes that hold the shared meshes, at the origin of the body.
    pub nodes: Vec<usize>,
}

/// Paint, which takes the livery; the rest of the parts, with the glass on
/// the left; and the glass on the right.  The renderer sorts panes
/// by node.
const NAMES: [&str; 3] = ["leaves.paint", "leaves.left", "leaves.right"];

/// Joins the folds of bellows, and the parts which an input in `moved` works.
pub(crate) fn join(m: &mut VehicleModel, moved: impl Fn(&Input) -> bool) {
    let mut bones: Vec<usize> = Vec::new();
    for i in 0..m.nodes.len() {
        let parent = m.nodes[i].parent;
        let fold = m.nodes[i].name.starts_with("bellows.");
        let moves = |d: &crate::animate::Drive| d.node == i && moved(&d.input);
        // The brightness of lamps and displays changes one by one.
        let lit = m.nodes[i].name.starts_with("lamp.")
            || m.screens.iter().any(|s| s.node == i || s.also.contains(&i));
        let part = fold || m.drives.iter().any(moves);
        if !lit && (part || parent.is_some_and(|p| bones.contains(&p))) {
            bones.push(i);
        }
    }
    bones.retain(|&i| !m.nodes[i].meshes.is_empty());
    if bones.is_empty() || bones.len() > usize::from(u8::MAX) {
        return;
    }
    let nodes = NAMES.map(|n| m.node(n, None, Affine3A::IDENTITY));
    for &level in &Level::ALL {
        let mut whole = [(); 3].map(|()| (MeshData::new(), Skin::default()));
        for (bone, &i) in bones.iter().enumerate() {
            let rest = m.rest(i);
            let painted = m.painted.contains(&i);
            let Some(at) = m.nodes[i].meshes.iter().position(|(l, _)| *l == level) else {
                continue;
            };
            let (_, mesh) = m.nodes[i].meshes.swap_remove(at);
            let glass = |s: &rtd_render::Section| s.material.0 == Mat::Glass as u32;
            for panes in [false, true] {
                let mut part = MeshData::new();
                let mut at = HashMap::new();
                for s in mesh.sections.iter().filter(|s| glass(s) == panes) {
                    let range = s.indices.start as usize..s.indices.end as usize;
                    take(&mut part, &mut at, &mesh, s.material, &mesh.indices[range]);
                }
                if part.is_empty() {
                    continue;
                }
                let right = panes && rest.translation.y < 0.0;
                let k = if painted { 0 } else { 1 + usize::from(right) };
                let (out, skin) = &mut whole[k];
                out.append(&part, rest);
                let count = out.positions.len();
                skin.joints.resize(count, [bone as u8, 0, 0, 0]);
                skin.weights.resize(count, [255, 0, 0, 0]);
            }
        }
        for (&node, (mesh, skin)) in nodes.iter().zip(whole) {
            if !mesh.is_empty() {
                m.extend(node, level, mesh);
                if let Some((_, mesh)) = m.nodes[node].meshes.last_mut() {
                    mesh.skin = Some(skin);
                }
            }
        }
    }
    m.painted.retain(|i| !bones.contains(i));
    if !m.nodes[nodes[0]].meshes.is_empty() {
        m.painted.push(nodes[0]);
    }
    m.leaves = Some(Leaves {
        bones,
        nodes: nodes.to_vec(),
    });
}
