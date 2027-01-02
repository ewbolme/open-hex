//! An engine fault in the middle of a turn (design §2.3.4): the bridge restores the last clean
//! boundary before the call returns, and says that the open turn is gone.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, answer, bridge_with_match, error_codes, match_status, send, send_accepted,
    send_operations, state_hash,
};
use common::executor_fixtures::uk_west_request;
use common::orders::{apply_request, assemble_task_force, entrench};
use common::protocol_fixtures::{major_nation, make_memory_envelope, slug};
use common::scenario::overflowing_economy;
use common::sessions::armed_bridge;
use common::staff::{dispatch_request, records_request};
use serde_json::{Value, json};
use sim_core::{HexCoord, MemoryBankKind};
use tactical_executor::{FallbackPolicyMode, NavalMissionPlan, NavalObjective, TheaterPlanBundle};
use wasm_bridge::BridgeCore;

/// Gives one good order and then the one that breaks the engine; returns the answer to the second.
fn break_the_engine(bridge: &mut BridgeCore) -> Value {
    send_accepted(bridge, &apply_request(&entrench("uk_infantry_1")));
    send(bridge, &apply_request(&assemble_task_force()))
}

/// Sends a theater plan whose fleet breaks the engine inside the tactical executor and returns the
/// answer.
fn break_the_engine_in_the_executor(bridge: &mut BridgeCore) -> Value {
    let fleet = NavalObjective::AssembleFleet {
        port_hex: HexCoord::new(5, 5),
        ship_ids: vec![slug("uk_destroyer_1")],
        sea_hex: HexCoord::new(6, 5),
        owner_nation: major_nation("uk"),
    };
    let naval_plan = NavalMissionPlan {
        major_power_id: slug("uk"),
        theater_command_id: slug("uk_theater_west"),
        role_id: slug("uk_theater_west_role"),
        turn: 2,
        missions: vec![fleet],
        notes: None,
    };
    let plan = TheaterPlanBundle {
        operational: None,
        air: None,
        naval: Some(naval_plan),
    };
    let request = uk_west_request(1939, Some(plan), FallbackPolicyMode::Hold, None);
    send(
        bridge,
        &json!({ "op": "execute_theater_plan", "request": request }),
    )
}

/// Asserts that `bridge` is back at the boundary that `status` and `hash` describe, one view epoch
/// later.
fn assert_restored(bridge: &mut BridgeCore, mut status: Value, hash: &Value) {
    let epoch = status["view_epoch"].as_u64().expect("a number");
    status["view_epoch"] = json!(epoch + 1);
    assert_eq!(match_status(bridge), status);
    assert_eq!(state_hash(bridge), *hash);
}

/// The open turn with its good order is lost; the match stands at its boundary in a new epoch.
#[test]
fn engine_fault_restores_the_last_boundary() {
    let mut bridge = armed_bridge();
    let (status, hash) = (match_status(&mut bridge), state_hash(&mut bridge));
    let _ = break_the_engine(&mut bridge);
    assert_restored(&mut bridge, status, &hash);
}

/// The answer passes the code of the fault and tells the developer that the turn was discarded.
#[test]
fn engine_fault_is_answered_with_its_code_and_the_lost_turn() {
    let response = break_the_engine(&mut armed_bridge());
    assert_eq!(
        error_codes(&response),
        [
            &json!("ENGINE_ERROR"),
            &json!("INTEGER_OVERFLOW"),
            &Value::Null
        ]
    );
    let message = response["error"]["message"].as_str().expect("a message");
    assert!(message.contains("discarded"), "{message}");
}

/// The match goes on after the restore: the same turn is ended without orders.
#[test]
fn restored_turn_can_be_ended() {
    let mut bridge = armed_bridge();
    let _ = break_the_engine(&mut bridge);
    send_operations(&mut bridge, &["end_turn"]);
    assert_eq!(match_status(&mut bridge)["turn_seq"], 4);
}

/// The dispatch of the lost turn goes with it, and the memory bank stays.
#[test]
fn restore_drops_the_open_dispatch_and_keeps_the_memory_bank() {
    let mut bridge = armed_bridge();
    let bank = make_memory_envelope("allies", "uk", 2, MemoryBankKind::Intel, "{}");
    let dispatch = dispatch_request("allies", "uk", "Put to sea.").to_string();
    assert!(bridge.record_staff_dispatch(&dispatch).is_ok());
    assert!(
        bridge
            .set_memory_envelope("allies", &json!(bank).to_string())
            .is_ok()
    );
    let _ = break_the_engine(&mut bridge);
    let records = answer(bridge.get_staff_records(&records_request("live", "allies")));
    assert_eq!(
        records,
        json!({ "dispatches": [], "memory_envelopes": [bank] })
    );
}

/// A fault inside the tactical executor is repaired in the same way.
#[test]
fn engine_fault_inside_the_executor_restores_the_last_boundary() {
    let mut bridge = armed_bridge();
    let (status, hash) = (match_status(&mut bridge), state_hash(&mut bridge));
    let _ = break_the_engine_in_the_executor(&mut bridge);
    assert_restored(&mut bridge, status, &hash);
}

/// The answer is then an error and not the halted success of the shared host, because the actions
/// that such a success lists are gone.
#[test]
fn engine_fault_inside_the_executor_is_answered_with_an_error() {
    let response = break_the_engine_in_the_executor(&mut armed_bridge());
    assert_eq!(response["kind"], "error", "{response}");
    assert_eq!(response["error"]["code"], "ENGINE_ERROR");
}

/// A turn whose end breaks the engine is discarded too, and the error has no fog-of-war code.
#[test]
fn engine_fault_at_the_end_of_a_turn_discards_the_turn() {
    let mut bridge = bridge_with_match(&overflowing_economy("germany"), BOTH_SIDES);
    let (status, hash) = (match_status(&mut bridge), state_hash(&mut bridge));
    send_operations(&mut bridge, &["begin_stage2", "finish_stage2"]);
    let response = send(&mut bridge, &json!({ "op": "end_turn" }));
    assert_eq!(
        error_codes(&response),
        [&json!("ENGINE_ERROR"), &Value::Null, &Value::Null]
    );
    assert_restored(&mut bridge, status, &hash);
}
