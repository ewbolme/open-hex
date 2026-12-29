//! Native and `wasm32-unknown-unknown` cross-architecture determinism and fail-closed parity
//! suite verifying bit-identical multi-turn convoy, extraction, factory scaling, R&D, action
//! execution, and production deployment outcomes against an independent `sim_core` reference
//! `WorldStateHash` (`G-1`, `INV-1`, `INV-2`, `INV-3`, `INV-4`, `INV-5`, `INV-6`).

mod common;

use common::{
    add_usa_to_uk_convoy, economy_sandbox_bundle, economy_sandbox_world, major_nation,
    material_map, safe_i64, sandbox_hex_id, set_power_stockpile, slug,
};
use economy_and_production::{
    DeployedEntityRef, EconomyActionValidator, EconomyErrorCode, InfraRepairQuoteInput,
    ReinforceBaseCosts, advance_power_production_queue, compute_infra_repair_points,
    compute_reinforce_cost, execute_economy_action, resolve_convoy_routes,
    start_power_economy_turn,
};
use fog_of_war::{FowSession, ValidationErrorCode};
use sim_core::{
    EconomyAction, HexCoord, PlayableSide, PortShipState, RefitEntityRef, TurnAction, VeterancyXp,
    WorldState, WorldStateHash,
};

/// Initializes the canonical 2-turn playthrough starting world for `match_seed`.
fn setup_playthrough_world(match_seed: u64) -> WorldState {
    let mut bundle = economy_sandbox_bundle();
    add_usa_to_uk_convoy(&mut bundle);
    let mut world = WorldState::from_scenario(bundle, match_seed).expect("playthrough world");
    world
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("USA enters war");
    world
        .set_convoy_interdiction_bps(&slug("convoy_usa_uk"), 1_000)
        .expect("set 10% convoy interdiction");
    world
        .set_hex_factories(sandbox_hex_id(0, 0), 3, 8)
        .expect("set London factories");
    world
        .set_hex_infra_damage(sandbox_hex_id(0, 0), 20)
        .expect("damage London by 20");
    for coordinate in [
        HexCoord::new(0, 0),
        HexCoord::new(2, 1),
        HexCoord::new(3, 1),
    ] {
        let hex_id = world.hex_id(coordinate).expect("valid hex");
        world
            .set_hex_supply_level(hex_id, 80)
            .expect("supply UK hex");
    }
    world
        .set_ground_unit_strength_and_xp(
            &slug("uk_infantry_1"),
            6_000,
            VeterancyXp::new(4_000).expect("4_000 xp"),
            None,
            Some(false),
        )
        .expect("damage uk_infantry_1");
    world
        .set_tech_progress_ic(&slug("uk"), &slug("armor"), 115)
        .expect("seed armor breakthrough progress");
    world
}

/// Runs the scripted 2-turn economy, convoy, R&D, action, and production queue sequence,
/// returning the final `WorldState` and intermediate `WorldStateHash` checkpoints.
fn run_economy_playthrough(match_seed: u64) -> (WorldState, Vec<WorldStateHash>) {
    let mut world = setup_playthrough_world(match_seed);
    let mut hashes = vec![world.compute_hash()];

    let convoy_report = resolve_convoy_routes(&mut world).expect("Turn 1 convoy resolution");
    assert_eq!(convoy_report.routes[0].delivered_fuel, 45);
    hashes.push(world.compute_hash());

    let turn1_economy_report =
        start_power_economy_turn(&mut world, &slug("uk")).expect("Turn 1 UK economy tick");
    assert_eq!(turn1_economy_report.produced_ic, 64);
    assert_eq!(turn1_economy_report.breakthroughs.len(), 1);
    hashes.push(world.compute_hash());

    let actions = [
        EconomyAction::RepairInfra {
            hex: HexCoord::new(0, 0),
            ic_spend: safe_i64(10),
        },
        EconomyAction::ReinforceGroundUnit {
            unit_id: slug("uk_infantry_1"),
        },
        EconomyAction::RefitEntity {
            target: RefitEntityRef::GroundUnit {
                id: slug("uk_armor_1"),
            },
        },
        EconomyAction::QueueProduction {
            unit_type_id: slug("transport"),
            target_hex: HexCoord::new(5, 5),
            command_node_id: slug("uk_theater_west"),
            owner_nation: major_nation("uk"),
        },
        EconomyAction::InvestResearch {
            tech_track_id: slug("industry"),
            ic_spend: safe_i64(4),
        },
    ];
    for action in &actions {
        execute_economy_action(&mut world, action).expect("Turn 1 economy action");
    }
    hashes.push(world.compute_hash());

    let queue_report =
        advance_power_production_queue(&mut world, &slug("uk")).expect("Turn 1 queue deployment");
    assert_eq!(
        queue_report.deployed,
        vec![DeployedEntityRef::PortShip(slug("dyn_s_1"))]
    );
    hashes.push(world.compute_hash());

    world
        .advance_turn(2, PlayableSide::Allies, slug("uk"))
        .expect("advance to Turn 2 UK");
    let turn2_economy_report =
        start_power_economy_turn(&mut world, &slug("uk")).expect("Turn 2 UK economy tick");
    assert_eq!(turn2_economy_report.produced_ic, 72);
    hashes.push(world.compute_hash());

    world
        .verify_cinv6()
        .expect("CINV-6 must hold at end of playthrough");
    (world, hashes)
}

/// Independently constructs the exact expected Turn-2 `WorldState` of [`run_economy_playthrough`]
/// using solely `sim_core` mutators and closed-form analytical calculations.
fn build_expected_playthrough_world(match_seed: u64) -> WorldState {
    let mut expected = setup_playthrough_world(match_seed);

    set_power_stockpile(
        &mut expected,
        "usa",
        material_map(&[("raw_materials", 180), ("steel", 120), ("aluminum", 80)]),
        350,
        9_000,
        0,
        0,
    );
    set_power_stockpile(
        &mut expected,
        "uk",
        material_map(&[("raw_materials", 229), ("steel", 125), ("aluminum", 60)]),
        285,
        6_240,
        72,
        10_000,
    );
    expected
        .set_hex_infra_damage(sandbox_hex_id(0, 0), 10)
        .expect("London repaired to 10");
    expected
        .set_ground_unit_strength_and_xp(
            &slug("uk_infantry_1"),
            8_500,
            VeterancyXp::new(2_823).expect("diluted xp"),
            None,
            Some(true),
        )
        .expect("reinforced uk_infantry_1");
    expected
        .advance_unlocked_tech_tier(&slug("uk"), &slug("armor"), 1)
        .expect("unlock armor tier 1");
    expected
        .set_tech_progress_ic(&slug("uk"), &slug("armor"), 30)
        .expect("Turn 2 armor progress");
    expected
        .set_tech_progress_ic(&slug("uk"), &slug("industry"), 4)
        .expect("invested industry progress");
    expected
        .set_ground_unit_strength_and_xp(
            &slug("uk_armor_1"),
            10_000,
            VeterancyXp::ZERO,
            Some(1),
            Some(true),
        )
        .expect("refitted uk_armor_1");
    let deployed_ship_id = expected.allocate_ship_id().expect("allocate dyn_s_1");
    expected
        .add_port_ship(
            deployed_ship_id,
            PortShipState {
                unit_type_id: slug("transport"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_west"),
                port_hex: sandbox_hex_id(5, 5),
                hp_bps: 10_000,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
            },
        )
        .expect("add deployed transport dyn_s_1");
    expected
        .advance_turn(2, PlayableSide::Allies, slug("uk"))
        .expect("advance expected world to Turn 2 UK");
    expected
        .verify_cinv6()
        .expect("expected reference world satisfies CINV-6");
    expected
}

/// Verifies multi-turn convoy, extraction, factory scaling, R&D, action execution, and production
/// deployment match an independent analytical `sim_core` reference `WorldStateHash` bit-for-bit
/// across native `x86_64` and `wasm32-unknown-unknown` (`G-1`, `INV-1`, `INV-3`, `INV-4`, `INV-5`,
/// `INV-6`).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn wasm_multi_turn_economy_playthrough_matches_independent_reference_hash() {
    let expected_reference = build_expected_playthrough_world(901);
    let (first_world, first_hashes) = run_economy_playthrough(901);
    let (_, second_hashes) = run_economy_playthrough(901);

    assert_eq!(first_world.turn_meta().turn, 2);
    assert_eq!(first_world.economy().stockpiles["uk"].available_ic, 72);
    assert_eq!(
        first_world.entities().ground_units["uk_armor_1"].refit_tier,
        1
    );
    assert!(first_world.entities().port_ships.contains_key("dyn_s_1"));
    assert_eq!(first_hashes, second_hashes);
    assert_eq!(
        first_world.compute_hash(),
        expected_reference.compute_hash(),
        "playthrough must match independent sim_core reference WorldStateHash bit-for-bit"
    );
}

/// Verifies invalid helper, validator, and executor inputs fail closed with exact error codes
/// without panicking across native and `wasm32` (`G-1`, `INV-1`, `INV-2`).
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn wasm_invalid_economy_inputs_fail_closed_without_panicking() {
    let repair_error = compute_infra_repair_points(InfraRepairQuoteInput {
        ic_spend: 10,
        cost_per_step: 0,
    })
    .expect_err("zero cost_per_step must fail");
    assert_eq!(repair_error.code, EconomyErrorCode::PreconditionFailed);

    let empty_materials = material_map(&[]);
    let reinforce_error = compute_reinforce_cost(
        ReinforceBaseCosts {
            ic_cost: 40,
            manpower_cost: 1_000,
            material_costs: &empty_materials,
        },
        10_000,
    )
    .expect_err("full strength must fail");
    assert_eq!(reinforce_error.code, EconomyErrorCode::PreconditionFailed);

    let mut world = economy_sandbox_world(902);
    let session = FowSession::new(world.clone());
    let validation_error = session
        .validate_action(
            &EconomyActionValidator,
            &TurnAction::Economy {
                action: EconomyAction::BuildMilitaryFactory {
                    hex: HexCoord::new(99, 99),
                    count: 1,
                },
            },
        )
        .expect_err("out-of-bounds hex must fail validation");
    assert_eq!(validation_error.code(), ValidationErrorCode::OutOfBounds);

    world
        .set_victor(PlayableSide::Allies)
        .expect("declare victor");
    let hash_before = world.compute_hash();
    let ended_error = execute_economy_action(
        &mut world,
        &EconomyAction::InvestResearch {
            tech_track_id: slug("industry"),
            ic_spend: safe_i64(10),
        },
    )
    .expect_err("ended match must fail with MatchEnded");
    assert_eq!(ended_error.code, EconomyErrorCode::MatchEnded);
    assert_eq!(world.compute_hash(), hash_before);
}
