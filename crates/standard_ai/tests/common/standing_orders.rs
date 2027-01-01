//! High Command orders that a caller passes to the Standard AI.

use standard_ai::{StandingOrderEntry, StandingOrderSource, StandingOrderSummary};
use tactical_executor::OperationalPosture;

use super::scenario::slug;

/// Builds the order of High Command that `theater` take `posture` with `priority`.
pub fn standing_order(
    theater: &str,
    posture: OperationalPosture,
    priority: u8,
) -> StandingOrderEntry {
    StandingOrderEntry {
        theater_command_id: slug(theater),
        posture_guidance: posture,
        priority,
        objectives_summary: "As High Command says.".to_owned(),
        constraints: vec!["No withdrawal.".to_owned()],
    }
}

/// Builds a summary of the British High Command of the round `turn` with the orders `entries`.
pub fn high_command_summary(turn: u32, entries: Vec<StandingOrderEntry>) -> StandingOrderSummary {
    StandingOrderSummary {
        side_id: slug("allies"),
        major_power_id: slug("uk"),
        turn,
        source: StandingOrderSource::HighCommand,
        fallback_reason: None,
        national_intent: "Wait for the Americans.".to_owned(),
        theater_directives: entries,
    }
}
