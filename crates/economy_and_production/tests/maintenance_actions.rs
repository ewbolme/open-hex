//! Integration tests for entity maintenance `EconomyAction` variants (`ReinforceGroundUnit`,
//! `RepairPortShip`, `ReinforceAirWing`), proportional `VeterancyXp` dilution, belligerent allied
//! base access, exact stockpile deductions, and positive/negative validator parity (`G-5`,
//! `INV-2`, `INV-3`, `INV-4`, `INV-6`).

mod common;

use std::collections::BTreeMap;

use common::{
    LandUnitSpawnParams, assert_accepted_and_execute, assert_rejected_atomically,
    economy_sandbox_world, economy_sandbox_world_with_allied_france, major_nation, material_map,
    sandbox_hex_id, set_power_stockpile, slug, spawn_land_unit,
};
use economy_and_production::{EconomyErrorCode, MIN_SUPPLY_LEVEL_FOR_REFIT, REINFORCE_STEP_BPS};
use fog_of_war::ValidationErrorCode;
use sim_core::{
    ActiveAirDirective, ActiveAirDirectiveKind, AirWingState, EconomyAction, HexCoord,
    PortShipState, VeterancyXp,
};

/// Verifies `ReinforceGroundUnit` succeeds across all validator paths at exact
/// `MIN_SUPPLY_LEVEL_FOR_REFIT` (`50`), restores `REINFORCE_STEP_BPS`, dilutes `VeterancyXp`,
/// preserves `entrenchment`, and deducts exact stockpiles (`G-5`, `INV-3`, `INV-4`, `INV-6`).
#[test]
fn reinforce_ground_unit_dilutes_xp_deducts_stockpiles_at_exact_supply_boundary() {
    assert_eq!(MIN_SUPPLY_LEVEL_FOR_REFIT, 50);
    assert_eq!(REINFORCE_STEP_BPS, 2_500);
    let mut world = economy_sandbox_world(430);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 50), ("tungsten", 13)]),
        200,
        5_000,
        100,
        9_100,
    );
    world
        .set_hex_supply_level(sandbox_hex_id(2, 1), MIN_SUPPLY_LEVEL_FOR_REFIT)
        .expect("set exact supply boundary 50");
    world
        .entrench_ground_unit(&slug("uk_infantry_1"), 2, false)
        .expect("entrench uk_infantry_1");
    world
        .set_ground_unit_strength_and_xp(
            &slug("uk_infantry_1"),
            6_000,
            VeterancyXp::new(4_000).expect("4_000 xp"),
            None,
            Some(false),
        )
        .expect("damage uk_infantry_1");

    let outcome = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::ReinforceGroundUnit {
            unit_id: slug("uk_infantry_1"),
        },
        "reinforce uk_infantry_1 at supply 50",
    );
    assert_eq!(outcome.restored_bps, 2_500);
    assert_eq!(outcome.ic_spent, 10);
    assert_eq!(outcome.manpower_spent, 250);
    assert_eq!(
        outcome.materials_spent,
        material_map(&[("raw_materials", 1)])
    );

    let unit = &world.entities().ground_units["uk_infantry_1"];
    assert_eq!(unit.strength_bps, 8_500);
    assert_eq!(unit.veterancy.get(), 2_823);
    assert_eq!(unit.entrenchment, 2);
    assert!(unit.has_acted);

    let stockpile = &world.economy().stockpiles["uk"];
    assert_eq!(stockpile.available_ic, 90);
    assert_eq!(stockpile.manpower, 4_750);
    assert_eq!(stockpile.fuel, 200);
    assert_eq!(stockpile.last_ic_headroom_bps, 9_100);
    assert_eq!(
        stockpile.materials,
        material_map(&[("raw_materials", 49), ("tungsten", 13)])
    );
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies `RepairPortShip` supports bounded multi-step same-turn repairs across all validator
/// paths, dilutes `VeterancyXp` precisely (`4_235` then `3_599`), and deducts exact stockpiles
/// (`G-5`, `INV-3`, `INV-6`).
#[test]
fn repair_port_ship_allows_multi_step_same_turn_and_dilutes_xp_precisely() {
    let mut world = economy_sandbox_world(431);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("steel", 20), ("tungsten", 7)]),
        180,
        5_000,
        100,
        8_700,
    );
    world
        .set_hex_supply_level(sandbox_hex_id(5, 5), 60)
        .expect("supply UK port");
    world
        .set_port_ship_hp_and_xp(
            &slug("uk_destroyer_1"),
            6_000,
            VeterancyXp::new(6_000).expect("6_000 xp"),
            None,
        )
        .expect("damage uk_destroyer_1");

    let first_step = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::RepairPortShip {
            ship_id: slug("uk_destroyer_1"),
        },
        "first same-turn port ship repair",
    );
    assert_eq!(first_step.restored_bps, 2_500);
    assert_eq!(first_step.ic_spent, 15);
    assert_eq!(first_step.manpower_spent, 75);
    assert_eq!(first_step.materials_spent, material_map(&[("steel", 1)]));
    assert_eq!(world.entities().port_ships["uk_destroyer_1"].hp_bps, 8_500);
    assert_eq!(
        world.entities().port_ships["uk_destroyer_1"]
            .veterancy
            .get(),
        4_235
    );
    assert_eq!(world.economy().stockpiles["uk"].available_ic, 85);
    assert_eq!(world.economy().stockpiles["uk"].manpower, 4_925);

    let second_step = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::RepairPortShip {
            ship_id: slug("uk_destroyer_1"),
        },
        "second same-turn port ship repair",
    );
    assert_eq!(second_step.restored_bps, 1_500);
    assert_eq!(second_step.ic_spent, 9);
    assert_eq!(second_step.manpower_spent, 45);
    assert_eq!(second_step.materials_spent, material_map(&[("steel", 1)]));
    assert_eq!(world.entities().port_ships["uk_destroyer_1"].hp_bps, 10_000);
    assert_eq!(
        world.entities().port_ships["uk_destroyer_1"]
            .veterancy
            .get(),
        3_599
    );

    let stockpile = &world.economy().stockpiles["uk"];
    assert_eq!(stockpile.available_ic, 76);
    assert_eq!(stockpile.manpower, 4_880);
    assert_eq!(stockpile.fuel, 180);
    assert_eq!(stockpile.last_ic_headroom_bps, 8_700);
    assert_eq!(
        stockpile.materials,
        material_map(&[("steel", 18), ("tungsten", 7)])
    );
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies `ReinforceAirWing` succeeds across all validator paths, dilutes `VeterancyXp`,
/// preserves `directive`, marks `has_acted`, and deducts exact stockpiles (`G-5`, `INV-3`,
/// `INV-6`).
#[test]
fn reinforce_air_wing_dilutes_xp_preserves_directive_and_deducts_stockpiles() {
    let mut world = economy_sandbox_world(432);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("aluminum", 15), ("tungsten", 5)]),
        190,
        4_000,
        60,
        8_400,
    );
    world
        .set_hex_supply_level(sandbox_hex_id(0, 0), 65)
        .expect("supply London airfield");
    let air_directive = Some(ActiveAirDirective {
        directive: ActiveAirDirectiveKind::AirSuperiority,
        target_hex: sandbox_hex_id(2, 1),
        radius_hexes: 2,
    });
    world
        .set_air_wing_directive(&slug("uk_air_wing_1"), air_directive.clone(), false)
        .expect("assign directive");
    world
        .set_air_wing_strength_and_xp(
            &slug("uk_air_wing_1"),
            8_000,
            VeterancyXp::new(5_000).expect("5_000 xp"),
            None,
            Some(false),
        )
        .expect("damage uk_air_wing_1");

    let outcome = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::ReinforceAirWing {
            air_wing_id: slug("uk_air_wing_1"),
        },
        "reinforce uk_air_wing_1",
    );
    assert_eq!(outcome.restored_bps, 2_000);
    assert_eq!(outcome.ic_spent, 10);
    assert_eq!(outcome.manpower_spent, 40);
    assert_eq!(outcome.materials_spent, material_map(&[("aluminum", 1)]));

    let air_wing = &world.entities().air_wings["uk_air_wing_1"];
    assert_eq!(air_wing.strength_bps, 10_000);
    assert_eq!(air_wing.veterancy.get(), 4_000);
    assert_eq!(air_wing.directive, air_directive);
    assert!(air_wing.has_acted);

    let stockpile = &world.economy().stockpiles["uk"];
    assert_eq!(stockpile.available_ic, 50);
    assert_eq!(stockpile.manpower, 3_960);
    assert_eq!(stockpile.fuel, 190);
    assert_eq!(stockpile.last_ic_headroom_bps, 8_400);
    assert_eq!(
        stockpile.materials,
        material_map(&[("aluminum", 14), ("tungsten", 5)])
    );
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies `ReinforceGroundUnit`, `RepairPortShip`, and `ReinforceAirWing` succeed across all
/// validator paths when UK units occupy supplied belligerent allied France hexes (`G-5`, `INV-2`,
/// `INV-6`).
#[test]
fn maintenance_actions_succeed_on_supplied_belligerent_allied_hexes() {
    let mut world = economy_sandbox_world_with_allied_france(433);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 40), ("steel", 20), ("aluminum", 20)]),
        200,
        5_000,
        100,
        10_000,
    );
    for hex_id in [sandbox_hex_id(4, 3), sandbox_hex_id(4, 4)] {
        world
            .set_hex_supply_level(hex_id, 65)
            .expect("supply allied France base");
    }
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParams {
            unit_slug: "uk_bef_infantry",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("uk"),
            command_node_slug: "uk_theater_west",
            coordinate: HexCoord::new(4, 3),
            strength_bps: 7_500,
            veterancy_xp: 0,
        },
    );
    world
        .add_port_ship(
            slug("uk_allied_port_ship"),
            PortShipState {
                unit_type_id: slug("destroyer"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_west"),
                port_hex: sandbox_hex_id(4, 4),
                hp_bps: 7_500,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
            },
        )
        .expect("station UK ship in allied French port");
    world
        .add_air_wing(
            slug("uk_allied_air_wing"),
            AirWingState {
                unit_type_id: slug("fighter_wing"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_west"),
                airfield_hex: sandbox_hex_id(4, 3),
                strength_bps: 8_000,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
                directive: None,
                has_acted: false,
            },
        )
        .expect("station UK wing on allied French airfield");

    let ground = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::ReinforceGroundUnit {
            unit_id: slug("uk_bef_infantry"),
        },
        "reinforce UK ground unit on belligerent ally Paris",
    );
    let naval = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::RepairPortShip {
            ship_id: slug("uk_allied_port_ship"),
        },
        "repair UK ship in belligerent ally port",
    );
    let air = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::ReinforceAirWing {
            air_wing_id: slug("uk_allied_air_wing"),
        },
        "reinforce UK air wing on belligerent ally airfield",
    );
    assert_eq!(ground.restored_bps, 2_500);
    assert_eq!(naval.restored_bps, 2_500);
    assert_eq!(air.restored_bps, 2_000);
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies `ReinforceGroundUnit`, `RepairPortShip`, and `ReinforceAirWing` reject isolated,
/// unmasked IC, manpower, and refit-material deficits with `InsufficientResources` (`G-5`,
/// `INV-2`, `INV-4`).
#[test]
fn maintenance_actions_reject_unmasked_resource_deficits_atomically() {
    let mut world = economy_sandbox_world(434);
    for hex_id in [
        sandbox_hex_id(2, 1),
        sandbox_hex_id(5, 5),
        sandbox_hex_id(0, 0),
    ] {
        world
            .set_hex_supply_level(hex_id, 65)
            .expect("supply UK base");
    }
    world
        .set_ground_unit_strength_and_xp(
            &slug("uk_infantry_1"),
            6_000,
            VeterancyXp::ZERO,
            None,
            Some(false),
        )
        .expect("damage uk_infantry_1");
    world
        .set_port_ship_hp_and_xp(&slug("uk_destroyer_1"), 6_000, VeterancyXp::ZERO, None)
        .expect("damage uk_destroyer_1");
    world
        .set_air_wing_strength_and_xp(
            &slug("uk_air_wing_1"),
            8_000,
            VeterancyXp::ZERO,
            None,
            Some(false),
        )
        .expect("damage uk_air_wing_1");

    let all_materials = material_map(&[("raw_materials", 10), ("steel", 10), ("aluminum", 10)]);
    let no_raw = material_map(&[("steel", 10), ("aluminum", 10)]);
    let no_steel = material_map(&[("raw_materials", 10), ("aluminum", 10)]);
    let no_aluminum = material_map(&[("raw_materials", 10), ("steel", 10)]);

    let deficit_cases = [
        (
            "ground reinforce IC deficit",
            9_i64,
            500_i64,
            &all_materials,
            EconomyAction::ReinforceGroundUnit {
                unit_id: slug("uk_infantry_1"),
            },
        ),
        (
            "ground reinforce manpower deficit",
            50,
            249,
            &all_materials,
            EconomyAction::ReinforceGroundUnit {
                unit_id: slug("uk_infantry_1"),
            },
        ),
        (
            "ground reinforce raw_materials deficit",
            50,
            500,
            &no_raw,
            EconomyAction::ReinforceGroundUnit {
                unit_id: slug("uk_infantry_1"),
            },
        ),
        (
            "port ship repair IC deficit",
            14,
            200,
            &all_materials,
            EconomyAction::RepairPortShip {
                ship_id: slug("uk_destroyer_1"),
            },
        ),
        (
            "port ship repair manpower deficit",
            50,
            74,
            &all_materials,
            EconomyAction::RepairPortShip {
                ship_id: slug("uk_destroyer_1"),
            },
        ),
        (
            "port ship repair steel deficit",
            50,
            200,
            &no_steel,
            EconomyAction::RepairPortShip {
                ship_id: slug("uk_destroyer_1"),
            },
        ),
        (
            "air wing reinforce IC deficit",
            9,
            200,
            &all_materials,
            EconomyAction::ReinforceAirWing {
                air_wing_id: slug("uk_air_wing_1"),
            },
        ),
        (
            "air wing reinforce manpower deficit",
            50,
            39,
            &all_materials,
            EconomyAction::ReinforceAirWing {
                air_wing_id: slug("uk_air_wing_1"),
            },
        ),
        (
            "air wing reinforce aluminum deficit",
            50,
            200,
            &no_aluminum,
            EconomyAction::ReinforceAirWing {
                air_wing_id: slug("uk_air_wing_1"),
            },
        ),
    ];

    for (label, available_ic, manpower, materials, action) in deficit_cases {
        set_power_stockpile(
            &mut world,
            "uk",
            materials.clone(),
            100,
            manpower,
            available_ic,
            10_000,
        );
        assert_rejected_atomically(
            &mut world,
            &action,
            ValidationErrorCode::InsufficientResources,
            &[EconomyErrorCode::PreconditionFailed],
            label,
        );
    }
}

/// Verifies full-strength/full-HP `RuleViolation` beats `InsufficientResources` on supplied
/// bases across all three maintenance actions when UK stockpiles are zero (`G-5`, `INV-2`).
#[test]
fn maintenance_actions_reject_full_strength_ahead_of_insufficient_resources() {
    let mut world = economy_sandbox_world(435);
    for hex_id in [
        sandbox_hex_id(3, 1),
        sandbox_hex_id(5, 5),
        sandbox_hex_id(0, 0),
    ] {
        world
            .set_hex_supply_level(hex_id, 65)
            .expect("supply full-strength entity base");
    }
    set_power_stockpile(&mut world, "uk", BTreeMap::new(), 0, 0, 0, 0);

    for (label, action) in [
        (
            "full-strength ground unit beats InsufficientResources",
            EconomyAction::ReinforceGroundUnit {
                unit_id: slug("uk_armor_1"),
            },
        ),
        (
            "full-HP port ship beats InsufficientResources",
            EconomyAction::RepairPortShip {
                ship_id: slug("uk_transport_1"),
            },
        ),
        (
            "full-strength air wing beats InsufficientResources",
            EconomyAction::ReinforceAirWing {
                air_wing_id: slug("uk_air_wing_1"),
            },
        ),
    ] {
        assert_rejected_atomically(
            &mut world,
            &action,
            ValidationErrorCode::RuleViolation,
            &[EconomyErrorCode::PreconditionFailed],
            label,
        );
    }
}

/// Verifies `ReinforceGroundUnit` rejects `AlreadyActed`, `Embarked`, low supply, pre-war
/// `BelligerentRequired`, enemy `UnknownVisibleEntity`, and same-side allied
/// `NotOwnedByActivePower` (`G-5`, `INV-2`, `INV-6`).
#[test]
fn reinforce_ground_unit_rejects_state_supply_and_access_violations() {
    let mut world = economy_sandbox_world(436);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 40)]),
        100,
        2_000,
        100,
        10_000,
    );
    world
        .set_hex_supply_level(sandbox_hex_id(2, 1), 65)
        .expect("supply uk_infantry_1 hex");
    world
        .set_ground_unit_strength_and_xp(
            &slug("uk_infantry_1"),
            6_000,
            VeterancyXp::ZERO,
            None,
            Some(true),
        )
        .expect("damage and mark uk_infantry_1 acted");
    world
        .set_ground_unit_strength_and_xp(
            &slug("uk_armor_1"),
            7_000,
            VeterancyXp::ZERO,
            None,
            Some(false),
        )
        .expect("damage uk_armor_1 before embark");
    world
        .assemble_task_force(
            slug("uk_tf_1"),
            major_nation("uk"),
            slug("uk_theater_west"),
            sandbox_hex_id(4, 5),
            &[slug("uk_transport_1")],
        )
        .expect("assemble UK task force");
    world
        .embark_ground_unit(&slug("uk_armor_1"), &slug("uk_tf_1"))
        .expect("embark uk_armor_1");
    world
        .set_ground_unit_strength_and_xp(
            &slug("canada_infantry_1"),
            7_000,
            VeterancyXp::ZERO,
            None,
            Some(false),
        )
        .expect("damage canada_infantry_1");
    world
        .set_hex_supply_level(sandbox_hex_id(0, 2), 49)
        .expect("set low supply on Canada hex");

    for (label, unit_slug, expected_code) in [
        (
            "already acted ground unit",
            "uk_infantry_1",
            ValidationErrorCode::AlreadyActed,
        ),
        (
            "embarked damaged ground unit",
            "uk_armor_1",
            ValidationErrorCode::RuleViolation,
        ),
        (
            "low supply ground unit",
            "canada_infantry_1",
            ValidationErrorCode::RuleViolation,
        ),
        (
            "enemy ground unit",
            "germany_infantry_1",
            ValidationErrorCode::UnknownVisibleEntity,
        ),
        (
            "allied USA ground unit",
            "usa_infantry_1",
            ValidationErrorCode::NotOwnedByActivePower,
        ),
    ] {
        assert_rejected_atomically(
            &mut world,
            &EconomyAction::ReinforceGroundUnit {
                unit_id: slug(unit_slug),
            },
            expected_code,
            &[EconomyErrorCode::PreconditionFailed],
            label,
        );
    }

    world
        .set_hex_owner(sandbox_hex_id(0, 2), Some(major_nation("usa")))
        .expect("transfer Canada hex to pre-war USA");
    world
        .set_hex_supply_level(sandbox_hex_id(0, 2), 80)
        .expect("restore supply");
    assert_rejected_atomically(
        &mut world,
        &EconomyAction::ReinforceGroundUnit {
            unit_id: slug("canada_infantry_1"),
        },
        ValidationErrorCode::BelligerentRequired,
        &[EconomyErrorCode::PreconditionFailed],
        "pre-war neutral hex requires belligerency",
    );
}

/// Verifies `RepairPortShip` and `ReinforceAirWing` reject unknown/enemy entities, same-side
/// allied entities, `AlreadyActed` air wings, low supply, and pre-war neutral/enemy bases
/// (`G-5`, `INV-2`, `INV-6`).
#[test]
fn repair_port_ship_and_reinforce_air_wing_reject_state_supply_and_access_violations() {
    let mut world = economy_sandbox_world(437);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("steel", 20), ("aluminum", 20)]),
        100,
        2_000,
        100,
        10_000,
    );
    world
        .add_port_ship(
            slug("usa_destroyer_1"),
            PortShipState {
                unit_type_id: slug("destroyer"),
                owner_nation: major_nation("usa"),
                command_node_id: slug("usa_theater_atlantic"),
                port_hex: sandbox_hex_id(1, 5),
                hp_bps: 7_000,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
            },
        )
        .expect("add allied USA port ship");
    world
        .add_air_wing(
            slug("usa_air_wing_1"),
            AirWingState {
                unit_type_id: slug("fighter_wing"),
                owner_nation: major_nation("usa"),
                command_node_id: slug("usa_theater_atlantic"),
                airfield_hex: sandbox_hex_id(0, 5),
                strength_bps: 7_000,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
                directive: None,
                has_acted: false,
            },
        )
        .expect("add allied USA air wing");
    world
        .set_port_ship_hp_and_xp(&slug("uk_destroyer_1"), 6_000, VeterancyXp::ZERO, None)
        .expect("damage uk_destroyer_1");
    world
        .set_air_wing_strength_and_xp(
            &slug("uk_air_wing_1"),
            8_000,
            VeterancyXp::ZERO,
            None,
            Some(true),
        )
        .expect("damage and mark uk_air_wing_1 acted");
    world
        .set_hex_supply_level(sandbox_hex_id(0, 0), 65)
        .expect("supply London airfield");
    world
        .set_hex_supply_level(sandbox_hex_id(5, 5), 49)
        .expect("low port supply");

    for (label, action, expected_code) in [
        (
            "unknown port ship",
            EconomyAction::RepairPortShip {
                ship_id: slug("missing_ship"),
            },
            ValidationErrorCode::UnknownVisibleEntity,
        ),
        (
            "allied USA port ship",
            EconomyAction::RepairPortShip {
                ship_id: slug("usa_destroyer_1"),
            },
            ValidationErrorCode::NotOwnedByActivePower,
        ),
        (
            "low-supply port ship",
            EconomyAction::RepairPortShip {
                ship_id: slug("uk_destroyer_1"),
            },
            ValidationErrorCode::RuleViolation,
        ),
        (
            "enemy air wing",
            EconomyAction::ReinforceAirWing {
                air_wing_id: slug("germany_air_wing_1"),
            },
            ValidationErrorCode::UnknownVisibleEntity,
        ),
        (
            "allied USA air wing",
            EconomyAction::ReinforceAirWing {
                air_wing_id: slug("usa_air_wing_1"),
            },
            ValidationErrorCode::NotOwnedByActivePower,
        ),
        (
            "acted air wing",
            EconomyAction::ReinforceAirWing {
                air_wing_id: slug("uk_air_wing_1"),
            },
            ValidationErrorCode::AlreadyActed,
        ),
    ] {
        assert_rejected_atomically(
            &mut world,
            &action,
            expected_code,
            &[EconomyErrorCode::PreconditionFailed],
            label,
        );
    }

    world
        .set_air_wing_strength_and_xp(
            &slug("uk_air_wing_1"),
            8_000,
            VeterancyXp::ZERO,
            None,
            Some(false),
        )
        .expect("clear air wing acted flag");
    world
        .set_hex_supply_level(sandbox_hex_id(0, 0), 49)
        .expect("low airfield supply");
    assert_rejected_atomically(
        &mut world,
        &EconomyAction::ReinforceAirWing {
            air_wing_id: slug("uk_air_wing_1"),
        },
        ValidationErrorCode::RuleViolation,
        &[EconomyErrorCode::PreconditionFailed],
        "low-supply air wing",
    );

    world
        .set_hex_supply_level(sandbox_hex_id(5, 5), 80)
        .expect("supply port");
    world
        .set_hex_supply_level(sandbox_hex_id(0, 0), 80)
        .expect("supply airfield");
    world
        .set_hex_owner(sandbox_hex_id(5, 5), Some(major_nation("usa")))
        .expect("pre-war USA holds port");
    world
        .set_hex_owner(sandbox_hex_id(0, 0), Some(major_nation("usa")))
        .expect("pre-war USA holds airfield");
    assert_rejected_atomically(
        &mut world,
        &EconomyAction::RepairPortShip {
            ship_id: slug("uk_destroyer_1"),
        },
        ValidationErrorCode::BelligerentRequired,
        &[EconomyErrorCode::PreconditionFailed],
        "pre-war neutral port",
    );
    assert_rejected_atomically(
        &mut world,
        &EconomyAction::ReinforceAirWing {
            air_wing_id: slug("uk_air_wing_1"),
        },
        ValidationErrorCode::BelligerentRequired,
        &[EconomyErrorCode::PreconditionFailed],
        "pre-war neutral airfield",
    );

    world
        .set_hex_owner(sandbox_hex_id(5, 5), Some(major_nation("germany")))
        .expect("enemy Germany holds port");
    assert_rejected_atomically(
        &mut world,
        &EconomyAction::RepairPortShip {
            ship_id: slug("uk_destroyer_1"),
        },
        ValidationErrorCode::NotOwnedByActivePower,
        &[EconomyErrorCode::PreconditionFailed],
        "enemy port",
    );
}
