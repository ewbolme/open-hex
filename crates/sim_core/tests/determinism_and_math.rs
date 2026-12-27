#![cfg(not(target_arch = "wasm32"))]

//! Determinism, canonical binary SHA-256 `WorldStateHash`, `WorldDynamicState` checkpoint
//! round-trips and fail-closed validation, domain-separated SHA-256 counter PRNG (`SimRngKey` and
//! `AiRngKey`), and checked fixed-point math (`SafeI64`, `VeterancyXp`, `MaterialMap`, basis-point
//! scaling) tests (`INV-1`, `INV-3`, `G-1`).

mod common;

use std::collections::BTreeSet;

use common::{
    air_wing_id, assert_state_hash_stable_and_non_zero, command_node_id, convoy_route_id, event_id,
    fresh_world_state, hex_id_6x4, major_nation, major_power_id, material_id, material_map,
    minimal_canonical_bundle, minor_nation, minor_nation_id, role_id, sea_zone_id, ship_id,
    side_id, task_force_id, tech_track_id, unit_id, unit_type_id, weather_zone_id,
};
use sim_core::{
    AiRngKey, BPS_SCALE, CombatSupportInput, EntityRngKey, GroundUnitLocation, GroundUnitState,
    InitialAlignment, MAX_JS_SAFE_INT, MAX_VETERANCY_XP, NationSlot, PlayableSide, SafeI64,
    SimDomainId, SimErrorCode, SimPhaseId, SimRngKey, StaticScenario, VeterancyTier, VeterancyXp,
    WeatherState, WorldDynamicState, WorldState, WorldStateHash, apply_modifier_bps_u16,
    checked_add_materials, checked_sub_materials, material_amount, normalize_material_map,
    scale_bps_i64, scale_bps_u32,
};

/// Verifies `WorldStateHash` is deterministic across identical builds and changes on every dynamic
/// state domain mutation including `action_seq` and `transient_reveals` (`INV-1`, `G-1`).
#[test]
fn world_state_hash_is_deterministic_and_sensitive_to_all_dynamic_domains() {
    let baseline_a = fresh_world_state(42);
    let baseline_b = fresh_world_state(42);
    let baseline_hash = assert_state_hash_stable_and_non_zero(&baseline_a);
    assert_eq!(baseline_hash, baseline_b.compute_hash());

    let different_seed = fresh_world_state(43);
    assert_ne!(baseline_hash, different_seed.compute_hash());

    type Mutation = fn(&mut WorldState);
    let mutations: &[(&str, Mutation)] = &[
        ("action_seq advance", |state| {
            state.advance_action_seq().expect("advance action_seq");
        }),
        ("entity sequence allocation", |state| {
            state.allocate_unit_id().expect("allocate unit id");
        }),
        ("transient reveal insertion", |state| {
            state
                .apply_transient_reveals(&side_id("allies"), &[hex_id_6x4(4, 1)])
                .expect("apply reveal");
        }),
        ("combat support attachment", |state| {
            state
                .set_combat_support(CombatSupportInput {
                    target_hex: hex_id_6x4(4, 1),
                    attacker_side: PlayableSide::Allies,
                    cas_attack_bonus_bps: 500,
                    cas_defense_penalty_bps: 200,
                    shore_bombardment_attack_bonus_bps: 0,
                    shore_bombardment_defense_penalty_bps: 0,
                    supporting_air_wings: BTreeSet::from([air_wing_id("uk_air_1")]),
                    supporting_task_forces: BTreeSet::new(),
                })
                .expect("set combat support");
        }),
        ("hex infra damage update", |state| {
            state
                .set_hex_infra_damage(hex_id_6x4(1, 1), 25)
                .expect("set infra damage");
        }),
        ("weather zone update", |state| {
            state
                .set_weather_zone_state(&weather_zone_id("temperate"), WeatherState::MudRain)
                .expect("set weather");
        }),
        ("decision flag update", |state| {
            state
                .set_decision_flag("winter_offensive", true)
                .expect("set decision flag");
        }),
        ("convoy interdiction update", |state| {
            state
                .set_convoy_interdiction_bps(&convoy_route_id("atlantic_lend_lease"), 1_500)
                .expect("set interdiction");
        }),
    ];

    let mut observed_hashes = BTreeSet::from([baseline_hash]);
    for (case_label, apply_mutation) in mutations {
        let mut mutated = fresh_world_state(42);
        apply_mutation(&mut mutated);
        let mutated_hash = mutated.compute_hash();
        assert_ne!(
            mutated_hash, baseline_hash,
            "mutation `{case_label}` must alter WorldStateHash"
        );
        assert!(
            observed_hashes.insert(mutated_hash),
            "mutation `{case_label}` collided with another state hash"
        );
    }
}

/// Verifies `WorldStateHash` stays invariant under canonical map normalization (explicit zero/false
/// or empty reveal clearing restores the exact baseline hash) (`INV-1`, `G-1`).
#[test]
fn world_state_hash_preserves_canonical_map_normalization_equivalence() {
    let mut state = fresh_world_state(77);
    let baseline_hash = state.compute_hash();

    state
        .apply_transient_reveals(&side_id("allies"), &[hex_id_6x4(4, 0)])
        .expect("apply reveal");
    assert_ne!(state.compute_hash(), baseline_hash);
    state
        .clear_transient_reveals(&side_id("allies"))
        .expect("clear reveal");
    assert!(state.transient_reveals().is_empty());
    assert_eq!(state.compute_hash(), baseline_hash);

    state
        .set_decision_flag("temporary_flag", true)
        .expect("set flag true");
    state
        .set_decision_flag("temporary_flag", false)
        .expect("clear flag to false");
    assert!(
        !state
            .diplomacy_weather()
            .decision_flags
            .contains_key("temporary_flag")
    );
    assert_eq!(state.compute_hash(), baseline_hash);

    state
        .set_tech_progress_ic(&major_power_id("uk"), &tech_track_id("armor"), 50)
        .expect("set positive tech progress");
    state
        .set_tech_progress_ic(&major_power_id("uk"), &tech_track_id("armor"), 0)
        .expect("clear tech progress to zero");
    assert!(
        !state
            .economy()
            .tech_progress_ic
            .contains_key(&major_power_id("uk"))
    );
    assert_eq!(state.compute_hash(), baseline_hash);
}

/// Verifies `WorldDynamicState` JSON round-trip and `WorldState::from_checkpoint` reconstruct
/// identical state, derived caches, and `WorldStateHash` (`INV-1`, `G-1`).
#[test]
fn world_dynamic_state_checkpoint_round_trips_identically() {
    let mut original = fresh_world_state(9001);
    original.advance_action_seq().expect("advance action_seq");
    original
        .apply_transient_reveals(&side_id("allies"), &[hex_id_6x4(5, 0)])
        .expect("apply reveal");
    let expected_hash = original.compute_hash();

    let exported = original.to_dynamic_state();
    let encoded_json = serde_json::to_string(&exported).expect("serialize WorldDynamicState");
    let decoded =
        WorldDynamicState::from_json_str(&encoded_json).expect("deserialize WorldDynamicState");
    assert_eq!(decoded, exported);

    let restored = WorldState::from_checkpoint(original.static_scenario().clone(), decoded)
        .expect("restore valid checkpoint");
    assert_eq!(restored.compute_hash(), expected_hash);
    assert_eq!(restored.role_topology(), original.role_topology());
    assert_eq!(
        restored.ground_unit_at(hex_id_6x4(1, 1)),
        Some(&unit_id("uk_inf_1"))
    );
    restored
        .verify_cinv6()
        .expect("restored checkpoint passes CINV-6");
}

/// Verifies `WorldDynamicState::from_json_str` rejects unknown fields without reflecting canary
/// secrets (`INV-1`, `INV-3`, `INV-6`).
#[test]
fn world_dynamic_state_from_json_rejects_unknown_field_without_reflection() {
    let baseline = fresh_world_state(11);
    let mut json_value =
        serde_json::to_value(baseline.to_dynamic_state()).expect("serialize checkpoint");
    let canary_secret = "sk_live_checkpoint_canary_secret_987";
    json_value
        .as_object_mut()
        .expect("checkpoint root object")
        .insert(canary_secret.to_owned(), serde_json::json!(true));
    let poisoned_json = serde_json::to_string(&json_value).expect("encode poisoned json");

    let error = WorldDynamicState::from_json_str(&poisoned_json)
        .expect_err("unknown field in checkpoint JSON must fail");
    assert_eq!(error.code, SimErrorCode::SerializationError);
    assert!(!error.to_string().contains(canary_secret));
}

/// Verifies `WorldState::from_checkpoint` fails closed across corrupted checkpoint invariants (`INV-1`, `INV-3`).
#[test]
fn from_checkpoint_rejects_corrupted_dynamic_state_invariants() {
    let baseline = fresh_world_state(21);
    let static_scenario = baseline.static_scenario().clone();

    type CheckpointMutator = fn(&mut WorldDynamicState);
    let invalid_checkpoints: &[(&str, CheckpointMutator)] = &[
        ("mismatched bundle_hash", |checkpoint| {
            checkpoint.bundle_hash.0[0] ^= 0xff;
        }),
        ("truncated hexes vector", |checkpoint| {
            checkpoint.hexes.pop();
        }),
        ("turn == 0", |checkpoint| {
            checkpoint.turn_meta.turn = 0;
        }),
        ("active_power mismatched with active_side", |checkpoint| {
            checkpoint.turn_meta.active_side = PlayableSide::Allies;
            checkpoint.turn_meta.active_power = major_power_id("germany");
        }),
        ("mutated immutable MajorPower side_id", |checkpoint| {
            checkpoint
                .diplomacy_weather
                .major_powers
                .get_mut(&major_power_id("uk"))
                .expect("uk exists")
                .side_id = side_id("axis");
        }),
        ("downgraded initial_belligerent major power", |checkpoint| {
            checkpoint
                .diplomacy_weather
                .major_powers
                .get_mut(&major_power_id("uk"))
                .expect("uk exists")
                .belligerent = false;
        }),
        ("unspawned minor marked belligerent", |checkpoint| {
            checkpoint
                .diplomacy_weather
                .minor_nations
                .get_mut(&minor_nation_id("poland"))
                .expect("poland exists")
                .belligerent = true;
        }),
        ("zero-bps minor alignment", |checkpoint| {
            checkpoint
                .diplomacy_weather
                .minor_nations
                .get_mut(&minor_nation_id("norway"))
                .expect("norway exists")
                .alignment = Some(InitialAlignment {
                side: PlayableSide::Allies,
                bps: 0,
            });
        }),
        ("sea hex assigned owner slot", |checkpoint| {
            checkpoint.hexes[hex_id_6x4(2, 0).0 as usize].owner = Some(NationSlot(0));
        }),
        ("unowned land hex with civilian factory", |checkpoint| {
            checkpoint.hexes[hex_id_6x4(4, 3).0 as usize].civilian_factories = 1;
        }),
        ("mine_developed on non-deposit hex", |checkpoint| {
            checkpoint.hexes[hex_id_6x4(1, 1).0 as usize].mine_developed = true;
        }),
        (
            "ground unit attached directly to NationalHighCommand",
            |checkpoint| {
                checkpoint
                    .entities
                    .ground_units
                    .get_mut(&unit_id("uk_inf_1"))
                    .expect("uk_inf_1 exists")
                    .command_node_id = command_node_id("uk_nhc");
            },
        ),
        ("ground unit zero strength", |checkpoint| {
            checkpoint
                .entities
                .ground_units
                .get_mut(&unit_id("uk_inf_1"))
                .expect("uk_inf_1 exists")
                .strength_bps = 0;
        }),
        ("broken embarked bijection", |checkpoint| {
            checkpoint
                .entities
                .ground_units
                .get_mut(&unit_id("uk_inf_1"))
                .expect("uk_inf_1 exists")
                .location = GroundUnitLocation::Embarked {
                task_force_id: task_force_id("ger_tf_1"),
            };
        }),
        ("negative fuel stockpile", |checkpoint| {
            checkpoint
                .economy
                .stockpiles
                .get_mut(&major_power_id("uk"))
                .expect("uk stockpile exists")
                .fuel = -1;
        }),
        ("non-canonical explicit false decision flag", |checkpoint| {
            checkpoint
                .diplomacy_weather
                .decision_flags
                .insert("stale_false".to_owned(), false);
        }),
        ("empty transient_reveals set", |checkpoint| {
            checkpoint
                .transient_reveals
                .insert(side_id("allies"), BTreeSet::new());
        }),
        (
            "unspawned neutral side in transient_reveals",
            |checkpoint| {
                checkpoint.transient_reveals.insert(
                    side_id("neutral_poland"),
                    BTreeSet::from([hex_id_6x4(5, 2)]),
                );
            },
        ),
        ("empty task force ships map", |checkpoint| {
            checkpoint
                .entities
                .task_forces
                .get_mut(&task_force_id("ger_tf_1"))
                .expect("ger_tf_1 exists")
                .ships
                .clear();
        }),
        (
            "invalid duplicate primary ground unit on same hex",
            |checkpoint| {
                checkpoint.entities.ground_units.insert(
                    unit_id("uk_inf_dup"),
                    GroundUnitState {
                        unit_type_id: unit_type_id("infantry_div"),
                        owner_nation: major_nation("uk"),
                        command_node_id: command_node_id("uk_theater_west"),
                        location: GroundUnitLocation::LandHex {
                            hex: hex_id_6x4(1, 1),
                        },
                        strength_bps: 10_000,
                        veterancy: VeterancyXp::ZERO,
                        entrenchment: 0,
                        movement_points_remaining: 3,
                        has_acted: false,
                        refit_tier: 0,
                    },
                );
            },
        ),
    ];

    for (case_label, mutate_checkpoint) in invalid_checkpoints {
        let mut corrupted = baseline.to_dynamic_state();
        mutate_checkpoint(&mut corrupted);
        let outcome = WorldState::from_checkpoint(static_scenario.clone(), corrupted);
        assert!(
            outcome.is_err(),
            "corrupted checkpoint case `{case_label}` must fail closed"
        );
    }
}

/// Verifies `SimRngKey` and `AiRngKey` produce deterministic, domain-separated, collision-free
/// draws across all 13 `EntityRngKey` variants and enforce zero-bound and `u32::MAX` guards (`INV-1`).
#[test]
fn stateless_sha256_prng_is_deterministic_collision_free_and_guarded() {
    let entity_keys = [
        EntityRngKey::Unit(unit_id("uk_inf_1")),
        EntityRngKey::GroundCombat {
            attacker: unit_id("uk_inf_1"),
            defender: unit_id("ger_arm_1"),
        },
        EntityRngKey::TechResearch {
            major_power: major_power_id("uk"),
            tech_track: tech_track_id("armor"),
        },
        EntityRngKey::WeatherZone(weather_zone_id("temperate")),
        EntityRngKey::SeaZone(sea_zone_id("sz_west")),
        EntityRngKey::TaskForce(task_force_id("ger_tf_1")),
        EntityRngKey::AirWing(air_wing_id("uk_air_1")),
        EntityRngKey::Ship(ship_id("uk_dd_1")),
        EntityRngKey::NavalEngagement {
            attacker: task_force_id("ger_tf_1"),
            defender: task_force_id("uk_tf_1"),
        },
        EntityRngKey::AirEngagement {
            attacker: air_wing_id("uk_air_1"),
            defender: air_wing_id("ger_air_1"),
        },
        EntityRngKey::ConvoyRoute(convoy_route_id("atlantic_lend_lease")),
        EntityRngKey::AirSector {
            hex: hex_id_6x4(4, 0),
            side: side_id("allies"),
        },
        EntityRngKey::Event(event_id("ev_usa_entry")),
    ];

    let mut distinct_outputs = BTreeSet::new();
    for entity_key in entity_keys {
        let sim_key = SimRngKey {
            match_seed: 123_456,
            turn: 1,
            phase_id: SimPhaseId(100),
            domain_id: SimDomainId::Ground,
            entity_key,
            action_seq: 0,
        };
        let bytes_first = sim_key.draw_bytes(0);
        let bytes_second = sim_key.draw_bytes(0);
        assert_eq!(bytes_first, bytes_second);
        assert_ne!(bytes_first, [0u8; 32]);
        let expected_u64 = u64::from_be_bytes([
            bytes_first[0],
            bytes_first[1],
            bytes_first[2],
            bytes_first[3],
            bytes_first[4],
            bytes_first[5],
            bytes_first[6],
            bytes_first[7],
        ]);
        assert_eq!(sim_key.draw_u64(0), expected_u64);
        assert!(distinct_outputs.insert(bytes_first));
    }

    // Verify length-framed composite keys cannot collide on string boundary shifts ("ab"+"c" vs "a"+"bc").
    let key_ab_c = SimRngKey {
        match_seed: 7,
        turn: 1,
        phase_id: SimPhaseId(100),
        domain_id: SimDomainId::Ground,
        entity_key: EntityRngKey::GroundCombat {
            attacker: unit_id("ab"),
            defender: unit_id("c"),
        },
        action_seq: 0,
    };
    let key_a_bc = SimRngKey {
        entity_key: EntityRngKey::GroundCombat {
            attacker: unit_id("a"),
            defender: unit_id("bc"),
        },
        ..key_ab_c.clone()
    };
    assert_ne!(key_ab_c.draw_bytes(0), key_a_bc.draw_bytes(0));

    // Verify AiRngKey is domain-separated and bounded draws advance draw_idx monotonically.
    let ai_key = AiRngKey {
        match_seed: 123_456,
        turn: 1,
        major_power_id: major_power_id("uk"),
        role_id: role_id("uk_high_cmd"),
        ai_step_seq: 0,
    };
    assert_ne!(ai_key.draw_bytes(0), [0u8; 32]);
    assert!(distinct_outputs.insert(ai_key.draw_bytes(0)));

    let mut draw_cursor = 0_u32;
    let zero_bound_error = key_ab_c
        .draw_bounded_u64(0, &mut draw_cursor)
        .expect_err("bound == 0 must fail");
    assert_eq!(zero_bound_error.code, SimErrorCode::InvalidStateTransition);
    assert_eq!(draw_cursor, 0);

    let sample_bounded = key_ab_c
        .draw_bounded_u64(17, &mut draw_cursor)
        .expect("bounded draw succeeds");
    assert!(sample_bounded < 17);
    assert!(draw_cursor >= 1);

    let bps_sample = ai_key
        .draw_bps(&mut draw_cursor)
        .expect("bps draw succeeds");
    assert!(bps_sample < BPS_SCALE);

    let mut overflow_cursor = u32::MAX;
    let overflow_error = ai_key
        .draw_bounded_u64(10, &mut overflow_cursor)
        .expect_err("u32::MAX draw_idx must fail closed");
    assert_eq!(overflow_error.code, SimErrorCode::IntegerOverflow);
    assert_eq!(overflow_cursor, u32::MAX);
}

/// Verifies `SafeI64` enforces `±MAX_JS_SAFE_INT` bounds on construction and serde round-trips (`INV-1`, `INV-6`).
#[test]
fn safe_i64_enforces_javascript_safe_integer_bounds() {
    let valid_cases = [0_i64, 1, -1, MAX_JS_SAFE_INT, -MAX_JS_SAFE_INT];
    for candidate in valid_cases {
        let safe_value = SafeI64::new(candidate).expect("safe integer within JS ceiling");
        assert_eq!(safe_value.get(), candidate);
        let serialized = serde_json::to_string(&safe_value).expect("serialize SafeI64");
        let parsed: SafeI64 = serde_json::from_str(&serialized).expect("deserialize SafeI64");
        assert_eq!(parsed, safe_value);
    }

    let invalid_cases = [
        MAX_JS_SAFE_INT + 1,
        -MAX_JS_SAFE_INT - 1,
        i64::MAX,
        i64::MIN,
    ];
    for candidate in invalid_cases {
        let error = SafeI64::new(candidate).expect_err("out-of-range integer must fail");
        assert_eq!(error.code, SimErrorCode::InvalidSafeInteger);
        let raw_json = candidate.to_string();
        assert!(
            serde_json::from_str::<SafeI64>(&raw_json).is_err(),
            "serde Deserialize must reject unsafe integer {candidate}"
        );
    }
}

/// Verifies `VeterancyXp` bounds, all five `VeterancyTier` thresholds, saturating `gain`, and
/// `u128`-widened `dilute_with_replacements` (`INV-1`, `INV-5`).
#[test]
fn veterancy_xp_validates_bounds_tiers_gain_and_dilution() {
    let tier_cases = [
        (0_u32, VeterancyTier::Green),
        (1_999, VeterancyTier::Green),
        (2_000, VeterancyTier::Regular),
        (3_999, VeterancyTier::Regular),
        (4_000, VeterancyTier::Seasoned),
        (5_999, VeterancyTier::Seasoned),
        (6_000, VeterancyTier::Veteran),
        (7_999, VeterancyTier::Veteran),
        (8_000, VeterancyTier::Elite),
        (MAX_VETERANCY_XP, VeterancyTier::Elite),
    ];
    for (raw_xp, expected_tier) in tier_cases {
        let veterancy = VeterancyXp::new(raw_xp).expect("valid VeterancyXp");
        assert_eq!(veterancy.get(), raw_xp);
        assert_eq!(veterancy.tier(), expected_tier);
    }

    let out_of_bounds_error =
        VeterancyXp::new(MAX_VETERANCY_XP + 1).expect_err("xp above MAX_VETERANCY_XP must fail");
    assert_eq!(out_of_bounds_error.code, SimErrorCode::OutOfBounds);

    let seasoned = VeterancyXp::new(5_000).expect("valid xp");
    assert_eq!(seasoned.gain(9_000).get(), MAX_VETERANCY_XP);
    assert_eq!(seasoned.gain(u32::MAX).get(), MAX_VETERANCY_XP);

    let rookie = VeterancyXp::new(1_000).expect("valid replacement xp");
    let diluted = seasoned
        .dilute_with_replacements(6_000, 4_000, rookie)
        .expect("dilution succeeds");
    // (5000 * 6000 + 1000 * 4000) / 10000 = 3400
    assert_eq!(diluted.get(), 3_400);

    let zero_total_error = seasoned
        .dilute_with_replacements(0, 0, rookie)
        .expect_err("zero combined strength must fail");
    assert_eq!(zero_total_error.code, SimErrorCode::InvalidStateTransition);
}

/// Verifies `MaterialMap` helpers and basis-point scaling enforce checked atomicity and truncation
/// toward zero (`INV-1`, `INV-3`, `INV-5`).
#[test]
fn material_map_and_bps_scaling_helpers_fail_closed_atomically() {
    let mut stockpile = material_map(&[("steel", 50), ("raw_materials", 0)]);
    assert_eq!(material_amount(&stockpile, &material_id("steel")), 50);
    assert_eq!(material_amount(&stockpile, &material_id("oil")), 0);

    normalize_material_map(&mut stockpile).expect("normalize strips zero");
    assert!(!stockpile.contains_key(&material_id("raw_materials")));

    // Atomic fail-closed check on overflow leaves destination untouched.
    let before_overflow = stockpile.clone();
    let overflow_delta = material_map(&[("oil", 10), ("steel", i64::MAX)]);
    let add_error = checked_add_materials(&mut stockpile, &overflow_delta)
        .expect_err("i64 overflow must fail closed");
    assert_eq!(add_error.code, SimErrorCode::IntegerOverflow);
    assert_eq!(stockpile, before_overflow);

    // Atomic fail-closed check on insufficient material subtraction leaves destination untouched.
    let sub_delta = material_map(&[("steel", 60)]);
    let sub_error =
        checked_sub_materials(&mut stockpile, &sub_delta).expect_err("underflow must fail closed");
    assert_eq!(sub_error.code, SimErrorCode::InvalidStateTransition);
    assert_eq!(stockpile, before_overflow);

    checked_add_materials(&mut stockpile, &material_map(&[("oil", 25)])).expect("add oil");
    checked_sub_materials(&mut stockpile, &material_map(&[("steel", 50)])).expect("consume steel");
    assert!(!stockpile.contains_key(&material_id("steel")));
    assert_eq!(material_amount(&stockpile, &material_id("oil")), 25);

    // Basis-point truncation toward zero and overflow checks.
    assert_eq!(scale_bps_i64(101, 5_000).expect("scale positive"), 50);
    assert_eq!(scale_bps_i64(-101, 5_000).expect("scale negative"), -50);
    assert_eq!(
        scale_bps_i64(i64::MAX, 20_000)
            .expect_err("overflow i64")
            .code,
        SimErrorCode::IntegerOverflow
    );

    assert_eq!(scale_bps_u32(101, 5_000).expect("scale u32"), 50);
    assert_eq!(
        scale_bps_u32(u32::MAX, 20_000)
            .expect_err("overflow u32")
            .code,
        SimErrorCode::IntegerOverflow
    );

    assert_eq!(
        apply_modifier_bps_u16(100, 1_500).expect("apply +15% modifier"),
        115
    );
    assert_eq!(
        apply_modifier_bps_u16(100, -10_000).expect("apply -100% modifier"),
        0
    );
    assert_eq!(
        apply_modifier_bps_u16(100, -10_001)
            .expect_err("negative result must overflow")
            .code,
        SimErrorCode::IntegerOverflow
    );
    assert_eq!(
        apply_modifier_bps_u16(u16::MAX, 10_000)
            .expect_err("u16 overflow must fail")
            .code,
        SimErrorCode::IntegerOverflow
    );

    // Confirm StaticScenario::from_bundle accepts a valid bundle with no unexpected errors.
    let _static_scenario =
        StaticScenario::from_bundle(minimal_canonical_bundle()).expect("valid bundle loads");
    let _ = (WorldStateHash([1u8; 32]), minor_nation("canada"));
}
