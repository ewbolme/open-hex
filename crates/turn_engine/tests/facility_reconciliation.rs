//! Cross-domain `HexCaptured` port and airfield reconciliation across `GroundAction::MoveUnit`,
//! Stage 2 `CampaignAction::RespondDecision` (including double-flipped hexes, deduplicated
//! ascending `HexId` order, and `100 -> 80` / `85 -> 0` / `0 -> > 0` supply transitions),
//! `end_turn` Step 1 expired decisions, and `NavalAirAction::AmphibiousAssault` (`G-3`, `INV-4`).

mod common;

use common::{
    insert_task_force_via_checkpoint, major_nation, make_decision_event, pin_autumn_weather_clear,
    sandbox_bundle, sandbox_hex_id, sandbox_world, slug, spawn_air_wing, spawn_land_unit,
};
use fog_of_war::{FilteredDomainEvent, SimulationEngine};
use scenario_schema::EventEffect;
use sim_core::{CampaignAction, GroundAction, HexCoord, NavalAirAction, TurnAction, WorldState};
use turn_engine::TurnEngine;

/// Builds a world holding a Turn-1 UK decision that double-flips German port `(7, 5)`, transfers
/// German airfields `(8, 4)` and Berlin `(11, 0)` in reverse `HexId` order with a duplicate, and
/// transfers unowned `(4, 0)` to UK.
fn build_stage2_channel_deal_world(match_seed: u64) -> WorldState {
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
                    EventEffect::TransferHexes {
                        hexes: vec![HexCoord::new(4, 0)],
                        new_owner: major_nation("uk"),
                    },
                ],
            )],
            1,
        ),
    );
    let mut world = WorldState::from_scenario(bundle, match_seed).expect("channel deal world");
    spawn_air_wing(
        &mut world,
        "germany_channel_wing",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(8, 4),
        None,
    );
    world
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
/// against live post-step ownership (ignoring double-flipped `(7, 5)`) in ascending `HexId` order
/// and recomputes supply with observable `100 -> 80` (Berlin `(11, 0)`), `85 -> 0` (untouched
/// German `(10, 0)`), and `0 -> > 0` (`(4, 0)`) transitions (`G-3`, `INV-4`).
#[test]
fn respond_decision_in_stage2_reconciles_against_live_owner_and_refreshes_supply() {
    let mut engine = TurnEngine::new(build_stage2_channel_deal_world(302)).expect("init engine");
    let supply_at = |world: &WorldState, column: u16, row: u16| {
        world
            .hex_dynamic(sandbox_hex_id(column, row))
            .expect("valid hex")
            .supply_level
    };
    let pre_world = engine.world().expect("pre-decision world");
    assert_eq!(supply_at(pre_world, 11, 0), 100);
    assert_eq!(supply_at(pre_world, 10, 0), 85);
    assert_eq!(supply_at(pre_world, 4, 0), 0);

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
    for trapped_wing in ["germany_channel_wing", "germany_air_wing_1"] {
        assert!(!post_world.entities().air_wings.contains_key(trapped_wing));
    }
    assert_eq!(
        supply_at(post_world, 11, 0),
        80,
        "transferred non-capital city Berlin (11, 0) must drop from 100 to 80 supply"
    );
    assert_eq!(
        supply_at(post_world, 10, 0),
        0,
        "untouched German (10, 0) must drop from 85 to 0 once Berlin leaves German control"
    );
    assert!(
        supply_at(post_world, 4, 0) > 0,
        "adjacent transferred (4, 0) must rise from 0 to supplied in same closure"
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

/// Verifies `end_turn` Step 1 expired pending decision transferring an enemy airfield reconciles
/// the stationed air wing inside the same turn-completion closure (`G-3`, `INV-4`).
#[test]
fn step_1_expired_decision_reconciles_transferred_airfield() {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_step_1_timeout_transfer"),
        make_decision_event(
            "uk",
            "opt_timeout",
            vec![(
                "opt_timeout",
                vec![EventEffect::TransferHexes {
                    hexes: vec![HexCoord::new(8, 4)],
                    new_owner: major_nation("uk"),
                }],
            )],
            1,
        ),
    );
    scenario_schema::validate_canonical_bundle(&bundle).expect("bundle must be canonical");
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
    post_world.verify_cinv6().expect("CINV-6 must hold");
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
