//! Ready matches: new ones on the usual scenarios, and those that the bridge cannot make itself,
//! which are written natively with `match_protocol` and loaded into a bridge as save files.

use match_protocol::{MatchSession, ProtocolReplayStep};
use serde_json::{Value, json};
use sim_core::{ScenarioBundle, StaticScenario, WorldDynamicState, WorldState};
use wasm_bridge::BridgeCore;

use super::bridge::{
    BOTH_SIDES, MATCH_ID, answer, bridge_with_match, bridge_with_scenario, send_accepted,
};
use super::orders::winning_answer;
use super::protocol_fixtures::{
    build_synthetic_multi_turn_save, mid_turn_victory_bundle, multi_domain_bundle,
    recompute_save_chain_hashes, repack_save_container, sandbox_bundle, slug,
};
use super::scenario::{MATCH_SEED, small_war};

/// Keys that the bridge gives to the first three turns.
pub const THREE_TURNS: [&str; 3] = ["turn-1", "turn-2", "turn-3"];

/// Starts a match on the sandbox of `match_protocol` in which both sides are local.
pub fn sandbox_match() -> BridgeCore {
    bridge_with_match(&sandbox_bundle(), BOTH_SIDES)
}

/// Starts a match on the small war of `standard_ai` in which both sides are local.
pub fn small_war_match() -> BridgeCore {
    bridge_with_match(&small_war(), BOTH_SIDES)
}

/// Builds the load request with the given local sides.
pub fn load_request(local_sides: &[&str]) -> Value {
    json!({ "local_sides": local_sides })
}

/// Loads `save` into a new bridge in which both sides are local.
pub fn bridge_with_save(bundle: &ScenarioBundle, save: &[u8]) -> BridgeCore {
    let mut bridge = bridge_with_scenario(bundle);
    answer(bridge.load_match(save, &load_request(BOTH_SIDES).to_string()));
    bridge
}

/// Writes a match on `bundle` whose first turn was closed under the key that the bridge forms for
/// the second turn, so that the second turn can never be closed (design §2.3.3).
pub fn save_with_foreign_key(bundle: &ScenarioBundle) -> Vec<u8> {
    let scenario = StaticScenario::from_bundle(bundle.clone()).expect("fixture: valid scenario");
    let mut session = MatchSession::new(scenario, MATCH_ID, MATCH_SEED).expect("fixture: starts");
    session.end_turn("turn-2").expect("fixture: turn 1 closes");
    session.to_save_bytes().expect("fixture: clean boundary")
}

/// Writes a match on `bundle` at the boundary after one turn without orders for each of `keys`,
/// with the world of that boundary altered by `change`. It makes states that no scenario can start
/// with.
pub fn save_with_changed_world(
    bundle: &ScenarioBundle,
    keys: &[&str],
    change: impl FnOnce(&mut WorldDynamicState),
) -> Vec<u8> {
    let scenario = StaticScenario::from_bundle(bundle.clone()).expect("fixture: valid scenario");
    let turns: Vec<_> = keys
        .iter()
        .map(|&key| (key, vec![ProtocolReplayStep::EndTurn {}]))
        .collect();
    let (mut header, mut body, _) =
        build_synthetic_multi_turn_save(&scenario, MATCH_ID, MATCH_SEED, &turns);
    let checkpoint = &mut body["checkpoints"][keys.len()];
    let mut world = serde_json::from_value(checkpoint["dynamic_state"].clone())
        .expect("fixture: a checkpoint holds a world");
    change(&mut world);
    let changed_hash = WorldState::from_checkpoint(scenario, world.clone())
        .expect("fixture: the changed world is valid")
        .compute_hash();
    checkpoint["dynamic_state"] = json!(world);
    checkpoint["state_hash"] = json!(changed_hash);
    body["turn_records"][keys.len() - 1]["post_state_hash"] = json!(changed_hash);
    header["latest_state_hash"] = json!(changed_hash);
    recompute_save_chain_hashes(&mut header, &mut body);
    repack_save_container(&mut header, &body, true)
}

/// Uses up the identifiers for new forces: the next order that makes a force breaks the engine.
pub fn use_up_force_identifiers(world: &mut WorldDynamicState) {
    world.turn_meta.next_entity_seq = u64::MAX;
}

/// Gives Britain more industrial capacity than any view can show.
pub fn overfill_british_industry(world: &mut WorldDynamicState) {
    let stockpile = world.economy.stockpiles.get_mut("uk");
    stockpile.expect("fixture: a British economy").available_ic = i64::MAX;
}

/// Loads a match on the sandbox with a convoy route in which Britain is active and
/// [`super::orders::assemble_task_force`] breaks the engine. Three turns are closed.
pub fn armed_bridge() -> BridgeCore {
    let bundle = multi_domain_bundle();
    let save = save_with_changed_world(&bundle, &THREE_TURNS, use_up_force_identifiers);
    bridge_with_save(&bundle, &save)
}

/// Adds to the sandbox a decision of the United States, whose turn is the second, that wins the
/// match for the Allies.
pub fn american_victory_bundle() -> ScenarioBundle {
    let mut bundle = mid_turn_victory_bundle();
    for event in bundle.events.events.values_mut() {
        if let Some(decision) = event.decision_prompt.as_mut() {
            decision.target_major_power = slug("usa");
        }
    }
    bundle
}

/// Loads a match with the given local sides in which the United States wins inside a turn that
/// cannot be closed, and lets it win: the match has ended and is not sealed (design §2.3.2).
pub fn ended_unsealed_bridge(local_sides: &[&str]) -> BridgeCore {
    let bundle = american_victory_bundle();
    let save = save_with_foreign_key(&bundle);
    let mut bridge = bridge_with_scenario(&bundle);
    answer(bridge.load_match(&save, &load_request(local_sides).to_string()));
    send_accepted(&mut bridge, &winning_answer());
    bridge
}
