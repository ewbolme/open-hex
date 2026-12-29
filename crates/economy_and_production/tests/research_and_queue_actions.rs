//! Integration tests for `InvestResearch` and `QueueProduction` actions, `FowSession`
//! integration, `MAX_JS_SAFE_INT` bounds, raw queue-length capping, unspawned minor precedence,
//! and post-`remove_field_hq` queue sanitization (`G-5`, `G-6`, `INV-2`, `INV-3`, `INV-4`,
//! `INV-5`).

mod common;

use std::collections::BTreeMap;

use common::{
    add_allied_france, assert_accepted_and_execute, assert_rejected_atomically,
    build_post_remove_field_hq_world, composite_with_economy, economy_sandbox_bundle,
    economy_sandbox_world, economy_sandbox_world_with_allied_france, major_nation, material_map,
    minor_nation, queue_item, safe_i64, sandbox_hex_id, set_power_stockpile, slug,
    world_with_uk_active,
};
use economy_and_production::{EconomyErrorCode, MAX_PRODUCTION_QUEUE_LEN, execute_economy_action};
use fog_of_war::{FowError, FowSession, ValidationErrorCode, validate_live_action};
use sim_core::{EconomyAction, HexCoord, MAX_JS_SAFE_INT, TurnAction, material_amount};

/// Verifies `InvestResearch` accumulates onto non-zero prior `tech_progress_ic`, preserves
/// untouched stockpile fields, integrates with `FowSession::execute_action`, and accepts exact
/// `tech_progress_ic + ic_spend == MAX_JS_SAFE_INT` across all validator paths (`G-5`, `INV-4`,
/// `INV-5`).
#[test]
fn invest_research_accumulates_prior_progress_and_accepts_exact_safe_int_ceiling() {
    let mut world = economy_sandbox_world(420);
    world
        .set_tech_progress_ic(&slug("uk"), &slug("industry"), 15)
        .expect("seed prior industry progress");
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 100), ("tungsten", 17)]),
        210,
        5_000,
        80,
        9_200,
    );
    let mut session = FowSession::new(world);
    let validator = composite_with_economy();
    let invest_action = EconomyAction::InvestResearch {
        tech_track_id: slug("industry"),
        ic_spend: safe_i64(20),
    };
    session
        .execute_action(
            &validator,
            &TurnAction::Economy {
                action: invest_action.clone(),
            },
            |world_mut| {
                let outcome =
                    execute_economy_action(world_mut, &invest_action).map_err(FowError::from)?;
                assert_eq!(outcome.ic_spent, 20);
                Ok((Vec::new(), Vec::new()))
            },
        )
        .expect("FowSession::execute_action InvestResearch must succeed");

    let fow_view = session.fow_view(&slug("allies")).expect("allies FowView");
    assert_eq!(fow_view.economy.stockpiles["uk"].available_ic.get(), 60);
    assert_eq!(
        fow_view.economy.tech_progress_ic["uk"]["industry"].get(),
        35
    );
    let stockpile = &session.world().economy().stockpiles["uk"];
    assert_eq!(stockpile.fuel, 210);
    assert_eq!(stockpile.manpower, 5_000);
    assert_eq!(stockpile.last_ic_headroom_bps, 9_200);
    assert_eq!(material_amount(&stockpile.materials, &slug("tungsten")), 17);

    // Exact MAX_JS_SAFE_INT sum succeeds across all 3 validator paths and stays FowView-projectable.
    let mut ceiling_world = session.world().clone();
    ceiling_world
        .set_tech_progress_ic(&slug("uk"), &slug("industry"), MAX_JS_SAFE_INT - 10)
        .expect("seed progress 10 below MAX_JS_SAFE_INT");
    let ceiling_outcome = assert_accepted_and_execute(
        &mut ceiling_world,
        &EconomyAction::InvestResearch {
            tech_track_id: slug("industry"),
            ic_spend: safe_i64(10),
        },
        "exact MAX_JS_SAFE_INT progress sum must succeed",
    );
    assert_eq!(ceiling_outcome.ic_spent, 10);
    let ceiling_view = FowSession::new(ceiling_world)
        .fow_view(&slug("allies"))
        .expect("fow_view must succeed at exact MAX_JS_SAFE_INT");
    assert_eq!(
        ceiling_view.economy.tech_progress_ic["uk"]["industry"].get(),
        MAX_JS_SAFE_INT
    );
}

/// Verifies `InvestResearch` rejects unknown tracks, maxed tracks, non-positive spends,
/// insufficient IC, and `MAX_JS_SAFE_INT` overflow atomically while keeping `fow_view()` healthy
/// (`G-5`, `INV-2`, `INV-4`, `INV-5`).
#[test]
fn invest_research_rejects_invalid_tracks_bounds_and_safe_int_overflow() {
    let mut world = economy_sandbox_world(421);
    set_power_stockpile(&mut world, "uk", BTreeMap::new(), 100, 1_000, 45, 10_000);
    world
        .set_tech_progress_ic(&slug("uk"), &slug("industry"), MAX_JS_SAFE_INT - 5)
        .expect("seed progress near MAX_JS_SAFE_INT");
    world
        .advance_unlocked_tech_tier(&slug("uk"), &slug("naval_tech"), 1)
        .expect("max out naval_tech");

    let rejection_cases = [
        (
            "unknown tech track",
            EconomyAction::InvestResearch {
                tech_track_id: slug("missing_track"),
                ic_spend: safe_i64(10),
            },
            ValidationErrorCode::InvalidTarget,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "already at max_tier",
            EconomyAction::InvestResearch {
                tech_track_id: slug("naval_tech"),
                ic_spend: safe_i64(10),
            },
            ValidationErrorCode::RuleViolation,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "zero ic_spend",
            EconomyAction::InvestResearch {
                tech_track_id: slug("armor"),
                ic_spend: safe_i64(0),
            },
            ValidationErrorCode::RuleViolation,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "negative ic_spend",
            EconomyAction::InvestResearch {
                tech_track_id: slug("armor"),
                ic_spend: safe_i64(-10),
            },
            ValidationErrorCode::RuleViolation,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "unmasked insufficient available_ic",
            EconomyAction::InvestResearch {
                tech_track_id: slug("armor"),
                ic_spend: safe_i64(46),
            },
            ValidationErrorCode::InsufficientResources,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "tech_progress_ic + ic_spend exceeds MAX_JS_SAFE_INT",
            EconomyAction::InvestResearch {
                tech_track_id: slug("industry"),
                ic_spend: safe_i64(10),
            },
            ValidationErrorCode::RuleViolation,
            &[EconomyErrorCode::IntegerOverflow][..],
        ),
    ];

    for (label, action, expected_validation, allowed_economy) in rejection_cases {
        assert_rejected_atomically(
            &mut world,
            &action,
            expected_validation,
            allowed_economy,
            label,
        );
    }

    let fow_view = FowSession::new(world)
        .fow_view(&slug("allies"))
        .expect("fow_view remains healthy after overflow rejection");
    assert_eq!(
        fow_view.economy.tech_progress_ic["uk"]["industry"].get(),
        MAX_JS_SAFE_INT - 5
    );
}

/// Verifies `QueueProduction` accepts ground (including occupied hexes and aligned minor owners),
/// naval (belligerent allied port), and air orders across all validator paths, appends exact
/// [`sim_core::ProductionQueueItem`] records, and deducts exact upfront manpower and materials
/// (`G-5`, `G-6`, `INV-3`, `INV-4`).
#[test]
fn queue_production_appends_orders_across_domains_and_deducts_exact_upfront_costs() {
    let mut world = economy_sandbox_world_with_allied_france(422);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[
            ("raw_materials", 100),
            ("steel", 60),
            ("aluminum", 40),
            ("tungsten", 19),
        ]),
        215,
        5_000,
        75,
        8_800,
    );

    let ground_outcome = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::QueueProduction {
            unit_type_id: slug("infantry_div"),
            target_hex: HexCoord::new(2, 1),
            command_node_id: slug("uk_hq_west"),
            owner_nation: minor_nation("canada"),
        },
        "occupied ground hex and aligned minor owner must succeed",
    );
    assert_eq!(ground_outcome.ic_spent, 0);
    assert_eq!(ground_outcome.manpower_spent, 1_000);
    assert_eq!(
        ground_outcome.materials_spent,
        material_map(&[("raw_materials", 10)])
    );

    assert_accepted_and_execute(
        &mut world,
        &EconomyAction::QueueProduction {
            unit_type_id: slug("destroyer"),
            target_hex: HexCoord::new(4, 4),
            command_node_id: slug("uk_theater_west"),
            owner_nation: major_nation("uk"),
        },
        "belligerent allied port hex must succeed for naval order",
    );
    assert_accepted_and_execute(
        &mut world,
        &EconomyAction::QueueProduction {
            unit_type_id: slug("fighter_wing"),
            target_hex: HexCoord::new(0, 0),
            command_node_id: slug("uk_theater_west"),
            owner_nation: major_nation("uk"),
        },
        "airfield hex must succeed for air order",
    );

    assert_eq!(
        world.economy().production_queue["uk"],
        vec![
            queue_item(
                "infantry_div",
                sandbox_hex_id(2, 1),
                "uk_hq_west",
                minor_nation("canada"),
                40,
                40,
            ),
            queue_item(
                "destroyer",
                sandbox_hex_id(4, 4),
                "uk_theater_west",
                major_nation("uk"),
                60,
                60,
            ),
            queue_item(
                "fighter_wing",
                sandbox_hex_id(0, 0),
                "uk_theater_west",
                major_nation("uk"),
                50,
                50,
            ),
        ]
    );
    let stockpile = &world.economy().stockpiles["uk"];
    assert_eq!(stockpile.available_ic, 75);
    assert_eq!(stockpile.fuel, 215);
    assert_eq!(stockpile.manpower, 3_500);
    assert_eq!(stockpile.last_ic_headroom_bps, 8_800);
    assert_eq!(
        stockpile.materials,
        material_map(&[
            ("raw_materials", 76),
            ("steel", 54),
            ("aluminum", 36),
            ("tungsten", 19),
        ])
    );
    world.verify_cinv6().expect("CINV-6 holds after queueing");
}

/// Verifies `QueueProduction` on a post-`remove_field_hq` world sanitizes capitulated minor orders
/// while preserving surviving orders' parent `TheaterBranchCommand` and appending the exact new
/// [`sim_core::ProductionQueueItem`] (`G-5`, `G-6`, `INV-3`).
#[test]
fn queue_production_preserves_parent_theater_and_sanitizes_capitulated_order_after_field_hq_removal()
 {
    let mut world = build_post_remove_field_hq_world(423);
    assert_accepted_and_execute(
        &mut world,
        &EconomyAction::QueueProduction {
            unit_type_id: slug("infantry_div"),
            target_hex: HexCoord::new(2, 0),
            command_node_id: slug("uk_theater_west"),
            owner_nation: major_nation("uk"),
        },
        "QueueProduction after FieldHq removal must succeed",
    );

    assert_eq!(
        world.economy().production_queue["uk"],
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
                sandbox_hex_id(2, 0),
                "uk_theater_west",
                major_nation("uk"),
                40,
                40,
            ),
        ]
    );
    world
        .verify_cinv6()
        .expect("CINV-6 holds after QueueProduction");
}

/// Verifies `QueueProduction` enforces exact `ValidationErrorCode` precedence across bounds,
/// terrain, unit types, owner nations (including unaligned `poland`/`norway` as
/// `NotOwnedByActivePower`), target-hex ownership, command nodes, unmasked resource deficits,
/// capitulated aligned minors, and `def.ic_cost > MAX_JS_SAFE_INT` (`G-5`, `INV-2`, `INV-4`).
#[test]
fn queue_production_rejects_domain_target_ownership_node_and_resource_errors() {
    let mut bundle = economy_sandbox_bundle();
    add_allied_france(&mut bundle);
    let mut mega_division = bundle.unit_types.ground["infantry_div"].clone();
    mega_division.ic_cost = MAX_JS_SAFE_INT + 1;
    bundle
        .unit_types
        .ground
        .insert(slug("mega_div"), mega_division);
    let mut world = world_with_uk_active(bundle, 424);
    world
        .capitulate_nation(&minor_nation("belgium"))
        .expect("capitulate Belgium");

    let full_materials = material_map(&[("raw_materials", 100), ("steel", 60), ("aluminum", 40)]);
    let scarce_materials = material_map(&[("raw_materials", 9)]);

    let rejection_cases = [
        (
            "out of bounds target hex",
            5_000_i64,
            &full_materials,
            EconomyAction::QueueProduction {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(99, 99),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
            ValidationErrorCode::OutOfBounds,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "sea target hex checked before unit_type_id",
            5_000,
            &full_materials,
            EconomyAction::QueueProduction {
                unit_type_id: slug("unknown_unit_type"),
                target_hex: HexCoord::new(2, 5),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
            ValidationErrorCode::InvalidTerrain,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "unknown unit_type_id",
            5_000,
            &full_materials,
            EconomyAction::QueueProduction {
                unit_type_id: slug("unknown_unit_type"),
                target_hex: HexCoord::new(0, 0),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
            ValidationErrorCode::InvalidTarget,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "naval order on non-port land hex",
            5_000,
            &full_materials,
            EconomyAction::QueueProduction {
                unit_type_id: slug("destroyer"),
                target_hex: HexCoord::new(0, 0),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
            ValidationErrorCode::InvalidTerrain,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "air order on non-airfield land hex",
            5_000,
            &full_materials,
            EconomyAction::QueueProduction {
                unit_type_id: slug("fighter_wing"),
                target_hex: HexCoord::new(1, 0),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
            ValidationErrorCode::InvalidTerrain,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "unknown owner_nation",
            5_000,
            &full_materials,
            EconomyAction::QueueProduction {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(0, 0),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("atlantis"),
            },
            ValidationErrorCode::InvalidTarget,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "foreign major power owner_nation",
            5_000,
            &full_materials,
            EconomyAction::QueueProduction {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(0, 0),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("france"),
            },
            ValidationErrorCode::NotOwnedByActivePower,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "unaligned spawned minor owner_nation",
            5_000,
            &full_materials,
            EconomyAction::QueueProduction {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(0, 0),
                command_node_id: slug("uk_theater_west"),
                owner_nation: minor_nation("norway"),
            },
            ValidationErrorCode::NotOwnedByActivePower,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "unaligned unspawned minor poland owner_nation",
            5_000,
            &full_materials,
            EconomyAction::QueueProduction {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(0, 0),
                command_node_id: slug("uk_theater_west"),
                owner_nation: minor_nation("poland"),
            },
            ValidationErrorCode::NotOwnedByActivePower,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "enemy target_hex",
            5_000,
            &full_materials,
            EconomyAction::QueueProduction {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(11, 0),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
            ValidationErrorCode::NotOwnedByActivePower,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "unowned target_hex",
            5_000,
            &full_materials,
            EconomyAction::QueueProduction {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(5, 2),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
            ValidationErrorCode::NotOwnedByActivePower,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "pre-war neutral USA target_hex requires belligerency",
            5_000,
            &full_materials,
            EconomyAction::QueueProduction {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(0, 5),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
            ValidationErrorCode::BelligerentRequired,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "NationalHighCommand rejected as InvalidCommandNode",
            5_000,
            &full_materials,
            EconomyAction::QueueProduction {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(0, 0),
                command_node_id: slug("uk_high_command"),
                owner_nation: major_nation("uk"),
            },
            ValidationErrorCode::InvalidCommandNode,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "missing command_node_id rejected as InvalidCommandNode",
            5_000,
            &full_materials,
            EconomyAction::QueueProduction {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(0, 0),
                command_node_id: slug("uk_missing_hq"),
                owner_nation: major_nation("uk"),
            },
            ValidationErrorCode::InvalidCommandNode,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "foreign command_node_id rejected as InvalidCommandNode",
            5_000,
            &full_materials,
            EconomyAction::QueueProduction {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(0, 0),
                command_node_id: slug("france_theater_home"),
                owner_nation: major_nation("uk"),
            },
            ValidationErrorCode::InvalidCommandNode,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "unmasked manpower deficit on QueueProduction",
            999,
            &full_materials,
            EconomyAction::QueueProduction {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(0, 0),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
            ValidationErrorCode::InsufficientResources,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "unmasked material deficit on QueueProduction",
            5_000,
            &scarce_materials,
            EconomyAction::QueueProduction {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(0, 0),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
            ValidationErrorCode::InsufficientResources,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "capitulated minor controlled by active power rejected as RuleViolation",
            5_000,
            &full_materials,
            EconomyAction::QueueProduction {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(0, 0),
                command_node_id: slug("uk_theater_west"),
                owner_nation: minor_nation("belgium"),
            },
            ValidationErrorCode::RuleViolation,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "def.ic_cost > MAX_JS_SAFE_INT fails closed pre-mutation",
            5_000,
            &full_materials,
            EconomyAction::QueueProduction {
                unit_type_id: slug("mega_div"),
                target_hex: HexCoord::new(0, 0),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
            ValidationErrorCode::RuleViolation,
            &[
                EconomyErrorCode::IntegerOverflow,
                EconomyErrorCode::PreconditionFailed,
            ][..],
        ),
    ];

    for (label, manpower, materials, action, expected_validation, allowed_economy) in
        rejection_cases
    {
        set_power_stockpile(
            &mut world,
            "uk",
            materials.clone(),
            200,
            manpower,
            75,
            10_000,
        );
        assert_rejected_atomically(
            &mut world,
            &action,
            expected_validation,
            allowed_economy,
            label,
        );
    }
}

/// Verifies `QueueProduction` accepts the 64th order (`len == MAX_PRODUCTION_QUEUE_LEN`), rejects
/// the 65th atomically, and enforces raw `production_queue_len == 64` even when the 64th item
/// belongs to a capitulated aligned minor (`G-5`, `INV-2`).
#[test]
fn queue_production_accepts_64th_order_and_rejects_65th_including_capitulated_items() {
    assert_eq!(MAX_PRODUCTION_QUEUE_LEN, 64);
    let mut world = economy_sandbox_world(425);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 100)]),
        200,
        5_000,
        75,
        10_000,
    );
    let base_order = queue_item(
        "infantry_div",
        sandbox_hex_id(0, 0),
        "uk_theater_west",
        major_nation("uk"),
        40,
        40,
    );
    world
        .set_production_queue(
            &slug("uk"),
            vec![base_order.clone(); MAX_PRODUCTION_QUEUE_LEN - 1],
        )
        .expect("seed 63 UK queue items");

    let queue_action = EconomyAction::QueueProduction {
        unit_type_id: slug("infantry_div"),
        target_hex: HexCoord::new(0, 0),
        command_node_id: slug("uk_theater_west"),
        owner_nation: major_nation("uk"),
    };
    assert_accepted_and_execute(&mut world, &queue_action, "64th order must succeed");
    assert_eq!(
        world.economy().production_queue["uk"].len(),
        MAX_PRODUCTION_QUEUE_LEN
    );
    assert_rejected_atomically(
        &mut world,
        &queue_action,
        ValidationErrorCode::RuleViolation,
        &[EconomyErrorCode::PreconditionFailed],
        "65th order must fail closed atomically",
    );

    // Raw queue cap also counts unpruned capitulated minor items to match FowView parity.
    let mut capitulated_cap_world = economy_sandbox_world(426);
    set_power_stockpile(
        &mut capitulated_cap_world,
        "uk",
        material_map(&[("raw_materials", 100)]),
        200,
        5_000,
        75,
        10_000,
    );
    let mut raw_full_queue = vec![base_order; MAX_PRODUCTION_QUEUE_LEN - 1];
    raw_full_queue.push(queue_item(
        "infantry_div",
        sandbox_hex_id(1, 2),
        "uk_theater_reserve",
        minor_nation("belgium"),
        40,
        40,
    ));
    capitulated_cap_world
        .set_production_queue(&slug("uk"), raw_full_queue)
        .expect("fill queue to 64 items including Belgium");
    capitulated_cap_world
        .capitulate_nation(&minor_nation("belgium"))
        .expect("capitulate Belgium after filling queue");
    assert_rejected_atomically(
        &mut capitulated_cap_world,
        &queue_action,
        ValidationErrorCode::RuleViolation,
        &[EconomyErrorCode::PreconditionFailed],
        "raw production_queue_len == 64 including capitulated minor must reject",
    );
}

/// Verifies `EconomyActionValidator` rejects an unspawned minor controlled by `active_power` with
/// `ValidationErrorCode::RuleViolation` on a mutated `FowView` (`G-5`, `INV-2`).
#[test]
fn queue_production_validator_rejects_unspawned_controlled_minor_with_rule_violation() {
    let fresh_world = economy_sandbox_world(427);
    let mut synthetic_fow = FowSession::new(fresh_world.clone())
        .fow_view(&slug("allies"))
        .expect("allies FowView");
    synthetic_fow
        .diplomacy
        .minor_nations
        .get_mut("canada")
        .expect("canada view")
        .spawned = false;
    let error = validate_live_action(
        &composite_with_economy(),
        &synthetic_fow,
        fresh_world.static_scenario(),
        &TurnAction::Economy {
            action: EconomyAction::QueueProduction {
                unit_type_id: slug("infantry_div"),
                target_hex: HexCoord::new(0, 0),
                command_node_id: slug("uk_theater_west"),
                owner_nation: minor_nation("canada"),
            },
        },
    )
    .expect_err("unspawned minor controlled by active_power must fail with RuleViolation");
    assert_eq!(error.code(), ValidationErrorCode::RuleViolation);
}
