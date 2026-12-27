//! Live terminal observer gating (`ObserverNotAllowed` pre-victory vs unmasked post-victory
//! `ObserverView` and `observer_render_slice`) and read-only `ReplayObserverSession` replay
//! inspection & monotonic revision tests (`INV-2 / G-2`, `INV-4`).

mod common;

use std::collections::BTreeSet;

use common::{assert_no_canary_in_json, baseline_bundle, baseline_world, hex_id, slug};
use fog_of_war::{
    FowError, FowErrorCode, FowSession, FowTracker, GroundUnitLocationView, HexVisibility,
    ReplayObserverSession,
};
use sim_core::{
    CombatSupportInput, CommandableEntityRef, HexCoord, HexId, HexRect, PlayableSide, WorldState,
};

/// Verifies live observer APIs fail closed with `ObserverNotAllowed` while `victor.is_none()` and
/// unlock unmasked `ObserverView` + `observer_render_slice` (with `Persistent` tiles, enemy
/// `supply_level`, empty `spotted_*`, all-side `detailed_*`, and all-side `command_links`) strictly
/// after `victor.is_some()` while excluding internal counters (`INV-2 / G-2`).
#[test]
fn live_observer_gate_rejects_pre_victory_and_unmasks_post_victory_without_internal_counters() {
    let mut world = baseline_world(501);
    world
        .set_decision_flag("observer_only_flag", true)
        .expect("set decision flag");
    world
        .mark_one_shot_event_fired(&slug("event_germany_decision"))
        .expect("mark one-shot event");
    world
        .set_hex_supply_level(hex_id(7, 0), 91)
        .expect("set Berlin supply");
    world
        .set_pending_decision(slug("event_usa_entry"), slug("usa"))
        .expect("set Allies pending decision");
    world
        .set_pending_decision(slug("event_germany_decision"), slug("germany"))
        .expect("set Axis pending decision");
    world
        .set_combat_support(CombatSupportInput {
            target_hex: hex_id(4, 1),
            attacker_side: PlayableSide::Allies,
            cas_attack_bonus_bps: 500,
            cas_defense_penalty_bps: 200,
            shore_bombardment_attack_bonus_bps: 0,
            shore_bombardment_defense_penalty_bps: 0,
            supporting_air_wings: BTreeSet::from([slug("uk_air_wing_1")]),
            supporting_task_forces: BTreeSet::new(),
        })
        .expect("set combat support");

    let full_viewport = HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 7,
        max_y: 4,
    };

    let mut tracker = FowTracker::new(world.static_scenario().bundle_hash());
    assert_eq!(
        tracker
            .project_live_observer_view(&world)
            .expect_err("pre-victory observer view must fail")
            .code,
        FowErrorCode::ObserverNotAllowed
    );
    assert_eq!(
        tracker
            .project_live_observer_render_slice(&world, full_viewport)
            .expect_err("pre-victory observer render slice must fail")
            .code,
        FowErrorCode::ObserverNotAllowed
    );

    let mut session = FowSession::new(world);
    assert_eq!(
        session
            .observer_view()
            .expect_err("pre-victory session observer_view must fail")
            .code,
        FowErrorCode::ObserverNotAllowed
    );
    assert_eq!(
        session
            .observer_render_slice(full_viewport)
            .expect_err("pre-victory session observer_render_slice must fail")
            .code,
        FowErrorCode::ObserverNotAllowed
    );

    session
        .mutate_world(|mutable_world| {
            mutable_world
                .set_victor(PlayableSide::Allies)
                .map_err(|_| FowError {
                    code: FowErrorCode::SimCoreError,
                    message: "set_victor failed",
                })?;
            Ok(((), Vec::new(), Vec::new()))
        })
        .expect("declare victor");

    let observer_view = session.observer_view().expect("post-victory observer_view");
    assert_eq!(observer_view.victor, Some(PlayableSide::Allies));
    assert_eq!(observer_view.hexes.len(), 8 * 5);
    assert!(
        observer_view
            .hexes
            .iter()
            .all(|hex| hex.visibility == HexVisibility::Persistent)
    );
    assert_eq!(
        observer_view
            .hexes
            .iter()
            .find(|hex| hex.hex_id == hex_id(7, 0))
            .expect("Berlin present")
            .supply_level,
        Some(91)
    );
    assert!(observer_view.economy.stockpiles.contains_key("uk"));
    assert!(observer_view.economy.stockpiles.contains_key("germany"));
    assert!(
        observer_view.diplomacy.major_powers["germany"]
            .morale_bps
            .is_some()
    );
    assert!(
        observer_view.diplomacy.major_powers["germany"]
            .mobilization_bps
            .is_some()
    );
    assert!(
        observer_view.diplomacy.minor_nations["canada"]
            .default_command_node_id
            .is_some()
    );
    assert!(
        observer_view
            .diplomacy
            .pending_decisions
            .contains_key("event_usa_entry")
    );
    assert!(
        observer_view
            .diplomacy
            .pending_decisions
            .contains_key("event_germany_decision")
    );
    assert!(observer_view.combat_support.is_some());
    assert!(observer_view.command_nodes.contains_key("uk_hq_london"));
    assert!(
        observer_view
            .command_nodes
            .contains_key("germany_hq_berlin")
    );
    assert!(
        observer_view
            .fired_one_shot_events
            .contains("event_germany_decision")
    );
    assert_eq!(
        observer_view.decision_flags.get("observer_only_flag"),
        Some(&true)
    );
    assert!(observer_view.ground_units.contains_key("uk_infantry_1"));
    assert!(observer_view.ground_units.contains_key("germany_reserve_1"));
    assert!(observer_view.port_ships.contains_key("germany_port_ship_1"));
    assert!(
        observer_view
            .task_forces
            .contains_key("germany_task_force_1")
    );
    assert!(observer_view.air_wings.contains_key("germany_air_wing_1"));
    assert!(
        observer_view
            .fixed_attachments
            .contains_key("coastal_battery_germany")
    );

    let observer_json = serde_json::to_string(&observer_view).expect("serialize ObserverView");
    assert_no_canary_in_json(
        &observer_json,
        &["action_seq", "next_entity_seq", "match_seed"],
    );

    let observer_slice = session
        .observer_render_slice(full_viewport)
        .expect("post-victory observer_render_slice");
    assert!(observer_slice.is_observer());
    assert_eq!(observer_slice.viewing_side(), None);
    assert!(
        observer_slice
            .convoy_routes()
            .contains_key("atlantic_lend_lease")
    );

    let chunk = &observer_slice.chunks()[0];
    assert_eq!(chunk.hexes.len(), 40);
    for (index, tile) in chunk.hexes.iter().enumerate() {
        assert_eq!(tile.hex_id, HexId(index as u32));
        assert_eq!(tile.visibility, HexVisibility::Persistent);
    }
    assert_eq!(chunk.hexes[hex_id(7, 0).0 as usize].supply_level, Some(91));

    // All 6 spotted_* vectors are empty in observer mode.
    assert!(chunk.spotted_ground_units.is_empty());
    assert!(chunk.spotted_port_ships.is_empty());
    assert!(chunk.spotted_task_forces.is_empty());
    assert!(chunk.spotted_air_wings.is_empty());
    assert!(chunk.spotted_field_hqs.is_empty());
    assert!(chunk.spotted_fixed_attachments.is_empty());

    // Detailed vectors expose all active sides sorted ascending by ID.
    assert!(
        chunk
            .detailed_ground_units
            .iter()
            .any(|unit| unit.unit_id == slug("uk_infantry_1"))
    );
    assert!(
        chunk
            .detailed_ground_units
            .iter()
            .any(|unit| unit.unit_id == slug("germany_reserve_1"))
    );
    assert!(
        chunk
            .detailed_port_ships
            .iter()
            .any(|ship| ship.ship_id == slug("germany_port_ship_1"))
    );
    assert!(
        chunk
            .detailed_air_wings
            .iter()
            .any(|wing| wing.air_wing_id == slug("germany_air_wing_1"))
    );
    assert!(
        chunk
            .detailed_task_forces
            .iter()
            .any(|task_force| task_force.task_force_id == slug("germany_task_force_1"))
    );
    assert!(
        chunk
            .detailed_field_hqs
            .iter()
            .any(|field_hq| field_hq.command_node_id == slug("germany_hq_berlin"))
    );
    assert!(
        chunk
            .detailed_fixed_attachments
            .iter()
            .any(|attachment| attachment.id == slug("coastal_battery_germany"))
    );
    assert!(
        chunk
            .detailed_ground_units
            .windows(2)
            .all(|pair| pair[0].unit_id < pair[1].unit_id)
    );

    // Standalone FowTracker::project_live_observer_render_slice matches session observer_slice post-victory.
    let tracker_observer_slice = tracker
        .project_live_observer_render_slice(session.world(), full_viewport)
        .expect("post-victory tracker observer_render_slice");
    assert!(tracker_observer_slice.is_observer());
    assert_eq!(tracker_observer_slice.viewing_side(), None);
    assert_eq!(tracker_observer_slice.chunks(), observer_slice.chunks());

    // Observer command_links include both Allied and Axis Field HQ links sorted by (hq_id, subordinate).
    assert_eq!(observer_slice.command_links().len(), 3);
    assert!(observer_slice.command_links().iter().any(|link| {
        link.hq_id == slug("uk_hq_london")
            && link.subordinate
                == CommandableEntityRef::GroundUnit {
                    id: slug("uk_infantry_1"),
                }
    }));
    assert!(observer_slice.command_links().iter().any(|link| {
        link.hq_id == slug("germany_hq_front")
            && link.subordinate
                == CommandableEntityRef::GroundUnit {
                    id: slug("germany_armor_1"),
                }
    }));
    assert!(observer_slice.command_links().iter().any(|link| {
        link.hq_id == slug("germany_hq_berlin")
            && link.subordinate
                == CommandableEntityRef::GroundUnit {
                    id: slug("germany_reserve_1"),
                }
    }));
    assert!(observer_slice.command_links().windows(2).all(|pair| (
        &pair[0].hq_id,
        &pair[0].subordinate
    ) < (
        &pair[1].hq_id,
        &pair[1].subordinate
    )));
}

/// Verifies `ReplayObserverSession` permits pre-victory observer and per-side inspection, advances
/// revisions monotonically across `load_replay_snapshot`, and rejects mismatched scenarios cleanly
/// (`INV-2`).
#[test]
fn replay_observer_session_inspects_pre_victory_snapshots_with_monotonic_revisions() {
    let initial_world = baseline_world(502);
    let initial_hash = initial_world.compute_hash();
    let full_viewport = HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 7,
        max_y: 4,
    };

    let mut replay = ReplayObserverSession::from_replay_snapshot(initial_world);
    assert_eq!(replay.turn(), 1);
    assert_eq!(replay.active_side(), PlayableSide::Allies);
    assert_eq!(replay.active_power(), &slug("uk"));
    assert_eq!(replay.victor(), None);
    assert_eq!(replay.state_hash(), initial_hash);
    assert!(replay.role_topology().major_powers.contains_key("uk"));

    let initial_observer = replay
        .observer_view()
        .expect("replay permits pre-victory observer_view");
    assert_eq!(initial_observer.state_revision, 1);
    let initial_slice = replay
        .observer_render_slice(full_viewport)
        .expect("replay permits pre-victory observer_render_slice");
    assert_eq!(initial_slice.state_revision(), 1);
    assert!(initial_slice.is_observer());
    let initial_fow = replay
        .fow_view(&slug("allies"))
        .expect("replay permits side fow_view");
    assert_eq!(initial_fow.state_revision, 1);
    assert_eq!(
        replay
            .render_slice(&slug("allies"), full_viewport)
            .expect("replay permits side render_slice")
            .state_revision(),
        1
    );
    let initial_axis_fow = replay
        .fow_view(&slug("axis"))
        .expect("replay permits axis fow_view");
    assert_eq!(initial_axis_fow.state_revision, 1);

    let mut foreign_bundle = baseline_bundle();
    foreign_bundle.meta.scenario_id = "foreign_replay_scenario".to_owned();
    let foreign_world =
        WorldState::from_scenario(foreign_bundle, 502).expect("build foreign scenario");
    assert_eq!(
        replay
            .load_replay_snapshot(foreign_world)
            .expect_err("foreign replay snapshot must fail with ScenarioMismatch")
            .code,
        FowErrorCode::ScenarioMismatch
    );
    assert_eq!(replay.state_hash(), initial_hash);

    let mut scrubbed_world = baseline_world(502);
    scrubbed_world
        .move_ground_unit(&slug("germany_reserve_1"), hex_id(6, 2), 2, true)
        .expect("move German reserve in scrubbed snapshot");
    let scrubbed_hash = scrubbed_world.compute_hash();
    replay
        .load_replay_snapshot(scrubbed_world)
        .expect("load_replay_snapshot succeeds");
    assert_eq!(replay.state_hash(), scrubbed_hash);
    assert_eq!(
        replay
            .observer_view()
            .expect("observer_view after replay scrub")
            .state_revision,
        2
    );
    assert_eq!(
        replay
            .observer_render_slice(full_viewport)
            .expect("observer_render_slice after replay scrub")
            .state_revision(),
        2
    );
    let allies_after_scrub = replay
        .fow_view(&slug("allies"))
        .expect("allies fow_view after replay scrub");
    assert_eq!(allies_after_scrub.state_revision, 1);
    let axis_after_scrub = replay
        .fow_view(&slug("axis"))
        .expect("axis fow_view after replay scrub");
    assert_eq!(axis_after_scrub.state_revision, 2);
    assert_eq!(
        axis_after_scrub.friendly_ground_units["germany_reserve_1"].location,
        GroundUnitLocationView::LandHex {
            coord: HexCoord::new(6, 2),
        }
    );
}
