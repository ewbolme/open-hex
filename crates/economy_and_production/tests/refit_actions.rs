//! Integration tests for `EconomyAction::RefitEntity` across `GroundUnit`, `PortShip`, and
//! `AirWing`, multi-tier upgrades, belligerent allied hex access, `FowSession` persistent
//! visibility refresh, repeat-refit rejection, and positive/negative validator parity (`G-5`,
//! `INV-2`, `INV-3`, `INV-4`, `INV-6`).

mod common;

use common::{
    LandUnitSpawnParams, assert_accepted_and_execute, assert_rejected_atomically,
    composite_with_economy, economy_sandbox_world, economy_sandbox_world_with_allied_france,
    major_nation, material_map, sandbox_hex_id, set_power_stockpile, slug, spawn_land_unit,
};
use economy_and_production::{
    EconomyErrorCode, MIN_SUPPLY_LEVEL_FOR_REFIT, REFIT_IC_COST, execute_economy_action,
};
use fog_of_war::{
    FowError, FowSession, HexVisibility, ValidationErrorCode, validate_live_action,
    validate_stage2_action,
};
use sim_core::{
    ActiveAirDirective, ActiveAirDirectiveKind, EconomyAction, HexCoord, RefitEntityRef,
    TurnAction, VeterancyXp, material_amount,
};

/// Verifies `RefitEntity` on a ground unit at exact `MIN_SUPPLY_LEVEL_FOR_REFIT` (`50`) passes
/// all validator paths, preserves strength, `veterancy`, `entrenchment`, and
/// `movement_points_remaining`, deducts exact costs, and refreshes persistent visibility through
/// `FowSession` (`G-5`, `INV-3`, `INV-6`).
#[test]
fn refit_ground_unit_preserves_movement_points_and_refreshes_fow_visibility() {
    assert_eq!(REFIT_IC_COST, 20);
    let mut world = economy_sandbox_world(440);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 40), ("steel", 30), ("tungsten", 11)]),
        210,
        5_000,
        60,
        9_300,
    );
    world
        .advance_unlocked_tech_tier(&slug("uk"), &slug("armor"), 1)
        .expect("unlock armor tier 1 (sensor_bonus +1)");
    world
        .set_hex_supply_level(sandbox_hex_id(3, 1), MIN_SUPPLY_LEVEL_FOR_REFIT)
        .expect("set exact supply boundary 50");
    world
        .set_ground_unit_mp_and_acted(&slug("uk_armor_1"), 2, false)
        .expect("set partial movement points");
    world
        .entrench_ground_unit(&slug("uk_armor_1"), 1, false)
        .expect("set entrenchment");
    world
        .set_ground_unit_strength_and_xp(
            &slug("uk_armor_1"),
            8_000,
            VeterancyXp::new(3_000).expect("3_000 xp"),
            None,
            Some(false),
        )
        .expect("set strength and xp");

    let refit_ground = EconomyAction::RefitEntity {
        target: RefitEntityRef::GroundUnit {
            id: slug("uk_armor_1"),
        },
    };
    let turn_action = TurnAction::Economy {
        action: refit_ground.clone(),
    };
    let validator = composite_with_economy();
    let mut stage2_probe = FowSession::new(world.clone());
    let live_fow = stage2_probe
        .fow_view(&slug("allies"))
        .expect("pre-refit FowView");
    let probe_hex = sandbox_hex_id(5, 1);
    assert_eq!(live_fow.hex_visibility(probe_hex), HexVisibility::Unseen);
    validate_live_action(&validator, &live_fow, world.static_scenario(), &turn_action)
        .expect("validate_live_action must accept ground refit at supply 50");
    stage2_probe.begin_stage2().expect("enter Stage 2");
    validate_stage2_action(
        &validator,
        stage2_probe.stage2_validation_view().expect("Stage 2 view"),
        stage2_probe.static_scenario(),
        &turn_action,
    )
    .expect("validate_stage2_action must accept ground refit at supply 50");

    let mut session = FowSession::new(world);
    let apply_result = session
        .execute_action(&validator, &turn_action, |world_mut| {
            let outcome =
                execute_economy_action(world_mut, &refit_ground).map_err(FowError::from)?;
            assert_eq!(outcome.ic_spent, REFIT_IC_COST);
            assert_eq!(outcome.manpower_spent, 0);
            assert_eq!(
                outcome.materials_spent,
                material_map(&[("raw_materials", 5), ("steel", 3)])
            );
            assert_eq!(outcome.new_refit_tier, Some(1));
            Ok((Vec::new(), Vec::new()))
        })
        .expect("FowSession::execute_action RefitEntity must succeed");
    assert!(apply_result.visibility_expanded);
    assert_eq!(
        session
            .fow_view(&slug("allies"))
            .expect("post-refit FowView")
            .hex_visibility(probe_hex),
        HexVisibility::Persistent
    );

    let upgraded = &session.world().entities().ground_units["uk_armor_1"];
    assert_eq!(upgraded.refit_tier, 1);
    assert_eq!(upgraded.strength_bps, 8_000);
    assert_eq!(upgraded.veterancy.get(), 3_000);
    assert_eq!(upgraded.entrenchment, 1);
    assert_eq!(upgraded.movement_points_remaining, 2);
    assert!(upgraded.has_acted);

    let stockpile = &session.world().economy().stockpiles["uk"];
    assert_eq!(stockpile.available_ic, 40);
    assert_eq!(stockpile.fuel, 210);
    assert_eq!(stockpile.manpower, 5_000);
    assert_eq!(stockpile.last_ic_headroom_bps, 9_300);
    assert_eq!(
        stockpile.materials,
        material_map(&[("raw_materials", 35), ("steel", 27), ("tungsten", 11)])
    );
}

/// Verifies `RefitEntity` jumps a ground unit directly from `refit_tier = 0` to `unlocked_tier = 2`
/// for a single `REFIT_IC_COST` across all validator paths (`G-5`, `INV-3`, `INV-4`).
#[test]
fn refit_ground_unit_jumps_directly_from_tier_zero_to_tier_two() {
    let mut world = economy_sandbox_world(441);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 50), ("steel", 40), ("tungsten", 9)]),
        200,
        5_000,
        60,
        9_000,
    );
    world
        .advance_unlocked_tech_tier(&slug("uk"), &slug("armor"), 2)
        .expect("unlock armor tier 2");
    world
        .set_hex_supply_level(sandbox_hex_id(3, 1), 75)
        .expect("supply UK armor hex");

    let outcome = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::RefitEntity {
            target: RefitEntityRef::GroundUnit {
                id: slug("uk_armor_1"),
            },
        },
        "refit armor directly from tier 0 to tier 2",
    );
    assert_eq!(outcome.ic_spent, REFIT_IC_COST);
    assert_eq!(outcome.manpower_spent, 0);
    assert_eq!(
        outcome.materials_spent,
        material_map(&[("raw_materials", 5), ("steel", 3)])
    );
    assert_eq!(outcome.new_refit_tier, Some(2));
    assert_eq!(world.entities().ground_units["uk_armor_1"].refit_tier, 2);

    let stockpile = &world.economy().stockpiles["uk"];
    assert_eq!(stockpile.available_ic, 40);
    assert_eq!(stockpile.fuel, 200);
    assert_eq!(stockpile.manpower, 5_000);
    assert_eq!(stockpile.last_ic_headroom_bps, 9_000);
    assert_eq!(
        material_amount(&stockpile.materials, &slug("raw_materials")),
        45
    );
    assert_eq!(material_amount(&stockpile.materials, &slug("steel")), 37);
    assert_eq!(material_amount(&stockpile.materials, &slug("tungsten")), 9);
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies `RefitEntity` on a `PortShip` passes all validator paths, preserves damaged `hp_bps`
/// and `veterancy`, and deducts exact refit costs (`G-5`, `INV-3`, `INV-4`).
#[test]
fn refit_port_ship_preserves_hp_and_veterancy_and_deducts_stockpiles() {
    let mut world = economy_sandbox_world(442);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("steel", 40), ("tungsten", 9)]),
        200,
        5_000,
        50,
        8_600,
    );
    world
        .advance_unlocked_tech_tier(&slug("uk"), &slug("naval_tech"), 1)
        .expect("unlock naval_tech tier 1");
    world
        .set_hex_supply_level(sandbox_hex_id(5, 5), 75)
        .expect("supply UK port");
    world
        .set_port_ship_hp_and_xp(
            &slug("uk_destroyer_1"),
            7_500,
            VeterancyXp::new(3_200).expect("3_200 xp"),
            None,
        )
        .expect("set ship hp and xp");

    let outcome = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::RefitEntity {
            target: RefitEntityRef::PortShip {
                id: slug("uk_destroyer_1"),
            },
        },
        "refit uk_destroyer_1",
    );
    assert_eq!(outcome.ic_spent, REFIT_IC_COST);
    assert_eq!(outcome.manpower_spent, 0);
    assert_eq!(outcome.materials_spent, material_map(&[("steel", 4)]));
    assert_eq!(outcome.new_refit_tier, Some(1));

    let ship = &world.entities().port_ships["uk_destroyer_1"];
    assert_eq!(ship.refit_tier, 1);
    assert_eq!(ship.hp_bps, 7_500);
    assert_eq!(ship.veterancy.get(), 3_200);

    let stockpile = &world.economy().stockpiles["uk"];
    assert_eq!(stockpile.available_ic, 30);
    assert_eq!(stockpile.fuel, 200);
    assert_eq!(stockpile.manpower, 5_000);
    assert_eq!(stockpile.last_ic_headroom_bps, 8_600);
    assert_eq!(material_amount(&stockpile.materials, &slug("steel")), 36);
    assert_eq!(material_amount(&stockpile.materials, &slug("tungsten")), 9);
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies `RefitEntity` on an `AirWing` passes all validator paths, preserves `strength_bps`,
/// `veterancy`, and `directive`, marks `has_acted`, and deducts exact refit costs (`G-5`,
/// `INV-3`, `INV-4`).
#[test]
fn refit_air_wing_preserves_strength_veterancy_and_directive() {
    let mut world = economy_sandbox_world(443);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("aluminum", 30), ("tungsten", 9)]),
        200,
        5_000,
        50,
        8_800,
    );
    world
        .advance_unlocked_tech_tier(&slug("uk"), &slug("air_tech"), 1)
        .expect("unlock air_tech tier 1");
    world
        .set_hex_supply_level(sandbox_hex_id(0, 0), 75)
        .expect("supply London airfield");
    let directive = Some(ActiveAirDirective {
        directive: ActiveAirDirectiveKind::CloseAirSupport,
        target_hex: sandbox_hex_id(2, 1),
        radius_hexes: 1,
    });
    world
        .set_air_wing_directive(&slug("uk_air_wing_1"), directive.clone(), false)
        .expect("set air directive");
    world
        .set_air_wing_strength_and_xp(
            &slug("uk_air_wing_1"),
            7_000,
            VeterancyXp::new(2_400).expect("2_400 xp"),
            None,
            Some(false),
        )
        .expect("set air wing strength and xp");

    let outcome = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::RefitEntity {
            target: RefitEntityRef::AirWing {
                id: slug("uk_air_wing_1"),
            },
        },
        "refit uk_air_wing_1",
    );
    assert_eq!(outcome.ic_spent, REFIT_IC_COST);
    assert_eq!(outcome.manpower_spent, 0);
    assert_eq!(outcome.materials_spent, material_map(&[("aluminum", 3)]));
    assert_eq!(outcome.new_refit_tier, Some(1));

    let air_wing = &world.entities().air_wings["uk_air_wing_1"];
    assert_eq!(air_wing.refit_tier, 1);
    assert_eq!(air_wing.strength_bps, 7_000);
    assert_eq!(air_wing.veterancy.get(), 2_400);
    assert_eq!(air_wing.directive, directive);
    assert!(air_wing.has_acted);

    let stockpile = &world.economy().stockpiles["uk"];
    assert_eq!(stockpile.available_ic, 30);
    assert_eq!(stockpile.fuel, 200);
    assert_eq!(stockpile.manpower, 5_000);
    assert_eq!(stockpile.last_ic_headroom_bps, 8_800);
    assert_eq!(material_amount(&stockpile.materials, &slug("aluminum")), 27);
    assert_eq!(material_amount(&stockpile.materials, &slug("tungsten")), 9);
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies `RefitEntity` succeeds across all validator paths for a UK unit stationed on a
/// supplied belligerent allied France hex (`G-5`, `INV-2`, `INV-6`).
#[test]
fn refit_ground_unit_succeeds_on_supplied_belligerent_allied_hex() {
    let mut world = economy_sandbox_world_with_allied_france(444);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 30), ("steel", 20)]),
        200,
        5_000,
        60,
        10_000,
    );
    world
        .advance_unlocked_tech_tier(&slug("uk"), &slug("armor"), 1)
        .expect("unlock armor tier 1");
    world
        .set_hex_supply_level(sandbox_hex_id(4, 3), 65)
        .expect("supply allied Paris");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParams {
            unit_slug: "uk_bef_armor",
            unit_type_slug: "armor_div",
            owner_nation: major_nation("uk"),
            command_node_slug: "uk_theater_west",
            coordinate: HexCoord::new(4, 3),
            strength_bps: 10_000,
            veterancy_xp: 0,
        },
    );

    let outcome = assert_accepted_and_execute(
        &mut world,
        &EconomyAction::RefitEntity {
            target: RefitEntityRef::GroundUnit {
                id: slug("uk_bef_armor"),
            },
        },
        "refit UK armor on supplied belligerent ally Paris",
    );
    assert_eq!(outcome.ic_spent, REFIT_IC_COST);
    assert_eq!(outcome.new_refit_tier, Some(1));
    assert_eq!(world.entities().ground_units["uk_bef_armor"].refit_tier, 1);
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies `RefitEntity` rejects unmasked IC (`< 20`) and refit-material deficits with
/// `InsufficientResources` atomically (`G-5`, `INV-2`, `INV-4`).
#[test]
fn refit_entity_rejects_unmasked_ic_and_material_deficits_atomically() {
    let mut world = economy_sandbox_world(445);
    world
        .advance_unlocked_tech_tier(&slug("uk"), &slug("armor"), 1)
        .expect("unlock armor tier 1");
    world
        .set_hex_supply_level(sandbox_hex_id(3, 1), 75)
        .expect("supply uk_armor_1 hex");

    let full_materials = material_map(&[("raw_materials", 20), ("steel", 20)]);
    let scarce_steel = material_map(&[("raw_materials", 20), ("steel", 2)]);
    for (label, available_ic, materials) in [
        ("refit IC deficit", 19_i64, &full_materials),
        ("refit steel deficit", 50, &scarce_steel),
    ] {
        set_power_stockpile(
            &mut world,
            "uk",
            materials.clone(),
            100,
            1_000,
            available_ic,
            10_000,
        );
        assert_rejected_atomically(
            &mut world,
            &EconomyAction::RefitEntity {
                target: RefitEntityRef::GroundUnit {
                    id: slug("uk_armor_1"),
                },
            },
            ValidationErrorCode::InsufficientResources,
            &[EconomyErrorCode::PreconditionFailed],
            label,
        );
    }
}

/// Verifies `RefitEntity` rejects untracked units (`InvalidTarget`), tech-tracked allied units
/// (`NotOwnedByActivePower`), enemy units (`UnknownVisibleEntity`), un-unlocked tracks, and
/// repeat refit on an entity already at `refit_tier == unlocked_tech_tier == 1` (`RuleViolation`)
/// (`G-5`, `INV-2`, `INV-6`).
#[test]
fn refit_entity_rejects_untracked_ownership_and_repeat_refit_atomically() {
    let mut world = economy_sandbox_world(446);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 40), ("steel", 40), ("aluminum", 40)]),
        200,
        5_000,
        100,
        10_000,
    );
    world
        .advance_unlocked_tech_tier(&slug("uk"), &slug("armor"), 1)
        .expect("unlock armor tier 1");
    // Place uk_armor_1 already at refit_tier == unlocked_tech_tier == 1 with has_acted == false.
    world
        .set_ground_unit_strength_and_xp(
            &slug("uk_armor_1"),
            10_000,
            VeterancyXp::ZERO,
            Some(1),
            Some(false),
        )
        .expect("mark uk_armor_1 already refitted to tier 1");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParams {
            unit_slug: "usa_armor_1",
            unit_type_slug: "armor_div",
            owner_nation: major_nation("usa"),
            command_node_slug: "usa_theater_atlantic",
            coordinate: HexCoord::new(0, 5),
            strength_bps: 10_000,
            veterancy_xp: 0,
        },
    );
    for hex_id in [
        sandbox_hex_id(2, 1),
        sandbox_hex_id(3, 1),
        sandbox_hex_id(5, 5),
        sandbox_hex_id(0, 5),
    ] {
        world.set_hex_supply_level(hex_id, 75).expect("supply hex");
    }

    for (label, target, expected_code) in [
        (
            "supplied untracked unit fails with InvalidTarget",
            RefitEntityRef::GroundUnit {
                id: slug("uk_infantry_1"),
            },
            ValidationErrorCode::InvalidTarget,
        ),
        (
            "tech-tracked allied USA unit fails with NotOwnedByActivePower",
            RefitEntityRef::GroundUnit {
                id: slug("usa_armor_1"),
            },
            ValidationErrorCode::NotOwnedByActivePower,
        ),
        (
            "enemy unit fails with UnknownVisibleEntity",
            RefitEntityRef::GroundUnit {
                id: slug("germany_infantry_1"),
            },
            ValidationErrorCode::UnknownVisibleEntity,
        ),
        (
            "ship with unlocked_tier == 0 fails with RuleViolation",
            RefitEntityRef::PortShip {
                id: slug("uk_destroyer_1"),
            },
            ValidationErrorCode::RuleViolation,
        ),
        (
            "repeat refit on entity already at unlocked_tier == 1 fails with RuleViolation",
            RefitEntityRef::GroundUnit {
                id: slug("uk_armor_1"),
            },
            ValidationErrorCode::RuleViolation,
        ),
    ] {
        assert_rejected_atomically(
            &mut world,
            &EconomyAction::RefitEntity { target },
            expected_code,
            &[EconomyErrorCode::PreconditionFailed],
            label,
        );
    }
}

/// Verifies `RefitEntity` rejects `AlreadyActed` ground and air units, low supply (`< 50`),
/// pre-war neutral hexes (`BelligerentRequired`), and `Embarked` ground units atomically (`G-5`,
/// `INV-2`, `INV-6`).
#[test]
fn refit_entity_rejects_acted_embarked_low_supply_and_pre_war_hexes_atomically() {
    let mut world = economy_sandbox_world(447);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 40), ("steel", 40), ("aluminum", 40)]),
        200,
        5_000,
        100,
        10_000,
    );
    world
        .advance_unlocked_tech_tier(&slug("uk"), &slug("armor"), 1)
        .expect("unlock armor tier 1");
    world
        .advance_unlocked_tech_tier(&slug("uk"), &slug("air_tech"), 1)
        .expect("unlock air_tech tier 1");
    for hex_id in [sandbox_hex_id(0, 0), sandbox_hex_id(3, 1)] {
        world.set_hex_supply_level(hex_id, 75).expect("supply hex");
    }

    let mut acted_world = world.clone();
    acted_world
        .set_ground_unit_mp_and_acted(&slug("uk_armor_1"), 0, true)
        .expect("mark armor acted");
    acted_world
        .set_air_wing_strength_and_xp(
            &slug("uk_air_wing_1"),
            10_000,
            VeterancyXp::ZERO,
            None,
            Some(true),
        )
        .expect("mark air wing acted");
    assert_rejected_atomically(
        &mut acted_world,
        &EconomyAction::RefitEntity {
            target: RefitEntityRef::GroundUnit {
                id: slug("uk_armor_1"),
            },
        },
        ValidationErrorCode::AlreadyActed,
        &[EconomyErrorCode::PreconditionFailed],
        "acted ground unit refit fails with AlreadyActed",
    );
    assert_rejected_atomically(
        &mut acted_world,
        &EconomyAction::RefitEntity {
            target: RefitEntityRef::AirWing {
                id: slug("uk_air_wing_1"),
            },
        },
        ValidationErrorCode::AlreadyActed,
        &[EconomyErrorCode::PreconditionFailed],
        "acted air wing refit fails with AlreadyActed",
    );

    let mut supply_world = world.clone();
    supply_world
        .set_hex_supply_level(sandbox_hex_id(3, 1), 49)
        .expect("drop supply below 50");
    assert_rejected_atomically(
        &mut supply_world,
        &EconomyAction::RefitEntity {
            target: RefitEntityRef::GroundUnit {
                id: slug("uk_armor_1"),
            },
        },
        ValidationErrorCode::RuleViolation,
        &[EconomyErrorCode::PreconditionFailed],
        "low-supply refit fails with RuleViolation",
    );
    supply_world
        .set_hex_supply_level(sandbox_hex_id(3, 1), 80)
        .expect("restore supply");
    supply_world
        .set_hex_owner(sandbox_hex_id(3, 1), Some(major_nation("usa")))
        .expect("transfer armor hex to pre-war USA");
    assert_rejected_atomically(
        &mut supply_world,
        &EconomyAction::RefitEntity {
            target: RefitEntityRef::GroundUnit {
                id: slug("uk_armor_1"),
            },
        },
        ValidationErrorCode::BelligerentRequired,
        &[EconomyErrorCode::PreconditionFailed],
        "pre-war neutral hex refit fails with BelligerentRequired",
    );

    world
        .assemble_task_force(
            slug("uk_tf_refit"),
            major_nation("uk"),
            slug("uk_theater_west"),
            sandbox_hex_id(4, 5),
            &[slug("uk_transport_1")],
        )
        .expect("assemble UK transport task force");
    world
        .embark_ground_unit(&slug("uk_armor_1"), &slug("uk_tf_refit"))
        .expect("embark uk_armor_1");
    assert_rejected_atomically(
        &mut world,
        &EconomyAction::RefitEntity {
            target: RefitEntityRef::GroundUnit {
                id: slug("uk_armor_1"),
            },
        },
        ValidationErrorCode::RuleViolation,
        &[EconomyErrorCode::PreconditionFailed],
        "embarked ground unit refit fails with RuleViolation",
    );
}
