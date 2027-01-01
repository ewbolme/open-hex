//! Cross-domain event reconciliation: `HexCaptured` port/airfield reconciliation across ground,
//! Stage 2 `RespondDecision` (including double-flipped hexes), `AmphibiousAssault`, and
//! `evaluate_capitulations`; `NationCapitulated` queue pruning, defensive mission expiry, and
//! surviving-minor `MinorAligned` transfer (including Phase B Step 9b); `EventEffect::SpawnUnit`
//! supply refresh; capitulated-power skipping; and `> 4_096`-hex headline-event log prioritization
//! (`G-2`, `G-3`, `INV-2`, `INV-4`, `INV-7`).

mod common;

use std::collections::BTreeMap;

use common::{
    add_atlantic_convoy_route, add_axis_italy, add_axis_minor_hungary, add_usa_minor_philippines,
    insert_task_force_via_checkpoint, major_nation, make_decision_event, minor_nation,
    sandbox_bundle, sandbox_hex_id, sandbox_world, slug, spawn_air_wing, spawn_land_unit,
    with_checkpoint_override,
};
use fog_of_war::{FilteredDomainEvent, MAX_TURN_EVENT_LOG_ENTRIES, SimulationEngine};
use scenario_schema::{
    CanonicalHexOverride, DeclarativeEventDef, EventEffect, MobilizationUnitDef,
};
use sim_core::{
    ActiveAirDirectiveKind, ActiveConvoyMissionKind, CampaignAction, ConditionExpr, GroundAction,
    HexCoord, HexId, NavalAirAction, PlayableSide, ProductionQueueItem, TerrainType, TurnAction,
    WorldState,
};
use turn_engine::TurnEngine;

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
                    // Double-flip German port (7, 5): Germany -> UK -> Germany.
                    EventEffect::TransferHexes {
                        hexes: vec![HexCoord::new(7, 5)],
                        new_owner: major_nation("uk"),
                    },
                    EventEffect::TransferHexes {
                        hexes: vec![HexCoord::new(7, 5)],
                        new_owner: major_nation("germany"),
                    },
                    // Transfer German airfields in reverse HexId order ((8, 4) = 56, then (11, 0) = 11)
                    // plus a repeat transfer to verify deduplicated ascending HexId reconciliation.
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
    // Give UK a continuous land bridge to (8, 4) so post-transfer supply recomputes > 0 at (8, 4).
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
    // Double-flipped (7, 5) ended owned by Germany, so germany_transport_1 stays docked untouched.
    let kept_ship = &post_world.entities().port_ships["germany_transport_1"];
    assert_eq!(kept_ship.port_hex, sandbox_hex_id(7, 5));
    assert_eq!(kept_ship.hp_bps, sim_core::BPS_SCALE);

    // Permanently transferred (11, 0) and (8, 4) reconciled Germany's wings and refreshed supply.
    assert!(
        !post_world
            .entities()
            .air_wings
            .contains_key("germany_channel_wing"),
        "trapped German air wings with no remaining German airfield must be destroyed"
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
            > 0,
        "RespondDecision must recompute supply in the same closure"
    );
    post_world.verify_cinv6().expect("CINV-6 must hold");

    // Exit Stage 2 so non-active Axis turn_event_log can be read and verify ascending HexId order.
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

/// Verifies `NavalAirAction::AmphibiousAssault` capturing an enemy port reconciles docked enemy
/// ships inside the same `apply_action` closure (`G-3`, `INV-4`).
#[test]
fn amphibious_assault_capture_reconciles_captured_port_ship() {
    let mut world = sandbox_world(303);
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

    // Unopposed amphibious landing captures German port (7, 5), destroying trapped germany_transport_1
    // (no other German port exists on the map).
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
/// capitulated production queues, and clears missions on capitulated major powers (`G-3`, `INV-4`).
#[test]
fn capitulation_reconciles_facilities_and_prunes_production_queues() {
    let mut bundle = sandbox_bundle();
    add_axis_italy(&mut bundle, true);
    let mut world = WorldState::from_scenario(bundle, 304).expect("world");

    // Station an Italian air wing at Germany's airfield (8, 4) and add a German production item.
    spawn_air_wing(
        &mut world,
        "italy_guest_wing",
        major_nation("italy"),
        "italy_theater_med",
        HexCoord::new(8, 4),
        None,
    );
    let world = with_checkpoint_override(&world, |dynamic| {
        dynamic
            .diplomacy_weather
            .major_powers
            .get_mut("germany")
            .expect("germany")
            .morale_bps = 0;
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
    assert!(
        post_world.economy().production_queue["germany"].is_empty(),
        "capitulated major power production queue must be pruned"
    );
    // Italy's guest wing on transferred German airfield (8, 4) must have been reconciled to Rome (9, 4).
    let italian_wing = &post_world.entities().air_wings["italy_guest_wing"];
    assert_eq!(italian_wing.airfield_hex, sandbox_hex_id(9, 4));
    assert_eq!(italian_wing.strength_bps, 8_000);
    post_world.verify_cinv6().expect("CINV-6 must hold");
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
    // UK ends turn -> Step 3 capitulates Germany and transfers Hungary to Italy (`MinorAligned`),
    // then advances to USA (not Italy!). Hungary's missions must remain intact.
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

    // USA ends turn -> Italy enters and Step 7 runs expire_power_missions("italy"), clearing Hungary's missions.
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
    // Restore at Turn 1 Germany active with Philippines infantry spent and holding Round 1 missions.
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

/// Verifies `EventEffect::SpawnUnit` (which emits zero `DomainEvent`s) adjacent to an empty UK
/// frontier hex triggers supply recomputation across Turn-1 init, Phase B Step 8, and
/// `CampaignAction::RespondDecision` (`G-3`, `INV-4`).
#[test]
fn spawn_unit_refreshes_adjacent_supply_in_turn_one_phase_b_and_respond_decision() {
    let build_frontier_bundle = |event_id: &str, event_def: DeclarativeEventDef| {
        let mut bundle = sandbox_bundle();
        // Give Germany hex (4, 0) directly adjacent to empty UK frontier hex (3, 0).
        bundle.map.hex_overrides.insert(
            sandbox_hex_id(4, 0),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                ..CanonicalHexOverride::default()
            },
        );
        bundle.events.events.insert(slug(event_id), event_def);
        scenario_schema::validate_canonical_bundle(&bundle)
            .expect("frontier spawn test bundle must be canonical");
        bundle
    };
    let spawn_effect = EventEffect::SpawnUnit {
        unit: MobilizationUnitDef {
            unit_type_id: slug("infantry_div"),
            hex: HexCoord::new(4, 0),
        },
        owner_nation: major_nation("germany"),
        command_node_id: Some(slug("germany_theater_west")),
    };

    // Case 1: Turn-1 init (`TurnEngine::new`).
    let turn1_bundle = build_frontier_bundle(
        "ev_turn_1_spawn",
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![spawn_effect.clone()],
        },
    );
    let turn1_engine = TurnEngine::from_scenario(turn1_bundle, 307).expect("Turn-1 spawn init");
    assert_eq!(
        turn1_engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(3, 0))
            .expect("frontier hex (3, 0)")
            .supply_level,
        0,
        "Turn-1 SpawnUnit ZOC must refresh (3, 0) supply to 0"
    );

    // Case 2: Phase B Step 8 round rollover.
    let turn2_bundle = build_frontier_bundle(
        "ev_turn_2_spawn",
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 2 },
            decision_prompt: None,
            effects: vec![spawn_effect.clone()],
        },
    );
    let mut turn2_engine =
        TurnEngine::from_scenario(turn2_bundle, 307).expect("Turn-1 init before Turn-2 spawn");
    assert!(
        turn2_engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(3, 0))
            .expect("(3, 0)")
            .supply_level
            > 0
    );
    let _ = turn2_engine.end_turn().expect("UK -> USA");
    let _ = turn2_engine.end_turn().expect("USA -> Germany");
    let _ = turn2_engine.end_turn().expect("Germany -> Turn 2 UK");
    assert_eq!(
        turn2_engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(3, 0))
            .expect("(3, 0)")
            .supply_level,
        0,
        "Phase B Step 8 SpawnUnit ZOC must refresh (3, 0) supply to 0"
    );

    // Case 3: `CampaignAction::RespondDecision`.
    let decision_bundle = build_frontier_bundle(
        "ev_decision_spawn",
        make_decision_event(
            "uk",
            "opt_spawn",
            vec![("opt_spawn", vec![spawn_effect])],
            1,
        ),
    );
    let mut decision_engine =
        TurnEngine::from_scenario(decision_bundle, 307).expect("init with pending decision");
    assert!(
        decision_engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(3, 0))
            .expect("(3, 0)")
            .supply_level
            > 0
    );
    let _ = decision_engine
        .apply_action(&TurnAction::Campaign {
            action: CampaignAction::RespondDecision {
                event_id: slug("ev_decision_spawn"),
                option_id: slug("opt_spawn"),
            },
        })
        .expect("RespondDecision spawning unit must succeed");
    assert_eq!(
        decision_engine
            .world()
            .expect("world")
            .hex_dynamic(sandbox_hex_id(3, 0))
            .expect("(3, 0)")
            .supply_level,
        0,
        "RespondDecision SpawnUnit ZOC must refresh (3, 0) supply to 0"
    );
}

/// Verifies capitulated opening powers are skipped cleanly both during Turn-1 initialization and
/// during Round `T+1` Phase B Step 9 (`G-2`, `INV-7`).
#[test]
fn capitulated_opening_power_is_skipped_in_turn_one_and_round_rollover() {
    let mut turn1_bundle = sandbox_bundle();
    turn1_bundle.events.events.insert(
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
    scenario_schema::validate_canonical_bundle(&turn1_bundle)
        .expect("turn1_bundle must be canonical");
    let turn1_engine =
        TurnEngine::from_scenario(turn1_bundle, 308).expect("Turn-1 UK capitulation skips to USA");
    assert_eq!(turn1_engine.active_power(), &slug("usa"));
    assert_eq!(
        turn1_engine.world().expect("world").economy().stockpiles["usa"].available_ic,
        30,
        "opening economy turn must run for surviving USA after skipping capitulated UK"
    );

    let mut turn2_bundle = sandbox_bundle();
    turn2_bundle.events.events.insert(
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
    scenario_schema::validate_canonical_bundle(&turn2_bundle)
        .expect("turn2_bundle must be canonical");
    let mut turn2_engine = TurnEngine::from_scenario(turn2_bundle, 308).expect("init Turn 1");
    let _ = turn2_engine.end_turn().expect("UK -> USA");
    let _ = turn2_engine.end_turn().expect("USA -> Germany");
    let rollover = turn2_engine
        .end_turn()
        .expect("Turn 2 Step 8 UK capitulation must skip to USA in Step 9");
    assert_eq!(rollover.next_turn, 2);
    assert_eq!(rollover.next_active_power, slug("usa"));
    assert_eq!(turn2_engine.active_power(), &slug("usa"));
    assert_eq!(
        turn2_engine.world().expect("world").economy().stockpiles["usa"].available_ic,
        30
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
    hex_overrides.insert(
        hex_id_at(0, 0),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Urban),
            initial_owner: Some(major_nation("uk")),
            city_name: Some("London".to_owned()),
            victory_points: 10,
            airfield_level: 1,
            ..CanonicalHexOverride::default()
        },
    );
    hex_overrides.insert(
        hex_id_at(1, 0),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Urban),
            initial_owner: Some(major_nation("usa")),
            city_name: Some("Washington".to_owned()),
            victory_points: 10,
            ..CanonicalHexOverride::default()
        },
    );
    for (column, minor_slug, city_name) in [
        (2, "canada", "Ottawa"),
        (3, "belgium", "Brussels"),
        (4, "norway", "Oslo"),
    ] {
        hex_overrides.insert(
            hex_id_at(column, 0),
            CanonicalHexOverride {
                initial_owner: Some(minor_nation(minor_slug)),
                city_name: Some(city_name.to_owned()),
                ..CanonicalHexOverride::default()
            },
        );
    }
    hex_overrides.insert(
        hex_id_at(5, 0),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Urban),
            initial_owner: Some(major_nation("germany")),
            city_name: Some("Berlin".to_owned()),
            victory_points: 10,
            ..CanonicalHexOverride::default()
        },
    );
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
    bundle
        .factions
        .major_powers
        .get_mut("usa")
        .expect("usa")
        .capital_hex = HexCoord::new(1, 0);
    bundle
        .factions
        .major_powers
        .get_mut("germany")
        .expect("germany")
        .capital_hex = HexCoord::new(5, 0);
    bundle
        .factions
        .minor_nations
        .get_mut("canada")
        .expect("canada")
        .capital_hex = HexCoord::new(2, 0);
    bundle
        .factions
        .minor_nations
        .get_mut("belgium")
        .expect("belgium")
        .capital_hex = HexCoord::new(3, 0);
    bundle
        .factions
        .minor_nations
        .get_mut("norway")
        .expect("norway")
        .capital_hex = HexCoord::new(4, 0);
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

/// Verifies a `> 4_096`-hex capitulation (with Step 3 early-victory short-circuit) partitions
/// non-`HexCaptured` headline events (`NationCapitulated`, `VictoryTriggered`) ahead of bulk
/// `HexCaptured` entries so headlines survive `SideLogBuffer` truncation (`G-3`, `INV-2`).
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

    let has_capitulated_headline = end_turn_result
        .turn_event_log
        .entries
        .iter()
        .take(4)
        .any(|entry| matches!(entry.event, FilteredDomainEvent::NationCapitulated { .. }));
    let has_victory_headline = end_turn_result
        .turn_event_log
        .entries
        .iter()
        .take(4)
        .any(|entry| matches!(entry.event, FilteredDomainEvent::VictoryTriggered { .. }));
    assert!(
        has_capitulated_headline && has_victory_headline,
        "NationCapitulated and VictoryTriggered must be partitioned ahead of bulk HexCaptured"
    );
}
