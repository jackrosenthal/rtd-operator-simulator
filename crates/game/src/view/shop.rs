//! Builds and paints vehicle models on a worker thread.

use std::sync::Arc;

use crossbeam_channel::{Receiver, Sender, unbounded};
use rtd_core::vehicle::VehicleSpec;
use rtd_render::Uploader;
use rtd_vehicles::bus::{self, Detail};
use rtd_vehicles::{Identity, Scheme, Uploaded, VehicleModel};
use rustc_hash::FxHashMap;

/// Width of a livery in pixels, for the player's vehicle and for others.
const PAINT: [u32; 2] = [4096, 1024];

/// Whether [`bus::build`] knows the type.
pub fn modeled(spec: &VehicleSpec) -> bool {
    ["gillig", "mci", "newflyer"]
        .iter()
        .any(|maker| spec.id.starts_with(maker))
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
}

struct Order {
    key: Key,
    spec: VehicleSpec,
    who: Identity,
}

pub struct Shop {
    orders: Sender<Order>,
    finished: Receiver<(Key, Arc<Product>)>,
    /// `None` while the worker builds.
    shelf: FxHashMap<Key, Option<Arc<Product>>>,
}

impl Shop {
    pub fn new(up: &Uploader) -> Self {
        let (orders, inbox) = unbounded::<Order>();
        let (out, finished) = unbounded();
        let up = up.clone();
        std::thread::spawn(move || {
            let mut bench = Bench::default();
            for o in inbox {
                let product = bench.build(&up, &o);
                if out.send((o.key, product)).is_err() {
                    return;
                }
            }
        });
        Self {
            orders,
            finished,
            shelf: FxHashMap::default(),
        }
    }

    /// The vehicle, once built.
    pub fn get(
        &mut self,
        spec: &VehicleSpec,
        player: bool,
        who: &Identity,
    ) -> Option<Arc<Product>> {
        for (key, product) in self.finished.try_iter() {
            self.shelf.insert(key, Some(product));
        }
        let key = Key {
            spec: spec.id.clone(),
            player,
            number: who.number,
        };
        if let Some(product) = self.shelf.get(&key) {
            return product.clone();
        }
        let order = Order {
            key: key.clone(),
            spec: spec.clone(),
            who: who.clone(),
        };
        self.shelf.insert(key, None);
        let _ = self.orders.send(order);
        None
    }

    /// Waits for everything ordered so far.
    pub fn finish(&mut self) {
        while self.shelf.values().any(Option::is_none) {
            let Ok((key, product)) = self.finished.recv() else {
                return;
            };
            self.shelf.insert(key, Some(product));
        }
    }
}

type Plain = (Arc<VehicleModel>, Arc<Uploaded>);

/// What the worker keeps: bare types, and the liveries painted so far.
#[derive(Default)]
struct Bench {
    plain: FxHashMap<(String, bool), Plain>,
    painted: Vec<(String, bool, Scheme, Arc<Product>)>,
}

impl Bench {
    fn build(&mut self, up: &Uploader, o: &Order) -> Arc<Product> {
        let scheme = Scheme::of(&o.spec.id, &o.who);
        let player = o.key.player;
        let known = self
            .painted
            .iter()
            .find(|(id, p, s, _)| *id == o.spec.id && *p == player && Some(s) == scheme.as_ref());
        if let Some((.., product)) = known {
            return product.clone();
        }
        let (model, bare) = self
            .plain
            .entry((o.spec.id.clone(), player))
            .or_insert_with(|| {
                let detail = if player {
                    Detail::Player
                } else {
                    Detail::Traffic
                };
                let model = bus::build(&o.spec, detail);
                let uploaded = Uploaded::new(&model, up);
                (Arc::new(model), Arc::new(uploaded))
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
            let entry = (o.spec.id.clone(), player, s, product.clone());
            self.painted.push(entry);
        }
        product
    }
}
