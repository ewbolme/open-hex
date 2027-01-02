//! A staff turn that stopped after `begin_stage2` (design §2.5.1): both ways to finish it close
//! the turn with the orders already given.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, answer, bridge_with_match, match_status, send_accepted, send_operations,
};
use common::orders::apply_request;
use common::protocol_fixtures::{multi_domain_bundle, multi_domain_three_turns};
use match_protocol::ProtocolReplayStep;
use serde_json::{Value, json};
use sim_core::TurnAction;
use wasm_bridge::BridgeCore;

/// Returns the research order that the staff gives before it stops.
fn staff_order() -> TurnAction {
    let [british_turn, ..] = multi_domain_three_turns();
    let mut steps = british_turn.into_iter();
    steps
        .find_map(|step| match step {
            ProtocolReplayStep::ApplyAction { action } => Some(action),
            _ => None,
        })
        .expect("fixture: the British turn begins with an order")
}

/// Leaves the British turn in the strategic stage with one order given.
fn bridge_with_a_stopped_turn() -> BridgeCore {
    let mut bridge = bridge_with_match(&multi_domain_bundle(), BOTH_SIDES);
    send_operations(&mut bridge, &["begin_stage2"]);
    send_accepted(&mut bridge, &apply_request(&staff_order()));
    bridge
}

/// Asserts that the British turn is closed with the staff's order first and the next power is up.
fn assert_turn_is_closed_with_the_order(bridge: &mut BridgeCore) {
    let status = match_status(bridge);
    assert_eq!([&status["turn_seq"], &status["open_turn_steps"]], [1, 0]);
    assert_eq!(status["active_power"], "usa");
    let steps: Value = answer(bridge.export_turn_bundle(1))["steps"].clone();
    assert_eq!(
        steps[1],
        json!({ "kind": "apply_action", "action": staff_order() })
    );
}

/// The Standard AI takes the turn over where it stopped and closes it.
#[test]
fn standard_ai_finishes_a_stopped_turn() {
    let mut bridge = bridge_with_a_stopped_turn();
    let played = answer(bridge.play_standard_ai_turn("{}"));
    assert_eq!(played["ai_error"], Value::Null);
    assert_turn_is_closed_with_the_order(&mut bridge);
}

/// Leaving the strategic stage and ending the turn closes it without further orders.
#[test]
fn envelope_finishes_a_stopped_turn() {
    let mut bridge = bridge_with_a_stopped_turn();
    send_operations(&mut bridge, &["finish_stage2", "end_turn"]);
    assert_turn_is_closed_with_the_order(&mut bridge);
}
