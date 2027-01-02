//! Staff records as a client sends them.

use serde_json::{Value, json};

use super::protocol_fixtures::make_provenance;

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
