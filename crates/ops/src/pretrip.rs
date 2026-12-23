//! The pre-trip inspection, from `pretrip.toml`.

use std::collections::{BTreeMap, BTreeSet};

use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg64;
use rtd_core::vehicle::VehicleClass;
use serde::{Deserialize, Serialize};

use crate::plan::Vehicle;
use crate::rules::Confidence;

const BUS_ITEMS: &str = "service/pretrip.toml";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnDefect {
    /// The mechanic fixes the defect, or trades the vehicle, before pull-out.
    Repair,
    Supply,
    Report,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub check: Option<String>,
    pub required: bool,
    #[serde(default)]
    pub certify: bool,
    pub on_defect: Option<OnDefect>,
    #[serde(default)]
    pub limits: BTreeMap<String, f64>,
    pub item_confidence: Confidence,
    pub source: String,
    pub cite: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Section {
    pub id: String,
    pub title: String,
    pub item: Vec<Item>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Checklist {
    pub section: Vec<Section>,
}

impl Checklist {
    /// Items for `vehicle`, with the winter section in season.
    pub fn bus(vehicle: &Vehicle, winter: bool) -> Self {
        let mut list: Self = rtd_core::assets::load(BUS_ITEMS).expect("shipped checklist is valid");
        list.section.retain(|s| winter || s.id != "winter");
        for section in &mut list.section {
            section.item.retain(|i| match i.id.as_str() {
                "articulation-joint" => vehicle.class == VehicleClass::ArticulatedBus,
                "bike-rack" => vehicle.bike_rack,
                _ => true,
            });
        }
        list
    }

    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.section.iter().flat_map(|s| &s.item)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemState {
    Unchecked,
    Good,
    /// Checked, with the defect in view.
    Defective,
    Reported,
    /// Repaired, replaced, or cleared by the mechanic.
    Resolved,
}

#[derive(Clone, Debug)]
pub struct Inspection {
    pub list: Checklist,
    defects: BTreeMap<String, &'static str>,
    checked: BTreeSet<String>,
    reported: BTreeSet<String>,
    resolved: BTreeSet<String>,
}

/// Defects the game can seed, and what the player sees.
const DEFECTS: &[(&str, &str)] = &[
    (
        "body-damage",
        "A fresh scrape runs along the right rear corner, and the last report omits the damage.",
    ),
    ("windshield-wipers", "The left wiper blade is torn."),
    ("mirrors-outside", "The right mirror arm is loose."),
    ("front-lights", "The right low beam is out."),
    ("bike-rack", "The bike rack latch does not catch."),
    ("tires-curb", "The inner rear dual is flat."),
    (
        "panels-curb",
        "An access panel latch is broken, and the panel swings open.",
    ),
    ("rear-lights", "The left brake light is out."),
    ("engine-area", "Coolant drips under the engine compartment."),
    ("tires-street", "A lug nut on the front wheel is missing."),
    ("doors", "The rear door does not close fully."),
    ("ramp-cycle", "The ramp stops halfway."),
    ("securement", "One securement belt is missing its hook."),
    ("seats-handrails", "A seat cushion is loose."),
    ("stop-request", "The cord on the left side does not ring."),
    ("safety-equipment", "The extinguisher needle is in the red."),
    ("customer-forms", "The pass-up forms are missing."),
    ("interior-lights", "A row of interior lights is out."),
    ("climate", "The defroster blows cold."),
    ("pa-system", "The PA microphone is dead."),
    (
        "static-leak",
        "Pressure drops 5 psi in a minute with the brakes released.",
    ),
    ("low-air-warning", "The low air buzzer stays silent."),
];

impl Inspection {
    pub fn new(list: Checklist) -> Self {
        Self {
            list,
            defects: BTreeMap::new(),
            checked: BTreeSet::new(),
            reported: BTreeSet::new(),
            resolved: BTreeSet::new(),
        }
    }

    /// Adds a defect with probability `chance`, and rarely a second.
    pub fn seed_defects(&mut self, seed: u64, chance: f64) {
        let mut rng = Pcg64::seed_from_u64(seed);
        let mut p = chance;
        while rng.random_bool(p.clamp(0.0, 1.0)) {
            let (id, text) = DEFECTS[rng.random_range(0..DEFECTS.len())];
            self.add_defect(id, text);
            p *= 0.2;
        }
    }

    /// Ignored when the checklist lacks the item.
    pub fn add_defect(&mut self, id: &str, text: &'static str) {
        if self.item(id).is_some() {
            self.defects.insert(id.into(), text);
        }
    }

    pub fn item(&self, id: &str) -> Option<&Item> {
        self.list.items().find(|i| i.id == id)
    }

    /// What the operator finds, or `None` for an unknown item.
    pub fn check(&mut self, id: &str) -> Option<Result<(), &'static str>> {
        self.item(id)?;
        self.checked.insert(id.into());
        Some(match self.state(id) {
            ItemState::Defective | ItemState::Reported => Err(self.defects[id]),
            _ => Ok(()),
        })
    }

    pub fn report(&mut self, id: &str) {
        self.reported.insert(id.into());
    }

    /// The mechanic or the supply window takes care of the item.
    pub fn resolve(&mut self, id: &str) {
        self.reported.insert(id.into());
        self.resolved.insert(id.into());
    }

    pub fn state(&self, id: &str) -> ItemState {
        let (checked, defect) = (self.checked.contains(id), self.defects.contains_key(id));
        match () {
            () if !checked => ItemState::Unchecked,
            () if !defect => ItemState::Good,
            () if self.resolved.contains(id) => ItemState::Resolved,
            () if self.reported.contains(id) => ItemState::Reported,
            () => ItemState::Defective,
        }
    }

    pub fn required_ratio(&self) -> f64 {
        let required = || self.list.items().filter(|i| i.required);
        let done = required().filter(|i| self.checked.contains(&i.id)).count();
        done as f64 / required().count().max(1) as f64
    }

    pub fn missed_items(&self) -> Vec<&Item> {
        self.list
            .items()
            .filter(|i| i.required && !self.checked.contains(&i.id))
            .collect()
    }

    pub fn is_checked(&self, id: &str) -> bool {
        self.checked.contains(id)
    }

    /// Defects the operator saw, and has yet to write up.
    pub fn unreported(&self) -> Vec<&str> {
        self.defects
            .keys()
            .filter(|id| self.state(id) == ItemState::Defective)
            .map(String::as_str)
            .collect()
    }

    /// Defects which had to be fixed before pull-out, and were not.
    pub fn unsafe_to_pull_out(&self) -> Vec<&Item> {
        self.list
            .items()
            .filter(|i| {
                self.defects.contains_key(&i.id)
                    && !self.resolved.contains(&i.id)
                    && i.on_defect == Some(OnDefect::Repair)
            })
            .collect()
    }

    /// Seeded defects the operator never saw.
    pub fn missed_defects(&self) -> Vec<&'static str> {
        self.defects
            .iter()
            .filter(|(id, _)| !self.checked.contains(*id))
            .map(|(_, text)| *text)
            .collect()
    }

    /// Seeded defects the operator found and wrote up.
    pub fn caught(&self) -> Vec<(&str, &'static str)> {
        self.defects
            .iter()
            .filter(|(id, _)| self.checked.contains(*id) && self.reported.contains(*id))
            .map(|(id, text)| (id.as_str(), *text))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bus() -> Vehicle {
        Vehicle {
            number: "6501".into(),
            class: VehicleClass::TransitBus,
            length: 12.4,
            combustion: true,
            bike_rack: true,
            cars: 1,
            doors_right: vec![true, true],
            announcements: true,
        }
    }

    #[test]
    fn checklist_fits_the_vehicle_and_season() {
        let summer = Inspection::new(Checklist::bus(&bus(), false));
        assert!(summer.item("chains").is_none());
        assert!(summer.item("articulation-joint").is_none());
        let artic = Vehicle {
            class: VehicleClass::ArticulatedBus,
            bike_rack: false,
            ..bus()
        };
        let winter = Inspection::new(Checklist::bus(&artic, true));
        assert!(winter.item("chains").is_some());
        assert!(winter.item("articulation-joint").is_some());
        assert!(winter.item("bike-rack").is_none());
    }

    #[test]
    fn a_defect_goes_from_found_to_reported_to_resolved() {
        let mut i = Inspection::new(Checklist::bus(&bus(), false));
        i.add_defect("rear-lights", "out");
        assert_eq!(i.unreported().len(), 0, "unseen defects are not known");
        assert_eq!(i.check("rear-lights"), Some(Err("out")));
        assert_eq!(i.unreported(), ["rear-lights"]);
        i.report("rear-lights");
        assert!(i.unreported().is_empty());
        assert_eq!(i.unsafe_to_pull_out().len(), 1);
        i.resolve("rear-lights");
        assert!(i.unsafe_to_pull_out().is_empty());
        assert_eq!(i.caught().len(), 1);
    }

    #[test]
    fn every_seeded_defect_belongs_to_an_item() {
        let i = Inspection::new(Checklist::bus(&bus(), true));
        for (id, _) in DEFECTS {
            assert!(i.item(id).is_some(), "{id}");
        }
    }
}
