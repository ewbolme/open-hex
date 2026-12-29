//! Integration tests for industrial `EconomyAction` variants (`ConvertCivilianFactory`,
//! `BuildMilitaryFactory`, `DevelopMine`, `RepairInfra`), exact stockpile deductions, frame
//! conditions, `MAX_INFRA_DAMAGE` clamping, and positive/negative validator parity (`G-5`,
//! `INV-2`, `INV-4`, `INV-5`).

mod common;

use std::collections::BTreeMap;

use common::{
    add_allied_france, assert_accepted_and_execute, assert_rejected_atomically,
    economy_sandbox_bundle, economy_sandbox_world, economy_sandbox_world_with_allied_france,
    major_nation, material_map, minor_nation, safe_i64, sandbox_hex_id, set_power_stockpile, slug,
    world_with_uk_active,
};
use economy_and_production::{EconomyActionOutcome, EconomyErrorCode, MAX_INFRA_DAMAGE};
use fog_of_war::ValidationErrorCode;
use sim_core::{DepositDef, EconomyAction, HexCoord, WorldState, material_amount};

/// Verifies `ConvertCivilianFactory` succeeds across all validator paths at exact
/// `min_mobilization_bps_for_conversion` (`4_000`) on an active aligned-minor hex, deducts IC,
/// and preserves `action_seq` and untouched stockpile fields (`G-5`, `INV-4`).
#[test]
fn convert_civilian_factory_succeeds_at_exact_mobilization_boundary_and_preserves_frame() {
    let mut world = economy_sandbox_world(410);
    world
        .set_nation_mobilization_bps(&major_nation("uk"), 4_000)
        .expect("set exact minimum mobilization threshold");
    world
        .set_hex_factories(sandbox_hex_id(0, 2), 2, 1)
        .expect("give Canada factories");
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 100), ("tungsten", 11)]),
        200,
        5_000,
        100,
        9_500,
    );
    let action_seq_before = world.turn_meta().action_seq;

    let outcome = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::ConvertCivilianFactory {
            hex: HexCoord::new(0, 2),
            count: 2,
        },
        "convert aligned minor civilian factories at exact mobilization boundary",
    );
    assert_eq!(
        outcome,
        EconomyActionOutcome {
            ic_spent: 40,
            manpower_spent: 0,
            materials_spent: BTreeMap::new(),
            infra_repaired: 0,
            restored_bps: 0,
            new_refit_tier: None,
        }
    );
    let canada_hex = world.hex_dynamic(sandbox_hex_id(0, 2)).expect("Canada hex");
    assert_eq!(canada_hex.civilian_factories, 0);
    assert_eq!(canada_hex.military_factories, 3);
    let stockpile = &world.economy().stockpiles["uk"];
    assert_eq!(stockpile.available_ic, 60);
    assert_eq!(stockpile.fuel, 200);
    assert_eq!(stockpile.manpower, 5_000);
    assert_eq!(stockpile.last_ic_headroom_bps, 9_500);
    assert_eq!(material_amount(&stockpile.materials, &slug("tungsten")), 11);
    assert_eq!(world.turn_meta().action_seq, action_seq_before);
}

/// Verifies `BuildMilitaryFactory` handles multi-count (`count: 2` -> `+2` factories, `100` IC),
/// succeeds on an active aligned-minor hex (`canada`), and preserves untouched stockpile fields
/// (`G-5`, `INV-4`).
#[test]
fn build_military_factory_handles_multi_count_and_aligned_minor_hexes_and_preserves_frame() {
    let mut world = economy_sandbox_world(411);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 90), ("tungsten", 7)]),
        180,
        4_500,
        180,
        8_000,
    );

    let london_outcome = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::BuildMilitaryFactory {
            hex: HexCoord::new(0, 0),
            count: 2,
        },
        "build two military factories on UK capital",
    );
    assert_eq!(london_outcome.ic_spent, 100);
    assert_eq!(london_outcome.manpower_spent, 0);
    assert!(london_outcome.materials_spent.is_empty());
    let london = world.hex_dynamic(sandbox_hex_id(0, 0)).expect("London");
    assert_eq!(london.civilian_factories, 3);
    assert_eq!(london.military_factories, 4);

    let canada_outcome = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::BuildMilitaryFactory {
            hex: HexCoord::new(0, 2),
            count: 1,
        },
        "build military factory on active aligned minor Canada",
    );
    assert_eq!(canada_outcome.ic_spent, 50);
    assert_eq!(
        world
            .hex_dynamic(sandbox_hex_id(0, 2))
            .expect("Canada hex")
            .military_factories,
        1
    );

    let stockpile = &world.economy().stockpiles["uk"];
    assert_eq!(stockpile.available_ic, 30);
    assert_eq!(stockpile.fuel, 180);
    assert_eq!(stockpile.manpower, 4_500);
    assert_eq!(stockpile.last_ic_headroom_bps, 8_000);
    assert_eq!(material_amount(&stockpile.materials, &slug("tungsten")), 7);
}

/// Verifies `ConvertCivilianFactory` and `BuildMilitaryFactory` fail closed atomically on illegal
/// bounds, ownership (including allied France and capitulated minor hexes), insufficient IC, low
/// mobilization, zero count, and `u16` overflow on both actions (`G-5`, `INV-2`, `INV-4`).
#[test]
fn factory_actions_reject_illegal_preconditions_atomically() {
    let mut world = economy_sandbox_world_with_allied_france(412);
    world
        .set_hex_factories(sandbox_hex_id(1, 0), 1, u16::MAX)
        .expect("max out military factories on (1, 0)");
    world
        .set_hex_factories(sandbox_hex_id(1, 2), 2, 0)
        .expect("give Belgium civilian factories");
    world
        .capitulate_nation(&minor_nation("belgium"))
        .expect("capitulate Belgium");

    let rejection_cases = [
        (
            "out of bounds hex",
            200_i64,
            EconomyAction::BuildMilitaryFactory {
                hex: HexCoord::new(99, 99),
                count: 1,
            },
            ValidationErrorCode::OutOfBounds,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "sea hex",
            200,
            EconomyAction::BuildMilitaryFactory {
                hex: HexCoord::new(2, 5),
                count: 1,
            },
            ValidationErrorCode::InvalidTerrain,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "allied France hex forbidden",
            200,
            EconomyAction::BuildMilitaryFactory {
                hex: HexCoord::new(4, 3),
                count: 1,
            },
            ValidationErrorCode::NotOwnedByActivePower,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "capitulated minor hex forbidden for conversion",
            200,
            EconomyAction::ConvertCivilianFactory {
                hex: HexCoord::new(1, 2),
                count: 1,
            },
            ValidationErrorCode::NotOwnedByActivePower,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "capitulated minor hex forbidden for build",
            200,
            EconomyAction::BuildMilitaryFactory {
                hex: HexCoord::new(1, 2),
                count: 1,
            },
            ValidationErrorCode::NotOwnedByActivePower,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "zero count rejected on ConvertCivilianFactory",
            200,
            EconomyAction::ConvertCivilianFactory {
                hex: HexCoord::new(0, 0),
                count: 0,
            },
            ValidationErrorCode::RuleViolation,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "zero count rejected on BuildMilitaryFactory",
            200,
            EconomyAction::BuildMilitaryFactory {
                hex: HexCoord::new(0, 0),
                count: 0,
            },
            ValidationErrorCode::RuleViolation,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "insufficient civilian factories rejected",
            200,
            EconomyAction::ConvertCivilianFactory {
                hex: HexCoord::new(0, 0),
                count: 4,
            },
            ValidationErrorCode::RuleViolation,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "unmasked insufficient IC on ConvertCivilianFactory",
            19,
            EconomyAction::ConvertCivilianFactory {
                hex: HexCoord::new(0, 0),
                count: 1,
            },
            ValidationErrorCode::InsufficientResources,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "unmasked insufficient IC on BuildMilitaryFactory",
            49,
            EconomyAction::BuildMilitaryFactory {
                hex: HexCoord::new(0, 0),
                count: 1,
            },
            ValidationErrorCode::InsufficientResources,
            &[EconomyErrorCode::PreconditionFailed][..],
        ),
        (
            "u16 military_factories overflow rejected on ConvertCivilianFactory",
            200,
            EconomyAction::ConvertCivilianFactory {
                hex: HexCoord::new(1, 0),
                count: 1,
            },
            ValidationErrorCode::RuleViolation,
            &[
                EconomyErrorCode::PreconditionFailed,
                EconomyErrorCode::IntegerOverflow,
            ][..],
        ),
        (
            "u16 military_factories overflow rejected on BuildMilitaryFactory",
            200,
            EconomyAction::BuildMilitaryFactory {
                hex: HexCoord::new(1, 0),
                count: 1,
            },
            ValidationErrorCode::RuleViolation,
            &[
                EconomyErrorCode::PreconditionFailed,
                EconomyErrorCode::IntegerOverflow,
            ][..],
        ),
    ];

    for (label, available_ic, action, expected_validation, allowed_economy) in rejection_cases {
        set_power_stockpile(
            &mut world,
            "uk",
            material_map(&[("raw_materials", 100)]),
            200,
            5_000,
            available_ic,
            9_500,
        );
        assert_rejected_atomically(
            &mut world,
            &action,
            expected_validation,
            allowed_economy,
            label,
        );
    }

    world
        .set_nation_mobilization_bps(&major_nation("uk"), 3_999)
        .expect("drop UK mobilization below 4_000");
    assert_rejected_atomically(
        &mut world,
        &EconomyAction::ConvertCivilianFactory {
            hex: HexCoord::new(0, 0),
            count: 1,
        },
        ValidationErrorCode::RuleViolation,
        &[EconomyErrorCode::PreconditionFailed],
        "low mobilization blocks conversion",
    );
}

/// Verifies `DevelopMine` succeeds on major power and active aligned-minor deposits across all
/// validator paths, deducts exact IC, and preserves untouched stockpile fields (`G-5`, `INV-4`).
#[test]
fn develop_mine_succeeds_on_major_and_active_aligned_minor_deposits() {
    let mut bundle = economy_sandbox_bundle();
    bundle
        .economy
        .deposit_hexes
        .get_mut(&sandbox_hex_id(0, 2))
        .expect("Canada deposit")
        .starts_developed = false;
    let mut world = world_with_uk_active(bundle, 413);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 90), ("tungsten", 13)]),
        210,
        5_000,
        80,
        9_000,
    );

    let uk_outcome = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::DevelopMine {
            hex: HexCoord::new(2, 0),
        },
        "develop UK undeveloped deposit",
    );
    assert_eq!(uk_outcome.ic_spent, 30);
    assert!(
        world
            .hex_dynamic(sandbox_hex_id(2, 0))
            .expect("UK deposit hex")
            .mine_developed
    );

    let canada_outcome = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::DevelopMine {
            hex: HexCoord::new(0, 2),
        },
        "develop active aligned minor Canada deposit",
    );
    assert_eq!(canada_outcome.ic_spent, 30);
    assert!(
        world
            .hex_dynamic(sandbox_hex_id(0, 2))
            .expect("Canada deposit hex")
            .mine_developed
    );

    let stockpile = &world.economy().stockpiles["uk"];
    assert_eq!(stockpile.available_ic, 20);
    assert_eq!(stockpile.fuel, 210);
    assert_eq!(stockpile.manpower, 5_000);
    assert_eq!(stockpile.last_ic_headroom_bps, 9_000);
    assert_eq!(material_amount(&stockpile.materials, &slug("tungsten")), 13);
}

/// Verifies `DevelopMine` rejects unmasked low IC, non-deposit hexes, already-developed deposits,
/// belligerent allied deposits (strict controlling-power ownership), capitulated-minor deposits,
/// and enemy deposits atomically (`G-5`, `INV-2`, `INV-4`).
#[test]
fn develop_mine_rejects_allied_capitulated_enemy_non_deposit_and_low_ic_atomically() {
    let mut bundle = economy_sandbox_bundle();
    add_allied_france(&mut bundle);
    bundle.economy.deposit_hexes.insert(
        sandbox_hex_id(1, 2),
        DepositDef {
            yield_per_turn: material_map(&[("steel", 15)]),
            fuel_yield: 0,
            starts_developed: false,
        },
    );
    bundle.economy.deposit_hexes.insert(
        sandbox_hex_id(4, 3),
        DepositDef {
            yield_per_turn: material_map(&[("steel", 20)]),
            fuel_yield: 0,
            starts_developed: false,
        },
    );
    let mut world = world_with_uk_active(bundle, 414);
    world
        .capitulate_nation(&minor_nation("belgium"))
        .expect("capitulate Belgium");

    let rejection_cases = [
        (
            "unmasked insufficient IC on DevelopMine",
            29_i64,
            EconomyAction::DevelopMine {
                hex: HexCoord::new(2, 0),
            },
            ValidationErrorCode::InsufficientResources,
        ),
        (
            "non-deposit hex",
            100,
            EconomyAction::DevelopMine {
                hex: HexCoord::new(0, 0),
            },
            ValidationErrorCode::InvalidTarget,
        ),
        (
            "already developed deposit",
            100,
            EconomyAction::DevelopMine {
                hex: HexCoord::new(1, 0),
            },
            ValidationErrorCode::RuleViolation,
        ),
        (
            "belligerent allied France deposit forbidden",
            100,
            EconomyAction::DevelopMine {
                hex: HexCoord::new(4, 3),
            },
            ValidationErrorCode::NotOwnedByActivePower,
        ),
        (
            "capitulated minor deposit forbidden",
            100,
            EconomyAction::DevelopMine {
                hex: HexCoord::new(1, 2),
            },
            ValidationErrorCode::NotOwnedByActivePower,
        ),
        (
            "enemy deposit forbidden",
            100,
            EconomyAction::DevelopMine {
                hex: HexCoord::new(9, 0),
            },
            ValidationErrorCode::NotOwnedByActivePower,
        ),
    ];

    for (label, available_ic, action, expected_code) in rejection_cases {
        set_power_stockpile(
            &mut world,
            "uk",
            BTreeMap::new(),
            100,
            1_000,
            available_ic,
            0,
        );
        assert_rejected_atomically(
            &mut world,
            &action,
            expected_code,
            &[EconomyErrorCode::PreconditionFailed],
            label,
        );
    }
}

/// Verifies `RepairInfra` repairs belligerent allied hexes across all validator paths, clamps
/// pre-existing damage above `MAX_INFRA_DAMAGE`, clamps over-repair (`damage = 5`, spend `30` ->
/// `infra_repaired == 5`), and preserves untouched stockpile fields (`G-5`, `INV-4`, `INV-5`).
#[test]
fn repair_infra_clamps_over_ceiling_and_over_repair_and_preserves_frame() {
    let mut world = economy_sandbox_world_with_allied_france(415);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 100), ("tungsten", 9)]),
        220,
        5_000,
        100,
        8_500,
    );
    world
        .set_hex_infra_damage(sandbox_hex_id(4, 3), 135)
        .expect("over-damage allied Paris");
    let allied_outcome = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::RepairInfra {
            hex: HexCoord::new(4, 3),
            ic_spend: safe_i64(30),
        },
        "repair belligerent ally Paris",
    );
    assert_eq!(allied_outcome.ic_spent, 30);
    assert_eq!(allied_outcome.infra_repaired, 30);
    let paris_damage = world
        .hex_dynamic(sandbox_hex_id(4, 3))
        .expect("Paris")
        .infra_damage;
    assert_eq!(paris_damage, 70);
    assert!(paris_damage <= MAX_INFRA_DAMAGE);

    world
        .set_hex_infra_damage(sandbox_hex_id(0, 0), 5)
        .expect("lightly damage London");
    let over_repair_outcome = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::RepairInfra {
            hex: HexCoord::new(0, 0),
            ic_spend: safe_i64(30),
        },
        "over-repair London cleanly",
    );
    assert_eq!(over_repair_outcome.ic_spent, 30);
    assert_eq!(over_repair_outcome.infra_repaired, 5);
    assert_eq!(
        world
            .hex_dynamic(sandbox_hex_id(0, 0))
            .expect("London")
            .infra_damage,
        0
    );

    let stockpile = &world.economy().stockpiles["uk"];
    assert_eq!(stockpile.available_ic, 40);
    assert_eq!(stockpile.fuel, 220);
    assert_eq!(stockpile.manpower, 5_000);
    assert_eq!(stockpile.last_ic_headroom_bps, 8_500);
    assert_eq!(material_amount(&stockpile.materials, &slug("tungsten")), 9);
}

/// Verifies `RepairInfra` rejects sea hexes, pre-war neutral allies (`BelligerentRequired`),
/// enemy hexes, undamaged hexes, non-positive or sub-step IC spends, and insufficient IC (`G-5`,
/// `INV-2`, `INV-5`).
#[test]
fn repair_infra_rejects_illegal_preconditions_atomically() {
    let mut bundle = economy_sandbox_bundle();
    bundle.economy.factory_rules.infra_repair_ic_cost = 20;
    let mut world = WorldState::from_scenario(bundle, 416).expect("repair rejection world");
    world
        .set_hex_infra_damage(sandbox_hex_id(0, 0), 30)
        .expect("damage London");
    world
        .set_hex_infra_damage(sandbox_hex_id(0, 5), 40)
        .expect("damage pre-war USA capital");
    world
        .set_hex_infra_damage(sandbox_hex_id(11, 0), 40)
        .expect("damage enemy Berlin");

    let rejection_cases = [
        (
            "sea hex rejected",
            100_i64,
            EconomyAction::RepairInfra {
                hex: HexCoord::new(2, 5),
                ic_spend: safe_i64(20),
            },
            ValidationErrorCode::InvalidTerrain,
        ),
        (
            "pre-war same-side USA requires belligerency",
            100,
            EconomyAction::RepairInfra {
                hex: HexCoord::new(0, 5),
                ic_spend: safe_i64(20),
            },
            ValidationErrorCode::BelligerentRequired,
        ),
        (
            "enemy hex rejected as NotOwnedByActivePower",
            100,
            EconomyAction::RepairInfra {
                hex: HexCoord::new(11, 0),
                ic_spend: safe_i64(20),
            },
            ValidationErrorCode::NotOwnedByActivePower,
        ),
        (
            "undamaged hex rejected",
            100,
            EconomyAction::RepairInfra {
                hex: HexCoord::new(1, 0),
                ic_spend: safe_i64(20),
            },
            ValidationErrorCode::RuleViolation,
        ),
        (
            "zero ic_spend rejected",
            100,
            EconomyAction::RepairInfra {
                hex: HexCoord::new(0, 0),
                ic_spend: safe_i64(0),
            },
            ValidationErrorCode::RuleViolation,
        ),
        (
            "negative ic_spend rejected",
            100,
            EconomyAction::RepairInfra {
                hex: HexCoord::new(0, 0),
                ic_spend: safe_i64(-10),
            },
            ValidationErrorCode::RuleViolation,
        ),
        (
            "tiny ic_spend yielding zero repair points rejected",
            100,
            EconomyAction::RepairInfra {
                hex: HexCoord::new(0, 0),
                ic_spend: safe_i64(1),
            },
            ValidationErrorCode::RuleViolation,
        ),
        (
            "unmasked insufficient IC on RepairInfra",
            19,
            EconomyAction::RepairInfra {
                hex: HexCoord::new(0, 0),
                ic_spend: safe_i64(20),
            },
            ValidationErrorCode::InsufficientResources,
        ),
    ];

    for (label, available_ic, action, expected_code) in rejection_cases {
        set_power_stockpile(
            &mut world,
            "uk",
            BTreeMap::new(),
            100,
            1_000,
            available_ic,
            0,
        );
        assert_rejected_atomically(
            &mut world,
            &action,
            expected_code,
            &[EconomyErrorCode::PreconditionFailed],
            label,
        );
    }
}
