//! Result type shared by the engine entry points.

use fog_of_war::{AnnotatedDomainEvent, RawCombatReport};

/// Unfiltered events and combat reports of one call, in the shape that
/// `FowSession::execute_action` accepts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NavalAirOutcome {
    /// Domain events with their side attribution.
    pub events: Vec<AnnotatedDomainEvent>,
    /// Combat reports before per-side redaction.
    pub combat_reports: Vec<RawCombatReport>,
}
