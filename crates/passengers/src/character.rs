//! Route character: how a route's riders differ from the system average.
//!
//! `assets/passengers/route_character.toml` holds one `[[route]]` table per
//! route.  Every field except `route` is optional:
//!
//! ```toml
//! [[route]]
//! route = "15"                # public name, as in `Route::short_name`
//! confidence = "inferred"     # confirmed, inferred, or assumed
//! source = "docs/research/route-culture.md"
//! regulars = 1.3              # multipliers of the system average
//! chattiness = 1.2
//! crowd_noise = 1.1
//! [route.purposes]            # multipliers by `Purpose`, in kebab case
//! night-shift = 1.8
//! [route.languages]           # share of riders most at ease in a language
//! spanish = 0.22
//! [[route.remarks]]           # thoughts about places along the way
//! text = "The Tattered Cover used to be right there."
//! near = "Colfax Ave & Elizabeth St"   # substring of a stop name
//! ```

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::person::{Language, Purpose};

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Characters {
    #[serde(default, rename = "route")]
    pub routes: Vec<RouteCharacter>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RouteCharacter {
    pub route: String,
    #[serde(default)]
    pub confidence: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default = "one")]
    pub regulars: f32,
    #[serde(default = "one")]
    pub chattiness: f32,
    #[serde(default = "one")]
    pub crowd_noise: f32,
    #[serde(default)]
    pub purposes: BTreeMap<Purpose, f32>,
    #[serde(default)]
    pub languages: BTreeMap<Language, f32>,
    #[serde(default)]
    pub remarks: Vec<Remark>,
}

/// A thought in a rider's voice about something along the route.
#[derive(Clone, Debug, Deserialize)]
pub struct Remark {
    pub text: String,
    /// Think this only near stops whose names contain the text.
    #[serde(default)]
    pub near: Option<String>,
}

fn one() -> f32 {
    1.0
}

impl Characters {
    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    pub fn route(&self, name: &str) -> Option<&RouteCharacter> {
        self.routes.iter().find(|r| r.route == name)
    }
}
