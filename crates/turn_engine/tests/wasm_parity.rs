//! Native (`x86_64`) and `wasm32-unknown-unknown` cross-architecture determinism and parity
//! suite asserting bit-identical canonical `WorldStateHash` across land-only `GroundSliceEngine`
//! parity, multi-domain `TurnEngine` action-only replay, an independent frozen-domain-crate
//! reference oracle, and pinned cross-architecture SHA-256 hex digests (`G-4`, `G-6`, `INV-1`).

mod common;

use campaign_and_events::{
    evaluate_campaign_events, evaluate_capitulations, evaluate_victory, execute_campaign_action,
    resolve_expired_pending_decisions,
};
use common::{
    add_atlantic_convoy_route, land_only_parity_bundle, major_nation, safe_i64, sandbox_bundle,
    slug,
};
use economy_and_production::{
    advance_power_production_queue, execute_economy_action, resolve_convoy_routes,
    start_power_economy_turn,
};
use fog_of_war::SimulationEngine;
use ground_and_supply::{
    GroundSliceEngine, compute_next_turn_cursor, execute_ground_action, initialize_land_state,
    run_land_turn_transition,
};
use naval_and_air_ops::{
    execute_naval_air_action, expire_air_interdiction, expire_power_missions,
    resolve_convoy_operations,
};
use sim_core::{
    CampaignAction, CommandableEntityRef, EconomyAction, GroundAction, HexCoord, NavalAirAction,
    ScenarioBundle, StaticScenario, TurnAction, WorldState, WorldStateHash,
};
use turn_engine::{ReplayStep, replay_from_static_scenario, replay_steps};

/// Pinned cross-architecture SHA-256 hex digest for the 2-round land-only parity scenario
/// (`match_seed = 601`), verified identically on native and `wasm32-unknown-unknown`.
const EXPECTED_LAND_PARITY_HASH_HEX: &str =
    "aeedfcbadf680f49b26585501cb40af907a8333ccff9e01360c22355ed0e87e0";

/// Pinned cross-architecture SHA-256 hex digest for the 2-round multi-domain scenario
/// (`match_seed = 602`), verified identically on native and `wasm32-unknown-unknown`.
const EXPECTED_MULTI_DOMAIN_HASH_HEX: &str =
    "5b5a490cd28d2582446c7317fdb38fe39d99c9a56dd2ce8ca01082ad7bef4746";

/// Builds the 2-round land-only [`ReplayStep`] sequence shared between `GroundSliceEngine` and
/// `TurnEngine`.
fn land_parity_steps() -> Vec<ReplayStep> {
    vec![
        ReplayStep::BeginStage2,
        ReplayStep::Action(TurnAction::Ground {
            action: GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: slug("canada_infantry_1"),
                },
                new_command_node_id: slug("uk_theater_reserve"),
            },
        }),
        ReplayStep::FinishStage2,
        ReplayStep::Action(TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(3, 1)],
            },
        }),
        ReplayStep::Action(TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("canada_infantry_1"),
            },
        }),
        ReplayStep::EndTurn,
        ReplayStep::EndTurn,
        ReplayStep::Action(TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("germany_infantry_1"),
                path: vec![HexCoord::new(8, 1)],
            },
        }),
        ReplayStep::EndTurn,
    ]
}

/// Builds the canonical 2-round multi-domain [`ScenarioBundle`] with active USA -> UK convoys.
fn multi_domain_bundle() -> ScenarioBundle {
    let mut bundle = sandbox_bundle();
    bundle
        .factions
        .major_powers
        .get_mut("usa")
        .expect("usa")
        .initial_belligerent = true;
    add_atlantic_convoy_route(&mut bundle);
    bundle
}

/// Builds the 2-round multi-domain [`ReplayStep`] sequence exercising all four domains and round
/// rollover.
fn multi_domain_steps() -> Vec<ReplayStep> {
    vec![
        ReplayStep::BeginStage2,
        ReplayStep::Action(TurnAction::Economy {
            action: EconomyAction::InvestResearch {
                tech_track_id: slug("armor"),
                ic_spend: safe_i64(10),
            },
        }),
        ReplayStep::Action(TurnAction::Campaign {
            action: CampaignAction::InfluenceMinor {
                minor_nation_id: slug("norway"),
                ic_spend: safe_i64(10),
            },
        }),
        ReplayStep::Action(TurnAction::Ground {
            action: GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: slug("uk_infantry_1"),
                },
                new_command_node_id: slug("uk_theater_reserve"),
            },
        }),
        ReplayStep::FinishStage2,
        ReplayStep::Action(TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(3, 1)],
            },
        }),
        ReplayStep::Action(TurnAction::NavalAir {
            action: NavalAirAction::AssembleTaskForce {
                port_hex: HexCoord::new(5, 5),
                ship_ids: vec![slug("uk_destroyer_1")],
                sea_hex: HexCoord::new(6, 5),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
        }),
        ReplayStep::EndTurn,
        ReplayStep::Action(TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("usa_infantry_1"),
            },
        }),
        ReplayStep::EndTurn,
        ReplayStep::Action(TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("germany_infantry_1"),
                path: vec![HexCoord::new(8, 1)],
            },
        }),
        ReplayStep::EndTurn,
    ]
}

/// Executes one end-of-turn transition on the frozen-domain oracle in exact `design.md` §2.3.3
/// phase order (including round rollover Phase B when `next_cursor.turn > completed_turn`).
fn oracle_complete_power_turn(world: &mut WorldState) {
    let completed_turn = world.turn_meta().turn;
    let completed_side = world.turn_meta().active_side;
    let completed_power = world.turn_meta().active_power.clone();

    let _ = resolve_expired_pending_decisions(world, &completed_power)
        .expect("oracle expired decisions");
    let _ =
        advance_power_production_queue(world, &completed_power).expect("oracle production queue");
    let _ = evaluate_capitulations(world).expect("oracle capitulations");
    let _ = evaluate_victory(world, false).expect("oracle mid-round victory");

    let next_cursor = compute_next_turn_cursor(world).expect("oracle next cursor");
    let is_round_rollover = next_cursor.turn > completed_turn;
    if is_round_rollover {
        let _ = resolve_convoy_operations(world).expect("oracle convoy operations");
        let _ = resolve_convoy_routes(world).expect("oracle convoy routes");
        let _ = evaluate_victory(world, true).expect("oracle end-of-round victory");
    }
    if next_cursor.active_side != completed_side || is_round_rollover {
        expire_air_interdiction(world, next_cursor.active_side)
            .expect("oracle expire air interdiction");
    }
    run_land_turn_transition(world, &next_cursor).expect("oracle land turn transition");
    expire_power_missions(world, &next_cursor.active_power).expect("oracle expire power missions");

    if is_round_rollover {
        let _ = evaluate_campaign_events(world).expect("oracle round-start campaign events");
        let _ = evaluate_capitulations(world).expect("oracle round-start capitulations");
        let _ = evaluate_victory(world, false).expect("oracle round-start victory");
    }
    let _ = start_power_economy_turn(world, &next_cursor.active_power)
        .expect("oracle start power economy");
}

/// Runs the Turn-1/Round-2 multi-domain sequence directly against the frozen `sim_core` and four
/// simulation domain crates in exact `design.md` §2.3 phase order as an independent hash oracle.
fn compute_independent_multi_domain_oracle_hash(match_seed: u64) -> WorldStateHash {
    let mut world = WorldState::from_scenario(multi_domain_bundle(), match_seed).expect("world");

    initialize_land_state(&mut world).expect("oracle initialize land state");
    let _ = evaluate_campaign_events(&mut world).expect("oracle round 1 campaign events");
    let _ = evaluate_capitulations(&mut world).expect("oracle round 1 capitulations");
    let _ = evaluate_victory(&mut world, false).expect("oracle round 1 victory");
    let _ = start_power_economy_turn(&mut world, &slug("uk")).expect("oracle uk opening economy");

    for step in multi_domain_steps() {
        match step {
            ReplayStep::BeginStage2 | ReplayStep::FinishStage2 => {}
            ReplayStep::Action(TurnAction::Economy { action }) => {
                let _ = execute_economy_action(&mut world, &action).expect("oracle economy action");
                let _ = world
                    .advance_action_seq()
                    .expect("oracle advance action_seq");
            }
            ReplayStep::Action(TurnAction::Campaign { action }) => {
                let _ =
                    execute_campaign_action(&mut world, &action).expect("oracle campaign action");
                let _ = world
                    .advance_action_seq()
                    .expect("oracle advance action_seq");
            }
            ReplayStep::Action(TurnAction::Ground { action }) => {
                let _ = execute_ground_action(&mut world, &action).expect("oracle ground action");
                let _ = world
                    .advance_action_seq()
                    .expect("oracle advance action_seq");
            }
            ReplayStep::Action(TurnAction::NavalAir { action }) => {
                let _ =
                    execute_naval_air_action(&mut world, &action).expect("oracle naval/air action");
                let _ = world
                    .advance_action_seq()
                    .expect("oracle advance action_seq");
            }
            ReplayStep::EndTurn => oracle_complete_power_turn(&mut world),
        }
    }

    world.verify_cinv6().expect("oracle CINV-6 holds");
    world.compute_hash()
}

/// Verifies bit-identical land-only `WorldStateHash` parity between `TurnEngine` and
/// `GroundSliceEngine` alongside a pinned SHA-256 hex digest on native and `wasm32` (`G-4`,
/// `G-6`, `INV-1`).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn wasm_land_only_turn_engine_matches_ground_slice_engine_and_pinned_digest() {
    let scenario =
        StaticScenario::from_bundle(land_only_parity_bundle()).expect("land parity scenario");
    let steps = land_parity_steps();

    let mut ground_engine =
        GroundSliceEngine::from_static_scenario(scenario.clone(), 601).expect("GroundSliceEngine");
    for step in &steps {
        match step {
            ReplayStep::BeginStage2 => ground_engine.begin_stage2().expect("begin Stage 2"),
            ReplayStep::FinishStage2 => {
                let _ = ground_engine.finish_stage2().expect("finish Stage 2");
            }
            ReplayStep::Action(action) => {
                let _ = ground_engine.apply_action(action).expect("apply action");
            }
            ReplayStep::EndTurn => {
                let _ = ground_engine.end_turn().expect("end turn");
            }
        }
    }
    let expected_hash = ground_engine.state_hash();
    assert_eq!(
        expected_hash.to_hex(),
        EXPECTED_LAND_PARITY_HASH_HEX,
        "GroundSliceEngine land parity digest must match pinned cross-architecture literal"
    );

    let mut replay_ground_engine =
        GroundSliceEngine::from_static_scenario(scenario.clone(), 601).expect("GroundSliceEngine");
    let ground_outcome =
        replay_steps(&mut replay_ground_engine, &steps).expect("replay on GroundSliceEngine");
    let (_, turn_engine_outcome) =
        replay_from_static_scenario(scenario, 601, &steps).expect("replay on TurnEngine");

    assert_eq!(ground_outcome.final_state_hash, expected_hash);
    assert_eq!(turn_engine_outcome, ground_outcome);
}

/// Verifies bit-identical multi-domain replay determinism across repeated runs, the independent
/// frozen-domain-crate oracle, and the pinned cross-architecture SHA-256 hex digest on native and
/// `wasm32` (`G-5`, `G-6`, `INV-1`).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn wasm_multi_domain_replay_matches_independent_oracle_and_pinned_digest() {
    let oracle_hash = compute_independent_multi_domain_oracle_hash(602);
    assert_eq!(
        oracle_hash.to_hex(),
        EXPECTED_MULTI_DOMAIN_HASH_HEX,
        "independent domain-crate oracle digest must match pinned cross-architecture literal"
    );

    let scenario =
        StaticScenario::from_bundle(multi_domain_bundle()).expect("multi-domain static scenario");
    let steps = multi_domain_steps();

    let (_, first_outcome) =
        replay_from_static_scenario(scenario.clone(), 602, &steps).expect("first replay");
    let (_, second_outcome) =
        replay_from_static_scenario(scenario, 602, &steps).expect("second replay");

    assert_eq!(first_outcome, second_outcome);
    assert_eq!(first_outcome.final_state_hash, oracle_hash);
    assert_eq!(
        first_outcome.final_state_hash.to_hex(),
        EXPECTED_MULTI_DOMAIN_HASH_HEX
    );
}
