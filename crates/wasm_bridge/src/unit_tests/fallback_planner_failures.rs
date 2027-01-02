//! Failures of the theater fallback planner (design §2.5.2): a planner error is a result that is
//! kept for the turn, and the theater's garrison gets no order.

use serde_json::{Value, json};
use standard_ai::TheaterDirectivePlan;

use super::executor_fixtures::{build_stored_zip_bytes, bundle_to_pack_files};
use super::scenario::{UK_MAIN, small_war};
use crate::BridgeCore;
use crate::dto::error::StandardAiCode;
use crate::dto::standard_ai::AiErrorDto;
use crate::fallback_plans::TurnFallbackPlans;

/// Second British theater of the small war.
const UK_NORTH: &str = "uk_north";

/// Asks for the fallback of `theater` in the first British turn.
fn plan_for(bridge: &mut BridgeCore, theater: &str) -> Value {
    let request = json!({
        "side_id": "allies",
        "major_power_id": "uk",
        "turn": 1,
        "theater_command_id": theater,
    });
    let fallback = bridge.plan_theater_fallback(&request.to_string());
    serde_json::from_str(&fallback.expect("a planner error is a result")).expect("JSON text")
}

/// Starts the small war, in which [`UK_MAIN`] has a garrison, leaves the strategic stage and plans
/// [`UK_NORTH`], so that the bridge keeps the plans of the turn.
fn bridge_with_kept_plans() -> BridgeCore {
    let archive = build_stored_zip_bytes(&bundle_to_pack_files(&small_war()));
    let start_request = json!({
        "match_seed": "0000000000000793",
        "local_sides": ["allies", "axis"],
    });
    let mut bridge = BridgeCore::new();
    bridge.load_scenario(&archive).expect("fixture: loads");
    bridge
        .start_match(&start_request.to_string())
        .expect("fixture: starts");
    for operation in ["begin_stage2", "finish_stage2"] {
        let response = bridge.handle_request(&json!({ "op": operation }).to_string());
        assert!(!response.contains(r#""kind":"error""#), "{response}");
    }
    plan_for(&mut bridge, UK_NORTH);
    bridge
}

/// Returns the plans that the bridge keeps for the turn.
fn kept_plans(bridge: &mut BridgeCore) -> &mut TurnFallbackPlans {
    let live_match = bridge.live_match.as_mut().expect("fixture: a match");
    live_match.fallback_plans.as_mut().expect("fixture: plans")
}

/// Puts a planner error in the place of the kept directive plan, which it returns.
fn fail_directive_plan(bridge: &mut BridgeCore) -> Result<TheaterDirectivePlan, AiErrorDto> {
    let planner_error = AiErrorDto {
        code: StandardAiCode::IntegerOverflow,
        message: "the directive planner failed".to_owned(),
    };
    std::mem::replace(&mut kept_plans(bridge).directive_plan, Err(planner_error))
}

/// Counts the recorded steps of the open turn.
fn open_turn_steps(bridge: &BridgeCore) -> usize {
    let live_match = bridge.live_match.as_ref().expect("fixture: a match");
    live_match.session.pending_steps().len()
}

/// The error of the directive planner is the answer for the theater, and nothing is applied.
#[test]
fn failed_directive_plan_is_answered_as_the_planner_error() {
    let mut bridge = bridge_with_kept_plans();
    let steps_before = open_turn_steps(&bridge);
    let _former_plan = fail_directive_plan(&mut bridge);
    assert_eq!(
        plan_for(&mut bridge, UK_MAIN),
        json!({
            "plan": null,
            "garrison_actions_applied": 0,
            "garrison_actions_refused": 0,
            "planner_error": {
                "code": "INTEGER_OVERFLOW",
                "message": "the directive planner failed",
            },
            "match_ended": false,
            "prior_standing_orders_used": false,
        })
    );
    assert_eq!(open_turn_steps(&bridge), steps_before);
}

/// The failure is kept for the turn: a repeated call returns it although the directive plan, put
/// back in between, would now give orders.
#[test]
fn repeated_call_returns_the_kept_failure() {
    let mut bridge = bridge_with_kept_plans();
    let former_plan = fail_directive_plan(&mut bridge);
    let first = plan_for(&mut bridge, UK_MAIN);
    kept_plans(&mut bridge).directive_plan = former_plan;
    assert_eq!(plan_for(&mut bridge, UK_MAIN), first);
}

/// A directive plan that leaves the theater out is an unknown theater to the planner.
#[test]
fn theater_without_a_directive_is_an_unknown_theater() {
    let mut bridge = bridge_with_kept_plans();
    let directive_plan = kept_plans(&mut bridge).directive_plan.as_mut();
    directive_plan
        .expect("fixture: a directive plan")
        .theater_directives
        .retain(|directive| directive.theater_command_id.as_str() != UK_MAIN);
    let fallback = plan_for(&mut bridge, UK_MAIN);
    assert_eq!(fallback["planner_error"]["code"], "UNKNOWN_THEATER");
    assert_eq!(fallback["plan"], Value::Null);
}
