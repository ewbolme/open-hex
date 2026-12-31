//! Host-only non-hashed campaign telemetry outputs and Fog-of-War event annotation adapter
//! (`G-1`, `INV-2`, `RSK-076`).

use fog_of_war::{AnnotatedDomainEvent, EventAttribution};
use sim_core::{DomainEvent, EventId, NationId, PlayableSide};

/// Crate-internal proleptic Gregorian calendar date returned by [`crate::campaign_date_for_turn`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CampaignCalendarDate {
    /// Astronomical proleptic Gregorian year.
    pub year: i32,
    /// Calendar month (`1..=12`).
    pub month: u8,
    /// Calendar day (`1..=31`).
    pub day: u8,
}

/// Host-only non-hashed telemetry returned by [`crate::execute_campaign_action`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampaignActionOutcome {
    /// Industrial Capacity deducted from the active power (`0` outside `InfluenceMinor`).
    pub ic_spent: i64,
    /// Ground-truth domain events emitted in canonical execution order.
    pub events: Vec<DomainEvent>,
}

/// Host-only non-hashed telemetry returned by [`crate::evaluate_campaign_events`] and
/// [`crate::resolve_expired_pending_decisions`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampaignEventsReport {
    /// Event identifiers whose conditions evaluated `true` during this pass.
    pub triggered_events: Vec<EventId>,
    /// Event identifiers whose decision prompts were newly registered in `pending_decisions`.
    pub registered_decisions: Vec<EventId>,
    /// Pending decision identifiers automatically resolved via `default_option_id`.
    pub resolved_decisions: Vec<EventId>,
    /// Ground-truth domain events emitted in canonical execution order.
    pub events: Vec<DomainEvent>,
}

/// Host-only non-hashed telemetry returned by [`crate::evaluate_capitulations`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapitulationReport {
    /// Nations capitulated during this pass in canonical `[Minor ASC, Major ASC]` order.
    pub capitulated_nations: Vec<NationId>,
    /// Ground-truth `HexCaptured` and `NationCapitulated` events emitted during cleanup.
    pub events: Vec<DomainEvent>,
}

/// Host-only non-hashed telemetry returned by [`crate::evaluate_victory`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VictoryOutcome {
    /// Winning playable side once victory is declared, or `None` while the campaign continues.
    pub winner: Option<PlayableSide>,
    /// Total victory points controlled by active spawned Allies nations.
    pub allies_vp: i64,
    /// Total victory points controlled by active spawned Axis nations.
    pub axis_vp: i64,
    /// Emitted `VictoryTriggered` event if this call transitioned `victor` from `None` to `Some`.
    pub events: Vec<DomainEvent>,
}

/// Wraps Cut 9 ground-truth [`DomainEvent`]s with empty `fog_of_war::EventAttribution` metadata
/// for eager per-side redaction inside `FowSession`.
///
/// Applies strictly to Cut 9's six emitted variants (`WarEntered`, `MinorAligned`, `MinorSpawned`,
/// `HexCaptured`, `NationCapitulated`, `VictoryTriggered`), which carry every field required for
/// per-side redaction without extra attribution hints.
pub fn annotate_campaign_events(events: &[DomainEvent]) -> Vec<AnnotatedDomainEvent> {
    events
        .iter()
        .cloned()
        .map(|event| AnnotatedDomainEvent {
            event,
            attribution: EventAttribution {
                former_facility_owner_side: None,
                moving_entity_side: None,
                contacted_entity_side: None,
            },
        })
        .collect()
}
