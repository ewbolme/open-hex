//! The harness's lists: what the release expects of its events, objectives and materials.

use std::collections::BTreeSet;

use ground_and_supply::CalendarDate;
use scenario_schema::{EventId, MaterialId};

/// An event tied to a date of history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEvent {
    /// Identifier of the event in the pack.
    pub event: EventId,
    /// Date of the event, later than 1 September 1939. The event is expected in the first round
    /// that starts on or after it.
    pub date: CalendarDate,
}

/// The lists that the authoring checks and the calendar sweep compare the pack with.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HarnessLists {
    /// Events that fire on a listed date.
    pub history_events: Vec<HistoryEvent>,
    /// Events that fire only when something else has happened.
    pub conditional_events: BTreeSet<EventId>,
    /// Conditional events that follow from a decision, and lapse when the deciding power falls
    /// before it decides.
    pub lapsing_events: BTreeSet<EventId>,
    /// Events that may fire more than once.
    pub repeatable_events: BTreeSet<EventId>,
    /// Names of the places the Axis does not own at the start and must take to win on points.
    pub axis_objectives: BTreeSet<String>,
    /// Materials that the pack may use.
    pub allowed_materials: BTreeSet<MaterialId>,
}

impl HarnessLists {
    /// Returns the lists of the released pack.
    pub fn release() -> Self {
        Self {
            history_events: HISTORY_EVENTS
                .iter()
                .filter_map(|&(event, year, month, day)| {
                    Some(HistoryEvent {
                        event: event.parse().ok()?,
                        date: CalendarDate { year, month, day },
                    })
                })
                .collect(),
            conditional_events: identifiers(CONDITIONAL_EVENTS),
            lapsing_events: identifiers(LAPSING_EVENTS),
            repeatable_events: BTreeSet::new(),
            axis_objectives: AXIS_OBJECTIVES
                .iter()
                .map(|&place| place.to_owned())
                .collect(),
            allowed_materials: identifiers(ALLOWED_MATERIALS),
        }
    }
}

/// Parses each name of a fixed list into an identifier of the pack.
///
/// A name that the schema's identifier rules refuse is left out; the Events and Materials checks
/// then report the pack entry that has no list entry.
fn identifiers<Identifier: std::str::FromStr + Ord>(names: &[&str]) -> BTreeSet<Identifier> {
    names.iter().filter_map(|name| name.parse().ok()).collect()
}

/// History events of the release with the year, month and day of each.
const HISTORY_EVENTS: &[(&str, i32, u8, u8)] = &[
    ("british_national_service", 1939, 10, 1),
    ("winter_war_alarm", 1939, 11, 30),
    ("canadian_troops_reach_britain", 1939, 12, 17),
    ("german_landings_in_scandinavia", 1940, 4, 9),
    ("german_offensive_in_the_west", 1940, 5, 10),
    ("british_landing_in_iceland", 1940, 5, 10),
    ("italian_war_decision", 1940, 6, 10),
    ("soviet_baltic_decision", 1940, 6, 15),
    ("american_selective_service", 1940, 9, 16),
    ("hungary_joins_the_axis", 1940, 11, 20),
    ("romania_joins_the_axis", 1940, 11, 23),
    ("bulgaria_joins_the_axis", 1941, 3, 1),
    ("american_lend_lease_decision", 1941, 3, 11),
    ("german_offensive_in_the_balkans", 1941, 4, 6),
    ("german_eastern_decision", 1941, 6, 22),
    ("germany_declares_war_on_the_usa", 1941, 12, 11),
    ("german_total_war_economy", 1943, 2, 18),
];

/// Events of the release that fire only when something else has happened.
const CONDITIONAL_EVENTS: &[&str] = &[
    "italian_attack_on_greece",
    "finland_joins_the_axis",
    "lend_lease_for_the_ussr",
    "siberian_reserves_reach_moscow",
    "fall_of_poland",
    "fall_of_france",
    "axis_takes_suez",
    "axis_takes_moscow",
    "allies_take_naples",
    "allies_take_tripoli",
    "allies_take_essen",
    "allies_take_hamburg",
    "allies_take_munich",
    "allies_take_vienna",
    "allies_take_koenigsberg",
    "allies_take_prague",
    "allies_take_kiel",
];

/// Conditional events of the release that follow from a decision option.
const LAPSING_EVENTS: &[&str] = &[
    "italian_attack_on_greece",
    "finland_joins_the_axis",
    "lend_lease_for_the_ussr",
    "siberian_reserves_reach_moscow",
];

/// Places the Axis does not own at the start and must take to win on points.
const AXIS_OBJECTIVES: &[&str] = &[
    "Warsaw",
    "Paris",
    "Lyon",
    "Marseille",
    "Brest",
    "Minsk",
    "Kiev",
    "Leningrad",
    "Sevastopol",
    "Copenhagen",
    "Oslo",
    "Narvik",
    "Amsterdam",
    "Brussels",
    "Belgrade",
    "Athens",
];

/// Materials the release may use. A new material is added here and to the pack in one change.
const ALLOWED_MATERIALS: &[&str] = &["oil", "iron_ore", "coal"];
