//! Builds and paints vehicle models on worker threads.

use std::sync::Arc;

use crossbeam_channel::{Receiver, Sender, unbounded};
use rtd_core::vehicle::VehicleSpec;
use rtd_render::{Mark, Uploader};
use rtd_vehicles::bus::Detail;
use rtd_vehicles::{Identity, Scheme, Uploaded, VehicleModel};
use rustc_hash::FxHashMap;

use crate::sim::cabin::{self, variant};

/// Width of a livery in pixels, for the player's vehicle and for others.
const PAINT: [u32; 2] = [4096, 1024];

/// Whether the type has a livery to wear.
pub fn modeled(spec: &VehicleSpec) -> bool {
    Scheme::of(&spec.id, &Identity::first(spec)).is_some()
}

/// A vehicle type in the livery of one or more vehicles.
pub struct Product {
    pub model: Arc<VehicleModel>,
    pub uploaded: Uploaded,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    spec: String,
    player: bool,
    number: u32,
    livery: Option<String>,
}

struct Order {
    key: Key,
    spec: VehicleSpec,
    who: Identity,
    snow_cover: f32,
}

enum Task {
    Build(Box<Order>),
    /// Frees what nobody uses.
    Sweep,
}

/// A product, and the moment when the graphics card has every part.
type Parcel = (Arc<Product>, Mark);

struct Entry {
    /// `None` while a worker builds.
    parcel: Option<Parcel>,
    /// When somebody last asked for the vehicle.
    asked: u64,
}

pub struct Shop {
    /// For the player's vehicle, and for the others.
    benches: [Sender<Task>; 2],
    finished: Receiver<(Key, Parcel)>,
    shelf: FxHashMap<Key, Entry>,
    /// Counts what `get` was asked.
    clock: u64,
    up: Uploader,
}

fn bench(player: bool) -> usize {
    usize::from(!player)
}

fn work(up: &Uploader, inbox: Receiver<Task>, out: &Sender<(Key, Parcel)>) {
    let mut bench = Bench::default();
    for task in inbox {
        match task {
            Task::Build(o) => {
                let product = bench.build(up, &o);
                product
                    .uploaded
                    .prepare(&product.model, &o.who, o.snow_cover);
                if out.send((o.key, (product, up.mark()))).is_err() {
                    return;
                }
            }
            Task::Sweep => bench.sweep(),
        }
    }
}

impl Shop {
    pub fn new(up: &Uploader) -> Self {
        let (out, finished) = unbounded();
        let benches = std::array::from_fn(|_| {
            let (tasks, inbox) = unbounded();
            let (up, out) = (up.clone(), out.clone());
            std::thread::spawn(move || work(&up, inbox, &out));
            tasks
        });
        Self {
            benches,
            finished,
            shelf: FxHashMap::default(),
            clock: 0,
            up: up.clone(),
        }
    }

    /// The vehicle, once the graphics card has every part.  `livery` is the id
    /// of the one to wear; without one, the number decides.
    pub fn get(
        &mut self,
        spec: &VehicleSpec,
        player: bool,
        who: &Identity,
        livery: Option<&str>,
        snow_cover: f32,
    ) -> Option<Arc<Product>> {
        self.collect();
        self.clock += 1;
        let key = Key {
            spec: spec.id.clone(),
            player,
            number: who.number,
            livery: livery.map(str::to_owned),
        };
        if let Some(entry) = self.shelf.get_mut(&key) {
            entry.asked = self.clock;
            let (product, mark) = entry.parcel.as_ref()?;
            return self.up.reached(*mark).then(|| product.clone());
        }
        let order = Order {
            key: key.clone(),
            spec: spec.clone(),
            who: who.clone(),
            snow_cover,
        };
        let entry = Entry {
            parcel: None,
            asked: self.clock,
        };
        self.shelf.insert(key, entry);
        let _ = self.benches[bench(player)].send(Task::Build(Box::new(order)));
        None
    }

    /// Whether somebody ordered the vehicle before.
    pub fn knows(
        &self,
        spec: &VehicleSpec,
        player: bool,
        who: &Identity,
        livery: Option<&str>,
    ) -> bool {
        self.shelf.contains_key(&Key {
            spec: spec.id.clone(),
            player,
            number: who.number,
            livery: livery.map(str::to_owned),
        })
    }

    fn put(&mut self, key: Key, parcel: Parcel) {
        if let Some(entry) = self.shelf.get_mut(&key) {
            entry.parcel = Some(parcel);
        }
    }

    fn collect(&mut self) {
        while let Ok((key, parcel)) = self.finished.try_recv() {
            self.put(key, parcel);
        }
    }

    /// Whether an order is still in the works.
    pub fn busy(&mut self) -> bool {
        self.collect();
        self.shelf.values().any(|e| e.parcel.is_none())
    }

    /// Whether the worker for the player's vehicle, or for the others, has
    /// orders.
    pub fn building(&mut self, player: bool) -> bool {
        self.collect();
        let mut all = self.shelf.iter();
        all.any(|(k, e)| k.player == player && e.parcel.is_none())
    }

    /// Waits for everything ordered so far.
    pub fn finish(&mut self) {
        while self.busy() {
            let Ok((key, parcel)) = self.finished.recv() else {
                return;
            };
            self.put(key, parcel);
        }
    }

    /// Frees vehicles which are not in a scene, except for the ones which
    /// somebody asked for last: so many of the player's, and of the others.
    pub fn tidy(&mut self, keep: [usize; 2]) {
        self.collect();
        // The bench holds each product too.
        let mut held: FxHashMap<*const Product, (usize, u64)> = FxHashMap::default();
        for e in self.shelf.values() {
            if let Some((p, _)) = &e.parcel {
                let h = held.entry(Arc::as_ptr(p)).or_insert((1, 0));
                *h = (h.0 + 1, h.1.max(e.asked));
            }
        }
        for player in [true, false] {
            let mut idle: Vec<(u64, *const Product)> = self
                .shelf
                .iter()
                .filter(|(k, _)| k.player == player)
                .filter_map(|(_, e)| {
                    let (p, _) = e.parcel.as_ref()?;
                    let (count, asked) = held[&Arc::as_ptr(p)];
                    (Arc::strong_count(p) <= count).then_some((asked, Arc::as_ptr(p)))
                })
                .collect();
            idle.sort_unstable_by(|a, b| b.cmp(a));
            idle.dedup();
            let Some(old) = idle.get(keep[bench(player)]..).filter(|o| !o.is_empty()) else {
                continue;
            };
            self.shelf.retain(|_, e| {
                let p = e.parcel.as_ref().map(|(p, _)| Arc::as_ptr(p));
                p.is_none_or(|p| old.iter().all(|o| o.1 != p))
            });
            let _ = self.benches[bench(player)].send(Task::Sweep);
        }
    }
}

type Plain = (Arc<VehicleModel>, Arc<Uploaded>);
/// Type, variant, and whether the player drives.
type Kind = (String, u32, bool);

/// What a worker keeps: bare types, and the liveries painted so far.
#[derive(Default)]
struct Bench {
    plain: FxHashMap<Kind, Plain>,
    painted: Vec<(Kind, Scheme, Arc<Product>)>,
}

impl Bench {
    fn sweep(&mut self) {
        self.painted.retain(|(.., p)| Arc::strong_count(p) > 1);
        let painted = &self.painted;
        self.plain
            .retain(|kind, _| painted.iter().any(|(k, ..)| k == kind));
    }

    fn build(&mut self, up: &Uploader, o: &Order) -> Arc<Product> {
        let chosen = o.key.livery.as_ref();
        let scheme = chosen
            .and_then(|l| Scheme::named(&o.spec.id, l, &o.who))
            .or_else(|| Scheme::of(&o.spec.id, &o.who));
        let player = o.key.player;
        let kind = (o.spec.id.clone(), variant(&o.spec, o.who.number), player);
        let known = self
            .painted
            .iter()
            .find(|(k, s, _)| *k == kind && Some(s) == scheme.as_ref());
        if let Some((.., product)) = known {
            return product.clone();
        }
        let (model, bare) = self.plain.entry(kind.clone()).or_insert_with(|| {
            let model = if player {
                cabin::model(&o.spec, o.who.number)
            } else {
                Arc::new(rtd_vehicles::build(&o.spec, o.who.number, Detail::Traffic))
            };
            let uploaded = Uploaded::new(&model, up);
            (model, Arc::new(uploaded))
        });
        let width = if player { PAINT[0] } else { PAINT[1] };
        let paint = scheme.clone().unwrap_or_else(|| {
            Scheme::of(&o.spec.id, &Identity::first(&o.spec)).expect("a type has a livery")
        });
        let product = Arc::new(Product {
            model: model.clone(),
            uploaded: bare.dress(model, up, paint, width),
        });
        if let Some(s) = scheme {
            self.painted.push((kind, s, product.clone()));
        }
        product
    }
}
