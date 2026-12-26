//! Builds and paints vehicle models on a worker thread.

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

/// A product, and the moment when the graphics card has every part.
type Parcel = (Arc<Product>, Mark);

pub struct Shop {
    orders: Sender<Order>,
    finished: Receiver<(Key, Parcel)>,
    /// `None` while the worker builds.
    shelf: FxHashMap<Key, Option<Parcel>>,
    up: Uploader,
}

impl Shop {
    pub fn new(up: &Uploader) -> Self {
        let (orders, inbox) = unbounded::<Order>();
        let (out, finished) = unbounded();
        let to = up.clone();
        std::thread::spawn(move || {
            let mut bench = Bench::default();
            for o in inbox {
                let product = bench.build(&to, &o);
                product
                    .uploaded
                    .prepare(&product.model, &to, &o.who, o.snow_cover);
                if out.send((o.key, (product, to.mark()))).is_err() {
                    return;
                }
            }
        });
        Self {
            orders,
            finished,
            shelf: FxHashMap::default(),
            up: up.clone(),
        }
    }

    /// The vehicle, once the graphics card has every part.  `livery` names a
    /// retired one to wear.
    pub fn get(
        &mut self,
        spec: &VehicleSpec,
        player: bool,
        who: &Identity,
        livery: Option<&str>,
        snow_cover: f32,
    ) -> Option<Arc<Product>> {
        self.collect();
        let key = Key {
            spec: spec.id.clone(),
            player,
            number: who.number,
            livery: livery.map(str::to_owned),
        };
        if let Some(parcel) = self.shelf.get(&key) {
            let (product, mark) = parcel.as_ref()?;
            return self.up.reached(*mark).then(|| product.clone());
        }
        let order = Order {
            key: key.clone(),
            spec: spec.clone(),
            who: who.clone(),
            snow_cover,
        };
        self.shelf.insert(key, None);
        let _ = self.orders.send(order);
        None
    }

    fn collect(&mut self) {
        for (key, parcel) in self.finished.try_iter() {
            self.shelf.insert(key, Some(parcel));
        }
    }

    /// Whether an order is still in the works.
    pub fn busy(&mut self) -> bool {
        self.collect();
        self.shelf.values().any(Option::is_none)
    }

    /// Waits for everything ordered so far.
    pub fn finish(&mut self) {
        while self.busy() {
            let Ok((key, parcel)) = self.finished.recv() else {
                return;
            };
            self.shelf.insert(key, Some(parcel));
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
