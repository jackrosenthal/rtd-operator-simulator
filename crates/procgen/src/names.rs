//! Invented businesses.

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

/// A shop name, and the trade alone for smaller signs.
pub fn shop(rng: &mut Rng, trade: Trade) -> (String, &'static str) {
    let kind = rng.pick(match trade {
        Trade::Trendy => TRENDY,
        Trade::Colfax => COLFAX,
        Trade::Strip => STRIP,
        Trade::Large => LARGE,
        Trade::Industrial => TRADES,
        Trade::Firm => FIRMS,
    });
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
