use glam::Vec3;
use rtd_core::world::{RailEdge, RailEdgeIx, RailGraph, RailKind};
use rustc_hash::FxHashSet;

/// Heights of the wire above the rail in meters, in the open and in a tunnel.
/// RTD's design criteria ask for 4.72 m and 4.95 m below structures.  The lowest
/// ceilings in the game leave less for light rail.
const LIGHT: [f32; 2] = [5.6, 4.5];
const COMMUTER: [f32; 2] = [6.5, 4.95];
/// The wire comes down over this distance before a tunnel.
const SLOPE: f32 = 90.0;

/// The overhead wire from which trains take power.
#[derive(Debug, Default)]
pub struct Overhead {
    tunnels: FxHashSet<u32>,
    pieces: Vec<[Vec3; 2]>,
}

impl Overhead {
    pub fn new(rails: &RailGraph) -> Self {
        let edge = |i: u32| &rails.edges[i as usize];
        let beside = |e: &RailEdge| {
            let ends = [e.from, e.to].map(|n| &rails.nodes[n.ix()].edges);
            let all = ends.into_iter().flatten().map(|o| o.0);
            all.filter(|&o| edge(o).electrified).collect::<Vec<_>>()
        };
        // The train between the airport's concourses, which never comes out into
        // the open, takes power from a rail.
        let mut tunnels: FxHashSet<u32> = FxHashSet::default();
        let mut next: Vec<u32> = (0..rails.edges.len() as u32)
            .filter(|&i| edge(i).electrified && !edge(i).tunnel)
            .collect();
        while let Some(i) = next.pop() {
            for o in beside(edge(i)) {
                if edge(o).tunnel && tunnels.insert(o) {
                    next.push(o);
                }
            }
        }
        let lines = tunnels.iter().flat_map(|&i| edge(i).points.windows(2));
        let pieces = lines.map(|w| [w[0].into(), w[1].into()]).collect();
        Self { tunnels, pieces }
    }

    /// Whether the wire runs through the tunnel which holds an edge.
    pub fn through(&self, e: RailEdgeIx) -> bool {
        self.tunnels.contains(&e.0)
    }

    /// How far the wire has come down over a point of the track, from 0 in the
    /// open to 1 in a tunnel.
    pub fn lowered(&self, p: Vec3) -> f32 {
        let far = self.pieces.iter().map(|[a, b]| {
            let d = *b - *a;
            let t = ((p - *a).dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0);
            let q = *a + d * t;
            // Another line may cross above the tunnel.
            match (q.z - p.z).abs() < 4.0 {
                true => q.truncate().distance(p.truncate()),
                false => SLOPE,
            }
        });
        let k = 1.0 - (far.fold(SLOPE, f32::min) / SLOPE);
        k * k * (3.0 - 2.0 * k)
    }

    /// Meters from the rail to the wire over a point of the track.
    pub fn height(&self, p: Vec3, kind: RailKind) -> f32 {
        let [open, tunnel] = match kind {
            RailKind::CommuterRail => COMMUTER,
            _ => LIGHT,
        };
        open + (tunnel - open) * self.lowered(p)
    }
}
