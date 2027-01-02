//! What a staff sends: its records, and standing orders of its High Command.

use serde_json::{Value, json};
use standard_ai::StandingOrderSummary;
use tactical_executor::OperationalPosture;

use super::protocol_fixtures::make_provenance;
use super::scenario::UK_MAIN;
use super::standing_orders::{high_command_summary, standing_order};

/// Second British theater of the small war.
pub const UK_NORTH: &str = "uk_north";

/// Builds a `StaffDispatchRequestDto` of the high command of `power`.
pub fn dispatch_request(side: &str, power: &str, summary_text: &str) -> Value {
    json!({
        "side_id": side,
        "major_power_id": power,
        "role_id": format!("{power}_high_command"),
        "stage_id": "stage_strategic",
        "summary_text": summary_text,
        "provenance": make_provenance("local", "staff-model", None),
    })
}

/// Builds a request for the records of `side` in the live match or the replay.
pub fn records_request(source: &str, side: &str) -> String {
    json!({ "source": source, "side_id": side }).to_string()
}

/// Builds orders of the British High Command for the first round of the small war: both theaters
/// defend, which neither would do by itself.
pub fn defensive_standing_orders() -> StandingOrderSummary {
    let defend = |theater| standing_order(theater, OperationalPosture::Defensive, 4);
    high_command_summary(1, vec![defend(UK_MAIN), defend(UK_NORTH)])
}
