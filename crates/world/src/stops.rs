use glam::DVec2;
use rstar::primitives::GeomWithData;
use rstar::{PointDistance, RTree};
use rtd_core::network::{Stop, StopIx};

/// Finds stops by position.
pub struct StopIndex(RTree<GeomWithData<[f64; 2], StopIx>>);

impl StopIndex {
    /// Leaves out stations, whose gates and platforms are stops themselves.
    pub fn new(stops: &[Stop]) -> Self {
        let points = (0u32..)
            .zip(stops)
            .filter(|(_, s)| !s.is_station)
            .map(|(i, s)| GeomWithData::new([s.pos[0] as f64, s.pos[1] as f64], StopIx(i)))
            .collect();
        Self(RTree::bulk_load(points))
    }

    /// Stops within `radius` meters and their distances, in no order.
    pub fn near(&self, p: DVec2, radius: f64) -> impl Iterator<Item = (StopIx, f64)> + '_ {
        let p = p.to_array();
        self.0
            .locate_within_distance(p, radius * radius)
            .map(move |s| (s.data, s.distance_2(&p).sqrt()))
    }
}
