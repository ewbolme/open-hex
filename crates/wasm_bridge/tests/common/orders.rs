//! Orders of the sandbox of `match_protocol`'s tests, as envelope requests.

use match_protocol::ProtocolReplayStep;
use serde_json::{Value, json};
use sim_core::{GroundAction, HexCoord, TurnAction};
use tactical_executor::{
    FallbackPolicyMode, GroundObjective, OperationalPlan, OperationalPosture, TheaterPlanBundle,
};

use super::executor_fixtures::uk_west_request;
use super::protocol_fixtures::{mid_turn_victory_action, multi_domain_three_turns, slug};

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

/// Lets the executor hold the British theater of the sandbox without a plan.
pub fn hold_theater_request(match_seed: u64) -> Value {
    let request = uk_west_request(match_seed, None, FallbackPolicyMode::Hold, None);
    json!({ "op": "execute_theater_plan", "request": request })
}

/// Lets the executor send the British infantry of the sandbox to capture a hex two steps away, in the
/// first turn.
pub fn capture_request(match_seed: u64) -> Value {
    let capture = GroundObjective::CaptureHex {
        target_hex: HexCoord::new(4, 1),
        priority: 8,
        assigned_units: vec![slug("uk_infantry_1")],
    };
    let operational_plan = OperationalPlan {
        major_power_id: slug("uk"),
        theater_command_id: slug("uk_theater_west"),
        role_id: slug("uk_theater_west_role"),
        turn: 1,
        posture: OperationalPosture::Offensive,
        objectives: vec![capture],
        notes: None,
    };
    let plan = TheaterPlanBundle {
        operational: Some(operational_plan),
        air: None,
        naval: None,
    };
    let request = uk_west_request(match_seed, Some(plan), FallbackPolicyMode::Hold, None);
    json!({ "op": "execute_theater_plan", "request": request })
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
