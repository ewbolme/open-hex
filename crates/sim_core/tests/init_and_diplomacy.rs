#![cfg(not(target_arch = "wasm32"))]

//! Scenario initialization defaults, pre-war neutrality `DiplomaticStatusView` predicates,
//! coupled one-way belligerency/capitulation/victory transitions, turn lifecycle, and monotonic
//! entity ID allocation tests (`INV-2`, `INV-3`, `G-2`).

mod common;

use std::collections::BTreeMap;

use common::{
    command_node_id, fresh_world_state, hex_id_6x4, major_nation, major_power_id,
    minimal_canonical_bundle, minor_nation, minor_nation_id, ship_id, side_id, task_force_id,
    unit_id, unit_type_id,
};
use scenario_schema::GroundUnitPlacement;
use sim_core::{
    AirWingId, BPS_SCALE, DiplomaticStatusView, HexCoord, InitialAlignment, NationDiplomaticStatus,
    NationId, PlayableSide, ShipId, SimErrorCode, StaticScenario, TaskForceId, UnitId, WorldState,
    can_attack_or_raid, can_share_friendly_access,
};

/// Minimal read-only [`DiplomaticStatusView`] double verifying `FowView`-safe pure predicates
/// operate strictly without `&WorldState`.
struct StandaloneDiplomacyMap(BTreeMap<NationId, NationDiplomaticStatus>);

impl DiplomaticStatusView for StandaloneDiplomacyMap {
    fn nation_diplomatic_status(&self, nation: &NationId) -> Option<NationDiplomaticStatus> {
        self.0.get(nation).cloned()
    }
}

/// Verifies Turn-1 `WorldState::from_scenario` defaults, `initial_tech_tiers` seeding,
/// `starts_developed` mine flags, and `dyn_*_<u64>` Turn-0 suffix scanning (`INV-1`, `INV-2`).
#[test]
fn from_scenario_seeds_turn_one_defaults_tech_tiers_and_entity_seq() {
    let mut bundle = minimal_canonical_bundle();
    bundle.oob.ground_units.insert(
        unit_id("dyn_u_41"),
        GroundUnitPlacement {
            unit_type_id: unit_type_id("infantry_div"),
            owner_nation: major_nation("uk"),
            command_node_id: command_node_id("uk_theater_west"),
            hex: HexCoord::new(0, 1),
            strength_bps: 10_000,
            experience_bps: 0,
        },
    );

    let state = WorldState::from_scenario(bundle, 777).expect("initialize WorldState");
    assert_eq!(state.turn_meta().turn, 1);
    assert_eq!(state.active_side(), PlayableSide::Allies);
    assert_eq!(state.active_power(), &major_power_id("uk"));
    assert_eq!(state.turn_meta().action_seq, 0);
    assert_eq!(state.turn_meta().next_entity_seq, 42);
    assert_eq!(state.turn_meta().victor, None);
    assert_eq!(state.turn_meta().combat_support, None);

    // Deposit starts_developed flags propagate cleanly to HexDynamicState.
    assert!(
        state
            .hex_dynamic(hex_id_6x4(0, 2))
            .expect("hex")
            .mine_developed
    );
    assert!(
        !state
            .hex_dynamic(hex_id_6x4(5, 2))
            .expect("hex")
            .mine_developed
    );
    assert!(
        !state
            .hex_dynamic(hex_id_6x4(1, 1))
            .expect("hex")
            .mine_developed
    );

    // Germany starts at armor tier 1 -> ger_arm_1 gets refit_tier 1 and MP 4 + 1 = 5.
    let german_armor = &state.entities().ground_units[&unit_id("ger_arm_1")];
    assert_eq!(german_armor.refit_tier, 1);
    assert_eq!(german_armor.movement_points_remaining, 5);
    assert!(!german_armor.has_acted);

    // Poland is spawnable_midgame -> spawned == false; Norway is on-map -> spawned == true.
    assert!(!state.diplomacy_weather().minor_nations[&minor_nation_id("poland")].spawned);
    assert!(state.diplomacy_weather().minor_nations[&minor_nation_id("norway")].spawned);
}

/// Verifies `StaticScenario::from_bundle` maps version mismatches, invalid bundles, and `u64::MAX`
/// dynamic suffix overflow to exact closed `SimErrorCode`s (`INV-3`).
#[test]
fn from_bundle_rejects_version_mismatch_invalid_scenario_and_seq_overflow() {
    let mut bad_version = minimal_canonical_bundle();
    bad_version.meta.schema_version = "9.9".to_owned();
    assert_eq!(
        StaticScenario::from_bundle(bad_version)
            .expect_err("version mismatch must fail")
            .code,
        SimErrorCode::VersionMismatch
    );

    let mut invalid_bundle = minimal_canonical_bundle();
    invalid_bundle.factions.sides.clear();
    assert_eq!(
        StaticScenario::from_bundle(invalid_bundle)
            .expect_err("invalid scenario must fail")
            .code,
        SimErrorCode::InvalidScenario
    );

    let mut max_suffix_bundle = minimal_canonical_bundle();
    let max_unit_slug = format!("dyn_u_{}", u64::MAX);
    max_suffix_bundle.oob.ground_units.insert(
        unit_id(&max_unit_slug),
        GroundUnitPlacement {
            unit_type_id: unit_type_id("infantry_div"),
            owner_nation: major_nation("uk"),
            command_node_id: command_node_id("uk_theater_west"),
            hex: HexCoord::new(0, 1),
            strength_bps: 10_000,
            experience_bps: 0,
        },
    );
    assert_eq!(
        WorldState::from_scenario(max_suffix_bundle, 1)
            .expect_err("u64::MAX dynamic suffix must overflow")
            .code,
        SimErrorCode::IntegerOverflow
    );
}

/// Verifies pure `DiplomaticStatusView` predicates enforce pre-war neutrality, same-power
/// self-access, unspawned/capitulated gating, and parity with `WorldState` wrappers (`INV-2`, `G-2`).
#[test]
fn diplomatic_predicates_enforce_prewar_neutrality_and_fow_parity() {
    let state = fresh_world_state(100);

    // Build an independent DiplomaticStatusView mirroring the initial world state.
    let mut standalone_entries = BTreeMap::new();
    for nation in state.static_scenario().nation_table() {
        let status = state
            .nation_diplomatic_status(nation)
            .expect("WorldState implements DiplomaticStatusView for all declared nations");
        standalone_entries.insert(nation.clone(), status);
    }
    let standalone_view = StandaloneDiplomacyMap(standalone_entries);

    let predicate_cases: &[(&str, &str, NationId, bool, bool)] = &[
        // (label, actor_power, target_nation, expected_can_attack, expected_friendly_access)
        (
            "belligerent Allies vs belligerent Axis",
            "uk",
            major_nation("germany"),
            true,
            false,
        ),
        (
            "belligerent UK vs own self",
            "uk",
            major_nation("uk"),
            false,
            true,
        ),
        (
            "belligerent UK vs own aligned minor Canada",
            "uk",
            minor_nation("canada"),
            false,
            true,
        ),
        (
            "belligerent UK vs pre-war neutral ally USA",
            "uk",
            major_nation("usa"),
            false,
            false,
        ),
        (
            "pre-war neutral USA vs own self",
            "usa",
            major_nation("usa"),
            false,
            true,
        ),
        (
            "pre-war neutral USA vs belligerent enemy Germany",
            "usa",
            major_nation("germany"),
            false,
            false,
        ),
        (
            "pre-war neutral USA vs belligerent ally UK",
            "usa",
            major_nation("uk"),
            false,
            false,
        ),
        (
            "belligerent Germany vs unaligned neutral Norway",
            "germany",
            minor_nation("norway"),
            false,
            false,
        ),
        (
            "belligerent Germany vs unspawned Poland",
            "germany",
            minor_nation("poland"),
            false,
            false,
        ),
    ];

    for (case_label, actor_slug, target_nation, expected_attack, expected_access) in predicate_cases
    {
        let actor_power = major_power_id(actor_slug);
        assert_eq!(
            can_attack_or_raid(&standalone_view, &actor_power, target_nation)
                .expect("standalone attack check"),
            *expected_attack,
            "standalone can_attack_or_raid mismatch for `{case_label}`"
        );
        assert_eq!(
            state
                .can_attack_or_raid(&actor_power, target_nation)
                .expect("WorldState attack check"),
            *expected_attack,
            "WorldState can_attack_or_raid mismatch for `{case_label}`"
        );
        assert_eq!(
            can_share_friendly_access(&standalone_view, &actor_power, target_nation)
                .expect("standalone access check"),
            *expected_access,
            "standalone can_share_friendly_access mismatch for `{case_label}`"
        );
        assert_eq!(
            state
                .can_share_friendly_access(&actor_power, target_nation)
                .expect("WorldState access check"),
            *expected_access,
            "WorldState can_share_friendly_access mismatch for `{case_label}`"
        );
    }

    assert_eq!(
        state
            .can_attack_or_raid(&major_power_id("nonexistent"), &major_nation("germany"))
            .expect_err("unknown actor fails")
            .code,
        SimErrorCode::UnknownEntity
    );
    assert_eq!(
        state
            .can_share_friendly_access(&major_power_id("uk"), &major_nation("nonexistent"))
            .expect_err("unknown target fails")
            .code,
        SimErrorCode::UnknownEntity
    );
}

/// Verifies `set_nation_belligerent_true`, `capitulate_nation`, `set_minor_alignment`, and morale/
/// mobilization mutators enforce one-way transitions, coupled propagation, and zero mutation on error
/// (`INV-2`, `INV-3`, `G-2`).
#[test]
fn diplomacy_and_gauge_mutators_enforce_one_way_coupled_transitions_fail_closed() {
    let mut state = fresh_world_state(101);
    let initial_hash = state.compute_hash();

    // Unaligned and unspawned minors cannot enter war directly.
    for target in [minor_nation("norway"), minor_nation("poland")] {
        let error = state
            .set_nation_belligerent_true(&target)
            .expect_err("unaligned/unspawned minor cannot become belligerent");
        assert_eq!(error.code, SimErrorCode::InvalidStateTransition);
        assert_eq!(state.compute_hash(), initial_hash);
    }

    // Align Norway under pre-war neutral USA -> Norway starts non-belligerent; trying to make
    // Norway belligerent before USA fails with BelligerentRequired.
    state
        .align_or_spawn_minor_nation(&minor_nation_id("norway"), &major_power_id("usa"), None)
        .expect("align norway under usa");
    let before_usa_war_hash = state.compute_hash();
    let bell_error = state
        .set_nation_belligerent_true(&minor_nation("norway"))
        .expect_err("minor of non-belligerent power requires controller belligerency");
    assert_eq!(bell_error.code, SimErrorCode::BelligerentRequired);
    assert_eq!(state.compute_hash(), before_usa_war_hash);

    // USA entering war propagates belligerent == true atomically to aligned non-capitulated Norway.
    state
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("usa enters war");
    assert!(state.diplomacy_weather().major_powers[&major_power_id("usa")].belligerent);
    assert!(state.diplomacy_weather().minor_nations[&minor_nation_id("norway")].belligerent);
    assert!(
        state
            .can_share_friendly_access(&major_power_id("uk"), &major_nation("usa"))
            .expect("belligerent allies share access")
    );
    assert!(
        state
            .can_attack_or_raid(&major_power_id("usa"), &major_nation("germany"))
            .expect("belligerent usa can attack germany")
    );

    // Capitulation is strictly one-way and blocks subsequent war entry or combat predicates.
    state
        .capitulate_nation(&minor_nation("canada"))
        .expect("canada capitulates");
    let after_cap_hash = state.compute_hash();
    assert_eq!(
        state
            .capitulate_nation(&minor_nation("canada"))
            .expect_err("duplicate capitulation fails")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        state
            .set_nation_belligerent_true(&minor_nation("canada"))
            .expect_err("capitulated nation cannot enter war")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert!(
        !state
            .can_share_friendly_access(&major_power_id("uk"), &minor_nation("canada"))
            .expect("capitulated nation has no friendly access")
    );
    assert_eq!(state.compute_hash(), after_cap_hash);

    // Morale/mobilization bounds and unspawned rejection.
    assert_eq!(
        state
            .set_nation_morale_bps(&minor_nation("poland"), 5_000)
            .expect_err("unspawned minor rejects morale update")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        state
            .set_nation_mobilization_bps(&major_nation("uk"), BPS_SCALE + 1)
            .expect_err("bps above scale rejected")
            .code,
        SimErrorCode::OutOfBounds
    );
    assert_eq!(state.compute_hash(), after_cap_hash);

    // Fresh state to verify set_minor_alignment normalization of bps == 0 to None.
    let mut align_state = fresh_world_state(102);
    align_state
        .set_minor_alignment(
            &minor_nation_id("norway"),
            Some(InitialAlignment {
                side: PlayableSide::Axis,
                bps: 0,
            }),
        )
        .expect("zero alignment normalizes to None");
    assert_eq!(
        align_state.diplomacy_weather().minor_nations[&minor_nation_id("norway")].alignment,
        None
    );
}

/// Verifies `advance_turn`, `refresh_power_turn_readiness`, `set_victor`, and deterministic
/// `allocate_*_id` collision skipping and overflow protection (`INV-2`, `INV-3`, `G-2`).
#[test]
fn turn_lifecycle_readiness_victory_and_id_allocators_fail_closed() {
    let mut state = fresh_world_state(103);

    // Mark German armor acted and depleted, then refresh readiness -> restores tech-adjusted MP (5).
    state
        .set_ground_unit_mp_and_acted(&unit_id("ger_arm_1"), 0, true)
        .expect("deplete german armor");
    state
        .set_task_force_mp_and_acted(&task_force_id("ger_tf_1"), 0, true)
        .expect("deplete german tf");
    state
        .refresh_power_turn_readiness(&major_power_id("germany"))
        .expect("refresh germany readiness");
    let german_armor = &state.entities().ground_units[&unit_id("ger_arm_1")];
    assert_eq!(german_armor.movement_points_remaining, 5);
    assert!(!german_armor.has_acted);
    let german_tf = &state.entities().task_forces[&task_force_id("ger_tf_1")];
    assert_eq!(german_tf.movement_points_remaining, 6);
    assert!(!german_tf.has_acted);

    // Invalid turn jump (+2) and wrong-side power fail closed.
    let before_turn_hash = state.compute_hash();
    assert_eq!(
        state
            .advance_turn(3, PlayableSide::Axis, major_power_id("germany"))
            .expect_err("turn jump by +2 rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        state
            .advance_turn(1, PlayableSide::Axis, major_power_id("uk"))
            .expect_err("wrong-side active_power rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(state.compute_hash(), before_turn_hash);

    // Valid turn transitions within same turn (next power) and next turn (+1).
    state
        .advance_turn(1, PlayableSide::Axis, major_power_id("germany"))
        .expect("switch to germany on turn 1");
    assert_eq!(state.active_side(), PlayableSide::Axis);
    assert_eq!(state.active_power(), &major_power_id("germany"));
    state
        .advance_turn(2, PlayableSide::Allies, major_power_id("uk"))
        .expect("advance to turn 2");
    assert_eq!(state.turn_meta().turn, 2);

    // Deterministic sequential dynamic ID allocation across all four entity types.
    assert_eq!(
        state.allocate_unit_id().expect("alloc unit"),
        UnitId::new("dyn_u_1").expect("valid")
    );
    assert_eq!(
        state.allocate_ship_id().expect("alloc ship"),
        ShipId::new("dyn_s_2").expect("valid")
    );
    assert_eq!(
        state.allocate_task_force_id().expect("alloc tf"),
        TaskForceId::new("dyn_tf_3").expect("valid")
    );
    assert_eq!(
        state.allocate_air_wing_id().expect("alloc air"),
        AirWingId::new("dyn_aw_4").expect("valid")
    );

    // Victory is one-way and locks out further turn advances.
    state
        .set_victor(PlayableSide::Allies)
        .expect("trigger victory");
    let victor_hash = state.compute_hash();
    assert_eq!(
        state
            .set_victor(PlayableSide::Axis)
            .expect_err("second set_victor rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        state
            .advance_turn(3, PlayableSide::Allies, major_power_id("uk"))
            .expect_err("advance_turn rejected after victory")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(state.compute_hash(), victor_hash);
    let _ = (ship_id("uk_dd_1"), side_id("allies"));
}
