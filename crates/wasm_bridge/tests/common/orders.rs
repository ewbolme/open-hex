//! Orders of the sandbox of `match_protocol`'s tests, as envelope requests.

use serde_json::{Value, json};
use sim_core::{GroundAction, TurnAction};

use super::protocol_fixtures::{mid_turn_victory_action, multi_domain_three_turns, slug};
use match_protocol::ProtocolReplayStep;

/// Wraps `action` in the envelope request that applies it.
pub fn apply_request(action: &TurnAction) -> Value {
    json!({ "op": "apply_action", "action": action })
}

/// Orders `unit` to entrench.
pub fn entrench(unit: &str) -> TurnAction {
    TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug(unit),
        },
    }
}

/// Answers the decision that wins the match for the Allies.
pub fn winning_answer() -> Value {
    apply_request(&mid_turn_victory_action())
}

/// Assembles the British task force in the sandbox; the order that breaks an armed session.
pub fn assemble_task_force() -> TurnAction {
    let [british_turn, ..] = multi_domain_three_turns();
    british_turn
        .into_iter()
        .find_map(|step| match step {
            ProtocolReplayStep::ApplyAction {
                action: action @ TurnAction::NavalAir { .. },
            } => Some(action),
            _ => None,
        })
        .expect("fixture: the British turn assembles a task force")
}
