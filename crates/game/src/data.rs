//! The data packs, and work done on other threads.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use crossbeam_channel::{Receiver, TryRecvError, bounded};
use rtd_core::network::Network;
use rtd_core::ridership::Ridership;
use rtd_core::{files, pack};
use rtd_procgen::solids::solids;
use rtd_procgen::stations::Service;
use rtd_schedule::{Curated, Schedule};
use rtd_world::{StreamConfig, World};

use crate::{hop, shopper};

/// A value which another thread computes.
pub struct Pending<T>(Receiver<T>);

impl<T: Send + 'static> Pending<T> {
    pub fn spawn(work: impl FnOnce() -> T + Send + 'static) -> Self {
        let (tx, rx) = bounded(1);
        std::thread::spawn(move || {
            let _ = tx.send(work());
        });
        Self(rx)
    }

    /// `None` when the thread panicked.
    pub fn wait(self) -> Option<T> {
        self.0.recv().ok()
    }

    /// `Some(None)` when the thread panicked, or the value was already taken.
    pub fn poll(&self) -> Option<Option<T>> {
        match self.0.try_recv() {
            Ok(v) => Some(Some(v)),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(None),
        }
    }
}

/// Everything which menus need.
pub struct Catalog {
    pub dir: PathBuf,
    pub schedule: Arc<Schedule>,
    pub ridership: Option<Arc<Ridership>>,
}

impl Catalog {
    pub fn load(dir: &Path) -> Result<Self> {
        let mut net: Network = pack::load(&dir.join("pack/network.bin"))?;
        let mut curated = Curated::load()?;
        // The counts cover the trips of the pack.
        let mut ridership = rtd_passengers::demand::load(dir, &net);
        if let Err(e) = hop::join(dir, &mut net, ridership.as_mut()) {
            tracing::warn!("no HOP trips: {e:#}");
        }
        if let Err(e) = shopper::join(dir, &mut net, &mut curated) {
            tracing::warn!("no SeniorShopper trips: {e:#}");
        }
        Ok(Self {
            dir: dir.to_owned(),
            schedule: Schedule::new(net, curated),
            ridership: ridership.map(Arc::new),
        })
    }
}

/// The streets and tracks, or `None` when only the schedule was built: the
/// game then runs on bare ground.
pub fn load_world(dir: &Path) -> Option<World> {
    let load = || {
        let net: Network = pack::load(&dir.join("pack/network.bin"))?;
        let service = Service::new(&net);
        let config = StreamConfig {
            solids: Arc::new(move |tile, surface, builder| {
                solids(tile, surface, builder, &service)
            }),
            ..StreamConfig::default()
        };
        World::load(dir, config)
    };
    match load() {
        Ok(w) => Some(w),
        Err(e) => {
            tracing::warn!("no streets or tracks: {e:#}");
            None
        }
    }
}

/// Shown when the schedule cannot be read.
#[derive(Clone, Debug)]
pub struct Missing {
    pub dir: PathBuf,
    pub reason: String,
    /// Whether the packs exist, and only need rebuilding.
    pub outdated: bool,
}

impl Missing {
    pub fn new(dir: &Path, error: &anyhow::Error) -> Self {
        Self {
            dir: dir.to_owned(),
            reason: format!("{error:#}"),
            outdated: files::exists(&dir.join("pack/network.bin")),
        }
    }

    pub fn command(&self) -> &'static str {
        if self.outdated {
            "cargo run --release -p rtd-data -- build"
        } else {
            "cargo run --release -p rtd-data -- all"
        }
    }
}
