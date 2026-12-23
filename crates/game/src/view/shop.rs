//! Builds and paints vehicle models on a worker thread.

use std::sync::Arc;

use crossbeam_channel::{Receiver, Sender, unbounded};
use rtd_core::vehicle::VehicleSpec;
use rtd_render::Uploader;
use rtd_vehicles::bus::Detail;
use rtd_vehicles::{Identity, Scheme, Uploaded, VehicleModel, rail};
use rustc_hash::FxHashMap;

/// Width of a livery in pixels, for the player's vehicle and for others.
const PAINT: [u32; 2] = [4096, 1024];

/// Whether the type has a livery to wear.
pub fn modeled(spec: &VehicleSpec) -> bool {
    Scheme::of(&spec.id, &Identity::first(spec)).is_some()
}

/// Selects among the models of a type.
fn variant(spec: &VehicleSpec, number: u32) -> u32 {
    if crate::sim::is_rail(spec.class) {
        rail::variant(spec, number)
    } else {
        0
    }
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

    /// The vehicle, once built.  `livery` names a retired one to wear.
    pub fn get(
        &mut self,
        spec: &VehicleSpec,
        player: bool,
        who: &Identity,
        livery: Option<&str>,
    ) -> Option<Arc<Product>> {
        for (key, product) in self.finished.try_iter() {
            self.shelf.insert(key, Some(product));
        }
        let key = Key {
            spec: spec.id.clone(),
            player,
            number: who.number,
            livery: livery.map(str::to_owned),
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
/// Type, variant, and whether the player drives.
type Kind = (String, u32, bool);

/// What the worker keeps: bare types, and the liveries painted so far.
#[derive(Default)]
struct Bench {
    plain: FxHashMap<Kind, Plain>,
    painted: Vec<(Kind, Scheme, Arc<Product>)>,
}

impl Bench {
    fn build(&mut self, up: &Uploader, o: &Order) -> Arc<Product> {
        let retired = o.key.livery.as_ref();
        let scheme = retired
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
            let detail = if player {
                Detail::Player
            } else {
                Detail::Traffic
            };
            let model = rtd_vehicles::build(&o.spec, o.who.number, detail);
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
            self.painted.push((kind, s, product.clone()));
        }
        product
    }
}
