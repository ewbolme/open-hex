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
        Self::default()
    }
}
