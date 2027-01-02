//! A whole power turn of the Standard AI (design §2.5.1; INV-1, INV-10): its report, and the state
//! that the match is left in after every kind of end.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::bridge::{
    BOTH_SIDES, MATCH_ID, answer, bridge_with_match, failure, failure_code, match_status,
    send_operations, state_hash,
};
use common::protocol_fixtures::multi_domain_bundle;
use common::scenario::{MATCH_SEED, add_decision, overflowing_economy, small_war, static_scenario};
use common::sessions::{
    american_victory_bundle, armed_bridge, bridge_with_save, overfill_british_industry,
    save_with_changed_world, save_with_foreign_key, small_war_match,
};
use common::staff::defensive_standing_orders;
use match_protocol::MatchSession;
use scenario_schema::EventEffect;
use serde_json::{Value, json};
use sim_core::{PlayableSide, ScenarioBundle};
use standard_ai::{PowerTurnReport, StandingOrderSummary, TurnOptions, play_power_turn};
use turn_engine::ReplayStep;
use wasm_bridge::BridgeCore;

/// Plays the active power's turn without prior standing orders.
fn play(bridge: &mut BridgeCore) -> Value {
    answer(bridge.play_standard_ai_turn("{}"))
}

/// Plays the first turn of a match on `bundle` natively, with the given standing orders, and returns
/// the AI's report and the result of ending the turn.
fn native_first_turn(
    bundle: ScenarioBundle,
    prior_standing_orders: Option<StandingOrderSummary>,
) -> (PowerTurnReport, Value) {
    let mut session = MatchSession::new(static_scenario(bundle), MATCH_ID, MATCH_SEED)
        .expect("fixture: the match starts");
    let options = TurnOptions {
        match_seed: MATCH_SEED,
        prior_standing_orders,
    };
    let report = play_power_turn(&mut session.recording_engine_mut(), &options)
        .expect("fixture: the AI plays");
    let (result, _) = session
        .end_turn("turn-1")
        .expect("fixture: the turn closes");
    let state_hash = session.state_hash();
    let end_turn = json!({
        "completed_turn": result.completed_turn,
        "completed_power": result.completed_power,
        "completed_side_id": result.completed_side_id,
        "transient_reveals_cleared": result.transient_reveals_cleared,
        "turn_event_log": result.turn_event_log,
        "combat_reports": result.combat_reports,
        "next_turn": result.next_turn,
        "next_active_side": result.next_active_side,
        "next_active_power": result.next_active_power,
        "state_hash": state_hash,
    });
    (report, end_turn)
}

/// The turn is the one that the AI plays natively, and the report says all that the design names.
#[test]
fn report_equals_the_turn_played_natively() {
    let (report, end_turn) = native_first_turn(small_war(), None);
    let is_action = |step: &&ReplayStep| matches!(step, ReplayStep::Action(_));
    let mut bridge = small_war_match();
    let played = play(&mut bridge);
    assert_eq!(
        played,
        json!({
            "side_id": "allies",
            "major_power_id": "uk",
            "turn": 1,
            "turn_seq": 1,
            "actions_applied": report.steps.iter().filter(is_action).count(),
            "dropped_candidates": report.dropped_candidates,
            "degraded_objectives": report.degraded_objectives,
            "theaters_executed": report.theaters_executed,
            "units_without_orders": report.units_without_orders,
            "land_contact": report.land_contact,
            "standing_orders": report.standing_orders,
            "end_turn": end_turn,
            "ai_error": null,
            "prior_standing_orders_used": false,
            "status": match_status(&mut bridge),
        })
    );
}

/// The turn is closed and recorded under its number.
#[test]
fn played_turn_is_closed_under_its_number() {
    let mut bridge = small_war_match();
    play(&mut bridge);
    let bundle = answer(bridge.export_turn_bundle(1));
    assert_eq!(bundle["header"]["idempotency_key"], "turn-1");
    assert_eq!(match_status(&mut bridge)["active_power"], "germany");
}

/// A side that is not local is not played.
#[test]
fn turn_of_a_side_that_is_not_local_is_refused() {
    let mut bridge = bridge_with_match(&small_war(), &["axis"]);
    let before = match_status(&mut bridge);
    assert_eq!(
        failure_code(bridge.play_standard_ai_turn("{}")),
        "SIDE_NOT_LOCAL"
    );
    assert_eq!(match_status(&mut bridge), before);
}

/// Standing orders of High Command reach the AI: it plays the turn that it plays natively under
/// them, which is not the turn that it plays without them.
#[test]
fn prior_standing_orders_change_the_turn_as_they_do_natively() {
    let prior_orders = defensive_standing_orders();
    let request = json!({ "prior_standing_orders": prior_orders });
    let (_, end_without_orders) = native_first_turn(small_war(), None);
    let (report, end_turn) = native_first_turn(small_war(), Some(prior_orders));
    assert_ne!(end_turn["state_hash"], end_without_orders["state_hash"]);

    let played = answer(small_war_match().play_standard_ai_turn(&request.to_string()));
    assert_eq!(played["end_turn"], end_turn);
    assert_eq!(played["standing_orders"], json!(report.standing_orders));
    assert_eq!(played["prior_standing_orders_used"], true);
}

/// Standing orders that do not fit their type count as none; the turn is played all the same.
#[test]
fn prior_standing_orders_that_do_not_fit_count_as_none() {
    let without_orders = play(&mut small_war_match());
    for misfit in [
        json!("attack"),
        json!({ "side_id": "allies" }),
        json!([1, 2]),
    ] {
        let request = json!({ "prior_standing_orders": misfit });
        let played = answer(small_war_match().play_standard_ai_turn(&request.to_string()));
        assert_eq!(played, without_orders, "{request}");
    }
}

/// A match that the AI wins inside its turn is sealed and has no end of turn.
#[test]
fn turn_that_wins_the_match_is_sealed_and_not_ended() {
    let mut bundle = small_war();
    let winner = PlayableSide::Allies;
    add_decision(
        &mut bundle,
        "peace",
        "uk",
        vec![EventEffect::TriggerVictory { winner }],
    );
    let played = play(&mut bridge_with_match(&bundle, BOTH_SIDES));
    assert_eq!(played["end_turn"], Value::Null);
    assert_eq!(played["ai_error"], Value::Null);
    assert_eq!(
        [&played["status"]["victor"], &played["status"]["sealed"]],
        [&json!("allies"), &json!(true)]
    );
}

/// A won turn whose seal fails is still reported; the match has ended and is not sealed.
#[test]
fn won_turn_that_cannot_be_sealed_is_reported() {
    let bundle = american_victory_bundle();
    let mut bridge = bridge_with_save(&bundle, &save_with_foreign_key(&bundle));
    let played = play(&mut bridge);
    assert_eq!(played["end_turn"], Value::Null);
    assert_eq!([&played["turn_seq"], &played["status"]["turn_seq"]], [2, 1]);
    assert_eq!(played["status"]["sealed"], false);
}

/// An AI that fails on a sound match does not stop it: the turn is ended once and the report
/// carries the error. Here the industry is larger than any view can show.
#[test]
fn ai_error_on_a_sound_match_is_reported_and_the_turn_is_ended() {
    let bundle = small_war();
    let save = save_with_changed_world(&bundle, &["turn-1", "turn-2"], overfill_british_industry);
    let mut bridge = bridge_with_save(&bundle, &save);
    let played = play(&mut bridge);
    assert_eq!(played["ai_error"]["code"], "ENGINE_FAULT");
    assert_eq!(played["end_turn"]["completed_power"], "uk");
    let counts = [
        "dropped_candidates",
        "degraded_objectives",
        "theaters_executed",
        "units_without_orders",
        "land_contact",
    ];
    assert!(
        counts.iter().all(|count| played[count].is_null()),
        "{played}"
    );
    assert_eq!(match_status(&mut bridge)["turn_seq"], 3);
}

/// An AI error on a sound match whose turn cannot be closed either, because its key is taken, closes
/// the match, so that no half-played turn takes orders.
#[test]
fn ai_error_in_a_turn_whose_key_is_taken_closes_the_match() {
    let bundle = small_war();
    let save = save_with_changed_world(&bundle, &["turn-1", "turn-3"], overfill_british_industry);
    let mut bridge = bridge_with_save(&bundle, &save);
    let error = failure(bridge.play_standard_ai_turn("{}"));
    assert_eq!(error["code"], "STANDARD_AI_ERROR");
    assert_eq!(error["standard_ai_error_code"], "ENGINE_FAULT");
    assert_eq!(
        [&error["turn_discarded"], &error["match_closed"]],
        [false, true]
    );
    assert_eq!(failure_code(bridge.get_match_status()), "MATCH_NOT_OPEN");
}

/// An AI error that leaves the engine broken discards the turn: the match is back at its boundary,
/// and passing the turn without orders goes on from there.
#[test]
fn ai_error_on_a_broken_engine_discards_the_turn() {
    let mut bridge = armed_bridge();
    let hash = state_hash(&mut bridge);
    let error = failure(bridge.play_standard_ai_turn("{}"));
    assert_eq!(error["code"], "STANDARD_AI_ERROR");
    assert_eq!(error["standard_ai_error_code"], "TACTICAL_FAULT");
    assert_eq!(
        [&error["turn_discarded"], &error["match_closed"]],
        [true, false]
    );
    assert_eq!(state_hash(&mut bridge), hash);
    send_operations(&mut bridge, &["end_turn"]);
}

/// A turn that the AI finished and the engine cannot end is discarded.
#[test]
fn finished_turn_that_breaks_the_engine_at_its_end_is_discarded() {
    let mut bridge = bridge_with_match(&overflowing_economy("germany"), BOTH_SIDES);
    let hash = state_hash(&mut bridge);
    let error = failure(bridge.play_standard_ai_turn("{}"));
    assert_eq!(error["code"], "MATCH_PROTOCOL_ERROR");
    assert_eq!(error["match_protocol_error_code"], "SESSION_POISONED");
    assert_eq!(
        [&error["turn_discarded"], &error["match_closed"]],
        [true, false]
    );
    let status = match_status(&mut bridge);
    assert_eq!([&status["turn_seq"], &status["open_turn_steps"]], [0, 0]);
    assert_eq!(state_hash(&mut bridge), hash);
}

/// A turn that the AI finished and that cannot be closed on a sound session closes the match, so
/// that no half-played turn takes orders.
#[test]
fn finished_turn_whose_key_is_taken_closes_the_match() {
    let bundle = multi_domain_bundle();
    let mut bridge = bridge_with_save(&bundle, &save_with_foreign_key(&bundle));
    let error = failure(bridge.play_standard_ai_turn("{}"));
    assert_eq!(error["code"], "MATCH_PROTOCOL_ERROR");
    assert_eq!(error["match_protocol_error_code"], "IDEMPOTENCY_CONFLICT");
    assert_eq!(
        [&error["turn_discarded"], &error["match_closed"]],
        [false, true]
    );
    assert_eq!(failure_code(bridge.get_match_status()), "MATCH_NOT_OPEN");
}
