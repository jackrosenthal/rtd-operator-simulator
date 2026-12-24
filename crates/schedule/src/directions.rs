//! Written directions from RTD's operator website: turns, garage routings,
//! notices tied to places, and restrooms.

use std::collections::BTreeSet;

use anyhow::Result;
use glam::DVec2;
use rtd_core::{assets, geo};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Way {
    Left,
    Right,
    Straight,
    BearLeft,
    BearRight,
}

#[derive(Clone, Debug, Deserialize)]
pub struct WrittenTurn {
    turn: Option<Way>,
    /// The website's words, usually the street turned onto.
    #[serde(default)]
    pub text: String,
    pub street: Option<String>,
    /// Latitude and longitude.
    at: Option<[f64; 2]>,
    /// Compass degrees.
    approach: Option<f64>,
    /// Where the website names the wrong side.
    path_turn: Option<Way>,
    #[serde(default)]
    pub gone: bool,
    #[serde(default)]
    pub alternate: bool,
}

impl WrittenTurn {
    /// `None` for a remark, e.g., "To assigned gate".
    pub fn way(&self) -> Option<Way> {
        self.path_turn.or(self.turn)
    }

    /// Middle of the intersection.
    pub fn place(&self) -> Option<DVec2> {
        self.at.map(|[lat, lon]| geo::project(lat, lon))
    }

    /// Direction of the bus before the turn, in radians counterclockwise from
    /// east.
    pub fn heading(&self) -> Option<f64> {
        self.approach.map(|a| (90.0 - a).to_radians())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct DirectedRoute {
    /// Public name, e.g., `15`.
    pub id: String,
    #[serde(default)]
    pub pattern: Vec<DirectedPattern>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DirectedPattern {
    #[serde(default)]
    pub turns: Vec<WrittenTurn>,
}

/// A way between a garage and a terminal.
#[derive(Clone, Debug, Deserialize)]
pub struct Routing {
    /// Id of the garage in `divisions.toml`.
    pub garage: String,
    pub kind: RoutingKind,
    /// The far end of a pull-out, or of a pull-in.
    #[serde(alias = "from")]
    pub to: String,
    #[serde(default)]
    pub routes: Vec<String>,
    #[serde(default)]
    pub turns: Vec<WrittenTurn>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RoutingKind {
    PullOut,
    PullIn,
}

/// A remark which binds the operator at a place.
#[derive(Clone, Debug, Deserialize)]
pub struct PlaceNotice {
    pub id: String,
    /// E.g., `speed` or `railroad`.
    pub kind: String,
    #[serde(default)]
    pub routes: Vec<String>,
    from: Option<[f64; 2]>,
    to: Option<[f64; 2]>,
    at: Option<[f64; 2]>,
    pub limit_mph: Option<f32>,
    pub text: String,
}

impl PlaceNotice {
    /// Ends of the stretch, or the point twice.
    pub fn span(&self) -> Option<[DVec2; 2]> {
        let place = |p: [f64; 2]| geo::project(p[0], p[1]);
        let from = self.from.or(self.at)?;
        Some([place(from), place(self.to.unwrap_or(from))])
    }
}

/// A restroom open to operators.
#[derive(Clone, Debug, Deserialize)]
pub struct Restroom {
    pub name: String,
    /// Name in the timetable, where that differs.
    pub stop: Option<String>,
    /// E.g., `24 hours` or `08:00-16:30`.
    pub hours: Option<String>,
    pub note: Option<String>,
    #[serde(default)]
    pub routes: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SignCode {
    /// Four characters, typed after DEST A.
    pub code: String,
    pub text: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CodedRoute {
    pub id: String,
    #[serde(default)]
    pub signs: Vec<SignCode>,
}

#[derive(Default)]
pub struct Directions {
    pub routes: Vec<DirectedRoute>,
    pub notices: Vec<PlaceNotice>,
    pub routings: Vec<Routing>,
    pub restrooms: Vec<Restroom>,
    pub codes: Vec<CodedRoute>,
}

impl Directions {
    /// Reads whichever files exist.
    pub(crate) fn load() -> Result<Self> {
        #[derive(Default, Deserialize)]
        struct Routes {
            #[serde(default)]
            route: Vec<DirectedRoute>,
            #[serde(default)]
            notice: Vec<PlaceNotice>,
        }
        #[derive(Default, Deserialize)]
        struct Routings {
            #[serde(default)]
            routing: Vec<Routing>,
        }
        #[derive(Default, Deserialize)]
        struct Places {
            #[serde(default)]
            restrooms: Vec<Restroom>,
        }
        #[derive(Default, Deserialize)]
        struct Codes {
            #[serde(default)]
            route: Vec<CodedRoute>,
        }
        fn read<T: Default + serde::de::DeserializeOwned>(name: &str) -> Result<T> {
            if assets::exists(name) {
                assets::load(name)
            } else {
                Ok(T::default())
            }
        }
        let routes: Routes = read("service/route_directions.toml")?;
        let routings: Routings = read("service/garage_routings.toml")?;
        let places: Places = read("service/operator_places.toml")?;
        let codes: Codes = read("service/sign_codes.toml")?;
        Ok(Self {
            routes: routes.route,
            notices: routes.notice,
            routings: routings.routing,
            restrooms: places.restrooms,
            codes: codes.route,
        })
    }

    pub fn patterns(&self, route: &str) -> &[DirectedPattern] {
        let found = self.routes.iter().find(|r| r.id == route);
        found.map_or(&[], |r| &r.pattern)
    }

    pub fn routings(&self, garage: &str, kind: RoutingKind, route: &str) -> Vec<&Routing> {
        let fits = |r: &&Routing| {
            r.garage == garage && r.kind == kind && r.routes.iter().any(|x| x == route)
        };
        self.routings.iter().filter(fits).collect()
    }

    pub fn notices<'a>(&'a self, route: &'a str) -> impl Iterator<Item = &'a PlaceNotice> {
        self.notices
            .iter()
            .filter(move |n| n.routes.iter().any(|r| r == route))
    }

    /// The restroom for a layover at `stop`, by the words which the names
    /// share.
    pub fn restroom(&self, route: &str, stop: &str) -> Option<&Restroom> {
        let words = |name: &str| {
            let name = name.split('(').next().unwrap_or(name);
            sign_words(route, name).0
        };
        let here = words(stop);
        self.restrooms
            .iter()
            .filter(|r| r.routes.iter().any(|x| x == route))
            .map(|r| (words(r.stop.as_ref().unwrap_or(&r.name)), r))
            .filter_map(|(w, r)| {
                let shared = w.intersection(&here).count();
                (shared * 2 > w.len()).then_some((shared, r))
            })
            .max_by_key(|x| x.0)
            .map(|x| x.1)
    }

    /// The code which shows a headsign of a route.  A route with one sign shows
    /// the sign on every trip.  `None` when several signs fit as well.
    pub fn sign_code(&self, route: &str, headsign: &str) -> Option<&SignCode> {
        if let [only] = self.signs(route) {
            return Some(only);
        }
        let (main, via) = sign_words(route, headsign);
        let fits: Vec<(bool, &SignCode)> = self
            .signs(route)
            .iter()
            .filter_map(|s| {
                let (m, v) = sign_words(route, &s.text);
                (m == main && (v.is_subset(&via) || via.is_subset(&v))).then_some((v == via, s))
            })
            .collect();
        let exact = fits.iter().any(|f| f.0);
        let mut best = fits.iter().filter(|f| f.0 == exact).map(|f| f.1);
        let first = best.next()?;
        best.all(|s| s.code == first.code).then_some(first)
    }

    pub fn signs(&self, route: &str) -> &[SignCode] {
        let found = self.codes.iter().find(|r| r.id == route);
        found.map_or(&[], |r| &r.signs)
    }
}

/// Words of a sign or place before and after `via`, without abbreviations and words
/// which the lists leave out at will.
fn sign_words(route: &str, text: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let text = text.to_lowercase().replace("park-n-ride", "pnr");
    let words =
        text.split(|c: char| !c.is_alphanumeric())
            .flat_map(|w| match w.strip_prefix("us") {
                Some(n) if n.starts_with(|c: char| c.is_ascii_digit()) => ["us", n],
                _ => [w, ""],
            });
    let mut out = (BTreeSet::new(), BTreeSet::new());
    let mut after = false;
    for w in words {
        let word = match w {
            "via" | "va" => {
                after = true;
                continue;
            }
            "" | "stn" | "station" | "statioon" | "pnr" | "st" | "street" | "ave" | "blvd"
            | "dr" | "rd" | "at" | "and" | "the" | "free" | "gate" | "route" | "all" => continue,
            "bdwy" => "broadway",
            "bfld" | "broomfiled" => "broomfield",
            "bldr" => "boulder",
            "cc" => "college",
            "community" => continue,
            "cir" => "circle",
            "cntr" | "ctr" => "center",
            "airpt" => "airport",
            "dmnd" | "dmd" => "diamond",
            "dtwn" | "dwtn" => "downtown",
            "gnprk" => "gunpark",
            "jct" => "junction",
            "leedsdale" => "leetsdale",
            "nrthglnn" => "northglenn",
            "prarie" => "prairie",
            "prk" => "park",
            "rdg" => "ridge",
            "school" => continue,
            "hs" => "high",
            "wash" => "washington",
            w if w == route.to_lowercase() => continue,
            w => w,
        };
        let side = if after { &mut out.1 } else { &mut out.0 };
        side.insert(word.to_owned());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headsigns_find_codes_across_abbreviations() {
        let sign = |code: &str, text: &str| SignCode {
            code: code.into(),
            text: text.into(),
        };
        let directions = Directions {
            codes: vec![CodedRoute {
                id: "1".into(),
                signs: vec![
                    sign("0001", "US36 & Broomfield Station"),
                    sign("0002", "Nine Mile via Tower"),
                    sign("0003", "Nine Mile via Quincy"),
                ],
            }],
            ..Directions::default()
        };
        let code = |head| directions.sign_code("1", head).map(|s| s.code.as_str());
        assert_eq!(code("US 36 & Bfld Stn"), Some("0001"));
        assert_eq!(code("Nine Mile Stn via Quincy"), Some("0003"));
        assert_eq!(code("Nine Mile Stn"), None);
    }
}
