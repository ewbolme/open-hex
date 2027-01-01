//! Cross-domain event reconciliation: `HexCaptured` port/airfield reconciliation across ground,
//! Stage 2 `RespondDecision` (including double-flipped hexes), Step 1 expired decisions,
//! `AmphibiousAssault`, and `evaluate_capitulations`; `NationCapitulated` queue pruning (major
//! and minor), defensive mission expiry, and surviving-minor `MinorAligned` transfer (including
//! Phase B Step 9b); `EventEffect::SpawnUnit` and `CampaignAction::DeclareWar` supply refresh;
//! capitulated-power skipping; and intra-closure headline-event log prioritization across all
//! closures (`G-2`, `G-3`, `INV-2`, `INV-4`, `INV-7`).

mod common;

use std::collections::BTreeMap;

use common::{
    add_atlantic_convoy_route, build_power_roles, insert_task_force_via_checkpoint, major_nation,
    make_decision_event, material_map, minor_nation, pin_autumn_weather_clear, safe_i64,
    sandbox_bundle, sandbox_hex_id, sandbox_world, slug, spawn_air_wing, spawn_land_unit,
    with_checkpoint_override,
};
use fog_of_war::{FilteredDomainEvent, MAX_TURN_EVENT_LOG_ENTRIES, SimulationEngine};
use scenario_schema::{
    CanonicalHexOverride, CommandNodeDef, DeclarativeEventDef, EventEffect, MobilizationUnitDef,
    NationEconomyInit,
};
use sim_core::{
    ActiveAirDirective, ActiveAirDirectiveKind, ActiveConvoyMissionKind, AirDirectiveKind,
    CampaignAction, CommandNodeKind, ConditionExpr, EconomyAction, GroundAction, HexCoord, HexId,
    MajorPowerDef, MinorNationDef, NavalAirAction, PlayableSide, ProductionQueueItem,
    ScenarioBundle, TerrainType, TurnAction, WorldState,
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

/// Builds a canonical bundle with German hex `(4, 0)` adjacent to empty UK frontier hex `(3, 0)`
/// and registers `event_id` with `event_definition`.
fn build_frontier_spawn_bundle(
    event_id: &str,
    event_definition: DeclarativeEventDef,
) -> ScenarioBundle {
    let mut bundle = sandbox_bundle();
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(4, 0),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("germany")),
            ..CanonicalHexOverride::default()
        },
    );
    bundle
        .events
        .events
        .insert(slug(event_id), event_definition);
    scenario_schema::validate_canonical_bundle(&bundle)
        .expect("frontier spawn test bundle must be canonical");
    bundle
}

/// Returns a standard `EventEffect::SpawnUnit` placing a German infantry division on `(4, 0)`.
fn germany_frontier_spawn_effect() -> EventEffect {
    EventEffect::SpawnUnit {
        unit: MobilizationUnitDef {
            unit_type_id: slug("infantry_div"),
            hex: HexCoord::new(4, 0),
        },
        owner_nation: major_nation("germany"),
        command_node_id: Some(slug("germany_theater_west")),
    }
}

/// Verifies `GroundAction::MoveUnit` capturing a German airfield reconciles its stationed air wing
/// inside the same `apply_action` closure (`G-3`, `INV-4`).
#[test]
fn ground_action_capture_reconciles_airfield_in_same_closure() {
    let mut world = sandbox_world(301);
    world
        .set_hex_owner(sandbox_hex_id(7, 4), Some(major_nation("uk")))
        .expect("uk owns staging hex (7, 4)");
    spawn_land_unit(
        &mut world,
        "uk_raider_infantry",
        "infantry_div",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(7, 4),
    );
    spawn_air_wing(
        &mut world,
        "germany_forward_wing",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(8, 4),
        None,
    );

    let mut engine = TurnEngine::new(world).expect("init TurnEngine");
    let _ = engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_raider_infantry"),
                path: vec![HexCoord::new(8, 4)],
            },
        })
        .expect("capture German airfield at (8, 4)");

    let axis_log = engine
        .turn_event_log(&slug("axis"))
        .expect("axis turn_event_log");
    assert!(
        axis_log.entries.iter().any(|entry| matches!(
            &entry.event,
            FilteredDomainEvent::FacilityReconciled { hex, relocated_air_wings, .. }
                if *hex == HexCoord::new(8, 4)
                    && relocated_air_wings.contains(&slug("germany_forward_wing"))
        )),
        "captured airfield must emit FacilityReconciled to former owner side"
    );

    let post_world = engine.world().expect("unpoisoned world");
    let relocated_wing = &post_world.entities().air_wings["germany_forward_wing"];
    assert_ne!(relocated_wing.airfield_hex, sandbox_hex_id(8, 4));
    assert_eq!(relocated_wing.strength_bps, 8_000);
    post_world.verify_cinv6().expect("CINV-6 must hold");
}

/// Verifies Stage 2 `CampaignAction::RespondDecision` reconciles captured facilities strictly
/// against live post-step ownership (ignoring a double-flipped hex that ended back with Germany)
/// in ascending `HexId` order and recomputes supply in the same closure (`G-3`, `INV-4`).
#[test]
fn respond_decision_in_stage2_reconciles_against_live_owner_and_refreshes_supply() {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_channel_deal"),
        make_decision_event(
            "uk",
            "opt_transfer",
            vec![(
                "opt_transfer",
                vec![
                    EventEffect::TransferHexes {
                        hexes: vec![HexCoord::new(7, 5)],
                        new_owner: major_nation("uk"),
                    },
                    EventEffect::TransferHexes {
                        hexes: vec![HexCoord::new(7, 5)],
                        new_owner: major_nation("germany"),
                    },
                    EventEffect::TransferHexes {
                        hexes: vec![HexCoord::new(8, 4)],
                        new_owner: major_nation("uk"),
                    },
                    EventEffect::TransferHexes {
                        hexes: vec![HexCoord::new(11, 0)],
                        new_owner: major_nation("uk"),
                    },
                    EventEffect::TransferHexes {
                        hexes: vec![HexCoord::new(8, 4)],
                        new_owner: major_nation("uk"),
                    },
                ],
            )],
            1,
        ),
    );

    let mut world = WorldState::from_scenario(bundle, 302).expect("world");
    spawn_air_wing(
        &mut world,
        "germany_channel_wing",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(8, 4),
        None,
    );
    for column in 4..=7 {
        world
            .set_hex_owner(sandbox_hex_id(column, 4), Some(major_nation("uk")))
            .expect("uk owns corridor hex");
    }

    let mut engine = TurnEngine::new(world).expect("init TurnEngine");
    engine.begin_stage2().expect("enter Stage 2");
    let _ = engine
        .apply_action(&TurnAction::Campaign {
            action: CampaignAction::RespondDecision {
                event_id: slug("ev_channel_deal"),
                option_id: slug("opt_transfer"),
            },
        })
        .expect("RespondDecision during Stage 2 must succeed");

    let post_world = engine.world().expect("unpoisoned world");
    assert_eq!(
        post_world.entities().port_ships["germany_transport_1"].port_hex,
        sandbox_hex_id(7, 5)
    );
    assert!(
        !post_world
            .entities()
            .air_wings
            .contains_key("germany_channel_wing")
    );
    assert!(
        !post_world
            .entities()
            .air_wings
            .contains_key("germany_air_wing_1")
    );
    assert!(
        post_world
            .hex_dynamic(sandbox_hex_id(8, 4))
            .expect("captured airfield")
            .supply_level
            > 0
    );
    post_world.verify_cinv6().expect("CINV-6 must hold");

    let _ = engine.finish_stage2().expect("exit Stage 2");
    let reconciled_hexes: Vec<HexCoord> = engine
        .turn_event_log(&slug("axis"))
        .expect("axis turn_event_log")
        .entries
        .iter()
        .filter_map(|entry| match entry.event {
            FilteredDomainEvent::FacilityReconciled { hex, .. } => Some(hex),
            _ => None,
        })
        .collect();
    assert_eq!(
        reconciled_hexes,
        vec![HexCoord::new(11, 0), HexCoord::new(8, 4)],
        "captured facilities must reconcile in deduplicated ascending HexId order"
    );
}

/// Verifies `end_turn` Step 1 expired pending decision reconciles transferred facilities and
/// refreshes supply after `SpawnUnit` inside the same turn-completion closure (`G-3`, `INV-4`).
#[test]
fn step_1_expired_decision_reconciles_facility_and_refreshes_supply() {
    let bundle = build_frontier_spawn_bundle(
        "ev_step_1_timeout_reconcile",
        make_decision_event(
            "uk",
            "opt_timeout",
            vec![(
                "opt_timeout",
                vec![
                    EventEffect::TransferHexes {
                        hexes: vec![HexCoord::new(8, 4)],
                        new_owner: major_nation("uk"),
                    },
                    germany_frontier_spawn_effect(),
                ],
            )],
            1,
        ),
    );
    let mut world = WorldState::from_scenario(bundle, 310).expect("world");
    spawn_air_wing(
        &mut world,
        "germany_timeout_wing",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(8, 4),
        None,
    );

    let mut engine = TurnEngine::new(world).expect("init TurnEngine");
    let _ = engine
        .end_turn()
        .expect("UK end_turn expires Step 1 decision");

    let post_world = engine.world().expect("unpoisoned world");
    let relocated_wing = &post_world.entities().air_wings["germany_timeout_wing"];
    assert_ne!(relocated_wing.airfield_hex, sandbox_hex_id(8, 4));
    assert_eq!(relocated_wing.strength_bps, 8_000);
    assert_eq!(
        post_world
            .hex_dynamic(sandbox_hex_id(3, 0))
            .expect("frontier hex (3, 0)")
            .supply_level,
        0,
        "Step 1 SpawnUnit ZOC must drop (3, 0) supply to 0"
    );
    post_world.verify_cinv6().expect("CINV-6 must hold");
}

/// Verifies `CampaignAction::DeclareWar` recomputes supply inside the same `apply_action` closure
/// when pre-war `usa` joins the belligerent `allies` supply group (`G-3`, `INV-4`).
#[test]
fn declare_war_action_refreshes_supply_in_same_closure() {
    let mut bundle = sandbox_bundle();
    // Place an isolated pre-war USA land hex at (4, 0) adjacent to UK hex (3, 0).
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(4, 0),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("usa")),
            ..CanonicalHexOverride::default()
        },
    );
    scenario_schema::validate_canonical_bundle(&bundle)
        .expect("declare-war supply bundle must be canonical");

    let mut engine = TurnEngine::from_scenario(bundle, 311).expect("init TurnEngine");
    let _ = engine.end_turn().expect("UK -> USA");
    assert_eq!(
        engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(4, 0))
            .expect("isolated pre-war USA hex (4, 0)")
            .supply_level,
        0,
        "pre-war USA hex disconnected from Washington must start at 0 supply"
    );

    engine.begin_stage2().expect("USA enters Stage 2");
    let _ = engine
        .apply_action(&TurnAction::Campaign {
            action: CampaignAction::DeclareWar {
                target: major_nation("germany"),
            },
        })
        .expect("USA DeclareWar against Germany must succeed");

    assert!(
        engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(4, 0))
            .expect("belligerent USA hex (4, 0)")
            .supply_level
            > 0,
        "DeclareWar WarEntered must recompute supply through adjacent UK territory in same closure"
    );
}

/// Verifies `NavalAirAction::AmphibiousAssault` capturing an enemy port reconciles docked enemy
/// ships inside the same `apply_action` closure under pinned Clear Autumn weather (`G-3`,
/// `INV-4`).
#[test]
fn amphibious_assault_capture_reconciles_captured_port_ship() {
    let mut bundle = sandbox_bundle();
    pin_autumn_weather_clear(&mut bundle);
    let mut world = WorldState::from_scenario(bundle, 303).expect("amphibious world");
    spawn_land_unit(
        &mut world,
        "uk_port_raiders",
        "infantry_div",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(5, 5),
    );
    let world = insert_task_force_via_checkpoint(
        &world,
        "uk_assault_fleet",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(6, 5),
        &[("uk_assault_transport", "transport", major_nation("uk"))],
        None,
    );
    let mut engine = TurnEngine::new(world).expect("init TurnEngine");
    let _ = engine
        .apply_action(&TurnAction::NavalAir {
            action: NavalAirAction::EmbarkGroundUnit {
                unit_id: slug("uk_port_raiders"),
                task_force_id: slug("uk_assault_fleet"),
            },
        })
        .expect("embark uk_port_raiders");
    let _ = engine.end_turn().expect("Turn 1 UK -> USA");
    let _ = engine.end_turn().expect("Turn 1 USA -> Germany");
    let _ = engine.end_turn().expect("Turn 1 Germany -> Turn 2 UK");

    let _ = engine
        .apply_action(&TurnAction::NavalAir {
            action: NavalAirAction::AmphibiousAssault {
                task_force_id: slug("uk_assault_fleet"),
                unit_id: slug("uk_port_raiders"),
                target_hex: HexCoord::new(7, 5),
            },
        })
        .expect("unopposed AmphibiousAssault captures German port");

    let post_world = engine.world().expect("unpoisoned world");
    assert!(
        !post_world
            .entities()
            .port_ships
            .contains_key("germany_transport_1"),
        "trapped German port ship must be reconciled and destroyed when its port is captured"
    );
    post_world.verify_cinv6().expect("CINV-6 must hold");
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
        dynamic
            .economy
            .production_queue
            .get_mut("germany")
            .expect("germany queue")
            .push(ProductionQueueItem {
                unit_type_id: slug("infantry_div"),
                target_hex: sandbox_hex_id(11, 0),
                command_node_id: slug("germany_theater_west"),
                owner_nation: major_nation("germany"),
                remaining_ic: 40,
                total_ic: 40,
            });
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
        let uk_queue = dynamic
            .economy
            .production_queue
            .get_mut("uk")
            .expect("uk queue");
        uk_queue.push(ProductionQueueItem {
            unit_type_id: slug("infantry_div"),
            target_hex: sandbox_hex_id(0, 2),
            command_node_id: slug("uk_theater_west"),
            owner_nation: minor_nation("canada"),
            remaining_ic: 40,
            total_ic: 40,
        });
        uk_queue.push(ProductionQueueItem {
            unit_type_id: slug("infantry_div"),
            target_hex: sandbox_hex_id(0, 0),
            command_node_id: slug("uk_theater_west"),
            owner_nation: major_nation("uk"),
            remaining_ic: 40,
            total_ic: 40,
        });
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

    let mut world = WorldState::from_scenario(bundle, 306).expect("world");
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
    let world = with_checkpoint_override(&world, |dynamic| {
        dynamic.turn_meta.active_side = PlayableSide::Axis;
        dynamic.turn_meta.active_power = slug("germany");
        let unit = dynamic
            .entities
            .ground_units
            .get_mut("philippines_infantry")
            .expect("philippines_infantry");
        unit.has_acted = true;
        unit.movement_points_remaining = 0;
    });

    let mut engine = TurnEngine::from_world_unmodified(world);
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

/// Verifies `EventEffect::SpawnUnit` during Turn-1 initialization refreshes supply on adjacent
/// empty frontier hex `(3, 0)` (`G-3`, `INV-4`).
#[test]
fn spawn_unit_in_turn_one_init_refreshes_adjacent_supply() {
    let bundle = build_frontier_spawn_bundle(
        "ev_turn_1_spawn",
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![germany_frontier_spawn_effect()],
        },
    );
    let engine = TurnEngine::from_scenario(bundle, 307).expect("Turn-1 spawn init");
    assert_eq!(
        engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(3, 0))
            .expect("frontier hex (3, 0)")
            .supply_level,
        0,
        "Turn-1 SpawnUnit ZOC must refresh (3, 0) supply to 0"
    );
}

/// Verifies `EventEffect::SpawnUnit` during Phase B Step 8 round rollover refreshes supply on
/// adjacent empty frontier hex `(3, 0)` (`G-3`, `INV-4`).
#[test]
fn spawn_unit_in_phase_b_step_8_refreshes_adjacent_supply() {
    let bundle = build_frontier_spawn_bundle(
        "ev_turn_2_spawn",
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 2 },
            decision_prompt: None,
            effects: vec![germany_frontier_spawn_effect()],
        },
    );
    let mut engine = TurnEngine::from_scenario(bundle, 307).expect("Turn-1 init");
    assert!(
        engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(3, 0))
            .expect("(3, 0)")
            .supply_level
            > 0
    );
    let _ = engine.end_turn().expect("UK -> USA");
    let _ = engine.end_turn().expect("USA -> Germany");
    let _ = engine.end_turn().expect("Germany -> Turn 2 UK");
    assert_eq!(
        engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(3, 0))
            .expect("(3, 0)")
            .supply_level,
        0,
        "Phase B Step 8 SpawnUnit ZOC must refresh (3, 0) supply to 0"
    );
}

/// Verifies `EventEffect::SpawnUnit` inside `CampaignAction::RespondDecision` refreshes supply on
/// adjacent empty frontier hex `(3, 0)` in the same closure (`G-3`, `INV-4`).
#[test]
fn spawn_unit_in_respond_decision_refreshes_adjacent_supply() {
    let bundle = build_frontier_spawn_bundle(
        "ev_decision_spawn",
        make_decision_event(
            "uk",
            "opt_spawn",
            vec![("opt_spawn", vec![germany_frontier_spawn_effect()])],
            1,
        ),
    );
    let mut engine = TurnEngine::from_scenario(bundle, 307).expect("init with pending decision");
    assert!(
        engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(3, 0))
            .expect("(3, 0)")
            .supply_level
            > 0
    );
    let _ = engine
        .apply_action(&TurnAction::Campaign {
            action: CampaignAction::RespondDecision {
                event_id: slug("ev_decision_spawn"),
                option_id: slug("opt_spawn"),
            },
        })
        .expect("RespondDecision spawning unit must succeed");
    assert_eq!(
        engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(3, 0))
            .expect("(3, 0)")
            .supply_level,
        0,
        "RespondDecision SpawnUnit ZOC must refresh (3, 0) supply to 0"
    );
}

/// Verifies Turn-1 capitulation of the opening power (`uk`) skips cleanly to the next surviving
/// `Allies` power (`usa`) and runs opening economy activation for `usa` (`G-2`, `INV-7`).
#[test]
fn turn_one_capitulation_skips_opening_power_and_activates_next_survivor() {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_turn_1_uk_falls"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::AdjustMorale {
                nation: major_nation("uk"),
                delta_bps: -10_000,
            }],
        },
    );
    scenario_schema::validate_canonical_bundle(&bundle).expect("bundle must be canonical");
    let engine =
        TurnEngine::from_scenario(bundle, 308).expect("Turn-1 UK capitulation skips to USA");
    assert_eq!(engine.active_power(), &slug("usa"));
    assert_eq!(
        engine.world().expect("world").economy().stockpiles["usa"].available_ic,
        30,
        "opening economy turn must run for surviving USA after skipping capitulated UK"
    );
}

/// Verifies Phase B Step 9 skips a power (`uk`) capitulated in Round 2 Step 8, refreshes the
/// next survivor's (`usa`) unit readiness and expires its Round-1 air directive, and runs Step 10
/// economy activation (`usa.available_ic`: `20 -> 30`) (`G-2`, `INV-7`).
#[test]
fn phase_b_step_9_skips_capitulated_power_and_refreshes_next_survivor() {
    let mut bundle = sandbox_bundle();
    pin_autumn_weather_clear(&mut bundle);
    bundle
        .factions
        .major_powers
        .get_mut("usa")
        .expect("usa")
        .initial_belligerent = true;
    bundle.events.events.insert(
        slug("ev_turn_2_uk_falls"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 2 },
            decision_prompt: None,
            effects: vec![EventEffect::AdjustMorale {
                nation: major_nation("uk"),
                delta_bps: -10_000,
            }],
        },
    );
    scenario_schema::validate_canonical_bundle(&bundle).expect("bundle must be canonical");

    let mut world = WorldState::from_scenario(bundle, 308).expect("world");
    spawn_air_wing(
        &mut world,
        "usa_fighter_wing_1",
        major_nation("usa"),
        "usa_theater_atlantic",
        HexCoord::new(0, 5),
        None,
    );

    let mut engine = TurnEngine::new(world).expect("init Turn 1");
    let _ = engine.end_turn().expect("UK -> USA");

    // Spend 10 USA IC (30 -> 20), act with usa_infantry_1, and set a USA air directive on Turn 1.
    engine.begin_stage2().expect("USA enters Stage 2");
    let _ = engine
        .apply_action(&TurnAction::Economy {
            action: EconomyAction::InvestResearch {
                tech_track_id: slug("armor"),
                ic_spend: safe_i64(10),
            },
        })
        .expect("USA spends 10 IC");
    let _ = engine.finish_stage2().expect("USA exits Stage 2");
    let _ = engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("usa_infantry_1"),
            },
        })
        .expect("usa_infantry_1 acts on Turn 1");
    let _ = engine
        .apply_action(&TurnAction::NavalAir {
            action: NavalAirAction::SetAirDirective {
                air_wing_id: slug("usa_fighter_wing_1"),
                directive: AirDirectiveKind::AirSuperiority,
                target_hex: HexCoord::new(0, 5),
                radius_hexes: 1,
            },
        })
        .expect("usa_fighter_wing_1 sets Round-1 directive");
    assert_eq!(
        engine.world().expect("world").economy().stockpiles["usa"].available_ic,
        20
    );

    let _ = engine.end_turn().expect("USA -> Germany");
    let rollover = engine
        .end_turn()
        .expect("Turn 2 Step 8 UK capitulation must skip to USA in Step 9");

    assert_eq!(rollover.next_turn, 2);
    assert_eq!(rollover.next_active_power, slug("usa"));
    assert_eq!(engine.active_power(), &slug("usa"));
    let post_world = engine.world().expect("world");
    assert_eq!(
        post_world.economy().stockpiles["usa"].available_ic,
        30,
        "Step 10 must refresh USA available_ic from 20 to 30"
    );
    assert!(
        !post_world.entities().ground_units["usa_infantry_1"].has_acted,
        "Step 9 must refresh USA unit readiness"
    );
    assert!(
        post_world.entities().air_wings["usa_fighter_wing_1"]
            .directive
            .is_none(),
        "Step 9 must expire USA's Turn-1 air directive"
    );
}

/// Builds a `65x65` world where Germany owns `> 4_100` land hexes at `0` morale to trigger
/// Step 3 `> 4_096`-hex capitulation and victory short-circuiting.
fn build_large_capitulation_world(match_seed: u64) -> WorldState {
    let mut bundle = sandbox_bundle();
    let map_width: u16 = 65;
    let map_height: u16 = 65;
    let hex_id_at =
        |column: u16, row: u16| HexId(u32::from(row) * u32::from(map_width) + u32::from(column));

    let mut hex_overrides = BTreeMap::new();
    for (column, owner, city_name, victory_points, airfield_level) in [
        (0, major_nation("uk"), "London", 10, 1),
        (1, major_nation("usa"), "Washington", 10, 0),
        (2, minor_nation("canada"), "Ottawa", 0, 0),
        (3, minor_nation("belgium"), "Brussels", 0, 0),
        (4, minor_nation("norway"), "Oslo", 0, 0),
        (5, major_nation("germany"), "Berlin", 10, 0),
    ] {
        hex_overrides.insert(
            hex_id_at(column, 0),
            CanonicalHexOverride {
                terrain: (victory_points > 0).then_some(TerrainType::Urban),
                initial_owner: Some(owner),
                city_name: Some(city_name.to_owned()),
                victory_points,
                airfield_level,
                ..CanonicalHexOverride::default()
            },
        );
    }
    for row in 1..map_height {
        for column in 0..map_width {
            hex_overrides.insert(
                hex_id_at(column, row),
                CanonicalHexOverride {
                    initial_owner: Some(major_nation("germany")),
                    ..CanonicalHexOverride::default()
                },
            );
        }
    }

    bundle.map.width = map_width;
    bundle.map.height = map_height;
    bundle.map.sea_zones.clear();
    bundle.map.hex_overrides = hex_overrides;
    for (power_slug, column) in [("usa", 1), ("germany", 5)] {
        bundle
            .factions
            .major_powers
            .get_mut(power_slug)
            .expect(power_slug)
            .capital_hex = HexCoord::new(column, 0);
    }
    for (minor_slug, column) in [("canada", 2), ("belgium", 3), ("norway", 4)] {
        bundle
            .factions
            .minor_nations
            .get_mut(minor_slug)
            .expect(minor_slug)
            .capital_hex = HexCoord::new(column, 0);
    }
    bundle.factions.minor_nations.remove("poland");
    bundle.factions.sides.remove("neutral_poland");
    bundle.oob.ground_units.clear();
    bundle.oob.port_ships.clear();
    bundle.oob.air_wings.clear();
    bundle.oob.command_nodes.remove("uk_hq_west");
    bundle.oob.command_nodes.remove("germany_hq_front");

    let mut world = WorldState::from_scenario(bundle, match_seed).expect("large map world");
    world
        .set_nation_morale_bps(&major_nation("germany"), 0)
        .expect("drop Germany morale to 0");
    world
}

/// Verifies a `> 4_096`-hex capitulation (with Step 3 early-victory short-circuit) stably
/// partitions `NationCapitulated` ahead of `VictoryTriggered`, both ahead of bulk `HexCaptured`
/// entries so headlines survive `SideLogBuffer` truncation (`G-3`, `INV-2`).
#[test]
fn large_capitulation_preserves_headline_events_ahead_of_bulk_hex_captures() {
    let mut engine = TurnEngine::from_world_unmodified(build_large_capitulation_world(309));
    let end_turn_result = engine
        .end_turn()
        .expect("Step 3 > 4096-hex capitulation + victory short-circuit must succeed");

    assert_eq!(engine.victor(), Some(PlayableSide::Allies));
    assert_eq!(
        end_turn_result.turn_event_log.entries.len(),
        MAX_TURN_EVENT_LOG_ENTRIES
    );
    assert!(end_turn_result.turn_event_log.truncated_count > 0);

    let capitulated_index = end_turn_result
        .turn_event_log
        .entries
        .iter()
        .position(|entry| matches!(entry.event, FilteredDomainEvent::NationCapitulated { .. }))
        .expect("NationCapitulated headline must survive truncation");
    let victory_index = end_turn_result
        .turn_event_log
        .entries
        .iter()
        .position(|entry| matches!(entry.event, FilteredDomainEvent::VictoryTriggered { .. }))
        .expect("VictoryTriggered headline must survive truncation");
    let first_hex_captured_index = end_turn_result
        .turn_event_log
        .entries
        .iter()
        .position(|entry| matches!(entry.event, FilteredDomainEvent::HexCaptured { .. }))
        .expect("bulk HexCaptured entries must appear after headlines");
    assert!(
        capitulated_index < victory_index && victory_index < first_hex_captured_index,
        "stable partition must preserve NationCapitulated < VictoryTriggered < HexCaptured"
    );
}

/// Asserts `axis_entries` placed `WarEntered` ahead of `FacilityReconciled` and both ahead of
/// `HexCaptured` after §2.3.5 stable intra-closure partitioning.
fn assert_stable_headline_order(axis_entries: &[fog_of_war::TurnEventEntry], closure_label: &str) {
    let war_entered_index = axis_entries
        .iter()
        .position(|entry| matches!(entry.event, FilteredDomainEvent::WarEntered { .. }))
        .unwrap_or_else(|| panic!("{closure_label}: missing WarEntered headline"));
    let facility_reconciled_index = axis_entries
        .iter()
        .position(|entry| matches!(entry.event, FilteredDomainEvent::FacilityReconciled { .. }))
        .unwrap_or_else(|| panic!("{closure_label}: missing FacilityReconciled headline"));
    let first_hex_captured_index = axis_entries
        .iter()
        .position(|entry| matches!(entry.event, FilteredDomainEvent::HexCaptured { .. }))
        .unwrap_or_else(|| panic!("{closure_label}: missing HexCaptured entry"));
    assert!(
        war_entered_index < facility_reconciled_index
            && facility_reconciled_index < first_hex_captured_index,
        "{closure_label}: expected WarEntered ({war_entered_index}) < FacilityReconciled \
         ({facility_reconciled_index}) < HexCaptured ({first_hex_captured_index})"
    );
}

/// Builds a world with a German air wing at `(8, 4)` and `event_definition` registered under
/// `event_id` to verify §2.3.5 stable headline partitioning across closures.
fn build_mixed_headline_world(
    event_id: &str,
    event_definition: DeclarativeEventDef,
    match_seed: u64,
) -> WorldState {
    let mut bundle = sandbox_bundle();
    bundle
        .events
        .events
        .insert(slug(event_id), event_definition);
    let mut world = WorldState::from_scenario(bundle, match_seed).expect("mixed headline world");
    spawn_air_wing(
        &mut world,
        "germany_headline_wing",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(8, 4),
        None,
    );
    world
}

/// Returns mixed `TransferHexes` + `SetBelligerent` effects whose raw pre-partition order is
/// `[HexCaptured, WarEntered, FacilityReconciled]`.
fn mixed_headline_effects() -> Vec<EventEffect> {
    vec![
        EventEffect::TransferHexes {
            hexes: vec![HexCoord::new(8, 4)],
            new_owner: major_nation("uk"),
        },
        EventEffect::SetBelligerent {
            nation: major_nation("usa"),
            belligerent: true,
        },
    ]
}

/// Verifies §2.3.5 stable headline-ahead-of-`HexCaptured` partitioning executes across
/// `TurnEngine::new`, `apply_action` (`RespondDecision`), and `end_turn` Phase B (`G-3`,
/// `INV-2`).
#[test]
fn headline_events_partition_stably_ahead_of_hex_captured_across_all_closures() {
    let init_world = build_mixed_headline_world(
        "ev_init_order",
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: mixed_headline_effects(),
        },
        313,
    );
    let init_engine = TurnEngine::new(init_world).expect("TurnEngine::new");
    assert_stable_headline_order(
        &init_engine
            .turn_event_log(&slug("axis"))
            .expect("axis log")
            .entries,
        "TurnEngine::new",
    );

    let action_world = build_mixed_headline_world(
        "ev_action_order",
        make_decision_event(
            "uk",
            "opt_apply",
            vec![("opt_apply", mixed_headline_effects())],
            1,
        ),
        313,
    );
    let mut action_engine = TurnEngine::new(action_world).expect("init action engine");
    let _ = action_engine
        .apply_action(&TurnAction::Campaign {
            action: CampaignAction::RespondDecision {
                event_id: slug("ev_action_order"),
                option_id: slug("opt_apply"),
            },
        })
        .expect("RespondDecision");
    assert_stable_headline_order(
        &action_engine
            .turn_event_log(&slug("axis"))
            .expect("axis log")
            .entries,
        "apply_action(RespondDecision)",
    );

    let phase_b_world = build_mixed_headline_world(
        "ev_phase_b_order",
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 2 },
            decision_prompt: None,
            effects: mixed_headline_effects(),
        },
        313,
    );
    let phase_b_world = with_checkpoint_override(&phase_b_world, |dynamic| {
        dynamic.turn_meta.active_side = PlayableSide::Axis;
        dynamic.turn_meta.active_power = slug("germany");
    });
    let mut phase_b_engine = TurnEngine::from_world_unmodified(phase_b_world);
    let _ = phase_b_engine
        .end_turn()
        .expect("Germany Turn 1 -> Turn 2 Phase B");
    assert_stable_headline_order(
        &phase_b_engine
            .turn_event_log(&slug("axis"))
            .expect("axis Turn 2 log")
            .entries,
        "end_turn Phase B",
    );
}
