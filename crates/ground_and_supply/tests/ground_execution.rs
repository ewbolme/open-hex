//! Live forward-only `execute_ground_action` verification across all five `GroundAction`
//! variants: two-phase zero-mutation preconditions, `PowerEconomyState` frame preservation,
//! friendly transit, exact-MP friendly transit exhaustion, unoccupied interdiction surge halts,
//! tight-fuel clamping, `SurpriseEncounter` (distance 1 ambush vs distance `>= 2` non-combative
//! halt and defender redaction), unseen `ZocContact` (normal and friendly-transit) vs spotted
//! terminal ZOC, 4-hex overrun-`FieldHq` two-sub-pass evacuation, mechanized `AttackHex` fuel
//! accounting across all outcomes, defensive non-hostile halts, `EntrenchUnit`, `MoveFieldHq`,
//! and `ReassignCommand` (`G-4`, `INV-2`, `INV-3`, `INV-4`).

mod common;

use std::collections::BTreeSet;

use common::{
    add_prewar_italy, major_nation, minor_nation, predict_base_combat_losses, sandbox_bundle,
    sandbox_hex_id, sandbox_world, slug, spawn_land_unit, with_action_seq,
};
use fog_of_war::{CombatDomain, FilteredDomainEvent, FowSession, SimulationEngine};
use ground_and_supply::{
    GroundActionValidator, GroundErrorCode, GroundSliceEngine, PHASE_SURPRISE_AMBUSH,
    SURPRISE_AMBUSH_ATTACKER_PENALTY_BPS, SURPRISE_AMBUSH_DEFENDER_BONUS_BPS,
    execute_ground_action, recompute_supply,
};
use scenario_schema::CanonicalHexOverride;
use sim_core::{
    CombatSupportInput, CommandNodeKind, CommandableEntityRef, DomainEvent, GroundAction,
    GroundUnitLocation, HexCoord, HexDir, PlayableSide, TerrainType, TurnAction, VeterancyXp,
    WorldState,
};

/// Asserts that `world`'s UK economy stockpile preserves every non-fuel field of
/// `expected_before` while deducting `fuel_cost`.
fn assert_economy_frame_with_fuel_delta(
    world: &WorldState,
    expected_before: &sim_core::PowerEconomyState,
    fuel_cost: i64,
    label: &str,
) {
    let actual = &world.economy().stockpiles["uk"];
    assert_eq!(
        actual.fuel,
        expected_before.fuel - fuel_cost,
        "{label}: fuel"
    );
    assert_eq!(
        actual.materials, expected_before.materials,
        "{label}: materials"
    );
    assert_eq!(
        actual.manpower, expected_before.manpower,
        "{label}: manpower"
    );
    assert_eq!(
        actual.available_ic, expected_before.available_ic,
        "{label}: available_ic"
    );
    assert_eq!(
        actual.last_ic_headroom_bps, expected_before.last_ic_headroom_bps,
        "{label}: last_ic_headroom_bps"
    );
}

/// Verifies `execute_ground_action` fails closed with zero mutation after victory, at
/// `action_seq == u64::MAX`, for capitulated major/minor forces, and on illegal direct inputs
/// across `MoveUnit`, `AttackHex`, `MoveFieldHq`, and `ReassignCommand` (`INV-3`).
#[test]
fn execute_ground_action_fails_closed_with_zero_mutation_on_invalid_preconditions() {
    let mut post_victory_world = sandbox_world(30);
    post_victory_world
        .set_victor(PlayableSide::Allies)
        .expect("set victor");
    let post_victory_hash = post_victory_world.compute_hash();
    let victory_error = execute_ground_action(
        &mut post_victory_world,
        &GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    )
    .expect_err("post-victory ground action must fail");
    assert_eq!(victory_error.code, GroundErrorCode::PreconditionFailed);
    assert_eq!(post_victory_world.compute_hash(), post_victory_hash);

    let mut overflow_world = with_action_seq(&sandbox_world(31), u64::MAX);
    let overflow_hash = overflow_world.compute_hash();
    let overflow_error = execute_ground_action(
        &mut overflow_world,
        &GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    )
    .expect_err("u64::MAX action_seq must fail with IntegerOverflow");
    assert_eq!(overflow_error.code, GroundErrorCode::IntegerOverflow);
    assert_eq!(overflow_world.compute_hash(), overflow_hash);

    let mut capitulated_minor_world = sandbox_world(32);
    capitulated_minor_world
        .capitulate_nation(&minor_nation("canada"))
        .expect("capitulate canada");
    let capitulated_minor_hash = capitulated_minor_world.compute_hash();
    assert_eq!(
        execute_ground_action(
            &mut capitulated_minor_world,
            &GroundAction::MoveUnit {
                unit_id: slug("canada_infantry_1"),
                path: vec![HexCoord::new(1, 2)],
            },
        )
        .expect_err("capitulated aligned minor unit must fail")
        .code,
        GroundErrorCode::PreconditionFailed
    );
    assert_eq!(
        capitulated_minor_world.compute_hash(),
        capitulated_minor_hash
    );

    let mut capitulated_major_world = sandbox_world(33);
    capitulated_major_world
        .capitulate_nation(&major_nation("uk"))
        .expect("capitulate active major power uk");
    let capitulated_major_hash = capitulated_major_world.compute_hash();
    assert_eq!(
        execute_ground_action(
            &mut capitulated_major_world,
            &GroundAction::EntrenchUnit {
                unit_id: slug("uk_infantry_1"),
            },
        )
        .expect_err("capitulated active major power must fail")
        .code,
        GroundErrorCode::PreconditionFailed
    );
    assert_eq!(
        capitulated_major_world.compute_hash(),
        capitulated_major_hash
    );

    // Direct unvalidated failures across MoveUnit (adjacent sea), AttackHex, MoveFieldHq, ReassignCommand.
    let mut direct_world = sandbox_world(34);
    direct_world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(3, 5), 4, false)
        .expect("place uk_infantry_1 at coastal (3, 5)");
    let direct_hash = direct_world.compute_hash();
    let direct_cases = [
        (
            "adjacent_sea_move",
            GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(4, 5)],
            },
        ),
        (
            "attack_empty_hex",
            GroundAction::AttackHex {
                attacker_id: slug("uk_armor_1"),
                target_hex: HexCoord::new(3, 2),
            },
        ),
        (
            "move_field_hq_unowned",
            GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(5, 1),
            },
        ),
        (
            "reassign_to_high_command",
            GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: slug("uk_armor_1"),
                },
                new_command_node_id: slug("uk_high_command"),
            },
        ),
    ];
    for (label, ground_action) in direct_cases {
        let error = execute_ground_action(&mut direct_world, &ground_action)
            .expect_err(&format!("{label}: must fail"));
        assert_eq!(error.code, GroundErrorCode::PreconditionFailed, "{label}");
        assert_eq!(direct_world.compute_hash(), direct_hash, "{label}");
    }
}

/// Verifies normal mechanized `MoveUnit` across friendly transit clears entrenchment, captures
/// unoccupied non-friendly hexes, deducts strictly `fuel`, and preserves every non-fuel field of
/// `PowerEconomyState` (`G-4`, `INV-4`).
#[test]
fn move_unit_transits_friendly_hex_captures_unoccupied_and_preserves_economy_frame() {
    let mut world = sandbox_world(35);
    world
        .entrench_ground_unit(&slug("uk_armor_1"), 2, false)
        .expect("entrench uk_armor_1");
    spawn_land_unit(
        &mut world,
        "uk_screen_1",
        "infantry_div",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(3, 2),
        10_000,
        0,
    );
    let pre_stockpile = world.economy().stockpiles["uk"].clone();

    let outcome = execute_ground_action(
        &mut world,
        &GroundAction::MoveUnit {
            unit_id: slug("uk_armor_1"),
            path: vec![HexCoord::new(3, 2), HexCoord::new(4, 2)],
        },
    )
    .expect("friendly transit move must succeed");

    let moved_unit = &world.entities().ground_units["uk_armor_1"];
    assert_eq!(
        moved_unit.location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(4, 2)
        }
    );
    assert_eq!(moved_unit.entrenchment, 0);
    assert_eq!(moved_unit.movement_points_remaining, 3);
    assert!(!moved_unit.has_acted);
    assert_eq!(outcome.events.len(), 1);
    assert!(matches!(
        outcome.events[0].event,
        DomainEvent::HexCaptured {
            hex,
            old_owner: None,
            ..
        } if hex == HexCoord::new(4, 2)
    ));
    assert!(outcome.combat_reports.is_empty());
    assert_economy_frame_with_fuel_delta(&world, &pre_stockpile, 2, "friendly_transit_move");
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Regression test (`§4.3.1`): path `[unseen interdicted hex, friendly-occupied hex, unoccupied
/// hex]` exhausting MP *exactly* on the friendly transit hex (`live_cost == remaining_mp`) halts
/// cleanly at `last_unoccupied_hex` with `has_acted = false`, zero error, and `CINV-6` intact
/// (`G-4`, `INV-2`, `INV-4`).
#[test]
fn move_unit_exact_mp_friendly_transit_exhaustion_halts_at_last_unoccupied_hex() {
    let mut bundle = sandbox_bundle();
    bundle
        .unit_types
        .ground
        .get_mut("infantry_div")
        .expect("infantry_div")
        .sensor_range = 0;
    let mut world = WorldState::from_scenario(bundle, 36).expect("zero-sensor world");
    world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(0, 3), 5, false)
        .expect("move uk_armor_1 away");
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(4, 2), 3, false)
        .expect("position uk_infantry_1 at (4, 2) with 3 MP");
    world
        .set_hex_air_interdiction(sandbox_hex_id(5, 2), 60)
        .expect("set unseen interdiction on (5, 2)");
    spawn_land_unit(
        &mut world,
        "uk_transit_blocker",
        "infantry_div",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(6, 2),
        10_000,
        0,
    );

    let action = GroundAction::MoveUnit {
        unit_id: slug("uk_infantry_1"),
        path: vec![
            HexCoord::new(5, 2),
            HexCoord::new(6, 2),
            HexCoord::new(7, 2),
        ],
    };
    let session = FowSession::new(world.clone());
    assert!(
        !session
            .active_fow_view()
            .expect("fow view")
            .is_hex_visible(sandbox_hex_id(5, 2))
    );
    session
        .validate_action(
            &GroundActionValidator,
            &TurnAction::Ground {
                action: action.clone(),
            },
        )
        .expect("validator must accept exact visible MP path");

    let outcome = execute_ground_action(&mut world, &action)
        .expect("exact-MP friendly transit exhaustion must not error");
    let unit = &world.entities().ground_units["uk_infantry_1"];
    assert_eq!(
        unit.location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(5, 2)
        }
    );
    assert_eq!(unit.movement_points_remaining, 0);
    assert!(!unit.has_acted);
    assert!(
        world
            .hex_dynamic(sandbox_hex_id(5, 2))
            .expect("(5, 2)")
            .owner
            .is_some()
    );
    assert!(
        world
            .hex_dynamic(sandbox_hex_id(7, 2))
            .expect("(7, 2)")
            .owner
            .is_none()
    );
    assert!(outcome.combat_reports.is_empty());
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies an unoccupied step encountering `0 < remaining_mp < live_cost` from unseen
/// `air_interdiction` enters and captures that hex, zeroes MP with `has_acted = false`, and halts
/// before any trailing path steps (`G-4`, `INV-2`).
#[test]
fn move_unit_unseen_interdiction_surge_halts_unoccupied_step_before_trailing_steps() {
    let mut bundle = sandbox_bundle();
    bundle
        .unit_types
        .ground
        .get_mut("infantry_div")
        .expect("infantry_div")
        .sensor_range = 0;
    let mut world = WorldState::from_scenario(bundle, 37).expect("zero-sensor world");
    world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(0, 3), 5, false)
        .expect("move uk_armor_1 away");
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(4, 2), 3, false)
        .expect("position uk_infantry_1 at (4, 2) with 3 MP");
    // Step 0 (5, 2): live cost 2 -> remaining_mp = 1.
    // Step 1 (6, 2): live cost 2 -> 0 < remaining_mp (1) < live_cost (2) enters (6, 2) and halts!
    world
        .set_hex_air_interdiction(sandbox_hex_id(5, 2), 60)
        .expect("set unseen interdiction on (5, 2)");
    world
        .set_hex_air_interdiction(sandbox_hex_id(6, 2), 60)
        .expect("set unseen interdiction on (6, 2)");

    let action = GroundAction::MoveUnit {
        unit_id: slug("uk_infantry_1"),
        path: vec![
            HexCoord::new(5, 2),
            HexCoord::new(6, 2),
            HexCoord::new(7, 2),
        ],
    };
    FowSession::new(world.clone())
        .validate_action(
            &GroundActionValidator,
            &TurnAction::Ground {
                action: action.clone(),
            },
        )
        .expect("validator sees visible MP cost 3 <= 3");

    let outcome = execute_ground_action(&mut world, &action).expect("surge halt must succeed");
    let unit = &world.entities().ground_units["uk_infantry_1"];
    assert_eq!(
        unit.location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(6, 2)
        }
    );
    assert_eq!(unit.movement_points_remaining, 0);
    assert!(!unit.has_acted);
    assert!(
        world
            .hex_dynamic(sandbox_hex_id(6, 2))
            .expect("(6, 2)")
            .owner
            .is_some()
    );
    assert!(
        world
            .hex_dynamic(sandbox_hex_id(7, 2))
            .expect("(7, 2)")
            .owner
            .is_none(),
        "trailing step (7, 2) after surge halt must not be entered or captured"
    );
    assert!(outcome.combat_reports.is_empty());
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Regression test (`§4.3.1`): tight-fuel mechanized movement completing normally through an
/// unseen interdicted hex clamps fuel non-negatively to `0` with zero error (`G-4`, `INV-2`).
#[test]
fn move_unit_tight_fuel_normal_completion_clamps_non_negatively() {
    let mut bundle = sandbox_bundle();
    bundle
        .unit_types
        .ground
        .get_mut("armor_div")
        .expect("armor_div")
        .sensor_range = 0;
    let mut normal_world = WorldState::from_scenario(bundle, 38).expect("normal world");
    normal_world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(4, 2), 5, false)
        .expect("place uk_armor_1 at (4, 2)");
    normal_world
        .set_hex_air_interdiction(sandbox_hex_id(5, 2), 70)
        .expect("set unseen interdiction on (5, 2)");
    let mut tight_economy = normal_world.economy().stockpiles["uk"].clone();
    tight_economy.fuel = 2;
    normal_world
        .set_power_economy(&slug("uk"), tight_economy.clone())
        .expect("set tight fuel = 2");

    execute_ground_action(
        &mut normal_world,
        &GroundAction::MoveUnit {
            unit_id: slug("uk_armor_1"),
            path: vec![HexCoord::new(5, 2), HexCoord::new(6, 2)],
        },
    )
    .expect("tight-fuel normal completion must clamp fuel to 0 without error");
    assert_economy_frame_with_fuel_delta(&normal_world, &tight_economy, 2, "tight_fuel_normal");
    normal_world.verify_cinv6().expect("CINV-6 holds");
}

/// Regression test (`§4.3.1`): tight-fuel mechanized movement hitting a `SurpriseEncounter` after
/// crossing unseen interdicted hexes clamps fuel non-negatively to `0` with zero error (`G-4`,
/// `INV-2`).
#[test]
fn move_unit_tight_fuel_surprise_encounter_clamps_non_negatively() {
    let mut surprise_bundle = sandbox_bundle();
    {
        let armor_definition = surprise_bundle
            .unit_types
            .ground
            .get_mut("armor_div")
            .expect("armor_div");
        armor_definition.sensor_range = 0;
        armor_definition.movement_points = 7;
        armor_definition.fuel_use = 7;
    }
    // Strait on (7, 2) <-> (8, 2) prevents ZocContact on (7, 2) so (8, 2) triggers SurpriseEncounter.
    surprise_bundle.map.hex_overrides.insert(
        sandbox_hex_id(7, 2),
        CanonicalHexOverride {
            weather_zone_id: Some(slug("continental")),
            strait_edges: BTreeSet::from([HexDir::NE]),
            ..CanonicalHexOverride::default()
        },
    );
    surprise_bundle.map.hex_overrides.insert(
        sandbox_hex_id(8, 2),
        CanonicalHexOverride {
            weather_zone_id: Some(slug("continental")),
            initial_owner: Some(major_nation("germany")),
            strait_edges: BTreeSet::from([HexDir::SW]),
            ..CanonicalHexOverride::default()
        },
    );
    let mut surprise_world =
        WorldState::from_scenario(surprise_bundle, 39).expect("surprise world");
    surprise_world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(4, 2), 7, false)
        .expect("place uk_armor_1 at (4, 2)");
    for column in 5..=7 {
        surprise_world
            .set_hex_air_interdiction(sandbox_hex_id(column, 2), 70)
            .expect("set unseen interdiction");
    }
    surprise_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(8, 2), 4, false)
        .expect("place unseen German defender at (8, 2)");
    let mut tight_surprise_economy = surprise_world.economy().stockpiles["uk"].clone();
    tight_surprise_economy.fuel = 5;
    surprise_world
        .set_power_economy(&slug("uk"), tight_surprise_economy.clone())
        .expect("set tight fuel = 5");

    let outcome = execute_ground_action(
        &mut surprise_world,
        &GroundAction::MoveUnit {
            unit_id: slug("uk_armor_1"),
            path: vec![
                HexCoord::new(5, 2),
                HexCoord::new(6, 2),
                HexCoord::new(7, 2),
                HexCoord::new(8, 2),
            ],
        },
    )
    .expect("tight-fuel SurpriseEncounter must clamp fuel to 0 without error");
    assert_economy_frame_with_fuel_delta(
        &surprise_world,
        &tight_surprise_economy,
        5,
        "tight_fuel_surprise",
    );
    assert_eq!(outcome.combat_reports.len(), 1);
    surprise_world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies distance-1 `SurpriseEncounter` resolves `CombatDomain::SurpriseAmbush` (`-3000/+2500`,
/// ignoring active `CombatSupportInput`), reveals the ambushing hex via `apply_recon_sweep`, and
/// emits attributed `SurpriseEncounter` and `RawCombatReport` (`G-4`, `INV-2`).
#[test]
fn move_unit_surprise_encounter_distance_one_resolves_ambush_ignoring_support() {
    let mut ambush_bundle = sandbox_bundle();
    ambush_bundle.map.hex_overrides.insert(
        sandbox_hex_id(6, 2),
        CanonicalHexOverride {
            weather_zone_id: Some(slug("continental")),
            strait_edges: BTreeSet::from([HexDir::SE]),
            ..CanonicalHexOverride::default()
        },
    );
    ambush_bundle.map.hex_overrides.insert(
        sandbox_hex_id(7, 2),
        CanonicalHexOverride {
            weather_zone_id: Some(slug("continental")),
            strait_edges: BTreeSet::from([HexDir::NW]),
            ..CanonicalHexOverride::default()
        },
    );
    let mut world = WorldState::from_scenario(ambush_bundle, 40).expect("ambush world");
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(4, 2), 4, false)
        .expect("place uk_infantry_1 at (4, 2)");
    world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(0, 1), 5, false)
        .expect("move uk_armor_1 away");
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(7, 2), 4, false)
        .expect("place unseen German defender at (7, 2)");
    recompute_supply(&mut world).expect("seed supply");
    world
        .set_combat_support(CombatSupportInput {
            target_hex: sandbox_hex_id(7, 2),
            attacker_side: PlayableSide::Allies,
            cas_attack_bonus_bps: 5_000,
            cas_defense_penalty_bps: 4_000,
            shore_bombardment_attack_bonus_bps: 3_000,
            shore_bombardment_defense_penalty_bps: 2_000,
            supporting_air_wings: BTreeSet::from([slug("uk_air_wing_1")]),
            supporting_task_forces: BTreeSet::new(),
        })
        .expect("attach active CombatSupportInput");

    let stats = world
        .static_scenario()
        .effective_ground_stats(&slug("infantry_div"), 0)
        .expect("infantry stats");
    let expected_losses = predict_base_combat_losses(
        40,
        1,
        PHASE_SURPRISE_AMBUSH,
        0,
        "uk_infantry_1",
        "germany_infantry_1",
        stats,
        stats,
        10_000,
        10_000,
        -5_000 + 1_500 + i64::from(SURPRISE_AMBUSH_ATTACKER_PENALTY_BPS),
        -5_000 + 1_500 + i64::from(SURPRISE_AMBUSH_DEFENDER_BONUS_BPS),
    );

    let outcome = execute_ground_action(
        &mut world,
        &GroundAction::MoveUnit {
            unit_id: slug("uk_infantry_1"),
            path: vec![
                HexCoord::new(5, 2),
                HexCoord::new(6, 2),
                HexCoord::new(7, 2),
            ],
        },
    )
    .expect("distance-1 SurpriseEncounter must succeed");

    let attacker = &world.entities().ground_units["uk_infantry_1"];
    assert_eq!(
        attacker.location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(6, 2)
        }
    );
    assert_eq!(attacker.movement_points_remaining, 0);
    assert!(attacker.has_acted);
    assert!(world.transient_reveals()["allies"].contains(&sandbox_hex_id(7, 2)));

    let surprise_event = outcome
        .events
        .iter()
        .find(|entry| matches!(entry.event, DomainEvent::SurpriseEncounter { .. }))
        .expect("SurpriseEncounter event must be emitted");
    assert_eq!(
        surprise_event.attribution.moving_entity_side,
        Some(slug("allies"))
    );
    assert_eq!(
        surprise_event.attribution.contacted_entity_side,
        Some(slug("axis"))
    );

    assert_eq!(outcome.combat_reports.len(), 1);
    let report = &outcome.combat_reports[0];
    assert_eq!(report.domain, CombatDomain::SurpriseAmbush);
    assert_eq!(report.hex, HexCoord::new(7, 2));
    assert!(!report.cas_applied);
    assert!(!report.shore_bombardment_applied);
    assert!(report.own_combat_support_summary.is_none());
    assert_eq!(report.attacker_losses_bps, u32::from(expected_losses.0));
    assert_eq!(report.defender_losses_bps, u32::from(expected_losses.1));
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies distance `>= 2` `SurpriseEncounter` behind a friendly transit hex halts
/// non-combatively at `start_hex` (preserving entrenchment, producing zero `RawCombatReport`) and
/// `FowSession` redacts `halting_hex` to `None` for an observing defender who cannot see it
/// (`G-4`, `INV-2`).
#[test]
fn move_unit_surprise_encounter_distance_two_halts_non_combatively_and_redacts_defender() {
    let mut bundle = sandbox_bundle();
    bundle
        .unit_types
        .ground
        .get_mut("infantry_div")
        .expect("infantry_div")
        .sensor_range = 0;
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(5, 2),
        CanonicalHexOverride {
            strait_edges: BTreeSet::from([HexDir::NE]),
            ..CanonicalHexOverride::default()
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(6, 2),
        CanonicalHexOverride {
            weather_zone_id: Some(slug("continental")),
            strait_edges: BTreeSet::from([HexDir::SW]),
            ..CanonicalHexOverride::default()
        },
    );
    let mut distance_two_world = WorldState::from_scenario(bundle, 41).expect("distance_two_world");
    distance_two_world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(0, 1), 5, false)
        .expect("move uk_armor_1 away");
    distance_two_world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(4, 2), 4, false)
        .expect("place uk_infantry_1 at (4, 2)");
    distance_two_world
        .entrench_ground_unit(&slug("uk_infantry_1"), 2, false)
        .expect("entrench uk_infantry_1");
    spawn_land_unit(
        &mut distance_two_world,
        "uk_transit_screen",
        "infantry_div",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(5, 2),
        10_000,
        0,
    );
    distance_two_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(6, 2), 4, false)
        .expect("place unseen German unit at (6, 2)");

    let mut engine = GroundSliceEngine::new(distance_two_world).expect("init GroundSliceEngine");
    let apply_result = engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(5, 2), HexCoord::new(6, 2)],
            },
        })
        .expect("distance-2 SurpriseEncounter must succeed non-combatively");

    assert!(apply_result.combat_reports.is_empty());
    let halted_unit = &engine.world().entities().ground_units["uk_infantry_1"];
    assert_eq!(
        halted_unit.location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(4, 2)
        }
    );
    assert_eq!(halted_unit.entrenchment, 2);
    assert!(halted_unit.has_acted);

    let axis_log = engine
        .turn_event_log(&slug("axis"))
        .expect("axis turn event log");
    let axis_surprise = axis_log
        .entries
        .iter()
        .find_map(|entry| match &entry.event {
            FilteredDomainEvent::SurpriseEncounter { halting_hex, .. } => Some(*halting_hex),
            _ => None,
        })
        .expect("Axis must receive SurpriseEncounter event");
    assert_eq!(axis_surprise, None);
}

/// Verifies unseen `ZocContact` halts with `has_acted = true`, reveals adjacent ZOC hexes, skips
/// trailing path steps without entering or capturing them, and delivers `ZocContact` strictly to
/// `moving_entity_side` (`G-4`, `INV-2`).
#[test]
fn move_unit_unseen_zoc_contact_halts_reveals_and_skips_trailing_steps() {
    let mut world = sandbox_world(42);
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(4, 2), 4, false)
        .expect("place uk_infantry_1 at (4, 2)");
    world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(0, 1), 5, false)
        .expect("move uk_armor_1 away");
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(7, 2), 4, false)
        .expect("place unseen German unit at (7, 2)");

    let mut engine = GroundSliceEngine::new(world).expect("init engine");
    let apply_result = engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![
                    HexCoord::new(5, 2),
                    HexCoord::new(6, 2),
                    HexCoord::new(6, 3),
                ],
            },
        })
        .expect("unseen ZocContact must succeed");

    let unit = &engine.world().entities().ground_units["uk_infantry_1"];
    assert_eq!(
        unit.location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(6, 2)
        }
    );
    assert_eq!(unit.movement_points_remaining, 0);
    assert!(unit.has_acted);
    assert!(apply_result.combat_reports.is_empty());
    assert!(
        engine
            .world()
            .hex_dynamic(sandbox_hex_id(6, 3))
            .expect("(6, 3)")
            .owner
            .is_none(),
        "trailing step (6, 3) after unseen ZocContact must not be entered or captured"
    );
    assert!(engine.world().transient_reveals()["allies"].contains(&sandbox_hex_id(7, 2)));
    assert!(apply_result.events.iter().any(|event| matches!(
        event,
        FilteredDomainEvent::ZocContact {
            halted_hex,
            contact_hexes,
            ..
        } if *halted_hex == HexCoord::new(6, 2) && contact_hexes == &vec![HexCoord::new(7, 2)]
    )));
    let axis_events = engine.turn_event_log(&slug("axis")).expect("axis log");
    assert!(
        !axis_events
            .entries
            .iter()
            .any(|entry| matches!(entry.event, FilteredDomainEvent::ZocContact { .. })),
        "ZocContact must never leak to contacted enemy side (CINV-2)"
    );
}

/// Verifies stepping through a friendly-occupied transit hex that lies in unseen hostile ZOC
/// halts at `last_unoccupied_hex`, sets `has_acted = true`, reveals the ZOC-projecting enemy,
/// and leaves trailing steps uncaptured (`G-4`, `INV-2`).
#[test]
fn move_unit_friendly_transit_unseen_zoc_halts_at_last_unoccupied_hex() {
    let mut bundle = sandbox_bundle();
    bundle
        .unit_types
        .ground
        .get_mut("infantry_div")
        .expect("infantry_div")
        .sensor_range = 0;
    let mut world = WorldState::from_scenario(bundle, 43).expect("zero-sensor world");
    world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(0, 3), 5, false)
        .expect("move uk_armor_1 away");
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(4, 2), 4, false)
        .expect("place uk_infantry_1 at (4, 2)");
    world
        .entrench_ground_unit(&slug("uk_infantry_1"), 2, false)
        .expect("entrench uk_infantry_1 at start");
    spawn_land_unit(
        &mut world,
        "uk_transit_screen",
        "infantry_div",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(5, 2),
        10_000,
        0,
    );
    // Unseen German unit at (6, 2) projects ZOC onto friendly-occupied (5, 2), not (4, 2).
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(6, 2), 4, false)
        .expect("place unseen German unit at (6, 2)");

    let mut engine = GroundSliceEngine::new(world).expect("init engine");
    let apply_result = engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(5, 2), HexCoord::new(5, 3)],
            },
        })
        .expect("friendly-transit unseen ZocContact must succeed");

    let unit = &engine.world().entities().ground_units["uk_infantry_1"];
    assert_eq!(
        unit.location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(4, 2)
        }
    );
    assert_eq!(unit.entrenchment, 2);
    assert_eq!(unit.movement_points_remaining, 0);
    assert!(unit.has_acted);
    assert!(apply_result.combat_reports.is_empty());
    assert!(engine.world().transient_reveals()["allies"].contains(&sandbox_hex_id(6, 2)));
    assert!(apply_result.events.iter().any(|event| matches!(
        event,
        FilteredDomainEvent::ZocContact {
            halted_hex,
            contact_hexes,
            ..
        } if *halted_hex == HexCoord::new(4, 2) && contact_hexes == &vec![HexCoord::new(6, 2)]
    )));
    assert!(
        engine
            .world()
            .hex_dynamic(sandbox_hex_id(5, 3))
            .expect("(5, 3)")
            .owner
            .is_none()
    );
    engine.world().verify_cinv6().expect("CINV-6 holds");
}

/// Verifies entering already-spotted terminal enemy ZOC zeroes MP while keeping `has_acted = false`
/// and emitting zero `ZocContact`, allowing an immediate follow-up `AttackHex` (`G-4`).
#[test]
fn move_unit_spotted_terminal_zoc_allows_follow_up_attack_hex() {
    let mut spotted_world = sandbox_world(44);
    spotted_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(4, 1), 4, false)
        .expect("place spotted German unit at (4, 1)");
    let mut spotted_engine = GroundSliceEngine::new(spotted_world).expect("init spotted engine");
    let move_result = spotted_engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(3, 1)],
            },
        })
        .expect("spotted terminal ZOC move must succeed");
    assert!(
        !move_result
            .events
            .iter()
            .any(|event| matches!(event, FilteredDomainEvent::ZocContact { .. }))
    );
    let moved = &spotted_engine.world().entities().ground_units["uk_infantry_1"];
    assert_eq!(moved.movement_points_remaining, 0);
    assert!(!moved.has_acted);

    let attack_result = spotted_engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::AttackHex {
                attacker_id: slug("uk_infantry_1"),
                target_hex: HexCoord::new(4, 1),
            },
        })
        .expect("follow-up AttackHex after spotted terminal ZOC move must succeed");
    assert_eq!(attack_result.combat_reports.len(), 1);
    spotted_engine.world().verify_cinv6().expect("CINV-6 holds");
}

/// Regression test (`§4.3.1`): 4-hex `MoveUnit` overrunning `germany_hq_front` on `(3, 2)` runs
/// Sub-pass A across all 4 captured hexes `(3, 2)..=(6, 2)` before Sub-pass B evacuates the HQ
/// strictly once from `(3, 2)` to `(3, 4)` (distance 2 from `(3, 2)` vs `(5, 0)` distance 3,
/// whereas step-by-step bouncing from `(4, 2)`/`(5, 2)`/`(6, 2)` would pick `(5, 0)`) (`G-4`,
/// `INV-4`).
#[test]
fn move_unit_four_hex_overrun_evacuates_field_hq_once_from_original_hex() {
    let mut world = sandbox_world(45);
    // Transfer (3, 2) to Germany and place germany_hq_front there BEFORE clearing German hexes
    // so every `set_hex_owner(hex, None)` succeeds cleanly with `.expect(...)`.
    world
        .set_hex_owner(sandbox_hex_id(3, 2), Some(major_nation("germany")))
        .expect("germany owns (3, 2)");
    world
        .move_field_hq(&slug("germany_hq_front"), sandbox_hex_id(3, 2))
        .expect("place germany_hq_front on first path hex (3, 2)");

    let germany_slot = world
        .hex_dynamic(sandbox_hex_id(11, 0))
        .expect("berlin")
        .owner;
    for row in 0..6 {
        for column in 7..12 {
            if column == 11 && row == 0 {
                continue;
            }
            let hex = sandbox_hex_id(column, row);
            if world
                .static_scenario()
                .static_hex(hex)
                .expect("hex")
                .terrain
                .is_land()
                && world.hex_dynamic(hex).expect("dyn").owner == germany_slot
            {
                world.set_hex_owner(hex, None).expect("clear german hex");
            }
        }
    }
    for coordinate in [
        HexCoord::new(3, 4),
        HexCoord::new(4, 2),
        HexCoord::new(5, 0),
        HexCoord::new(5, 2),
        HexCoord::new(6, 2),
    ] {
        world
            .set_hex_owner(
                world.hex_id(coordinate).expect("id"),
                Some(major_nation("germany")),
            )
            .expect("set german path or fallback hex");
    }
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(0, 1), 4, false)
        .expect("move uk_infantry_1 away from German fallbacks");
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(11, 0), 4, false)
        .expect("park germany_infantry_1 at berlin");
    world
        .move_ground_unit(&slug("germany_armor_1"), sandbox_hex_id(10, 0), 5, false)
        .expect("park germany_armor_1 on unowned (10, 0)");

    let outcome = execute_ground_action(
        &mut world,
        &GroundAction::MoveUnit {
            unit_id: slug("uk_armor_1"),
            path: vec![
                HexCoord::new(3, 2),
                HexCoord::new(4, 2),
                HexCoord::new(5, 2),
                HexCoord::new(6, 2),
            ],
        },
    )
    .expect("4-hex overrun MoveUnit must succeed");

    let captured_coordinates: Vec<HexCoord> = outcome
        .events
        .iter()
        .filter_map(|entry| match entry.event {
            DomainEvent::HexCaptured { hex, .. } => Some(hex),
            _ => None,
        })
        .collect();
    assert_eq!(
        captured_coordinates,
        vec![
            HexCoord::new(3, 2),
            HexCoord::new(4, 2),
            HexCoord::new(5, 2),
            HexCoord::new(6, 2),
        ]
    );
    assert_eq!(
        world.entities().command_nodes["germany_hq_front"].kind,
        CommandNodeKind::FieldHq {
            hex: HexCoord::new(3, 4)
        },
        "Sub-pass B must evacuate strictly once from original (3, 2) to (3, 4), not (5, 0)"
    );
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies mechanized `AttackHex` advancing capture deducts `attack_fuel_cost(4) == 2` and
/// preserves all non-fuel `PowerEconomyState` fields (`G-4`, `INV-4`).
#[test]
fn attack_hex_advancing_capture_deducts_mechanized_fuel_and_preserves_economy_frame() {
    let mut capture_world = sandbox_world(46);
    capture_world
        .set_hex_owner(sandbox_hex_id(3, 2), Some(major_nation("germany")))
        .expect("germany owns (3, 2)");
    capture_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 2), 4, false)
        .expect("place weak defender at (3, 2)");
    capture_world
        .set_ground_unit_strength_and_xp(
            &slug("germany_infantry_1"),
            500,
            VeterancyXp::ZERO,
            None,
            None,
        )
        .expect("weaken defender to 500 bps");
    let pre_capture_economy = capture_world.economy().stockpiles["uk"].clone();
    let capture_outcome = execute_ground_action(
        &mut capture_world,
        &GroundAction::AttackHex {
            attacker_id: slug("uk_armor_1"),
            target_hex: HexCoord::new(3, 2),
        },
    )
    .expect("advancing AttackHex must succeed");
    assert_eq!(capture_outcome.combat_reports.len(), 1);
    assert!(capture_outcome.combat_reports[0].hex_captured);
    assert_eq!(
        capture_world.entities().ground_units["uk_armor_1"].location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(3, 2)
        }
    );
    assert_economy_frame_with_fuel_delta(
        &capture_world,
        &pre_capture_economy,
        2,
        "attack_advancing_capture",
    );
    capture_world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies mechanized `AttackHex` non-advancing repulse deducts `attack_fuel_cost(4) == 2` and
/// preserves all non-fuel `PowerEconomyState` fields (`G-4`, `INV-4`).
#[test]
fn attack_hex_non_advancing_repulse_deducts_mechanized_fuel_and_preserves_economy_frame() {
    let mut repulse_bundle = sandbox_bundle();
    repulse_bundle.map.hex_overrides.insert(
        sandbox_hex_id(3, 2),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Mountain),
            initial_owner: Some(major_nation("germany")),
            fort_level: 3,
            ..CanonicalHexOverride::default()
        },
    );
    let mut repulse_world = WorldState::from_scenario(repulse_bundle, 47).expect("repulse world");
    repulse_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 2), 4, false)
        .expect("place fortified defender at (3, 2)");
    repulse_world
        .entrench_ground_unit(&slug("germany_infantry_1"), 3, false)
        .expect("entrench defender to 3");
    let pre_repulse_economy = repulse_world.economy().stockpiles["uk"].clone();
    let repulse_outcome = execute_ground_action(
        &mut repulse_world,
        &GroundAction::AttackHex {
            attacker_id: slug("uk_armor_1"),
            target_hex: HexCoord::new(3, 2),
        },
    )
    .expect("repulsed AttackHex must succeed");
    assert_eq!(repulse_outcome.combat_reports.len(), 1);
    assert!(!repulse_outcome.combat_reports[0].hex_captured);
    let repulsed_armor = &repulse_world.entities().ground_units["uk_armor_1"];
    assert_eq!(
        repulsed_armor.location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(2, 2)
        }
    );
    assert!(repulsed_armor.has_acted);
    assert_eq!(repulsed_armor.movement_points_remaining, 0);
    assert_economy_frame_with_fuel_delta(
        &repulse_world,
        &pre_repulse_economy,
        2,
        "attack_non_advancing_repulse",
    );
    repulse_world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies mechanized `AttackHex` attacker destruction (`200 <= MIN_COMBAT_LOSS_BPS`) still
/// deducts `attack_fuel_cost(4) == 2` and preserves all non-fuel `PowerEconomyState` fields
/// (`G-4`, `INV-4`).
#[test]
fn attack_hex_attacker_destruction_deducts_mechanized_fuel_and_preserves_economy_frame() {
    let mut destroyed_world = sandbox_world(48);
    destroyed_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 2), 4, false)
        .expect("place defender at (3, 2)");
    destroyed_world
        .set_ground_unit_strength_and_xp(&slug("uk_armor_1"), 200, VeterancyXp::ZERO, None, None)
        .expect("weaken attacker to 200 bps");
    let pre_destroyed_economy = destroyed_world.economy().stockpiles["uk"].clone();
    let destroyed_outcome = execute_ground_action(
        &mut destroyed_world,
        &GroundAction::AttackHex {
            attacker_id: slug("uk_armor_1"),
            target_hex: HexCoord::new(3, 2),
        },
    )
    .expect("attacker-destroyed AttackHex must succeed");
    assert_eq!(destroyed_outcome.combat_reports.len(), 1);
    assert!(
        !destroyed_world
            .entities()
            .ground_units
            .contains_key("uk_armor_1")
    );
    assert_economy_frame_with_fuel_delta(
        &destroyed_world,
        &pre_destroyed_economy,
        2,
        "attack_attacker_destroyed",
    );
    destroyed_world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies stepping onto an unseen non-belligerent occupant halts defensively without combat or
/// `SurpriseEncounter`, sets `has_acted = true`, and reveals the occupant via `apply_recon_sweep`
/// (`G-4`, `INV-2`).
#[test]
fn move_unit_defensive_non_hostile_halt_reveals_occupant_without_combat() {
    let mut bundle = sandbox_bundle();
    add_prewar_italy(&mut bundle);
    let mut world = WorldState::from_scenario(bundle, 49).expect("italy world");
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(4, 2), 4, false)
        .expect("place uk_infantry_1 at (4, 2)");
    world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(0, 1), 5, false)
        .expect("move uk_armor_1 away");
    world
        .move_ground_unit(&slug("italy_infantry_1"), sandbox_hex_id(7, 2), 4, false)
        .expect("place unseen non-hostile Italian unit at (7, 2)");

    let halt_outcome = execute_ground_action(
        &mut world,
        &GroundAction::MoveUnit {
            unit_id: slug("uk_infantry_1"),
            path: vec![
                HexCoord::new(5, 2),
                HexCoord::new(6, 2),
                HexCoord::new(7, 2),
            ],
        },
    )
    .expect("defensive non-hostile halt must succeed without error");
    assert_eq!(
        world.entities().ground_units["uk_infantry_1"].location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(6, 2)
        }
    );
    assert!(world.entities().ground_units["uk_infantry_1"].has_acted);
    assert!(halt_outcome.combat_reports.is_empty());
    assert!(
        !halt_outcome
            .events
            .iter()
            .any(|entry| matches!(entry.event, DomainEvent::SurpriseEncounter { .. }))
    );
    assert!(world.transient_reveals()["allies"].contains(&sandbox_hex_id(7, 2)));
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies `EntrenchUnit` increments entrenchment by `1`, sets `mp = 0` and `has_acted = true`,
/// spends zero fuel, and emits zero events or combat reports (`G-4`).
#[test]
fn entrench_unit_increments_entrenchment_and_spends_zero_fuel() {
    let mut world = sandbox_world(50);
    let pre_stockpile = world.economy().stockpiles["uk"].clone();
    let outcome = execute_ground_action(
        &mut world,
        &GroundAction::EntrenchUnit {
            unit_id: slug("uk_armor_1"),
        },
    )
    .expect("EntrenchUnit must succeed");

    assert!(outcome.events.is_empty());
    assert!(outcome.combat_reports.is_empty());
    let unit = &world.entities().ground_units["uk_armor_1"];
    assert_eq!(unit.entrenchment, 1);
    assert_eq!(unit.movement_points_remaining, 0);
    assert!(unit.has_acted);
    assert_economy_frame_with_fuel_delta(&world, &pre_stockpile, 0, "entrench_unit");
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies `MoveFieldHq` does not recompute mid-turn supply, succeeds into unseen hostile ZOC,
/// and defensively halts without moving while calling `apply_recon_sweep` if an unseen
/// non-friendly occupant stands on `target_hex` (`G-4`, `INV-2`).
#[test]
fn move_field_hq_skips_supply_recompute_allows_unseen_zoc_and_halts_on_unseen_occupant() {
    let mut bundle = sandbox_bundle();
    add_prewar_italy(&mut bundle);
    let mut world = WorldState::from_scenario(bundle, 51).expect("world");
    world
        .set_hex_owner(sandbox_hex_id(7, 1), Some(major_nation("uk")))
        .expect("uk owns (7, 1)");
    world
        .set_hex_supply_level(sandbox_hex_id(7, 1), 77)
        .expect("set sentinel supply 77");
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(8, 1), 4, false)
        .expect("place unseen German unit at (8, 1)");

    let move_outcome = execute_ground_action(
        &mut world,
        &GroundAction::MoveFieldHq {
            command_node_id: slug("uk_hq_west"),
            target_hex: HexCoord::new(7, 1),
        },
    )
    .expect("MoveFieldHq into unseen enemy ZOC must succeed");
    assert!(move_outcome.events.is_empty());
    assert!(move_outcome.combat_reports.is_empty());
    assert_eq!(
        world.entities().command_nodes["uk_hq_west"].kind,
        CommandNodeKind::FieldHq {
            hex: HexCoord::new(7, 1)
        }
    );
    assert_eq!(
        world
            .hex_dynamic(sandbox_hex_id(7, 1))
            .expect("(7, 1)")
            .supply_level,
        77,
        "MoveFieldHq must not recompute mid-turn supply"
    );

    // Capitulated Italy occupant on UK-owned (9, 3) is unseen to ValidationView -> defensive halt!
    world
        .set_hex_owner(sandbox_hex_id(9, 3), Some(major_nation("uk")))
        .expect("uk owns (9, 3)");
    world
        .move_ground_unit(&slug("italy_infantry_1"), sandbox_hex_id(9, 3), 4, false)
        .expect("place Italian unit on UK-owned (9, 3)");
    world
        .capitulate_nation(&major_nation("italy"))
        .expect("capitulate Italy so occupant is unseen to ValidationView");

    let defensive_outcome = execute_ground_action(
        &mut world,
        &GroundAction::MoveFieldHq {
            command_node_id: slug("uk_hq_west"),
            target_hex: HexCoord::new(9, 3),
        },
    )
    .expect("MoveFieldHq onto unseen non-friendly occupant must halt cleanly");
    assert!(defensive_outcome.combat_reports.is_empty());
    assert_eq!(
        world.entities().command_nodes["uk_hq_west"].kind,
        CommandNodeKind::FieldHq {
            hex: HexCoord::new(7, 1)
        }
    );
    assert!(world.transient_reveals()["allies"].contains(&sandbox_hex_id(9, 3)));
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies `ReassignCommand` updates `command_node_id` while preserving MP, entrenchment,
/// `has_acted`, and fuel, emitting zero events or combat reports (`G-4`).
#[test]
fn reassign_command_updates_command_node_preserving_readiness_and_fuel() {
    let mut world = sandbox_world(52);
    world
        .entrench_ground_unit(&slug("uk_armor_1"), 2, false)
        .expect("entrench uk_armor_1");
    let pre_unit = world.entities().ground_units["uk_armor_1"].clone();
    let pre_stockpile = world.economy().stockpiles["uk"].clone();

    let outcome = execute_ground_action(
        &mut world,
        &GroundAction::ReassignCommand {
            target: CommandableEntityRef::GroundUnit {
                id: slug("uk_armor_1"),
            },
            new_command_node_id: slug("uk_theater_reserve"),
        },
    )
    .expect("ReassignCommand must succeed");

    assert!(outcome.events.is_empty());
    assert!(outcome.combat_reports.is_empty());
    let post_unit = &world.entities().ground_units["uk_armor_1"];
    assert_eq!(post_unit.command_node_id, slug("uk_theater_reserve"));
    assert_eq!(post_unit.entrenchment, pre_unit.entrenchment);
    assert_eq!(
        post_unit.movement_points_remaining,
        pre_unit.movement_points_remaining
    );
    assert_eq!(post_unit.has_acted, pre_unit.has_acted);
    assert_economy_frame_with_fuel_delta(&world, &pre_stockpile, 0, "reassign_command");
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Builds a sandbox world with German-aligned belligerent `poland_infantry_1` unseen at unowned
/// `(7, 2)` across a strait from `(6, 2)`, optionally capitulating `germany` (`CODE-001`).
fn world_with_unseen_german_aligned_minor(match_seed: u64, capitulate_germany: bool) -> WorldState {
    let mut bundle = sandbox_bundle();
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(6, 2),
        CanonicalHexOverride {
            weather_zone_id: Some(slug("continental")),
            strait_edges: BTreeSet::from([HexDir::SE]),
            ..CanonicalHexOverride::default()
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(7, 2),
        CanonicalHexOverride {
            weather_zone_id: Some(slug("continental")),
            strait_edges: BTreeSet::from([HexDir::NW]),
            ..CanonicalHexOverride::default()
        },
    );
    let mut world = WorldState::from_scenario(bundle, match_seed).expect("minor encounter world");
    world
        .align_or_spawn_minor_nation(
            &slug("poland"),
            &slug("germany"),
            Some(slug("germany_theater_west")),
        )
        .expect("align poland under germany");
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(4, 2), 4, false)
        .expect("place uk_infantry_1 at (4, 2)");
    world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(0, 1), 5, false)
        .expect("move uk_armor_1 away from (7, 2)");
    spawn_land_unit(
        &mut world,
        "poland_infantry_1",
        "infantry_div",
        minor_nation("poland"),
        "germany_theater_west",
        HexCoord::new(7, 2),
        10_000,
        0,
    );
    if capitulate_germany {
        world
            .capitulate_nation(&major_nation("germany"))
            .expect("capitulate controlling major power germany");
    }
    let poland_state = &world.diplomacy_weather().minor_nations["poland"];
    assert!(poland_state.spawned && !poland_state.capitulated && poland_state.belligerent);
    world
}

/// Regression test (`CODE-001`): entering an unseen hex occupied by a belligerent minor whose
/// controlling major power has capitulated halts non-hostilely with zero combat instead of
/// failing with an engine error (`G-4`, `INV-2`, `INV-3`).
#[test]
fn move_unit_halts_as_non_hostile_when_unseen_minor_controller_has_capitulated() {
    let world = world_with_unseen_german_aligned_minor(60, true);
    let mut engine = GroundSliceEngine::new(world).expect("init GroundSliceEngine");
    assert!(
        !engine
            .active_fow_view()
            .expect("active fow view")
            .is_hex_visible(sandbox_hex_id(7, 2)),
        "occupied minor hex (7, 2) must be unseen before MoveUnit"
    );

    let apply_result = engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![
                    HexCoord::new(5, 2),
                    HexCoord::new(6, 2),
                    HexCoord::new(7, 2),
                ],
            },
        })
        .expect("unseen minor with capitulated controller must halt non-hostilely");

    let halted_unit = &engine.world().entities().ground_units["uk_infantry_1"];
    assert_eq!(
        halted_unit.location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(6, 2)
        }
    );
    assert_eq!(halted_unit.movement_points_remaining, 0);
    assert!(halted_unit.has_acted);
    assert!(
        engine.world().transient_reveals()["allies"].contains(&sandbox_hex_id(7, 2)),
        "non-hostile halt must reveal the occupied hex in transient_reveals"
    );
    assert!(apply_result.combat_reports.is_empty());
    assert!(
        !apply_result
            .events
            .iter()
            .any(|event| matches!(event, FilteredDomainEvent::SurpriseEncounter { .. }))
    );
    engine.world().verify_cinv6().expect("CINV-6 holds");
}

/// Companion valid-neighbor test (`CODE-001`): entering the same unseen minor-occupied hex while
/// its controlling major power remains active still triggers `SurpriseEncounter` ambush combat
/// (`G-4`, `INV-2`).
#[test]
fn move_unit_triggers_surprise_ambush_when_unseen_minor_controller_is_active() {
    let world = world_with_unseen_german_aligned_minor(60, false);
    let mut engine = GroundSliceEngine::new(world).expect("init GroundSliceEngine");
    assert!(
        !engine
            .active_fow_view()
            .expect("active fow view")
            .is_hex_visible(sandbox_hex_id(7, 2)),
        "occupied minor hex (7, 2) must be unseen before MoveUnit"
    );

    let apply_result = engine
        .apply_action(&TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![
                    HexCoord::new(5, 2),
                    HexCoord::new(6, 2),
                    HexCoord::new(7, 2),
                ],
            },
        })
        .expect("unseen minor with active controller must trigger SurpriseEncounter ambush");

    let halted_unit = &engine.world().entities().ground_units["uk_infantry_1"];
    assert_eq!(
        halted_unit.location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(6, 2)
        }
    );
    assert_eq!(halted_unit.movement_points_remaining, 0);
    assert!(halted_unit.has_acted);
    assert!(engine.world().transient_reveals()["allies"].contains(&sandbox_hex_id(7, 2)));
    assert!(
        apply_result
            .events
            .iter()
            .any(|event| matches!(event, FilteredDomainEvent::SurpriseEncounter { .. }))
    );
    assert_eq!(apply_result.combat_reports.len(), 1);
    assert_eq!(
        apply_result.combat_reports[0].domain,
        CombatDomain::SurpriseAmbush
    );
    engine.world().verify_cinv6().expect("CINV-6 holds");
}

/// Regression test (`CODE-003`, `CODE-005`): direct `execute_ground_action` for `MoveFieldHq`
/// rejects an active same-side non-belligerent occupant with `PreconditionFailed` and zero
/// mutation, while permitting relocation onto a friendly-access occupied hex (`G-4`, `INV-3`).
#[test]
fn execute_ground_action_move_field_hq_rejects_active_same_side_non_belligerent_occupant_and_allows_friendly_access()
 {
    let mut world = sandbox_world(61);
    world
        .move_ground_unit(&slug("usa_infantry_1"), sandbox_hex_id(0, 1), 4, false)
        .expect("place active same-side non-belligerent usa_infantry_1 on UK-owned (0, 1)");
    let pre_reject_hash = world.compute_hash();

    let reject_error = execute_ground_action(
        &mut world,
        &GroundAction::MoveFieldHq {
            command_node_id: slug("uk_hq_west"),
            target_hex: HexCoord::new(0, 1),
        },
    )
    .expect_err("MoveFieldHq onto active same-side non-belligerent occupant must fail closed");
    assert_eq!(reject_error.code, GroundErrorCode::PreconditionFailed);
    assert_eq!(world.compute_hash(), pre_reject_hash);

    let friendly_outcome = execute_ground_action(
        &mut world,
        &GroundAction::MoveFieldHq {
            command_node_id: slug("uk_hq_west"),
            target_hex: HexCoord::new(2, 1),
        },
    )
    .expect("MoveFieldHq onto friendly-access occupied hex must succeed");
    assert!(friendly_outcome.events.is_empty());
    assert!(friendly_outcome.combat_reports.is_empty());
    assert_eq!(
        world.entities().command_nodes["uk_hq_west"].kind,
        CommandNodeKind::FieldHq {
            hex: HexCoord::new(2, 1)
        }
    );
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Regression test (`CODE-005`): direct `execute_ground_action` for `ReassignCommand` accepts all
/// four `CommandableEntityRef` variants targeting a `FieldHq` and rejects unknown destination
/// command nodes with `PreconditionFailed` and zero mutation (`G-4`, `INV-3`).
#[test]
fn execute_ground_action_reassign_command_supports_all_entity_variants_and_field_hq_target() {
    let mut world = sandbox_world(62);
    world
        .assemble_task_force(
            slug("uk_task_force_1"),
            major_nation("uk"),
            slug("uk_theater_west"),
            sandbox_hex_id(4, 5),
            &[slug("uk_transport_1")],
        )
        .expect("assemble UK task force for ReassignCommand coverage");

    let target_variants = [
        CommandableEntityRef::GroundUnit {
            id: slug("uk_armor_1"),
        },
        CommandableEntityRef::PortShip {
            id: slug("uk_destroyer_1"),
        },
        CommandableEntityRef::TaskForce {
            id: slug("uk_task_force_1"),
        },
        CommandableEntityRef::AirWing {
            id: slug("uk_air_wing_1"),
        },
    ];
    for target in target_variants {
        let outcome = execute_ground_action(
            &mut world,
            &GroundAction::ReassignCommand {
                target,
                new_command_node_id: slug("uk_hq_west"),
            },
        )
        .expect("ReassignCommand onto same-power FieldHq must succeed");
        assert!(outcome.events.is_empty());
        assert!(outcome.combat_reports.is_empty());
    }

    assert_eq!(
        world.entities().ground_units["uk_armor_1"].command_node_id,
        slug("uk_hq_west")
    );
    assert_eq!(
        world.entities().port_ships["uk_destroyer_1"].command_node_id,
        slug("uk_hq_west")
    );
    assert_eq!(
        world.entities().task_forces["uk_task_force_1"].command_node_id,
        slug("uk_hq_west")
    );
    assert_eq!(
        world.entities().air_wings["uk_air_wing_1"].command_node_id,
        slug("uk_hq_west")
    );

    let pre_error_hash = world.compute_hash();
    let unknown_node_error = execute_ground_action(
        &mut world,
        &GroundAction::ReassignCommand {
            target: CommandableEntityRef::GroundUnit {
                id: slug("uk_armor_1"),
            },
            new_command_node_id: slug("missing_command_node"),
        },
    )
    .expect_err("unknown destination command node must fail closed");
    assert_eq!(unknown_node_error.code, GroundErrorCode::PreconditionFailed);
    assert_eq!(world.compute_hash(), pre_error_hash);
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Regression test (`CODE-005`): direct `execute_ground_action` rejects invalid `EntrenchUnit`
/// and `MoveFieldHq` preconditions with `PreconditionFailed` and zero state mutation (`INV-3`).
#[test]
fn execute_ground_action_direct_entrench_and_move_field_hq_reject_invalid_preconditions() {
    let mut world = sandbox_world(63);
    world
        .entrench_ground_unit(
            &slug("uk_infantry_1"),
            ground_and_supply::MAX_ENTRENCHMENT,
            false,
        )
        .expect("entrench uk_infantry_1 to MAX_ENTRENCHMENT");
    world
        .set_ground_unit_mp_and_acted(&slug("uk_armor_1"), 0, false)
        .expect("zero uk_armor_1 remaining movement points");
    world
        .add_field_hq(
            slug("usa_hq_atlantic"),
            slug("usa"),
            slug("usa_theater_atlantic"),
            sandbox_hex_id(0, 5),
        )
        .expect("add USA FieldHq");
    world
        .set_hex_owner(sandbox_hex_id(8, 0), Some(major_nation("uk")))
        .expect("uk owns out-of-range (8, 0)");
    assert!(
        sim_core::hex_distance(HexCoord::new(1, 1), HexCoord::new(8, 0))
            > u32::from(ground_and_supply::FIELD_HQ_MOVE_RANGE_HEXES)
    );

    let baseline_hash = world.compute_hash();
    let invalid_cases = [
        (
            "entrench_at_max_entrenchment",
            GroundAction::EntrenchUnit {
                unit_id: slug("uk_infantry_1"),
            },
        ),
        (
            "entrench_at_zero_movement_points",
            GroundAction::EntrenchUnit {
                unit_id: slug("uk_armor_1"),
            },
        ),
        (
            "move_field_hq_beyond_move_range",
            GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(8, 0),
            },
        ),
        (
            "move_field_hq_owned_by_other_power",
            GroundAction::MoveFieldHq {
                command_node_id: slug("usa_hq_atlantic"),
                target_hex: HexCoord::new(2, 0),
            },
        ),
    ];

    for (label, ground_action) in invalid_cases {
        let error = execute_ground_action(&mut world, &ground_action)
            .expect_err(&format!("{label}: must fail closed"));
        assert_eq!(error.code, GroundErrorCode::PreconditionFailed, "{label}");
        assert_eq!(world.compute_hash(), baseline_hash, "{label}");
    }
}
