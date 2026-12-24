use std::sync::LazyLock;

use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Local,
    Airport,
}

#[derive(Clone, Debug)]
pub struct Pass {
    pub label: String,
    pub cents: u32,
    /// Id in `fares.toml`, or `from>to` for an upgrade.
    pub product: String,
}

const LOCAL: [&str; 9] = [
    "3 3-hr",
    "D3 3-hr",
    "",
    "D Day",
    "DD Day",
    "",
    "Free Ride Coupon",
    "",
    "",
];
const AIRPORT: [&str; 9] = [
    "A Day",
    "3 -> A",
    "D -> A",
    "Free Ride Coupon",
    "",
    "",
    "",
    "",
    "",
];

/// The button which prints a product.
pub fn find(product: &str) -> Option<(Tab, usize)> {
    [Tab::Local, Tab::Airport].into_iter().find_map(|tab| {
        let cell = tab
            .passes()
            .iter()
            .position(|p| p.as_ref().is_some_and(|p| p.product == product))?;
        Some((tab, cell))
    })
}

impl Tab {
    /// Buttons of the 3 x 3 grid, row by row.
    pub fn passes(self) -> &'static [Option<Pass>] {
        static TABS: LazyLock<[Vec<Option<Pass>>; 2]> = LazyLock::new(|| {
            #[derive(Deserialize)]
            struct File {
                products: Vec<Product>,
                upgrades: Vec<Upgrade>,
            }
            #[derive(Deserialize)]
            struct Product {
                id: String,
                price_cents: u32,
                printer_button: Option<String>,
            }
            #[derive(Deserialize)]
            struct Upgrade {
                from: String,
                to: String,
                price_cents: u32,
                printer_button: String,
            }
            let file: File =
                rtd_core::assets::load("service/fares.toml").expect("shipped fares are valid");
            let products = file.products.into_iter().filter_map(|p| {
                Some(Pass {
                    label: p.printer_button?,
                    cents: p.price_cents,
                    product: p.id,
                })
            });
            let upgrades = file.upgrades.into_iter().map(|u| Pass {
                label: u.printer_button,
                cents: u.price_cents,
                product: format!("{}>{}", u.from, u.to),
            });
            let all: Vec<Pass> = products.chain(upgrades).collect();
            [LOCAL, AIRPORT].map(|tab| {
                tab.map(|label| all.iter().find(|p| p.label == label).cloned())
                    .to_vec()
            })
        });
        &TABS[self as usize]
    }
}
