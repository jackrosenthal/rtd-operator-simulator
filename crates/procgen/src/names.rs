//! Invented businesses.

use glam::Vec2;

use crate::kit::Rng;

const FIRST: &[&str] = &[
    "Magpie",
    "Larkspur",
    "Cottonwood",
    "Blue Spruce",
    "Sagebrush",
    "Timberline",
    "Tumbleweed",
    "Prairie Dog",
    "Red Rock",
    "Snowmelt",
    "Aspen Leaf",
    "Bighorn",
    "Chokecherry",
    "Switchback",
    "Yucca",
    "Gold Pan",
    "Juniper",
    "High Plains",
    "Silver Lode",
    "Kestrel",
    "Marmot",
    "Alpenglow",
    "Sunflower",
    "Pine Cone",
    "Coyote",
    "Bluebird",
    "Meadowlark",
    "Arroyo",
    "Paintbrush",
    "Granite",
];

/// Shops grouped by the kind of street they suit.
const TRENDY: &[&str] = &[
    "Coffee",
    "Taproom",
    "Kitchen",
    "Books",
    "Bakery",
    "Records",
    "Wine Bar",
    "Noodles",
    "Gallery",
    "Outfitters",
    "Pizza",
    "Cocktails",
    "Yoga",
    "Florist",
    "Creamery",
    "Deli",
    "Tacos",
];
const COLFAX: &[&str] = &[
    "Liquors",
    "Pawn",
    "Tattoo",
    "Barber Shop",
    "Tacos",
    "Laundry",
    "Used Books",
    "Donuts",
    "Pho",
    "Auto Parts",
    "Diner",
    "Lounge",
    "Smoke Shop",
    "Dispensary",
    "Thrift",
    "Records",
    "Check Cashing",
    "Guitars",
    "Beauty Supply",
    "Bar & Grill",
];
const STRIP: &[&str] = &[
    "Nails",
    "Cleaners",
    "Liquors",
    "Pizza",
    "Teriyaki",
    "Dental",
    "Karate",
    "Hair",
    "Vision",
    "Pet Supply",
    "Mattress",
    "Wireless",
    "Tax Service",
    "Bagels",
    "Burritos",
    "Fitness",
    "Tutoring",
];
const LARGE: &[&str] = &[
    "Grocery",
    "Home Center",
    "Furniture",
    "Sporting Goods",
    "Market",
    "Hardware",
    "Electronics",
];
const TRADES: &[&str] = &[
    "Supply Co.",
    "Logistics",
    "Fabrication",
    "Tile & Stone",
    "Plumbing",
    "Printing",
    "Cold Storage",
    "Auto Body",
    "Electric",
    "Moving & Storage",
    "Brewing Co.",
    "Roofing",
    "Restaurant Supply",
];
const FIRMS: &[&str] = &[
    "Financial",
    "Energy",
    "Partners",
    "Health",
    "Mutual",
    "Title",
    "Group",
    "Telecom",
    "Insurance",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trade {
    Trendy,
    Colfax,
    Strip,
    Large,
    Industrial,
    Firm,
}

fn kinds(trade: Trade) -> &'static [&'static str] {
    match trade {
        Trade::Trendy => TRENDY,
        Trade::Colfax => COLFAX,
        Trade::Strip => STRIP,
        Trade::Large => LARGE,
        Trade::Industrial => TRADES,
        Trade::Firm => FIRMS,
    }
}

/// A shop name, and the trade alone for smaller signs.
pub fn shop(rng: &mut Rng, trade: Trade) -> (String, &'static str) {
    let kind = rng.pick(kinds(trade));
    (format!("{} {kind}", rng.pick(FIRST)), kind)
}

/// Like [`shop`], for a shop at `at` in the world.  Shops of a trade keep about
/// a block apart.
pub fn shop_at(rng: &mut Rng, trade: Trade, at: Vec2) -> (String, &'static str) {
    const SHOP: f32 = 7.5;
    let block = (at / (SHOP * 20.0)).floor();
    let mut order = Rng::at(block.x, block.y);
    let place = (at / SHOP).floor().as_ivec2();
    // The steps share no factor with the length of any list.
    let step = order.pick(&[3, 9, 11, 13]);
    let i = step * (place.x + 6 * place.y) + order.below(100) as i32;
    let kinds = kinds(trade);
    let kind = kinds[i.rem_euclid(kinds.len() as i32) as usize];
    (format!("{} {kind}", rng.pick(FIRST)), kind)
}

pub fn motel(rng: &mut Rng) -> String {
    let kind = rng.pick(&["Motel", "Motor Lodge", "Motor Inn", "Court", "Inn"]);
    format!("{} {kind}", rng.pick(FIRST))
}

pub fn apartments(rng: &mut Rng) -> String {
    let kind = rng.pick(&["Arms", "Manor", "Terrace", "Court", "Place", "Towers"]);
    format!("The {} {kind}", rng.pick(FIRST))
}

/// Lines of business, which decide what hangs in the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Food,
    /// Bars, and everything lit by neon.
    Drink,
    /// Liquor, pawn, and check cashing: busy with posters.
    Corner,
    Personal,
    Goods,
}

pub fn line(kind: &str) -> Line {
    match kind {
        "Taproom" | "Wine Bar" | "Cocktails" | "Lounge" | "Bar & Grill" => Line::Drink,
        "Liquors" | "Pawn" | "Smoke Shop" | "Check Cashing" | "Laundry" | "Auto Parts"
        | "Wireless" | "Dispensary" => Line::Corner,
        "Coffee" | "Kitchen" | "Bakery" | "Noodles" | "Pizza" | "Creamery" | "Deli" | "Tacos"
        | "Donuts" | "Pho" | "Diner" | "Teriyaki" | "Bagels" | "Burritos" | "Grocery"
        | "Market" => Line::Food,
        "Yoga" | "Tattoo" | "Barber Shop" | "Nails" | "Cleaners" | "Dental" | "Karate" | "Hair"
        | "Vision" | "Tax Service" | "Fitness" | "Tutoring" => Line::Personal,
        _ => Line::Goods,
    }
}

/// One word for a tall, narrow sign.
pub fn blade(kind: &str) -> String {
    let word = match kind {
        "Liquors" => "LIQUOR",
        "Bar & Grill" | "Taproom" | "Wine Bar" | "Cocktails" => "BAR",
        "Check Cashing" => "CHECKS",
        "Auto Parts" => "PARTS",
        _ => kind.split(' ').next().unwrap_or(kind),
    };
    word.to_uppercase()
}
