//! Cross-domain `NationCapitulated` cleanup: guest-facility reconciliation, major and minor
//! production-queue pruning, defensive mission clearing, surviving-minor `MinorAligned` custody
//! transfer (`DEC-088`), and Phase B Step 9b readiness/mission refresh (`G-2`, `G-3`, `INV-4`).

mod common;

use common::{
    add_atlantic_convoy_route, build_power_roles, insert_task_force_via_checkpoint, major_nation,
    material_map, minor_nation, push_production_order, sandbox_bundle, sandbox_hex_id,
    sandbox_world, slug, spawn_air_wing, spawn_land_unit, with_checkpoint_override,
};
use fog_of_war::SimulationEngine;
use scenario_schema::{
    CanonicalHexOverride, CommandNodeDef, DeclarativeEventDef, EventEffect, NationEconomyInit,
};
use sim_core::{
    ActiveAirDirective, ActiveAirDirectiveKind, ActiveConvoyMissionKind, CommandNodeKind,
    ConditionExpr, HexCoord, MajorPowerDef, MinorNationDef, PlayableSide, ScenarioBundle,
    TerrainType, WorldState,
};
use turn_engine::TurnEngine;

/// Inserts Axis major power `italy` owning capital `(9, 4)` and land hex `(9, 3)` into `bundle`.
fn add_axis_italy(bundle: &mut ScenarioBundle, initial_belligerent: bool) {
    bundle.factions.major_powers.insert(
        slug("italy"),
        MajorPowerDef {
            side_id: slug("axis"),
            initial_belligerent,
            initial_morale_bps: 7_500,
            initial_mobilization_bps: 5_000,
            capitulation_threshold_bps: 2_000,
            capital_hex: HexCoord::new(9, 4),
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(9, 4),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Urban),
            weather_zone_id: Some(slug("continental")),
            initial_owner: Some(major_nation("italy")),
            city_name: Some("Rome".to_owned()),
            victory_points: 6,
            airfield_level: 1,
            ..CanonicalHexOverride::default()
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(9, 3),
        CanonicalHexOverride {
            weather_zone_id: Some(slug("continental")),
            initial_owner: Some(major_nation("italy")),
            ..CanonicalHexOverride::default()
        },
    );
    bundle.oob.command_nodes.insert(
        slug("italy_high_command"),
        CommandNodeDef {
            major_power_id: slug("italy"),
            parent: None,
            kind: CommandNodeKind::NationalHighCommand,
        },
    );
    bundle.oob.command_nodes.insert(
        slug("italy_theater_med"),
        CommandNodeDef {
            major_power_id: slug("italy"),
            parent: Some(slug("italy_high_command")),
            kind: CommandNodeKind::TheaterBranchCommand,
        },
    );
    bundle.economy.initial_stockpiles.insert(
        slug("italy"),
        NationEconomyInit {
            materials: material_map(&[("raw_materials", 80), ("steel", 40)]),
            fuel: 120,
            manpower: 4_000,
        },
    );
    bundle.roles.power_roles.insert(
        slug("italy"),
        build_power_roles(
            "italy",
            "italy_high_command",
            &[("italy_theater_role", "italy_theater_med")],
        ),
    );
}

/// Inserts Axis aligned minor `hungary` under `germany` owning capital `(10, 4)` into `bundle`.
fn add_axis_minor_hungary(bundle: &mut ScenarioBundle) {
    bundle.factions.minor_nations.insert(
        slug("hungary"),
        MinorNationDef {
            side_id: slug("axis"),
            controlling_major_power: Some(slug("germany")),
            default_command_node_id: Some(slug("germany_theater_west")),
            initial_belligerent: true,
            initial_alignment: None,
            initial_morale_bps: 7_000,
            initial_mobilization_bps: 4_000,
            capitulation_threshold_bps: 2_000,
            capital_hex: HexCoord::new(10, 4),
            spawnable_midgame: false,
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(10, 4),
        CanonicalHexOverride {
            weather_zone_id: Some(slug("continental")),
            initial_owner: Some(minor_nation("hungary")),
            city_name: Some("Budapest".to_owned()),
            victory_points: 2,
            airfield_level: 1,
            ..CanonicalHexOverride::default()
        },
    );
}

/// Inserts Allied aligned minor `philippines` under `usa` owning capital `(1, 3)` into `bundle`.
fn add_usa_minor_philippines(bundle: &mut ScenarioBundle, initial_belligerent: bool) {
    bundle.factions.minor_nations.insert(
        slug("philippines"),
        MinorNationDef {
            side_id: slug("allies"),
            controlling_major_power: Some(slug("usa")),
            default_command_node_id: Some(slug("usa_theater_atlantic")),
            initial_belligerent,
            initial_alignment: None,
            initial_morale_bps: 7_000,
            initial_mobilization_bps: 4_000,
            capitulation_threshold_bps: 2_000,
            capital_hex: HexCoord::new(1, 3),
            spawnable_midgame: false,
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(1, 3),
        CanonicalHexOverride {
            initial_owner: Some(minor_nation("philippines")),
            city_name: Some("Manila".to_owned()),
            victory_points: 2,
            airfield_level: 1,
            ..CanonicalHexOverride::default()
        },
    );
}

/// Builds a Turn-1 Germany world where Round-2 Step 8 capitulates `usa` and transfers spent
/// `philippines` forces holding Round-1 directives and convoy missions to entering `uk`.
fn build_step_9b_world(match_seed: u64) -> WorldState {
    let mut bundle = sandbox_bundle();
    bundle
        .factions
        .major_powers
        .get_mut("usa")
        .expect("usa")
        .initial_belligerent = true;
    add_usa_minor_philippines(&mut bundle, true);
    add_atlantic_convoy_route(&mut bundle);
    bundle.events.events.insert(
        slug("ev_turn_2_usa_collapse"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 2 },
            decision_prompt: None,
            effects: vec![EventEffect::AdjustMorale {
                nation: major_nation("usa"),
                delta_bps: -10_000,
            }],
        },
    );

    let mut world = WorldState::from_scenario(bundle, match_seed).expect("step 9b world");
    spawn_land_unit(
        &mut world,
        "philippines_infantry",
        "infantry_div",
        minor_nation("philippines"),
        "usa_theater_atlantic",
        HexCoord::new(1, 3),
    );
    spawn_air_wing(
        &mut world,
        "philippines_wing",
        minor_nation("philippines"),
        "usa_theater_atlantic",
        HexCoord::new(1, 3),
        Some((
            ActiveAirDirectiveKind::AirSuperiority,
            HexCoord::new(1, 3),
            1,
        )),
    );
    let world = insert_task_force_via_checkpoint(
        &world,
        "philippines_escort_task_force",
        minor_nation("philippines"),
        "usa_theater_atlantic",
        HexCoord::new(2, 5),
        &[(
            "philippines_destroyer",
            "destroyer",
            minor_nation("philippines"),
        )],
        Some(("atlantic_convoy", ActiveConvoyMissionKind::Escort)),
    );
    with_checkpoint_override(&world, |dynamic| {
        dynamic.turn_meta.active_side = PlayableSide::Axis;
        dynamic.turn_meta.active_power = slug("germany");
        let unit = dynamic
            .entities
            .ground_units
            .get_mut("philippines_infantry")
            .expect("philippines_infantry");
        unit.has_acted = true;
        unit.movement_points_remaining = 0;
    })
}

/// Verifies `evaluate_capitulations` reconciles facilities hosting surviving allied forces, prunes
/// capitulated production queues, and clears active air/convoy missions on capitulated major
/// powers (`G-3`, `INV-4`).
#[test]
fn capitulation_reconciles_facilities_and_prunes_production_queues() {
    let mut bundle = sandbox_bundle();
    add_axis_italy(&mut bundle, true);
    add_atlantic_convoy_route(&mut bundle);
    let mut world = WorldState::from_scenario(bundle, 304).expect("world");

    spawn_air_wing(
        &mut world,
        "italy_guest_wing",
        major_nation("italy"),
        "italy_theater_med",
        HexCoord::new(8, 4),
        None,
    );
    let world = insert_task_force_via_checkpoint(
        &world,
        "germany_capitulating_raider",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(6, 5),
        &[(
            "germany_raider_destroyer",
            "destroyer",
            major_nation("germany"),
        )],
        Some(("atlantic_convoy", ActiveConvoyMissionKind::Raid)),
    );
    let world = with_checkpoint_override(&world, |dynamic| {
        dynamic
            .diplomacy_weather
            .major_powers
            .get_mut("germany")
            .expect("germany")
            .morale_bps = 0;
        dynamic
            .entities
            .air_wings
            .get_mut("germany_air_wing_1")
            .expect("germany_air_wing_1")
            .directive = Some(ActiveAirDirective {
            directive: ActiveAirDirectiveKind::AirSuperiority,
            target_hex: sandbox_hex_id(11, 0),
            radius_hexes: 1,
        });
        push_production_order(
            dynamic,
            "germany",
            major_nation("germany"),
            HexCoord::new(11, 0),
            "germany_theater_west",
            40,
        );
    });

    let mut engine = TurnEngine::from_world_unmodified(world);
    let _ = engine
        .end_turn()
        .expect("Step 3 capitulates Germany while Italy survives");

    let post_world = engine.world().expect("unpoisoned world");
    assert!(post_world.diplomacy_weather().major_powers["germany"].capitulated);
    assert!(post_world.economy().production_queue["germany"].is_empty());
    assert!(
        !post_world
            .entities()
            .air_wings
            .contains_key("germany_air_wing_1")
    );
    assert!(
        !post_world
            .entities()
            .task_forces
            .contains_key("germany_capitulating_raider")
    );
    let italian_wing = &post_world.entities().air_wings["italy_guest_wing"];
    assert_eq!(italian_wing.airfield_hex, sandbox_hex_id(9, 4));
    assert_eq!(italian_wing.strength_bps, 8_000);
    post_world.verify_cinv6().expect("CINV-6 must hold");
}

/// Verifies capitulating a minor nation (`canada`) prunes only the minor's queued production
/// orders while preserving its controlling major power's (`uk`) own queued orders (`G-3`,
/// `INV-4`).
#[test]
fn minor_nation_capitulation_prunes_minor_orders_and_preserves_controller_orders() {
    let world = with_checkpoint_override(&sandbox_world(312), |dynamic| {
        dynamic
            .diplomacy_weather
            .minor_nations
            .get_mut("canada")
            .expect("canada")
            .morale_bps = 0;
        push_production_order(
            dynamic,
            "uk",
            minor_nation("canada"),
            HexCoord::new(0, 2),
            "uk_theater_west",
            40,
        );
        push_production_order(
            dynamic,
            "uk",
            major_nation("uk"),
            HexCoord::new(0, 0),
            "uk_theater_west",
            40,
        );
    });

    let mut engine = TurnEngine::from_world_unmodified(world);
    let _ = engine
        .end_turn()
        .expect("Step 3 capitulates Canada and prunes only Canada's order");

    let post_world = engine.world().expect("unpoisoned world");
    assert!(post_world.diplomacy_weather().minor_nations["canada"].capitulated);
    let remaining_owners: Vec<_> = post_world.economy().production_queue["uk"]
        .iter()
        .map(|item| item.owner_nation.clone())
        .collect();
    assert_eq!(remaining_owners, vec![major_nation("uk")]);
}

/// Verifies surviving-minor `MinorAligned` transfer (`DEC-088`) retains existing minor missions
/// until `new_controller`'s next turn-start Step 7 (`G-3`, `INV-4`).
#[test]
fn surviving_minor_transfer_retains_missions_until_new_controller_turn_start() {
    let mut bundle = sandbox_bundle();
    add_axis_italy(&mut bundle, true);
    add_axis_minor_hungary(&mut bundle);
    add_atlantic_convoy_route(&mut bundle);

    let mut world = WorldState::from_scenario(bundle, 305).expect("world");
    spawn_air_wing(
        &mut world,
        "hungary_air_wing",
        minor_nation("hungary"),
        "germany_theater_west",
        HexCoord::new(10, 4),
        Some((
            ActiveAirDirectiveKind::AirSuperiority,
            HexCoord::new(10, 4),
            1,
        )),
    );
    let world = insert_task_force_via_checkpoint(
        &world,
        "hungary_raider_task_force",
        minor_nation("hungary"),
        "germany_theater_west",
        HexCoord::new(6, 5),
        &[("hungary_destroyer", "destroyer", minor_nation("hungary"))],
        Some(("atlantic_convoy", ActiveConvoyMissionKind::Raid)),
    );
    let world = with_checkpoint_override(&world, |dynamic| {
        dynamic
            .diplomacy_weather
            .major_powers
            .get_mut("germany")
            .expect("germany")
            .morale_bps = 0;
    });

    let mut engine = TurnEngine::from_world_unmodified(world);
    let after_uk = engine.end_turn().expect("UK -> USA");
    assert_eq!(after_uk.next_active_power, slug("usa"));
    {
        let mid_world = engine.world().expect("unpoisoned world");
        assert_eq!(
            mid_world.diplomacy_weather().minor_nations["hungary"].controlling_major_power,
            Some(slug("italy"))
        );
        assert!(
            mid_world.entities().air_wings["hungary_air_wing"]
                .directive
                .is_some()
        );
        assert!(
            mid_world.entities().task_forces["hungary_raider_task_force"]
                .convoy_mission
                .is_some()
        );
    }

    let after_usa = engine.end_turn().expect("USA -> Italy");
    assert_eq!(after_usa.next_active_power, slug("italy"));
    let post_world = engine.world().expect("unpoisoned world");
    assert!(
        post_world.entities().air_wings["hungary_air_wing"]
            .directive
            .is_none()
    );
    assert!(
        post_world.entities().task_forces["hungary_raider_task_force"]
            .convoy_mission
            .is_none()
    );
}

/// Verifies Phase B Step 9b refreshes readiness and expires stale missions when Round `T+1`
/// Step 8 capitulation transfers a spent minor to the already-entering `active_power` (`G-2`,
/// `G-3`, `INV-4`).
#[test]
fn phase_b_step_9b_refreshes_and_expires_minor_transferred_to_entering_power() {
    let mut engine = TurnEngine::from_world_unmodified(build_step_9b_world(306));
    let rollover = engine
        .end_turn()
        .expect("Turn 1 Germany -> Turn 2 UK with Step 8 USA capitulation and Step 9b refresh");
    assert_eq!(rollover.next_turn, 2);
    assert_eq!(rollover.next_active_power, slug("uk"));

    let post_world = engine.world().expect("unpoisoned world");
    assert_eq!(
        post_world.diplomacy_weather().minor_nations["philippines"].controlling_major_power,
        Some(slug("uk"))
    );
    let refreshed_unit = &post_world.entities().ground_units["philippines_infantry"];
    assert!(!refreshed_unit.has_acted);
    assert_eq!(refreshed_unit.movement_points_remaining, 4);
    assert!(
        post_world.entities().air_wings["philippines_wing"]
            .directive
            .is_none()
    );
    assert!(
        post_world.entities().task_forces["philippines_escort_task_force"]
            .convoy_mission
            .is_none()
    );
}
