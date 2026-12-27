#![cfg(not(target_arch = "wasm32"))]

//! Scenario initialization defaults, pre-war neutrality `DiplomaticStatusView` predicates,
//! coupled one-way belligerency/capitulation/victory transitions, turn lifecycle, readiness
//! refresh, and monotonic entity ID allocation tests (`INV-2`, `INV-3`, `G-2`).

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{
    fresh_world_state, hex_id_6x4, major_nation, minimal_canonical_bundle, minor_nation, slug,
};
use scenario_schema::GroundUnitPlacement;
use sim_core::{
    AirWingId, BPS_SCALE, CombatSupportInput, DiplomaticStatusView, HexCoord, InitialAlignment,
    MajorPowerId, NationDiplomaticStatus, NationId, PlayableSide, ShipId, SimErrorCode,
    StaticScenario, TaskForceId, UnitId, WorldState, can_attack_or_raid, can_share_friendly_access,
};

/// Minimal read-only [`DiplomaticStatusView`] double verifying `FowView`-safe pure predicates
/// operate strictly without `&WorldState`.
struct StandaloneDiplomacyMap(BTreeMap<NationId, NationDiplomaticStatus>);

impl DiplomaticStatusView for StandaloneDiplomacyMap {
    fn nation_diplomatic_status(&self, nation: &NationId) -> Option<NationDiplomaticStatus> {
        self.0.get(nation).cloned()
    }
}

/// Verifies `from_scenario` and `from_static_scenario` seed Turn-1 defaults, `initial_tech_tiers`,
/// `starts_developed` mines, and `dyn_*_<u64>` Turn-0 suffix scanning identically (`INV-1`, `INV-2`).
#[test]
fn from_scenario_and_from_static_scenario_seed_turn_one_defaults_and_entity_seq() {
    let mut bundle = minimal_canonical_bundle();
    bundle.oob.ground_units.insert(
        slug("dyn_u_41"),
        GroundUnitPlacement {
            unit_type_id: slug("infantry_div"),
            owner_nation: major_nation("uk"),
            command_node_id: slug("uk_theater_west"),
            hex: HexCoord::new(0, 1),
            strength_bps: BPS_SCALE,
            experience_bps: 0,
        },
    );

    let from_scenario_state =
        WorldState::from_scenario(bundle.clone(), 777).expect("initialize via from_scenario");
    let static_scenario = StaticScenario::from_bundle(bundle).expect("build StaticScenario");
    let from_static_state =
        WorldState::from_static_scenario(static_scenario, 777).expect("initialize via static");
    assert_eq!(
        from_scenario_state.compute_hash(),
        from_static_state.compute_hash()
    );

    assert_eq!(from_scenario_state.turn_meta().turn, 1);
    assert_eq!(from_scenario_state.active_side(), PlayableSide::Allies);
    assert_eq!(
        from_scenario_state.active_power(),
        &slug::<MajorPowerId>("uk")
    );
    assert_eq!(from_scenario_state.turn_meta().action_seq, 0);
    assert_eq!(from_scenario_state.turn_meta().next_entity_seq, 42);
    assert_eq!(from_scenario_state.turn_meta().victor, None);
    assert_eq!(from_scenario_state.turn_meta().combat_support, None);

    // Deposit starts_developed flags propagate cleanly to HexDynamicState.
    assert!(
        from_scenario_state
            .hex_dynamic(hex_id_6x4(0, 2))
            .expect("deposit hex")
            .mine_developed
    );
    assert!(
        !from_scenario_state
            .hex_dynamic(hex_id_6x4(5, 2))
            .expect("undeveloped deposit hex")
            .mine_developed
    );
    assert!(
        !from_scenario_state
            .hex_dynamic(hex_id_6x4(1, 1))
            .expect("non-deposit hex")
            .mine_developed
    );

    // Germany starts at armor tier 1 -> germany_armor_1 gets refit_tier 1 and MP 4 + 1 = 5.
    let german_armor = &from_scenario_state.entities().ground_units["germany_armor_1"];
    assert_eq!(german_armor.refit_tier, 1);
    assert_eq!(german_armor.movement_points_remaining, 5);
    assert!(!german_armor.has_acted);

    // Poland is spawnable_midgame -> spawned == false; Norway is on-map -> spawned == true.
    assert!(!from_scenario_state.diplomacy_weather().minor_nations["poland"].spawned);
    assert!(from_scenario_state.diplomacy_weather().minor_nations["norway"].spawned);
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
    max_suffix_bundle.oob.ground_units.insert(
        slug(&format!("dyn_u_{}", u64::MAX)),
        GroundUnitPlacement {
            unit_type_id: slug("infantry_div"),
            owner_nation: major_nation("uk"),
            command_node_id: slug("uk_theater_west"),
            hex: HexCoord::new(0, 1),
            strength_bps: BPS_SCALE,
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

/// Verifies pure `DiplomaticStatusView` predicates enforce precedence order (unknown -> unspawned/
/// capitulated -> same-power self-access -> pair-wise belligerency) and match across standalone
/// view, `DiplomacyWeatherState`, and `WorldState` (`INV-2`, `G-2`).
#[test]
fn diplomatic_predicates_enforce_prewar_neutrality_precedence_and_view_parity() {
    let mut state = fresh_world_state(100);
    // Align Norway under pre-war neutral USA so USA has a non-belligerent controlled minor.
    state
        .align_or_spawn_minor_nation(&slug("norway"), &slug("usa"), None)
        .expect("align norway under non-belligerent usa");

    let mut standalone_entries = BTreeMap::new();
    for nation in state.static_scenario().nation_table() {
        let status = state
            .nation_diplomatic_status(nation)
            .expect("WorldState implements DiplomaticStatusView");
        assert_eq!(
            state.diplomacy_weather().nation_diplomatic_status(nation),
            Some(status.clone()),
            "DiplomacyWeatherState must match WorldState DiplomaticStatusView"
        );
        standalone_entries.insert(nation.clone(), status);
    }
    let standalone_view = StandaloneDiplomacyMap(standalone_entries);

    let predicate_cases: &[(&str, &str, NationId, bool, bool)] = &[
        (
            "belligerent Allies vs belligerent Axis",
            "uk",
            major_nation("germany"),
            true,
            false,
        ),
        (
            "belligerent Germany vs opposing aligned minor Canada",
            "germany",
            minor_nation("canada"),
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
            "pre-war neutral USA vs own aligned minor Norway",
            "usa",
            minor_nation("norway"),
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
            "belligerent Germany vs unspawned Poland",
            "germany",
            minor_nation("poland"),
            false,
            false,
        ),
    ];

    for (case_label, actor_slug, target_nation, expected_attack, expected_access) in predicate_cases
    {
        let actor_power: MajorPowerId = slug(actor_slug);
        assert_eq!(
            can_attack_or_raid(&standalone_view, &actor_power, target_nation)
                .expect("standalone attack"),
            *expected_attack,
            "standalone can_attack_or_raid mismatch for `{case_label}`"
        );
        assert_eq!(
            can_attack_or_raid(state.diplomacy_weather(), &actor_power, target_nation)
                .expect("diplomacy state attack"),
            *expected_attack,
            "DiplomacyWeatherState can_attack_or_raid mismatch for `{case_label}`"
        );
        assert_eq!(
            state
                .can_attack_or_raid(&actor_power, target_nation)
                .expect("WorldState attack"),
            *expected_attack,
            "WorldState can_attack_or_raid mismatch for `{case_label}`"
        );
        assert_eq!(
            can_share_friendly_access(&standalone_view, &actor_power, target_nation)
                .expect("standalone access"),
            *expected_access,
            "standalone can_share_friendly_access mismatch for `{case_label}`"
        );
        assert_eq!(
            can_share_friendly_access(state.diplomacy_weather(), &actor_power, target_nation)
                .expect("diplomacy state access"),
            *expected_access,
            "DiplomacyWeatherState can_share_friendly_access mismatch for `{case_label}`"
        );
        assert_eq!(
            state
                .can_share_friendly_access(&actor_power, target_nation)
                .expect("WorldState access"),
            *expected_access,
            "WorldState can_share_friendly_access mismatch for `{case_label}`"
        );
    }

    // Precedence step 2 precedes step 3: capitulated actor returns false even for self-access,
    // and capitulated target returns false for can_attack_or_raid.
    state
        .capitulate_nation(&major_nation("uk"))
        .expect("capitulate uk");
    assert!(
        !state
            .can_share_friendly_access(&slug("uk"), &major_nation("uk"))
            .expect("capitulated actor self-access must be false")
    );
    assert!(
        !state
            .can_attack_or_raid(&slug("germany"), &major_nation("uk"))
            .expect("attacking capitulated target must be false")
    );

    assert_eq!(
        state
            .can_attack_or_raid(&slug("nonexistent"), &major_nation("germany"))
            .expect_err("unknown actor fails")
            .code,
        SimErrorCode::UnknownEntity
    );
    assert_eq!(
        state
            .can_share_friendly_access(&slug("uk"), &major_nation("nonexistent"))
            .expect_err("unknown target fails")
            .code,
        SimErrorCode::UnknownEntity
    );
}

/// Verifies `set_nation_belligerent_true` enforces one-way transitions, propagates to aligned
/// non-capitulated minors, skips aligned capitulated minors, and fails closed (`INV-2`, `INV-3`).
#[test]
fn belligerency_propagation_skips_capitulated_minors_and_fails_closed() {
    let mut state = fresh_world_state(101);
    let initial_hash = state.compute_hash();

    for target in [minor_nation("norway"), minor_nation("poland")] {
        assert_eq!(
            state
                .set_nation_belligerent_true(&target)
                .expect_err("unaligned or unspawned minor cannot enter war")
                .code,
            SimErrorCode::InvalidStateTransition
        );
        assert_eq!(state.compute_hash(), initial_hash);
    }

    // Align Norway (active) and spawn Poland (then capitulate Poland) both under non-belligerent USA.
    state
        .align_or_spawn_minor_nation(&slug("norway"), &slug("usa"), None)
        .expect("align norway under usa");
    state
        .align_or_spawn_minor_nation(&slug("poland"), &slug("usa"), None)
        .expect("spawn poland under usa");
    state
        .capitulate_nation(&minor_nation("poland"))
        .expect("capitulate poland while non-belligerent");

    let before_usa_war_hash = state.compute_hash();
    let belligerency_error = state
        .set_nation_belligerent_true(&minor_nation("norway"))
        .expect_err("minor of non-belligerent controller fails with BelligerentRequired");
    assert_eq!(belligerency_error.code, SimErrorCode::BelligerentRequired);
    assert_eq!(state.compute_hash(), before_usa_war_hash);

    // USA enters war: propagates belligerent == true to active Norway while skipping capitulated Poland.
    state
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("usa enters war");
    assert!(state.diplomacy_weather().major_powers["usa"].belligerent);
    assert!(state.diplomacy_weather().minor_nations["norway"].belligerent);
    assert!(
        !state.diplomacy_weather().minor_nations["poland"].belligerent,
        "capitulated aligned minor must stay non-belligerent on controller war entry"
    );
    assert!(
        state
            .can_share_friendly_access(&slug("uk"), &major_nation("usa"))
            .expect("belligerent allies share access")
    );
    assert!(
        state
            .can_attack_or_raid(&slug("usa"), &major_nation("germany"))
            .expect("belligerent usa can attack germany")
    );
}

/// Verifies `capitulate_nation`, `set_nation_morale_bps`, `set_nation_mobilization_bps`, and
/// `set_minor_alignment` assert positive post-state updates and fail closed on illegal bounds (`INV-3`).
#[test]
fn capitulation_gauges_and_minor_alignment_enforce_positive_updates_and_bounds() {
    let mut state = fresh_world_state(102);

    // Positive updates on morale and mobilization.
    state
        .set_nation_morale_bps(&major_nation("uk"), 6_400)
        .expect("update uk morale");
    state
        .set_nation_mobilization_bps(&major_nation("uk"), 7_800)
        .expect("update uk mobilization");
    assert_eq!(
        state.diplomacy_weather().major_powers["uk"].morale_bps,
        6_400
    );
    assert_eq!(
        state.diplomacy_weather().major_powers["uk"].mobilization_bps,
        7_800
    );

    // Positive and zero-normalized minor alignment updates.
    state
        .set_minor_alignment(
            &slug("norway"),
            Some(InitialAlignment {
                side: PlayableSide::Axis,
                bps: 4_200,
            }),
        )
        .expect("update norway alignment");
    assert_eq!(
        state.diplomacy_weather().minor_nations["norway"].alignment,
        Some(InitialAlignment {
            side: PlayableSide::Axis,
            bps: 4_200,
        })
    );
    state
        .set_minor_alignment(
            &slug("norway"),
            Some(InitialAlignment {
                side: PlayableSide::Axis,
                bps: 0,
            }),
        )
        .expect("zero alignment normalizes to None");
    assert_eq!(
        state.diplomacy_weather().minor_nations["norway"].alignment,
        None
    );

    // Capitulation is one-way and blocks subsequent war entry or repeat capitulation.
    state
        .capitulate_nation(&minor_nation("canada"))
        .expect("capitulate canada");
    let after_capitulation_hash = state.compute_hash();
    assert_eq!(
        state
            .capitulate_nation(&minor_nation("canada"))
            .expect_err("duplicate capitulation rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        state
            .set_nation_belligerent_true(&minor_nation("canada"))
            .expect_err("capitulated nation cannot become belligerent")
            .code,
        SimErrorCode::InvalidStateTransition
    );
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
    assert_eq!(
        state
            .set_minor_alignment(
                &slug("canada"),
                Some(InitialAlignment {
                    side: PlayableSide::Allies,
                    bps: 500,
                }),
            )
            .expect_err("aligned minor rejects alignment lean")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        state
            .set_minor_alignment(
                &slug("poland"),
                Some(InitialAlignment {
                    side: PlayableSide::Allies,
                    bps: 500,
                }),
            )
            .expect_err("spawnable_midgame minor rejects alignment lean")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(state.compute_hash(), after_capitulation_hash);
}

/// Verifies `advance_turn`, `refresh_power_turn_readiness`, and `set_victor` enforce turn bounds,
/// `combat_support` clearing, readiness isolation across powers, and `u32::MAX` overflow (`INV-2`, `INV-3`).
#[test]
fn turn_lifecycle_readiness_and_victory_enforce_transitions_and_isolation() {
    let mut state = fresh_world_state(103);

    // Deplete German ground/TF/air and UK/Canada ground units, verify depleted state, then refresh Germany only.
    state
        .set_ground_unit_mp_and_acted(&slug("germany_armor_1"), 0, true)
        .expect("deplete german armor");
    state
        .set_task_force_mp_and_acted(&slug("germany_task_force_1"), 0, true)
        .expect("deplete german task force");
    state
        .set_air_wing_directive(&slug("germany_air_wing_1"), None, true)
        .expect("mark german air wing acted");
    state
        .set_ground_unit_mp_and_acted(&slug("canada_infantry_1"), 0, true)
        .expect("deplete canadian unit");
    state
        .set_ground_unit_mp_and_acted(&slug("uk_infantry_1"), 0, true)
        .expect("deplete uk unit");

    for unit_slug in ["germany_armor_1", "canada_infantry_1", "uk_infantry_1"] {
        let depleted_unit = &state.entities().ground_units[unit_slug];
        assert_eq!(depleted_unit.movement_points_remaining, 0);
        assert!(depleted_unit.has_acted);
    }
    let depleted_task_force = &state.entities().task_forces["germany_task_force_1"];
    assert_eq!(depleted_task_force.movement_points_remaining, 0);
    assert!(depleted_task_force.has_acted);
    assert!(state.entities().air_wings["germany_air_wing_1"].has_acted);
    assert_eq!(
        state
            .set_ground_unit_mp_and_acted(&slug("unknown_unit"), 0, true)
            .expect_err("unknown ground unit rejected")
            .code,
        SimErrorCode::UnknownEntity
    );
    assert_eq!(
        state
            .set_task_force_mp_and_acted(&slug("unknown_task_force"), 0, true)
            .expect_err("unknown task force rejected")
            .code,
        SimErrorCode::UnknownEntity
    );

    state
        .refresh_power_turn_readiness(&slug("germany"))
        .expect("refresh germany readiness");
    let german_armor = &state.entities().ground_units["germany_armor_1"];
    assert_eq!(german_armor.movement_points_remaining, 5);
    assert!(!german_armor.has_acted);
    let german_task_force = &state.entities().task_forces["germany_task_force_1"];
    assert_eq!(german_task_force.movement_points_remaining, 6);
    assert!(!german_task_force.has_acted);
    assert!(!state.entities().air_wings["germany_air_wing_1"].has_acted);
    // UK and Canadian units remain untouched by Germany's readiness refresh.
    assert!(state.entities().ground_units["uk_infantry_1"].has_acted);
    assert!(state.entities().ground_units["canada_infantry_1"].has_acted);

    // Refreshing UK also restores UK-controlled aligned minor Canada.
    state
        .refresh_power_turn_readiness(&slug("uk"))
        .expect("refresh uk readiness");
    assert!(!state.entities().ground_units["canada_infantry_1"].has_acted);
    assert_eq!(
        state.entities().ground_units["canada_infantry_1"].movement_points_remaining,
        3
    );

    // Attach combat_support, verify invalid turn jumps fail closed, then valid advance clears support.
    state
        .set_combat_support(CombatSupportInput {
            target_hex: hex_id_6x4(4, 1),
            attacker_side: PlayableSide::Allies,
            cas_attack_bonus_bps: 200,
            cas_defense_penalty_bps: 100,
            shore_bombardment_attack_bonus_bps: 0,
            shore_bombardment_defense_penalty_bps: 0,
            supporting_air_wings: BTreeSet::from([slug("uk_air_wing_1")]),
            supporting_task_forces: BTreeSet::new(),
        })
        .expect("attach combat support");
    let before_turn_hash = state.compute_hash();
    assert_eq!(
        state
            .advance_turn(3, PlayableSide::Axis, slug("germany"))
            .expect_err("turn jump by +2 rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    let wrong_side_error = state
        .advance_turn(1, PlayableSide::Axis, slug("uk"))
        .expect_err("wrong-side active_power rejected");
    assert!(matches!(
        wrong_side_error.code,
        SimErrorCode::InvalidStateTransition | SimErrorCode::ImmutableSideViolation
    ));
    assert_eq!(state.compute_hash(), before_turn_hash);

    state
        .advance_turn(2, PlayableSide::Axis, slug("germany"))
        .expect("advance to turn 2 clears combat_support");
    assert_eq!(state.turn_meta().turn, 2);
    assert_eq!(state.turn_meta().combat_support, None);
    assert_eq!(
        state
            .advance_turn(1, PlayableSide::Allies, slug("uk"))
            .expect_err("backward turn rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );

    // Capitulated power rejected as next_active_power.
    state
        .capitulate_nation(&major_nation("usa"))
        .expect("capitulate usa");
    assert_eq!(
        state
            .advance_turn(2, PlayableSide::Allies, slug("usa"))
            .expect_err("capitulated next_active_power rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );

    // Same-turn handoff at u32::MAX succeeds, whereas attempting to advance past u32::MAX fails closed.
    let mut max_turn_checkpoint = state.to_dynamic_state();
    max_turn_checkpoint.turn_meta.turn = u32::MAX;
    let mut max_turn_state =
        WorldState::from_checkpoint(state.static_scenario().clone(), max_turn_checkpoint)
            .expect("load u32::MAX turn checkpoint");
    max_turn_state
        .advance_turn(u32::MAX, PlayableSide::Allies, slug("uk"))
        .expect("same-turn handoff at u32::MAX succeeds");
    let max_turn_error = max_turn_state
        .advance_turn(0, PlayableSide::Axis, slug("germany"))
        .expect_err("advancing past u32::MAX fails closed");
    assert!(matches!(
        max_turn_error.code,
        SimErrorCode::IntegerOverflow | SimErrorCode::InvalidStateTransition
    ));

    // Victory is one-way and blocks subsequent advance_turn.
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
            .advance_turn(3, PlayableSide::Allies, slug("uk"))
            .expect_err("advance_turn rejected after victory")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(state.compute_hash(), victor_hash);
}

/// Verifies `allocate_{unit,ship,task_force,air_wing}_id` skip occupied IDs (including ships
/// inside `task_forces[*].ships`) and fail closed with unchanged `next_entity_seq` and `action_seq`
/// on `u64::MAX` exhaustion (`INV-1`, `INV-3`).
#[test]
fn id_allocators_and_action_seq_skip_collisions_and_guard_u64_max_overflow() {
    let mut state = fresh_world_state(104);

    // Seed a port ship with dyn_s_2 and a task force ship with dyn_s_3 via checkpoint so
    // allocate_ship_id must skip both namespaces.
    let mut checkpoint = state.to_dynamic_state();
    let base_ship = checkpoint.entities.port_ships["uk_destroyer_1"].clone();
    checkpoint
        .entities
        .port_ships
        .insert(slug("dyn_s_2"), base_ship);
    let task_force_ship =
        checkpoint.entities.task_forces["germany_task_force_1"].ships["germany_destroyer_1"]
            .clone();
    checkpoint
        .entities
        .task_forces
        .get_mut("germany_task_force_1")
        .expect("german task force exists")
        .ships
        .insert(slug("dyn_s_3"), task_force_ship);
    state = WorldState::from_checkpoint(state.static_scenario().clone(), checkpoint)
        .expect("restore collision-seeded checkpoint");

    assert_eq!(
        state.allocate_unit_id().expect("alloc unit"),
        UnitId::new("dyn_u_1").expect("valid")
    );
    assert_eq!(
        state
            .allocate_ship_id()
            .expect("alloc ship skips dyn_s_2 and dyn_s_3"),
        ShipId::new("dyn_s_4").expect("valid")
    );
    assert_eq!(
        state.allocate_task_force_id().expect("alloc task force"),
        TaskForceId::new("dyn_tf_5").expect("valid")
    );
    assert_eq!(
        state.allocate_air_wing_id().expect("alloc air wing"),
        AirWingId::new("dyn_aw_6").expect("valid")
    );

    // Exhaust u64::MAX on both action_seq and next_entity_seq and verify zero mutation on overflow.
    let mut max_checkpoint = state.to_dynamic_state();
    max_checkpoint.turn_meta.action_seq = u64::MAX;
    max_checkpoint.turn_meta.next_entity_seq = u64::MAX;
    let existing_unit = max_checkpoint.entities.ground_units["uk_infantry_1"].clone();
    max_checkpoint.entities.ground_units.insert(
        slug(&format!("dyn_u_{}", u64::MAX)),
        sim_core::GroundUnitState {
            location: sim_core::GroundUnitLocation::LandHex {
                hex: hex_id_6x4(0, 1),
            },
            ..existing_unit
        },
    );
    let mut max_state =
        WorldState::from_checkpoint(state.static_scenario().clone(), max_checkpoint)
            .expect("restore u64::MAX checkpoint");
    let before_overflow_hash = max_state.compute_hash();

    assert_eq!(
        max_state
            .advance_action_seq()
            .expect_err("action_seq u64::MAX overflows")
            .code,
        SimErrorCode::IntegerOverflow
    );
    assert_eq!(
        max_state
            .allocate_unit_id()
            .expect_err("occupied u64::MAX unit allocator overflows")
            .code,
        SimErrorCode::IntegerOverflow
    );
    assert_eq!(max_state.turn_meta().action_seq, u64::MAX);
    assert_eq!(max_state.turn_meta().next_entity_seq, u64::MAX);
    assert_eq!(max_state.compute_hash(), before_overflow_hash);
}
