//! Integration tests for unified FIFO production queue advancement
//! (`advance_power_production_queue`), 4-tier deployment hex fallback and safe deferral,
//! near-`u64::MAX` collision-skipping atomic allocation probes, post-`remove_field_hq` parent
//! preservation, and capitulated-order pruning (`prune_capitulated_production_orders`) (`G-6`,
//! `INV-1`, `INV-2`, `INV-3`, `INV-4`, `INV-6`).

mod common;

use std::collections::BTreeMap;

use common::{
    LandUnitSpawnParams, add_allied_france, build_post_remove_field_hq_world,
    economy_sandbox_bundle, economy_sandbox_world, major_nation, material_map, minor_nation,
    power_roles, queue_item, sandbox_hex_id, set_power_stockpile, slug, spawn_land_unit,
    with_checkpoint_override,
};
use economy_and_production::{
    DeployedEntityRef, EconomyErrorCode, MAX_PRODUCTION_IC_PER_ITEM_PER_TURN,
    PHASE_PRODUCTION_QUEUE_TICK, advance_power_production_queue, execute_economy_action,
    prune_capitulated_production_orders,
};
use fog_of_war::{FowError, FowSession, HexVisibility};
use sim_core::{
    EconomyAction, GroundUnitLocation, HexCoord, PlayableSide, PortShipState, ShipId, SimPhaseId,
    VeterancyXp, WorldState,
};

/// Builds a world holding colliding `dyn_s_<u64::MAX-3>` and `dyn_s_<u64::MAX-1>` ships inside an
/// active naval `TaskForce` (absent from `port_ships`).
fn world_with_near_max_task_force_ships(match_seed: u64) -> WorldState {
    let first_ship_id: ShipId = slug(&format!("dyn_s_{}", u64::MAX - 3));
    let second_ship_id: ShipId = slug(&format!("dyn_s_{}", u64::MAX - 1));
    let mut world = economy_sandbox_world(match_seed);
    for ship_id in [&first_ship_id, &second_ship_id] {
        world
            .add_port_ship(
                ship_id.clone(),
                PortShipState {
                    unit_type_id: slug("destroyer"),
                    owner_nation: major_nation("uk"),
                    command_node_id: slug("uk_theater_west"),
                    port_hex: sandbox_hex_id(5, 5),
                    hp_bps: 10_000,
                    veterancy: VeterancyXp::ZERO,
                    refit_tier: 0,
                },
            )
            .expect("add colliding ship to port");
    }
    world
        .assemble_task_force(
            slug("uk_tf_collision"),
            major_nation("uk"),
            slug("uk_theater_west"),
            sandbox_hex_id(4, 5),
            &[first_ship_id, second_ship_id],
        )
        .expect("assemble TaskForce holding colliding dyn_s_* IDs");
    set_power_stockpile(&mut world, "uk", BTreeMap::new(), 100, 1_000, 100, 10_000);
    world
}

/// Verifies FIFO IC funding capped at `MAX_PRODUCTION_IC_PER_ITEM_PER_TURN`, multi-domain
/// ground/port-ship/air-wing deployment at current `unlocked_tech_tier` with monotonic `dyn_*`
/// IDs, `CINV-6` compliance, and `FowSession` persistent visibility expansion (`G-6`, `INV-3`,
/// `INV-6`).
#[test]
fn advance_production_queue_funds_fifo_capped_and_deploys_all_domains_with_fow_refresh() {
    assert_eq!(PHASE_PRODUCTION_QUEUE_TICK, SimPhaseId(240));
    assert_eq!(MAX_PRODUCTION_IC_PER_ITEM_PER_TURN, 50);

    let mut world = economy_sandbox_world(501);
    for track_slug in ["armor", "naval_tech", "air_tech"] {
        world
            .advance_unlocked_tech_tier(&slug("uk"), &slug(track_slug), 1)
            .expect("unlock tier 1");
    }
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 100), ("steel", 80)]),
        200,
        5_000,
        120,
        9_000,
    );
    world
        .set_production_queue(
            &slug("uk"),
            vec![
                queue_item(
                    "armor_div",
                    sandbox_hex_id(1, 0),
                    "uk_theater_west",
                    major_nation("uk"),
                    60,
                    80,
                ),
                queue_item(
                    "armor_div",
                    sandbox_hex_id(3, 2),
                    "uk_theater_west",
                    major_nation("uk"),
                    20,
                    80,
                ),
                queue_item(
                    "destroyer",
                    sandbox_hex_id(5, 5),
                    "uk_theater_west",
                    major_nation("uk"),
                    15,
                    60,
                ),
                queue_item(
                    "fighter_wing",
                    sandbox_hex_id(0, 0),
                    "uk_theater_west",
                    major_nation("uk"),
                    10,
                    50,
                ),
            ],
        )
        .expect("seed 4-item mixed production queue");

    let probe_hex = sandbox_hex_id(5, 2);
    let mut session = FowSession::new(world);
    assert_eq!(
        session
            .fow_view(&slug("allies"))
            .expect("pre-deploy FowView")
            .hex_visibility(probe_hex),
        HexVisibility::Unseen
    );

    let report = session
        .mutate_world(|world_mut| {
            let tick_report =
                advance_power_production_queue(world_mut, &slug("uk")).map_err(FowError::from)?;
            Ok((tick_report, Vec::new(), Vec::new()))
        })
        .expect("advance_power_production_queue must succeed");

    assert_eq!(report.ic_spent, 95);
    assert_eq!(report.deferred_count, 0);
    assert_eq!(report.pruned_capitulated_count, 0);
    assert_eq!(
        report.deployed,
        vec![
            DeployedEntityRef::GroundUnit(slug("dyn_u_1")),
            DeployedEntityRef::PortShip(slug("dyn_s_2")),
            DeployedEntityRef::AirWing(slug("dyn_aw_3")),
        ]
    );

    let world_after = session.world();
    world_after.verify_cinv6().expect("CINV-6 must hold");
    assert_eq!(world_after.economy().stockpiles["uk"].available_ic, 25);
    assert_eq!(world_after.economy().stockpiles["uk"].fuel, 200);
    assert_eq!(world_after.economy().stockpiles["uk"].manpower, 5_000);
    assert_eq!(
        world_after.economy().stockpiles["uk"].last_ic_headroom_bps,
        9_000
    );
    assert_eq!(world_after.economy().production_queue["uk"].len(), 1);
    assert_eq!(
        world_after.economy().production_queue["uk"][0].remaining_ic,
        10
    );

    let ground = &world_after.entities().ground_units["dyn_u_1"];
    assert_eq!(
        ground.location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(3, 2)
        }
    );
    assert_eq!(ground.strength_bps, 10_000);
    assert_eq!(ground.veterancy, VeterancyXp::ZERO);
    assert_eq!(ground.refit_tier, 1);
    assert_eq!(ground.movement_points_remaining, 6);
    assert_eq!(ground.entrenchment, 0);
    assert!(!ground.has_acted);

    let ship = &world_after.entities().port_ships["dyn_s_2"];
    assert_eq!(ship.port_hex, sandbox_hex_id(5, 5));
    assert_eq!(ship.hp_bps, 10_000);
    assert_eq!(ship.veterancy, VeterancyXp::ZERO);
    assert_eq!(ship.refit_tier, 1);

    let air_wing = &world_after.entities().air_wings["dyn_aw_3"];
    assert_eq!(air_wing.airfield_hex, sandbox_hex_id(0, 0));
    assert_eq!(air_wing.strength_bps, 10_000);
    assert_eq!(air_wing.veterancy, VeterancyXp::ZERO);
    assert_eq!(air_wing.refit_tier, 1);
    assert_eq!(air_wing.directive, None);
    assert!(!air_wing.has_acted);

    assert_eq!(
        session
            .fow_view(&slug("allies"))
            .expect("post-deploy FowView")
            .hex_visibility(probe_hex),
        HexVisibility::Persistent
    );
}

/// Verifies `advance_power_production_queue` prunes capitulated aligned-minor orders before FIFO
/// IC funding so dropped orders consume zero IC (`G-6`, `INV-3`).
#[test]
fn advance_production_queue_prunes_capitulated_minor_before_funding_and_deployment() {
    let mut world = economy_sandbox_world(502);
    set_power_stockpile(&mut world, "uk", BTreeMap::new(), 100, 1_000, 30, 10_000);
    world
        .set_production_queue(
            &slug("uk"),
            vec![
                queue_item(
                    "infantry_div",
                    sandbox_hex_id(0, 2),
                    "uk_theater_west",
                    minor_nation("canada"),
                    30,
                    40,
                ),
                queue_item(
                    "infantry_div",
                    sandbox_hex_id(1, 0),
                    "uk_theater_west",
                    major_nation("uk"),
                    30,
                    40,
                ),
            ],
        )
        .expect("queue Canada ahead of UK");
    world
        .capitulate_nation(&minor_nation("canada"))
        .expect("capitulate Canada");

    let report =
        advance_power_production_queue(&mut world, &slug("uk")).expect("prune before funding");
    assert_eq!(report.pruned_capitulated_count, 1);
    assert_eq!(report.ic_spent, 30);
    assert_eq!(
        report.deployed,
        vec![DeployedEntityRef::GroundUnit(slug("dyn_u_1"))]
    );
    assert!(world.economy().production_queue["uk"].is_empty());
    assert_eq!(world.economy().stockpiles["uk"].available_ic, 0);
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies scarce `available_ic` (`35`) funds items strictly in FIFO order across three `25`-IC
/// orders (`25` deploys item 0, `10` reduces item 1 to `15`, item 2 remains `25`) (`G-6`,
/// `INV-4`).
#[test]
fn advance_production_queue_funds_scarce_ic_strictly_in_fifo_order() {
    let mut world = economy_sandbox_world(503);
    set_power_stockpile(&mut world, "uk", BTreeMap::new(), 100, 1_000, 35, 10_000);
    world
        .set_production_queue(
            &slug("uk"),
            vec![
                queue_item(
                    "infantry_div",
                    sandbox_hex_id(1, 0),
                    "uk_theater_west",
                    major_nation("uk"),
                    25,
                    40,
                ),
                queue_item(
                    "infantry_div",
                    sandbox_hex_id(2, 0),
                    "uk_theater_west",
                    major_nation("uk"),
                    25,
                    40,
                ),
                queue_item(
                    "infantry_div",
                    sandbox_hex_id(3, 0),
                    "uk_theater_west",
                    major_nation("uk"),
                    25,
                    40,
                ),
            ],
        )
        .expect("queue three 25-IC orders");

    let report =
        advance_power_production_queue(&mut world, &slug("uk")).expect("scarce FIFO funding");
    assert_eq!(report.ic_spent, 35);
    assert_eq!(report.deployed.len(), 1);
    assert_eq!(world.economy().stockpiles["uk"].available_ic, 0);
    let remaining_queue = &world.economy().production_queue["uk"];
    assert_eq!(remaining_queue.len(), 2);
    assert_eq!(remaining_queue[0].remaining_ic, 15);
    assert_eq!(remaining_queue[0].target_hex, sandbox_hex_id(2, 0));
    assert_eq!(remaining_queue[1].remaining_ic, 25);
    assert_eq!(remaining_queue[1].target_hex, sandbox_hex_id(3, 0));
}

/// Verifies Tier 1 target-hex deployment records local batch occupancy so a second simultaneous
/// completion targeting the same hex falls back cleanly to Tier 2 (`owner_nation.capital_hex`)
/// (`G-6`, `INV-3`).
#[test]
fn advance_production_queue_falls_back_from_claimed_target_hex_to_capital() {
    let mut world = economy_sandbox_world(504);
    set_power_stockpile(&mut world, "uk", BTreeMap::new(), 100, 1_000, 100, 10_000);
    world
        .set_production_queue(
            &slug("uk"),
            vec![
                queue_item(
                    "infantry_div",
                    sandbox_hex_id(1, 0),
                    "uk_theater_west",
                    major_nation("uk"),
                    10,
                    40,
                ),
                queue_item(
                    "infantry_div",
                    sandbox_hex_id(1, 0),
                    "uk_theater_west",
                    major_nation("uk"),
                    10,
                    40,
                ),
            ],
        )
        .expect("queue two simultaneous completions for (1, 0)");

    let report =
        advance_power_production_queue(&mut world, &slug("uk")).expect("deploy Tier 1 and Tier 2");
    assert_eq!(report.deployed.len(), 2);
    assert!(world.ground_unit_at(sandbox_hex_id(1, 0)).is_some());
    assert!(world.ground_unit_at(sandbox_hex_id(0, 0)).is_some());
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies Tier 3 fallback minimizes `(owner_tier, hex_distance, candidate_hex_id)` so
/// `owner_tier = 0` beats closer `owner_tier = 1` (breaking ties by lowest `HexId`), and
/// `owner_tier = 1` beats closer `owner_tier = 2` (`G-6`, `INV-1`, `INV-3`).
#[test]
fn advance_production_queue_minimizes_tier_three_by_owner_tier_distance_and_hex_id() {
    let mut bundle = economy_sandbox_bundle();
    add_allied_france(&mut bundle);
    let mut world = WorldState::from_scenario(bundle, 505).expect("Tier 3 world");
    set_power_stockpile(&mut world, "uk", BTreeMap::new(), 100, 1_000, 100, 10_000);

    // Target (2, 1) and Canada capital (0, 2) are both occupied. Canada holds equidistant
    // (0, 1) (HexId 12) and (2, 3) (HexId 38) at distance 2, while UK holds closer (2, 2) at
    // distance 1. Tier 3 must select owner_tier 0 and lowest HexId (0, 1).
    world
        .set_hex_owner(sandbox_hex_id(0, 1), Some(minor_nation("canada")))
        .expect("Canada owns (0, 1)");
    world
        .set_hex_owner(sandbox_hex_id(2, 3), Some(minor_nation("canada")))
        .expect("Canada owns (2, 3)");
    world
        .set_production_queue(
            &slug("uk"),
            vec![queue_item(
                "infantry_div",
                sandbox_hex_id(2, 1),
                "uk_theater_west",
                minor_nation("canada"),
                10,
                40,
            )],
        )
        .expect("queue Canada order triggering Tier 3 owner_tier 0");
    advance_power_production_queue(&mut world, &slug("uk")).expect("deploy owner_tier 0");
    assert!(world.ground_unit_at(sandbox_hex_id(0, 1)).is_some());

    // Exhaust Canada's last free hex (2, 3); target occupied France hex (5, 3). France owns
    // adjacent (4, 4) (distance 1, owner_tier 2), while UK's closest free hexes are distance 2
    // with lowest HexId (3, 2). Tier 3 must pick owner_tier 1 `(3, 2)` over closer France `(4, 4)`.
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParams {
            unit_slug: "blocker_canada",
            unit_type_slug: "infantry_div",
            owner_nation: minor_nation("canada"),
            command_node_slug: "uk_theater_west",
            coordinate: HexCoord::new(2, 3),
            strength_bps: 10_000,
            veterancy_xp: 0,
        },
    );
    world
        .set_hex_owner(sandbox_hex_id(5, 3), Some(major_nation("france")))
        .expect("France owns (5, 3)");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParams {
            unit_slug: "blocker_france_east",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("france"),
            command_node_slug: "france_theater_home",
            coordinate: HexCoord::new(5, 3),
            strength_bps: 10_000,
            veterancy_xp: 0,
        },
    );
    world
        .set_production_queue(
            &slug("uk"),
            vec![queue_item(
                "infantry_div",
                sandbox_hex_id(5, 3),
                "uk_theater_west",
                minor_nation("canada"),
                10,
                40,
            )],
        )
        .expect("queue Canada order triggering owner_tier 1 vs owner_tier 2");
    advance_power_production_queue(&mut world, &slug("uk")).expect("deploy owner_tier 1");
    assert!(world.ground_unit_at(sandbox_hex_id(3, 2)).is_some());
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies naval port ships fall back to a Tier 3 belligerent allied port with free stacking and
/// safely defer at Tier 4 (`remaining_ic == 0`) without blocking subsequent queue completions
/// (`G-6`, `INV-3`).
#[test]
fn advance_production_queue_stacks_ships_on_allied_port_and_defers_tier_four_without_blocking() {
    let mut bundle = economy_sandbox_bundle();
    add_allied_france(&mut bundle);
    let mut world = WorldState::from_scenario(bundle, 506).expect("naval fallback world");
    set_power_stockpile(&mut world, "uk", BTreeMap::new(), 100, 1_000, 100, 10_000);

    world
        .set_hex_owner(sandbox_hex_id(5, 5), Some(major_nation("germany")))
        .expect("Germany captures UK port");
    world
        .set_production_queue(
            &slug("uk"),
            vec![
                queue_item(
                    "destroyer",
                    sandbox_hex_id(5, 5),
                    "uk_theater_west",
                    major_nation("uk"),
                    5,
                    60,
                ),
                queue_item(
                    "destroyer",
                    sandbox_hex_id(5, 5),
                    "uk_theater_west",
                    major_nation("uk"),
                    5,
                    60,
                ),
            ],
        )
        .expect("queue two ships falling back to allied France port");
    let stacked_report =
        advance_power_production_queue(&mut world, &slug("uk")).expect("deploy stacked ships");
    assert_eq!(stacked_report.deployed.len(), 2);
    let ships_at_france_port = world
        .entities()
        .port_ships
        .values()
        .filter(|ship| ship.port_hex == sandbox_hex_id(4, 4))
        .count();
    assert_eq!(ships_at_france_port, 2);

    // Capture France port too so zero friendly ports remain; ship defers without blocking ground.
    world
        .set_hex_owner(sandbox_hex_id(4, 4), Some(major_nation("germany")))
        .expect("Germany captures France port");
    world
        .set_production_queue(
            &slug("uk"),
            vec![
                queue_item(
                    "destroyer",
                    sandbox_hex_id(5, 5),
                    "uk_theater_west",
                    major_nation("uk"),
                    10,
                    60,
                ),
                queue_item(
                    "infantry_div",
                    sandbox_hex_id(2, 0),
                    "uk_theater_west",
                    major_nation("uk"),
                    10,
                    40,
                ),
            ],
        )
        .expect("queue unplaceable ship ahead of valid ground unit");
    let deferred_report =
        advance_power_production_queue(&mut world, &slug("uk")).expect("defer Tier 4 ship");
    assert_eq!(deferred_report.deferred_count, 1);
    assert_eq!(deferred_report.deployed.len(), 1);
    assert!(world.ground_unit_at(sandbox_hex_id(2, 0)).is_some());
    assert_eq!(world.economy().production_queue["uk"].len(), 1);
    assert_eq!(world.economy().production_queue["uk"][0].remaining_ic, 0);
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies a pre-existing Tier-4 deferred order (`remaining_ic == 0`) deploys cleanly with
/// `available_ic == 0` once a friendly port is liberated (`G-6`, `INV-3`).
#[test]
fn advance_production_queue_deploys_pre_existing_deferred_ship_with_zero_ic_after_port_liberation()
{
    let mut world = economy_sandbox_world(507);
    set_power_stockpile(&mut world, "uk", BTreeMap::new(), 100, 1_000, 0, 10_000);
    world
        .set_production_queue(
            &slug("uk"),
            vec![queue_item(
                "destroyer",
                sandbox_hex_id(5, 5),
                "uk_theater_west",
                major_nation("uk"),
                0,
                60,
            )],
        )
        .expect("seed pre-existing deferred ship at remaining_ic == 0");

    let report = advance_power_production_queue(&mut world, &slug("uk"))
        .expect("deferred ship must deploy even with available_ic == 0");
    assert_eq!(report.ic_spent, 0);
    assert_eq!(report.deferred_count, 0);
    assert_eq!(
        report.deployed,
        vec![DeployedEntityRef::PortShip(slug("dyn_s_1"))]
    );
    assert!(world.economy().production_queue["uk"].is_empty());
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies the pre-commit allocation probe skips a colliding `dyn_s_*` ship ID held strictly
/// inside an active `TaskForce` near `u64::MAX` (`G-6`, `INV-1`, `INV-3`).
#[test]
fn advance_production_queue_skips_colliding_task_force_ship_id_near_u64_max() {
    let mut world = with_checkpoint_override(&world_with_near_max_task_force_ships(508), |state| {
        state.turn_meta.next_entity_seq = u64::MAX - 3;
    });
    world
        .set_production_queue(
            &slug("uk"),
            vec![queue_item(
                "destroyer",
                sandbox_hex_id(5, 5),
                "uk_theater_west",
                major_nation("uk"),
                10,
                60,
            )],
        )
        .expect("queue ship colliding with TaskForce member");

    let report =
        advance_power_production_queue(&mut world, &slug("uk")).expect("skip TaskForce collision");
    assert_eq!(
        report.deployed,
        vec![DeployedEntityRef::PortShip(slug(&format!(
            "dyn_s_{}",
            u64::MAX - 2
        )))]
    );
    world
        .verify_cinv6()
        .expect("CINV-6 ship conservation holds");
}

/// Verifies `u64::MAX` exhaustion on item 2 of a 2-item deployment batch aborts the entire tick
/// atomically with `IntegerOverflow` and an unchanged `WorldStateHash` (`G-6`, `INV-1`, `INV-3`).
#[test]
fn advance_production_queue_aborts_atomically_on_u64_max_exhaustion_with_unchanged_hash() {
    let mut world = with_checkpoint_override(&world_with_near_max_task_force_ships(509), |state| {
        state.turn_meta.next_entity_seq = u64::MAX - 2;
    });
    world
        .set_production_queue(
            &slug("uk"),
            vec![
                queue_item(
                    "infantry_div",
                    sandbox_hex_id(1, 0),
                    "uk_theater_west",
                    major_nation("uk"),
                    10,
                    40,
                ),
                queue_item(
                    "destroyer",
                    sandbox_hex_id(5, 5),
                    "uk_theater_west",
                    major_nation("uk"),
                    10,
                    60,
                ),
            ],
        )
        .expect("queue 2-item batch overflowing at item 2");
    let hash_before = world.compute_hash();

    let error = advance_power_production_queue(&mut world, &slug("uk"))
        .expect_err("u64::MAX exhaustion must abort atomically");
    assert_eq!(error.code, EconomyErrorCode::IntegerOverflow);
    assert_eq!(world.compute_hash(), hash_before);
}

/// Verifies `prune_capitulated_production_orders` enforces its guard table (`MatchEnded`, unknown,
/// unspawned, non-capitulated), returns `Ok(0)` for capitulated unaligned minors and empty queues,
/// and forfeits upfront manpower/materials (`G-6`, `INV-2`).
#[test]
fn prune_capitulated_orders_enforces_guard_table_and_forfeits_upfront_costs() {
    let mut world = economy_sandbox_world(510);
    let hash_initial = world.compute_hash();

    for nation in [
        major_nation("unknown_power"),
        minor_nation("poland"),
        major_nation("uk"),
        minor_nation("canada"),
    ] {
        let error = prune_capitulated_production_orders(&mut world, &nation)
            .expect_err("invalid or non-capitulated target must fail closed");
        assert_eq!(error.code, EconomyErrorCode::PreconditionFailed);
        assert_eq!(world.compute_hash(), hash_initial);
    }

    world
        .capitulate_nation(&minor_nation("norway"))
        .expect("capitulate unaligned Norway");
    let hash_after_norway = world.compute_hash();
    assert_eq!(
        prune_capitulated_production_orders(&mut world, &minor_nation("norway"))
            .expect("capitulated unaligned minor returns Ok(0)"),
        0
    );
    assert_eq!(world.compute_hash(), hash_after_norway);

    execute_economy_action(
        &mut world,
        &EconomyAction::QueueProduction {
            unit_type_id: slug("infantry_div"),
            target_hex: HexCoord::new(0, 2),
            command_node_id: slug("uk_theater_west"),
            owner_nation: minor_nation("canada"),
        },
    )
    .expect("queue Canada order");
    let stockpile_after_queue = world.economy().stockpiles["uk"].clone();
    world
        .capitulate_nation(&minor_nation("canada"))
        .expect("capitulate Canada");
    assert_eq!(
        prune_capitulated_production_orders(&mut world, &minor_nation("canada"))
            .expect("prune Canada order"),
        1
    );
    assert!(world.economy().production_queue["uk"].is_empty());
    assert_eq!(world.economy().stockpiles["uk"], stockpile_after_queue);

    world
        .capitulate_nation(&major_nation("usa"))
        .expect("capitulate USA");
    assert_eq!(
        prune_capitulated_production_orders(&mut world, &major_nation("usa"))
            .expect("empty queue on capitulated major returns Ok(0)"),
        0
    );

    world
        .set_victor(PlayableSide::Allies)
        .expect("declare victor");
    let hash_ended = world.compute_hash();
    let ended_error = prune_capitulated_production_orders(&mut world, &major_nation("usa"))
        .expect_err("ended match must return MatchEnded");
    assert_eq!(ended_error.code, EconomyErrorCode::MatchEnded);
    assert_eq!(world.compute_hash(), hash_ended);
}

/// Verifies `prune_capitulated_production_orders` directly clears a capitulated major power's
/// non-empty queue while leaving unrelated major powers untouched (`G-6`, `INV-3`).
#[test]
fn prune_capitulated_orders_clears_capitulated_major_power_non_empty_queue() {
    let mut world = economy_sandbox_world(511);
    world
        .set_production_queue(
            &slug("uk"),
            vec![
                queue_item(
                    "infantry_div",
                    sandbox_hex_id(0, 1),
                    "uk_theater_west",
                    major_nation("uk"),
                    30,
                    40,
                ),
                queue_item(
                    "infantry_div",
                    sandbox_hex_id(0, 2),
                    "uk_theater_west",
                    minor_nation("canada"),
                    25,
                    40,
                ),
            ],
        )
        .expect("seed UK queue");
    world
        .set_production_queue(
            &slug("germany"),
            vec![queue_item(
                "infantry_div",
                sandbox_hex_id(10, 0),
                "germany_theater_west",
                major_nation("germany"),
                35,
                40,
            )],
        )
        .expect("seed Germany queue");
    let germany_queue_before = world.economy().production_queue["germany"].clone();
    world
        .capitulate_nation(&major_nation("uk"))
        .expect("capitulate major UK");

    let cleared = prune_capitulated_production_orders(&mut world, &major_nation("uk"))
        .expect("pruning capitulated major power clears entire queue");
    assert_eq!(cleared, 2);
    assert!(world.economy().production_queue["uk"].is_empty());
    assert_eq!(
        world.economy().production_queue["germany"],
        germany_queue_before
    );
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies two-minor simultaneous capitulation removes both capitulated minors' orders in one
/// `prune_capitulated_production_orders` call while keeping surviving UK and Germany orders intact
/// (`G-6`, `INV-3`).
#[test]
fn prune_capitulated_orders_sanitizes_two_simultaneously_capitulated_minors() {
    let mut world = economy_sandbox_world(512);
    world
        .set_production_queue(
            &slug("uk"),
            vec![
                queue_item(
                    "infantry_div",
                    sandbox_hex_id(0, 1),
                    "uk_theater_west",
                    major_nation("uk"),
                    30,
                    40,
                ),
                queue_item(
                    "infantry_div",
                    sandbox_hex_id(0, 2),
                    "uk_theater_west",
                    minor_nation("canada"),
                    25,
                    40,
                ),
                queue_item(
                    "infantry_div",
                    sandbox_hex_id(1, 2),
                    "uk_theater_reserve",
                    minor_nation("belgium"),
                    20,
                    40,
                ),
            ],
        )
        .expect("seed UK, Canada, Belgium orders");
    world
        .capitulate_nation(&minor_nation("canada"))
        .expect("capitulate Canada");
    world
        .capitulate_nation(&minor_nation("belgium"))
        .expect("capitulate Belgium");

    let removed = prune_capitulated_production_orders(&mut world, &minor_nation("canada"))
        .expect("pruning Canada must sanitize co-capitulated Belgium order too");
    assert_eq!(removed, 2);
    assert_eq!(world.economy().production_queue["uk"].len(), 1);
    assert_eq!(
        world.economy().production_queue["uk"][0].owner_nation,
        major_nation("uk")
    );
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies minor-after-major capitulation cleanup clears the enclosing capitulated major power's
/// entire queue cleanly when invoked for the aligned minor (`G-6`, `INV-3`).
#[test]
fn prune_capitulated_orders_clears_enclosing_major_queue_on_minor_after_major_capitulation() {
    let mut world = economy_sandbox_world(513);
    world
        .set_production_queue(
            &slug("uk"),
            vec![
                queue_item(
                    "infantry_div",
                    sandbox_hex_id(0, 1),
                    "uk_theater_west",
                    major_nation("uk"),
                    30,
                    40,
                ),
                queue_item(
                    "infantry_div",
                    sandbox_hex_id(0, 2),
                    "uk_theater_west",
                    minor_nation("canada"),
                    25,
                    40,
                ),
            ],
        )
        .expect("seed UK and Canada orders");
    world
        .capitulate_nation(&major_nation("uk"))
        .expect("capitulate UK first");
    world
        .capitulate_nation(&minor_nation("canada"))
        .expect("capitulate Canada second");

    let cleared = prune_capitulated_production_orders(&mut world, &minor_nation("canada"))
        .expect("minor-after-major prune must clear capitulated major power queue");
    assert_eq!(cleared, 2);
    assert!(world.economy().production_queue["uk"].is_empty());
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies `prune_capitulated_production_orders` preserves a surviving order's parent
/// `TheaterBranchCommand` auto-reparented by `remove_field_hq` (`G-6`, `INV-3`).
#[test]
fn prune_capitulated_orders_preserves_parent_theater_after_field_hq_removal() {
    let mut world = build_post_remove_field_hq_world(514);
    let removed = prune_capitulated_production_orders(&mut world, &minor_nation("canada"))
        .expect("prune Canada order after FieldHq removal");
    assert_eq!(removed, 1);
    let uk_queue = &world.economy().production_queue["uk"];
    assert_eq!(uk_queue.len(), 1);
    assert_eq!(uk_queue[0].command_node_id, slug("uk_theater_west"));
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies `advance_power_production_queue` preserves a surviving order's parent
/// `TheaterBranchCommand` auto-reparented by `remove_field_hq` and deploys it cleanly (`G-6`,
/// `INV-3`).
#[test]
fn advance_production_queue_preserves_parent_theater_and_deploys_after_field_hq_removal() {
    let mut world = build_post_remove_field_hq_world(515);
    let report = advance_power_production_queue(&mut world, &slug("uk"))
        .expect("advance_power_production_queue after FieldHq removal");
    assert_eq!(report.pruned_capitulated_count, 1);
    assert_eq!(
        report.deployed,
        vec![DeployedEntityRef::GroundUnit(slug("dyn_u_1"))]
    );
    assert_eq!(
        world.entities().ground_units["dyn_u_1"].command_node_id,
        slug("uk_theater_west")
    );
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies `advance_power_production_queue` enforces its guard table (`MatchEnded`, unknown
/// `PreconditionFailed`, capitulated `InactivePower`) and succeeds on a zero-operational-node
/// power with an empty queue (`G-6`, `INV-2`, `INV-4`).
#[test]
fn advance_production_queue_enforces_guard_table_and_zero_node_empty_queue() {
    let mut bundle = economy_sandbox_bundle();
    bundle.oob.command_nodes.remove("usa_theater_atlantic");
    bundle.oob.ground_units.remove("usa_infantry_1");
    bundle
        .roles
        .power_roles
        .insert(slug("usa"), power_roles("usa", "usa_high_command", &[]));
    let mut world = WorldState::from_scenario(bundle, 516).expect("queue guard world");

    let usa_report = advance_power_production_queue(&mut world, &slug("usa"))
        .expect("zero-node empty queue must succeed");
    assert_eq!(usa_report.ic_spent, 0);
    assert!(usa_report.deployed.is_empty());

    let hash_before = world.compute_hash();
    let unknown_error = advance_power_production_queue(&mut world, &slug("unknown_power"))
        .expect_err("unknown power must fail with PreconditionFailed");
    assert_eq!(unknown_error.code, EconomyErrorCode::PreconditionFailed);
    assert_eq!(world.compute_hash(), hash_before);

    world
        .capitulate_nation(&major_nation("usa"))
        .expect("capitulate USA");
    let hash_capitulated = world.compute_hash();
    let inactive_error = advance_power_production_queue(&mut world, &slug("usa"))
        .expect_err("capitulated power must fail with InactivePower");
    assert_eq!(inactive_error.code, EconomyErrorCode::InactivePower);
    assert_eq!(world.compute_hash(), hash_capitulated);

    world
        .set_victor(PlayableSide::Axis)
        .expect("declare Axis victor");
    let hash_ended = world.compute_hash();
    let ended_error = advance_power_production_queue(&mut world, &slug("uk"))
        .expect_err("ended match must fail with MatchEnded");
    assert_eq!(ended_error.code, EconomyErrorCode::MatchEnded);
    assert_eq!(world.compute_hash(), hash_ended);
}
