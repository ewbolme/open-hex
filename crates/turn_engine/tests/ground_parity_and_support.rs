//! Multi-turn land-only `WorldStateHash` parity between `TurnEngine` and `GroundSliceEngine`,
//! deliberate `AttackHex` CAS/shore-bombardment combat support wrapping and report ordering,
//! pre-checked invalid `AttackHex` rejection, unconditional `combat_support` clearing,
//! `SurpriseEncounter` support isolation, and `AmphibiousAssault` single-support resolution
//! (`G-3`, `G-4`, `INV-1`, `INV-6`).

mod common;

use std::collections::BTreeSet;

use common::{
    insert_task_force_via_checkpoint, land_only_parity_bundle, major_nation,
    pin_autumn_weather_clear, sandbox_bundle, sandbox_hex_id, sandbox_world, slug, spawn_air_wing,
    spawn_land_unit, with_checkpoint_override,
};
use fog_of_war::{ApplyActionError, CombatDomain, FowErrorCode, SimulationEngine};
use ground_and_supply::GroundSliceEngine;
use scenario_schema::CanonicalHexOverride;
use sim_core::{
    ActiveAirDirectiveKind, AirDirectiveKind, CombatSupportInput, CommandableEntityRef,
    GroundAction, HexCoord, HexDir, NavalAirAction, PlayableSide, TurnAction, WeatherState,
    WorldState,
};
use turn_engine::TurnEngine;

/// Executes `action` on both `turn_engine` and `ground_engine` and asserts bit-identical hashes.
fn apply_and_assert_parity(
    turn_engine: &mut TurnEngine,
    ground_engine: &mut GroundSliceEngine,
    action: &TurnAction,
    step_label: &str,
) {
    let _ = turn_engine.apply_action(action).expect(step_label);
    let _ = ground_engine.apply_action(action).expect(step_label);
    assert_eq!(
        turn_engine.state_hash(),
        ground_engine.state_hash(),
        "WorldStateHash diverged after {step_label}"
    );
}

/// Ends the active turn on both engines and asserts bit-identical cursor and state hashes.
fn end_turn_and_assert_parity(
    turn_engine: &mut TurnEngine,
    ground_engine: &mut GroundSliceEngine,
    step_label: &str,
) {
    let turn_result = turn_engine.end_turn().expect(step_label);
    let ground_result = ground_engine.end_turn().expect(step_label);
    assert_eq!(
        turn_result.next_turn, ground_result.next_turn,
        "{step_label}"
    );
    assert_eq!(
        turn_result.next_active_power, ground_result.next_active_power,
        "{step_label}"
    );
    assert_eq!(
        turn_result.transient_reveals_cleared, ground_result.transient_reveals_cleared,
        "{step_label}"
    );
    assert_eq!(
        turn_engine.state_hash(),
        ground_engine.state_hash(),
        "WorldStateHash diverged after {step_label}"
    );
}

/// Verifies multi-turn land-only `WorldStateHash` parity between `TurnEngine` and
/// `GroundSliceEngine` across initialization, Stage 2 reassignment, live ground actions,
/// side-half transient-reveal clears, and round rollovers (`G-4`, `INV-1`).
#[test]
fn turn_engine_matches_ground_slice_engine_across_multi_turn_land_playthrough() {
    let mut bundle = land_only_parity_bundle();
    bundle
        .weather
        .zones
        .get_mut("temperate")
        .expect("temperate zone")
        .initial_weather = WeatherState::MudRain;

    let mut initial_world = WorldState::from_scenario(bundle, 201).expect("init parity world");
    initial_world
        .apply_transient_reveals(&slug("allies"), &[sandbox_hex_id(10, 3)])
        .expect("seed Allies transient reveal");

    let mut turn_engine = TurnEngine::new(initial_world.clone()).expect("init TurnEngine");
    let mut ground_engine = GroundSliceEngine::new(initial_world).expect("init GroundSliceEngine");
    assert_eq!(
        turn_engine.state_hash(),
        ground_engine.state_hash(),
        "Turn-1 init hash parity"
    );

    turn_engine.begin_stage2().expect("TurnEngine Stage 2");
    ground_engine
        .begin_stage2()
        .expect("GroundSliceEngine Stage 2");
    apply_and_assert_parity(
        &mut turn_engine,
        &mut ground_engine,
        &TurnAction::Ground {
            action: GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: slug("canada_infantry_1"),
                },
                new_command_node_id: slug("uk_theater_reserve"),
            },
        },
        "stage2_reassign",
    );
    let _ = turn_engine
        .finish_stage2()
        .expect("TurnEngine finish Stage 2");
    let _ = ground_engine
        .finish_stage2()
        .expect("GroundSliceEngine finish Stage 2");

    apply_and_assert_parity(
        &mut turn_engine,
        &mut ground_engine,
        &TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(3, 1)],
            },
        },
        "uk_move_unit",
    );
    apply_and_assert_parity(
        &mut turn_engine,
        &mut ground_engine,
        &TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: slug("canada_infantry_1"),
            },
        },
        "canada_entrench",
    );
    apply_and_assert_parity(
        &mut turn_engine,
        &mut ground_engine,
        &TurnAction::Ground {
            action: GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(2, 1),
            },
        },
        "uk_move_field_hq",
    );

    // Same-side UK -> USA preserves Allies transient reveal; USA -> Germany clears it.
    end_turn_and_assert_parity(&mut turn_engine, &mut ground_engine, "turn_1_uk_to_usa");
    end_turn_and_assert_parity(
        &mut turn_engine,
        &mut ground_engine,
        "turn_1_usa_to_germany",
    );

    apply_and_assert_parity(
        &mut turn_engine,
        &mut ground_engine,
        &TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("germany_infantry_1"),
                path: vec![HexCoord::new(8, 1)],
            },
        },
        "germany_move_unit",
    );

    // Round 1 -> Round 2 rollover rolls weather and refreshes UK readiness identically.
    end_turn_and_assert_parity(
        &mut turn_engine,
        &mut ground_engine,
        "round_1_rollover_to_turn_2_uk",
    );
    apply_and_assert_parity(
        &mut turn_engine,
        &mut ground_engine,
        &TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(4, 1)],
            },
        },
        "turn_2_uk_advance",
    );
}

/// Builds a Channel-front `WorldState` with a UK attacker at `(6, 4)`, a German defender at
/// `(7, 4)`, a UK CAS wing at `(5, 4)`, a German Air Superiority interceptor at `(8, 4)`, and a
/// UK surface Task Force at `(6, 5)` for shore bombardment.
fn build_supported_attack_world(match_seed: u64) -> WorldState {
    let mut world = sandbox_world(match_seed);
    world
        .set_hex_owner(sandbox_hex_id(6, 4), Some(major_nation("uk")))
        .expect("uk owns (6, 4)");
    world
        .set_hex_owner(sandbox_hex_id(7, 4), Some(major_nation("germany")))
        .expect("germany owns (7, 4)");
    spawn_land_unit(
        &mut world,
        "uk_assault_infantry",
        "infantry_div",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(6, 4),
    );
    spawn_land_unit(
        &mut world,
        "germany_coastal_defender",
        "infantry_div",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(7, 4),
    );
    spawn_air_wing(
        &mut world,
        "uk_cas_wing",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(5, 4),
        Some((
            ActiveAirDirectiveKind::CloseAirSupport,
            HexCoord::new(7, 4),
            1,
        )),
    );
    spawn_air_wing(
        &mut world,
        "germany_interceptor_wing",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(8, 4),
        Some((
            ActiveAirDirectiveKind::AirSuperiority,
            HexCoord::new(7, 4),
            1,
        )),
    );
    insert_task_force_via_checkpoint(
        &world,
        "uk_bombardment_task_force",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(6, 5),
        &[("uk_cruiser_1", "destroyer", major_nation("uk"))],
        None,
    )
}

/// Builds a pinned-`Clear` Autumn `WorldState` seeded for a supported `AmphibiousAssault` on
/// German port `(7, 5)` with UK marines, landing Task Force, UK CAS wing, and German interceptor.
fn build_amphibious_assault_world(match_seed: u64) -> WorldState {
    let mut bundle = sandbox_bundle();
    pin_autumn_weather_clear(&mut bundle);
    let mut world = WorldState::from_scenario(bundle, match_seed).expect("amphibious world");
    spawn_land_unit(
        &mut world,
        "uk_marines",
        "infantry_div",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(5, 5),
    );
    spawn_land_unit(
        &mut world,
        "germany_port_garrison",
        "infantry_div",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(7, 5),
    );
    spawn_air_wing(
        &mut world,
        "uk_amphib_cas",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(5, 4),
        Some((
            ActiveAirDirectiveKind::CloseAirSupport,
            HexCoord::new(7, 5),
            1,
        )),
    );
    spawn_air_wing(
        &mut world,
        "germany_amphib_interceptor",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(8, 4),
        Some((
            ActiveAirDirectiveKind::AirSuperiority,
            HexCoord::new(7, 5),
            1,
        )),
    );
    insert_task_force_via_checkpoint(
        &world,
        "uk_landing_task_force",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(6, 5),
        &[
            ("uk_escort_destroyer", "destroyer", major_nation("uk")),
            ("uk_landing_transport", "transport", major_nation("uk")),
        ],
        None,
    )
}

/// Verifies deliberate `AttackHex` resolves CAS and shore bombardment before ground combat, emits
/// the air-support report before the ground report, and unconditionally clears `combat_support`
/// afterward (`G-3`, `INV-6`).
#[test]
fn deliberate_attack_hex_orders_support_before_combat_and_clears_combat_support() {
    let world = build_supported_attack_world(202);
    let mut engine = TurnEngine::new(world).expect("init TurnEngine");

    let action_result = engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::AttackHex {
                attacker_id: slug("uk_assault_infantry"),
                target_hex: HexCoord::new(7, 4),
            },
        })
        .expect("supported AttackHex must succeed");

    assert_eq!(
        action_result.combat_reports.len(),
        2,
        "CAS interception and ground combat must emit two ordered reports"
    );
    assert_eq!(
        action_result.combat_reports[0].domain,
        CombatDomain::Air,
        "support combat report must precede ground combat report"
    );
    assert_eq!(action_result.combat_reports[1].domain, CombatDomain::Ground);
    assert!(action_result.combat_reports[1].cas_applied);
    assert!(action_result.combat_reports[1].shore_bombardment_applied);
    assert!(
        engine
            .world()
            .expect("unpoisoned world")
            .turn_meta()
            .combat_support
            .is_none(),
        "combat_support must be cleared unconditionally after AttackHex"
    );
}

/// Verifies a validator-rejected `AttackHex` returns `ApplyActionError::Validation` with zero
/// world mutation, zero CAS losses, and `!is_poisoned()` (`G-3`, `G-7`, `INV-3`, `INV-6`).
#[test]
fn validator_rejected_attack_hex_skips_support_and_never_poisons() {
    let mut engine = TurnEngine::new(build_supported_attack_world(203)).expect("init TurnEngine");
    let hash_before = engine.state_hash();

    let validation_error = engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::AttackHex {
                attacker_id: slug("uk_assault_infantry"),
                target_hex: HexCoord::new(9, 1),
            },
        })
        .expect_err("non-adjacent AttackHex must fail validation");
    assert!(matches!(validation_error, ApplyActionError::Validation(_)));
    assert_eq!(engine.state_hash(), hash_before);
    assert!(!engine.is_poisoned());
    assert_eq!(
        engine
            .world()
            .expect("unpoisoned world")
            .entities()
            .air_wings["uk_cas_wing"]
            .strength_bps,
        sim_core::BPS_SCALE
    );
}

/// Verifies `AttackHex` at `action_seq == u64::MAX` rejects at Step 1 pre-check with
/// `FowErrorCode::IntegerOverflow`, zero CAS losses, zero mutation, and `!is_poisoned()` (`G-3`,
/// `G-7`, `INV-3`, `INV-6`).
#[test]
fn action_seq_overflow_attack_hex_rejects_before_support_without_poisoning() {
    let base_engine = TurnEngine::new(build_supported_attack_world(203)).expect("init TurnEngine");
    let max_action_seq_world =
        with_checkpoint_override(base_engine.world().expect("world"), |dynamic| {
            dynamic.turn_meta.action_seq = u64::MAX;
        });
    let mut overflow_engine = TurnEngine::from_world_unmodified(max_action_seq_world);
    let overflow_hash_before = overflow_engine.state_hash();

    let overflow_error = overflow_engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::AttackHex {
                attacker_id: slug("uk_assault_infantry"),
                target_hex: HexCoord::new(7, 4),
            },
        })
        .expect_err("u64::MAX action_seq AttackHex must fail pre-check");
    assert!(matches!(
        overflow_error,
        ApplyActionError::Engine(ref fow_error) if fow_error.code == FowErrorCode::IntegerOverflow
    ));
    assert_eq!(overflow_engine.state_hash(), overflow_hash_before);
    assert!(!overflow_engine.is_poisoned());
    assert_eq!(
        overflow_engine
            .world()
            .expect("unpoisoned world")
            .entities()
            .air_wings["uk_cas_wing"]
            .strength_bps,
        sim_core::BPS_SCALE
    );
}

/// Verifies `AttackHex` unconditionally clears any pre-existing stale `turn_meta.combat_support`
/// even when zero active CAS or bombardment units support the target (`INV-6`).
#[test]
fn attack_hex_unconditionally_clears_stale_combat_support() {
    let mut world = sandbox_world(204);
    world
        .set_hex_owner(sandbox_hex_id(3, 1), Some(major_nation("germany")))
        .expect("germany owns (3, 1)");
    spawn_land_unit(
        &mut world,
        "germany_forward_unit",
        "infantry_div",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(3, 1),
    );
    let seeded_world = with_checkpoint_override(&world, |dynamic| {
        dynamic.turn_meta.combat_support = Some(CombatSupportInput {
            target_hex: sandbox_hex_id(3, 1),
            attacker_side: PlayableSide::Allies,
            cas_attack_bonus_bps: 500,
            cas_defense_penalty_bps: 250,
            shore_bombardment_attack_bonus_bps: 0,
            shore_bombardment_defense_penalty_bps: 0,
            supporting_air_wings: BTreeSet::new(),
            supporting_task_forces: BTreeSet::new(),
        });
    });

    let mut engine = TurnEngine::from_world_unmodified(seeded_world);
    let _ = engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::AttackHex {
                attacker_id: slug("uk_infantry_1"),
                target_hex: HexCoord::new(3, 1),
            },
        })
        .expect("AttackHex must succeed");
    assert!(
        engine
            .world()
            .expect("unpoisoned world")
            .turn_meta()
            .combat_support
            .is_none()
    );
}

/// Builds a canonical world with a symmetric strait edge between `(4, 1)` and `(5, 1)` and an
/// unseen German defender at `(5, 1)` covered by UK CAS and German Air Superiority wings.
fn build_strait_surprise_world(match_seed: u64) -> WorldState {
    let mut bundle = sandbox_bundle();
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(4, 1),
        CanonicalHexOverride {
            strait_edges: BTreeSet::from([HexDir::SE]),
            ..CanonicalHexOverride::default()
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(5, 1),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("germany")),
            strait_edges: BTreeSet::from([HexDir::NW]),
            ..CanonicalHexOverride::default()
        },
    );
    scenario_schema::validate_canonical_bundle(&bundle)
        .expect("strait-edged surprise ambush bundle must be canonical");

    let mut world = WorldState::from_scenario(bundle, match_seed).expect("surprise ambush world");
    spawn_land_unit(
        &mut world,
        "germany_ambush_defender",
        "infantry_div",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(5, 1),
    );
    spawn_air_wing(
        &mut world,
        "uk_cas_ambush_wing",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(5, 4),
        Some((
            ActiveAirDirectiveKind::CloseAirSupport,
            HexCoord::new(5, 1),
            1,
        )),
    );
    spawn_air_wing(
        &mut world,
        "germany_ambush_interceptor",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(8, 4),
        Some((
            ActiveAirDirectiveKind::AirSuperiority,
            HexCoord::new(5, 1),
            1,
        )),
    );
    world
}

/// Verifies `SurpriseEncounter` ambushes triggered during `MoveUnit` never invoke CAS or shore
/// bombardment combat support (`G-3`, `INV-6`).
#[test]
fn surprise_encounter_never_invokes_combat_support() {
    let mut engine = TurnEngine::new(build_strait_surprise_world(205)).expect("init TurnEngine");
    let action_result = engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![
                    HexCoord::new(3, 1),
                    HexCoord::new(4, 1),
                    HexCoord::new(5, 1),
                ],
            },
        })
        .expect("MoveUnit into unseen enemy must resolve SurpriseEncounter");

    assert_eq!(action_result.combat_reports.len(), 1);
    assert_eq!(
        action_result.combat_reports[0].domain,
        CombatDomain::SurpriseAmbush
    );
    assert!(!action_result.combat_reports[0].cas_applied);
    assert!(!action_result.combat_reports[0].shore_bombardment_applied);
    assert_eq!(
        engine
            .world()
            .expect("unpoisoned world")
            .entities()
            .air_wings["uk_cas_ambush_wing"]
            .strength_bps,
        sim_core::BPS_SCALE,
        "CAS wing must not fly on SurpriseEncounter"
    );
    assert!(
        engine
            .world()
            .expect("unpoisoned world")
            .turn_meta()
            .combat_support
            .is_none()
    );
}

/// Verifies `NavalAirAction::AmphibiousAssault` executes exactly one internal combat-support pass
/// without duplicate orchestration by `TurnEngine` and clears `combat_support` afterward (`G-3`,
/// `INV-6`).
#[test]
fn amphibious_assault_resolves_single_support_pass_and_clears_support() {
    let mut engine = TurnEngine::new(build_amphibious_assault_world(206)).expect("init TurnEngine");

    let _ = engine
        .apply_action(&TurnAction::NavalAir {
            action: NavalAirAction::EmbarkGroundUnit {
                unit_id: slug("uk_marines"),
                task_force_id: slug("uk_landing_task_force"),
            },
        })
        .expect("embark uk_marines");

    // Advance to Turn 2 UK so embarked uk_marines has fresh readiness; re-issue directives under
    // pinned Clear Autumn weather.
    let _ = engine.end_turn().expect("Turn 1 UK -> USA");
    let _ = engine.end_turn().expect("Turn 1 USA -> Germany");
    let _ = engine
        .apply_action(&TurnAction::NavalAir {
            action: NavalAirAction::SetAirDirective {
                air_wing_id: slug("germany_amphib_interceptor"),
                directive: AirDirectiveKind::AirSuperiority,
                target_hex: HexCoord::new(7, 5),
                radius_hexes: 1,
            },
        })
        .expect("set Turn 1 Germany AirSuperiority directive");
    let _ = engine.end_turn().expect("Turn 1 Germany -> Turn 2 UK");
    let _ = engine
        .apply_action(&TurnAction::NavalAir {
            action: NavalAirAction::SetAirDirective {
                air_wing_id: slug("uk_amphib_cas"),
                directive: AirDirectiveKind::CloseAirSupport,
                target_hex: HexCoord::new(7, 5),
                radius_hexes: 1,
            },
        })
        .expect("set Turn 2 UK CAS directive");

    let assault_result = engine
        .apply_action(&TurnAction::NavalAir {
            action: NavalAirAction::AmphibiousAssault {
                task_force_id: slug("uk_landing_task_force"),
                unit_id: slug("uk_marines"),
                target_hex: HexCoord::new(7, 5),
            },
        })
        .expect("AmphibiousAssault must succeed");

    let air_reports = assault_result
        .combat_reports
        .iter()
        .filter(|report| report.domain == CombatDomain::Air)
        .count();
    let amphibious_reports: Vec<_> = assault_result
        .combat_reports
        .iter()
        .filter(|report| report.domain == CombatDomain::Amphibious)
        .collect();

    assert_eq!(
        air_reports, 1,
        "AmphibiousAssault must execute strictly one CAS support pass"
    );
    assert_eq!(amphibious_reports.len(), 1);
    assert!(amphibious_reports[0].cas_applied);
    assert!(amphibious_reports[0].shore_bombardment_applied);
    assert!(
        engine
            .world()
            .expect("unpoisoned world")
            .turn_meta()
            .combat_support
            .is_none()
    );
}
