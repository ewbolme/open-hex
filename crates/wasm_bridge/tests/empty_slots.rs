//! Methods that need a slot which is empty (design §2.2.3 to §2.2.11, §2.9.1; INV-8): each is
//! refused with the code of that slot, and closing what is not open does nothing.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, answer, archive_of, bridge_with_match, bridge_with_scenario, failure_code,
    match_status, planner_request, send_operations, start_request,
};
use common::protocol_fixtures::{make_memory_envelope, sandbox_bundle};
use common::sessions::{load_request, save_with_foreign_key};
use common::staff::dispatch_request;
use serde_json::json;
use sim_core::MemoryBankKind;
use wasm_bridge::BridgeCore;

/// Calls one method with a well-formed request and returns the code of its refusal.
type RefusedCall = fn(&mut BridgeCore) -> String;

/// Asserts that every call in `calls` is refused with `expected_code`.
fn assert_refused(bridge: &mut BridgeCore, calls: &[(&str, RefusedCall)], expected_code: &str) {
    for (method, call) in calls {
        assert_eq!(call(bridge), expected_code, "{method}");
    }
}

/// A new bridge has no scenario, and everything that needs one says so.
#[test]
fn methods_that_need_a_scenario_are_refused_before_one_is_loaded() {
    let calls: [(&str, RefusedCall); 7] = [
        ("get_scenario_summary", |bridge| {
            failure_code(bridge.get_scenario_summary())
        }),
        ("get_scenario_reference", |bridge| {
            failure_code(bridge.get_scenario_reference())
        }),
        ("get_asset_manifest", |bridge| {
            failure_code(bridge.get_asset_manifest())
        }),
        ("get_asset_png", |bridge| {
            failure_code(bridge.get_asset_png("main"))
        }),
        ("start_match", |bridge| {
            failure_code(bridge.start_match(&start_request(BOTH_SIDES).to_string()))
        }),
        ("load_match", |bridge| {
            let save = save_with_foreign_key(&sandbox_bundle());
            failure_code(bridge.load_match(&save, &load_request(BOTH_SIDES).to_string()))
        }),
        ("open_replay_from_save", |bridge| {
            let save = save_with_foreign_key(&sandbox_bundle());
            failure_code(bridge.open_replay_from_save(&save))
        }),
    ];
    assert_refused(&mut BridgeCore::new(), &calls, "SCENARIO_NOT_LOADED");
}

/// With a scenario and no match, everything that reads or changes a match is refused.
#[test]
fn methods_that_need_a_match_are_refused_without_one() {
    let calls: [(&str, RefusedCall); 13] = [
        ("get_match_status", |bridge| {
            failure_code(bridge.get_match_status())
        }),
        ("get_render_data", |bridge| {
            let viewer = json!({ "kind": "side", "side_id": "allies" });
            let request = json!({ "source": "live", "viewer": viewer });
            failure_code(bridge.get_render_data(&request.to_string()))
        }),
        ("get_observer_view", |bridge| {
            failure_code(bridge.get_observer_view("live"))
        }),
        ("play_standard_ai_turn", |bridge| {
            failure_code(bridge.play_standard_ai_turn("{}"))
        }),
        ("plan_strategic_fallback", |bridge| {
            failure_code(
                bridge.plan_strategic_fallback(&planner_request("allies", "uk", 1).to_string()),
            )
        }),
        ("plan_theater_fallback", |bridge| {
            let mut request = planner_request("allies", "uk", 1);
            request["theater_command_id"] = json!("uk_theater_west");
            failure_code(bridge.plan_theater_fallback(&request.to_string()))
        }),
        ("save_match", |bridge| failure_code(bridge.save_match())),
        ("export_turn_bundle", |bridge| {
            failure_code(bridge.export_turn_bundle(1))
        }),
        ("import_turn_bundle", |bridge| {
            failure_code(bridge.import_turn_bundle(&first_bundle()))
        }),
        ("open_replay_from_match", |bridge| {
            failure_code(bridge.open_replay_from_match())
        }),
        ("record_staff_dispatch", |bridge| {
            let request = dispatch_request("allies", "uk", "Hold the coast.");
            failure_code(bridge.record_staff_dispatch(&request.to_string()))
        }),
        ("set_memory_envelope", |bridge| {
            let bank = make_memory_envelope("allies", "uk", 1, MemoryBankKind::Intel, "{}");
            failure_code(bridge.set_memory_envelope("allies", &json!(bank).to_string()))
        }),
        ("get_staff_records", |bridge| {
            let request = json!({ "source": "live", "side_id": "allies" });
            failure_code(bridge.get_staff_records(&request.to_string()))
        }),
    ];
    let mut bridge = bridge_with_scenario(&sandbox_bundle());
    assert_refused(&mut bridge, &calls, "MATCH_NOT_OPEN");
}

/// Makes the bundle of the first turn of a sandbox match on another bridge.
fn first_bundle() -> String {
    let mut other_host = bridge_with_match(&sandbox_bundle(), BOTH_SIDES);
    send_operations(&mut other_host, &["end_turn"]);
    other_host
        .export_turn_bundle(1)
        .expect("the closed turn is exported")
}

/// A live match is no replay: everything that reads a replay is refused without one.
#[test]
fn methods_that_need_a_replay_are_refused_without_one() {
    let calls: [(&str, RefusedCall); 6] = [
        ("get_replay_status", |bridge| {
            failure_code(bridge.get_replay_status())
        }),
        ("move_replay", |bridge| {
            failure_code(bridge.move_replay(r#"{"kind":"step_forward"}"#))
        }),
        ("get_replay_fow_view", |bridge| {
            failure_code(bridge.get_replay_fow_view("allies"))
        }),
        ("get_observer_view", |bridge| {
            failure_code(bridge.get_observer_view("replay"))
        }),
        ("get_render_data", |bridge| {
            let request = json!({ "source": "replay", "viewer": { "kind": "observer" } });
            failure_code(bridge.get_render_data(&request.to_string()))
        }),
        ("get_staff_records", |bridge| {
            let request = json!({ "source": "replay", "side_id": "allies" });
            failure_code(bridge.get_staff_records(&request.to_string()))
        }),
    ];
    let mut bridge = bridge_with_match(&sandbox_bundle(), BOTH_SIDES);
    assert_refused(&mut bridge, &calls, "REPLAY_NOT_OPEN");
}

/// Closing a match or a replay that is not open succeeds and keeps the scenario.
#[test]
fn closing_empty_slots_does_nothing() {
    let mut bridge = BridgeCore::new();
    let summary = answer(bridge.load_scenario(&archive_of(&sandbox_bundle())));
    assert!(bridge.close_match().is_ok());
    assert!(bridge.close_replay().is_ok());
    assert_eq!(answer(bridge.get_scenario_summary()), summary);
}

/// Closing the live match empties its slot; the scenario stays and starts the next match.
#[test]
fn closed_match_is_gone_and_another_can_start() {
    let mut bridge = bridge_with_match(&sandbox_bundle(), BOTH_SIDES);
    assert!(bridge.close_match().is_ok());
    assert_eq!(failure_code(bridge.get_match_status()), "MATCH_NOT_OPEN");
    answer(bridge.start_match(&start_request(BOTH_SIDES).to_string()));
    assert_eq!(match_status(&mut bridge)["turn_seq"], 0);
}

/// The memory figure can be read before anything is loaded.
#[test]
fn memory_statistics_give_a_whole_number_of_pages() {
    let statistics = answer(BridgeCore::new().get_memory_statistics());
    assert!(statistics["linear_memory_pages"].is_u64(), "{statistics}");
}

/// The version is the constant that the whole workspace is built with.
#[test]
fn version_is_that_of_the_protocol_types() {
    assert_eq!(
        BridgeCore::new().abi_version(),
        tactical_executor::PROTOCOL_ABI_VERSION
    );
}
