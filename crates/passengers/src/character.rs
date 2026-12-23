//! Route character: who rides each route, where they go, and what the ride is
//! like.  The header of `assets/passengers/route_character.toml` documents the
//! fields.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::env::Environment;
use crate::person::{Language, Purpose};

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Characters {
    #[serde(default, rename = "route")]
    pub routes: Vec<RouteCharacter>,
    /// The average mix of riders in each band.
    #[serde(default)]
    pub baseline: BTreeMap<Band, Mix>,
}

/// Time of day, by the hour on the service day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Band {
    Early,
    AmPeak,
    Midday,
    PmPeak,
    Evening,
    Late,
}

impl Band {
    /// `time` counts seconds since the service day began.
    pub fn at(time: f64) -> Self {
        match (time / 3600.0).rem_euclid(24.0) {
            3.0..6.0 => Self::Early,
            6.0..9.0 => Self::AmPeak,
            9.0..15.0 => Self::Midday,
            15.0..18.0 => Self::PmPeak,
            18.0..22.0 => Self::Evening,
            _ => Self::Late,
        }
    }
}

/// Weights of purposes and ages, and the share of riders with each belonging
/// or mobility aid.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Mix {
    #[serde(default)]
    pub purposes: BTreeMap<Purpose, f32>,
    #[serde(default)]
    pub ages: BTreeMap<String, f32>,
    #[serde(default)]
    pub belongings: BTreeMap<String, f32>,
    #[serde(default)]
    pub mobility: BTreeMap<String, f32>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct RouteCharacter {
    pub route: String,
    pub summary: String,
    pub confidence: String,
    pub source: String,
    /// Multipliers of the system average.
    pub regulars: f32,
    pub chattiness: f32,
    pub crowd_noise: f32,
    /// Multipliers of the band's average mix.
    #[serde(flatten)]
    pub mix: Mix,
    /// Share of riders who speak the language, and little English.
    pub languages: BTreeMap<Language, f32>,
    pub destinations: Vec<Destination>,
    pub moods: Vec<Mood>,
    pub situations: Vec<Situation>,
    pub topics: Vec<Topical>,
    pub events: Vec<EventDemand>,
    pub remarks: Vec<Remark>,
    /// Text in the names of stops along a winding mountain road.
    pub mountain_road: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Destination {
    pub name: String,
    pub share: f32,
    /// The same, for trips starting in the morning.
    pub am_share: Option<f32>,
    #[serde(default)]
    pub places: Vec<String>,
    pub draws: Vec<Draw>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Draw {
    Purpose(Purpose),
    /// `transfer`.
    Other(String),
}

impl Destination {
    pub fn draws(&self, purpose: Purpose) -> bool {
        self.draws.contains(&Draw::Purpose(purpose))
    }

    pub fn transfer(&self) -> bool {
        self.draws.iter().any(|d| matches!(d, Draw::Other(_)))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Mood {
    pub bands: Vec<Band>,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CabinTone {
    Quiet,
    Lively,
}

impl Mood {
    fn tone(&self) -> Option<CabinTone> {
        const QUIET: &[&str] = &[
            "uiet",
            "asleep",
            "silence",
            "whisper",
            "Hardly anyone",
            "closed eyes",
            "Tired",
            "Calm",
        ];
        const LIVELY: &[&str] = &[
            "Loud",
            "heerful",
            "many-voiced",
            "at once",
            "Bars",
            "Bar staff",
            "Theatergoers",
            "concerts",
        ];
        let has = |words: &[&str]| words.iter().any(|w| self.text.contains(w));
        if has(LIVELY) {
            Some(CabinTone::Lively)
        } else if has(QUIET) {
            Some(CabinTone::Quiet)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SituationKind {
    ThanksOperator,
    ChatWithOperator,
    AsksDirections,
    RiderHelpsRider,
    RampBoarding,
    Stroller,
    GroceryLoad,
    Luggage,
    BikeOnRack,
    WorkGear,
    ShortFare,
    FareDispute,
    SleepingRider,
    LoudMedia,
    LoudCall,
    IntoxicatedRider,
    DrugUse,
    Argument,
    MentalHealthCrisis,
    OperatorAbuse,
    SecurityBoards,
    StandingLoad,
    SchoolCrush,
    EventCrowd,
    PassUp,
    ConnectingRiders,
    RiderAtEndOfLine,
    AirOut,
    QuietTrip,
    /// Bags or gear go in the bays under a coach.
    BayLuggage,
    BaggageTip,
    SkiGear,
    /// Nerves on an icy mountain road.
    CanyonNerves,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Situation {
    pub kind: SituationKind,
    /// All day when absent.
    #[serde(default)]
    pub bands: Vec<Band>,
    /// Multiplier of the average rate.
    pub rate: f32,
}

/// Something riders talk about.
#[derive(Clone, Debug, Deserialize)]
pub struct Topical {
    pub text: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EventDemand {
    pub event: String,
    pub boardings: f32,
}

/// A thought in a rider's voice about something along the route.
#[derive(Clone, Debug, Deserialize)]
pub struct Remark {
    pub text: String,
    /// Think this only near stops whose names contain the text.
    #[serde(default)]
    pub near: Option<String>,
}

/// The part of a stop's name that every gate and platform shares.
pub(crate) fn place_name(stop: &str) -> &str {
    let cut = |s: &'_ str, at: &str| s.find(at).unwrap_or(s.len());
    let end = cut(stop, " Gate")
        .min(cut(stop, " Track"))
        .min(cut(stop, " Platform"));
    &stop[..end]
}

impl RouteCharacter {
    pub fn situation(&self, kind: SituationKind, time: f64) -> f32 {
        let band = Band::at(time);
        self.situations
            .iter()
            .find(|s| s.kind == kind && (s.bands.is_empty() || s.bands.contains(&band)))
            .map_or(1.0, |s| s.rate)
    }

    pub fn mood(&self, time: f64) -> Option<&Mood> {
        let band = Band::at(time);
        self.moods.iter().find(|m| m.bands.contains(&band))
    }

    pub fn tone(&self, time: f64) -> Option<CabinTone> {
        self.mood(time).and_then(Mood::tone)
    }

    pub(crate) fn destination(&self, stop: &str) -> Option<&Destination> {
        let name = place_name(stop);
        self.destinations
            .iter()
            .find(|d| place_name(&d.name) == name)
    }

    /// Multiplier of average boardings for what is going on.  The averages
    /// already mix days with and without each event, so a common event raises
    /// demand little, and its absence lowers demand.
    pub fn demand(&self, env: &Environment) -> f32 {
        self.events
            .iter()
            .map(|e| {
                let Some((on, usual)) = env.occasion(&e.event) else {
                    return 1.0;
                };
                let now = if on { e.boardings } else { 1.0 };
                now / (1.0 + usual * (e.boardings - 1.0))
            })
            .product()
    }
}

impl Characters {
    /// The curated table, or an empty one when the asset is absent.
    pub fn load() -> anyhow::Result<Self> {
        const PATH: &str = "passengers/route_character.toml";
        if rtd_core::assets::exists(PATH) {
            rtd_core::assets::load(PATH)
        } else {
            Ok(Self::default())
        }
    }

    /// `name` is the public name, as in `Route::short_name`.
    pub fn route(&self, name: &str) -> Option<&RouteCharacter> {
        self.routes.iter().find(|r| r.route == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_leave_the_average_day_alone() {
        let route = RouteCharacter {
            events: vec![EventDemand {
                event: "ski-day".to_owned(),
                boardings: 2.2,
            }],
            ..Default::default()
        };
        let mut env = Environment::default();
        let without = route.demand(&env);
        env.occasions.push("ski-day".to_owned());
        let with = route.demand(&env);
        let (_, usual) = env.occasion("ski-day").unwrap();
        assert!((with / without - 2.2).abs() < 1e-3);
        assert!((usual * with + (1.0 - usual) * without - 1.0).abs() < 1e-3);
    }

    #[test]
    fn situations_apply_in_their_bands() {
        let characters = Characters::load().unwrap();
        let colfax = characters.route("15").unwrap();
        let rate = |hour: f64| colfax.situation(SituationKind::SleepingRider, hour * 3600.0);
        assert!(rate(23.0) > rate(12.0));
        assert_eq!(rate(23.0), rate(25.0));
    }
}
