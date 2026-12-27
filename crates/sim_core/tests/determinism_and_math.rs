#![cfg(not(target_arch = "wasm32"))]

//! Determinism, canonical binary SHA-256 `WorldStateHash` oracle parity, `WorldDynamicState`
//! checkpoint round-trips and fail-closed validation, domain-separated SHA-256 counter PRNG
//! (`SimRngKey` and `AiRngKey`), and checked fixed-point math (`SafeI64`, `VeterancyXp`,
//! `MaterialMap`, basis-point scaling) tests (`INV-1`, `INV-3`, `G-1`).

mod common;
#[path = "common/reference.rs"]
mod reference;

use std::collections::BTreeSet;

use common::{
    fresh_world_state, hex_id_6x4, major_nation, material_map, minimal_canonical_bundle,
    minor_nation, slug,
};
use reference::{
    first_u64_be, reference_ai_rng_bytes, reference_sim_rng_bytes, reference_world_state_hash,
};
use sim_core::{
    ActiveAirDirective, ActiveAirDirectiveKind, ActiveConvoyMissionKind, AiRngKey, BPS_SCALE,
    CombatSupportInput, ConvoyMissionAssignment, DigestHex, EntityRngKey, FixedAttachmentState,
    GroundUnitLocation, GroundUnitState, HexRect, InitialAlignment, MAX_JS_SAFE_INT,
    MAX_VETERANCY_XP, NationSlot, PlayableSide, PortShipState, PowerEconomyState,
    ProductionQueueItem, SafeI64, SimDomainId, SimErrorCode, SimPhaseId, SimRngKey,
    TechTierModifiers, VeterancyTier, VeterancyXp, WeatherState, WorldDynamicState, WorldState,
    WorldStateHash, apply_modifier_bps_u16, checked_add_materials, checked_sub_materials,
    compute_world_state_hash, material_amount, normalize_material_map, scale_bps_i64,
    scale_bps_u32,
};

/// Builds a richly mutated `WorldState` exercising embarked subordinates, runtime minor theater,
/// active directives, convoy mission, production queue, combat support, events, and reveals.
fn build_rich_mutated_world_state(match_seed: u64) -> WorldState {
    let mut state = fresh_world_state(match_seed);
    state.advance_action_seq().expect("advance action_seq");
    state
        .assemble_task_force(
            slug("uk_task_force_1"),
            major_nation("uk"),
            slug("uk_theater_west"),
            hex_id_6x4(2, 2),
            &[slug("uk_transport_1"), slug("uk_destroyer_1")],
        )
        .expect("assemble UK task force");
    state
        .embark_ground_unit(&slug("uk_infantry_1"), &slug("uk_task_force_1"))
        .expect("embark uk_infantry_1");
    state
        .set_task_force_convoy_mission(
            &slug("uk_task_force_1"),
            Some(ConvoyMissionAssignment {
                route_id: slug("atlantic_lend_lease"),
                mission: ActiveConvoyMissionKind::Escort,
            }),
        )
        .expect("assign convoy escort");
    state
        .set_air_wing_directive(
            &slug("uk_air_wing_1"),
            Some(ActiveAirDirective {
                directive: ActiveAirDirectiveKind::AirSuperiority,
                target_hex: hex_id_6x4(4, 1),
                radius_hexes: 2,
            }),
            true,
        )
        .expect("assign air directive");
    state
        .align_or_spawn_minor_nation(&slug("norway"), &slug("uk"), None)
        .expect("align norway with new theater");
    state
        .set_production_queue(
            &slug("uk"),
            vec![ProductionQueueItem {
                unit_type_id: slug("infantry_div"),
                target_hex: hex_id_6x4(0, 1),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
                remaining_ic: 6,
                total_ic: 10,
            }],
        )
        .expect("set UK production queue");
    state
        .set_combat_support(CombatSupportInput {
            target_hex: hex_id_6x4(4, 1),
            attacker_side: PlayableSide::Allies,
            cas_attack_bonus_bps: 300,
            cas_defense_penalty_bps: 150,
            shore_bombardment_attack_bonus_bps: 200,
            shore_bombardment_defense_penalty_bps: 100,
            supporting_air_wings: BTreeSet::from([slug("uk_air_wing_1")]),
            supporting_task_forces: BTreeSet::from([slug("uk_task_force_1")]),
        })
        .expect("set combat support");
    state
        .set_decision_flag("rich_flag", true)
        .expect("set flag");
    state
        .mark_one_shot_event_fired(&slug("event_usa_entry"))
        .expect("mark one-shot event");
    state
        .set_pending_decision(slug("event_usa_entry"), slug("usa"))
        .expect("set pending decision");
    state
        .apply_transient_reveals(&slug("allies"), &[hex_id_6x4(4, 1), hex_id_6x4(5, 0)])
        .expect("apply transient reveals");
    state
}

/// Verifies `WorldStateHash` matches the independent canonical binary SHA-256 oracle across
/// baseline and richly mutated states, stays invariant across separate `Arc<StaticScenario>`
/// instances and recycled `UnitSlot`s, and validates `from_hex` error paths (`INV-1`, `G-1`).
#[test]
fn world_state_hash_matches_binary_oracle_and_stays_cache_invariant() {
    let baseline_a = fresh_world_state(42);
    let baseline_b = fresh_world_state(42);
    let expected_baseline = reference_world_state_hash(&baseline_a);
    assert_eq!(baseline_a.compute_hash(), expected_baseline);
    assert_eq!(compute_world_state_hash(&baseline_a), expected_baseline);
    assert_eq!(baseline_b.compute_hash(), expected_baseline);

    let rich_state = build_rich_mutated_world_state(42);
    let expected_rich = reference_world_state_hash(&rich_state);
    assert_eq!(rich_state.compute_hash(), expected_rich);
    assert_ne!(expected_rich, expected_baseline);

    // Recycled UnitSlot allocations must not alter canonical WorldStateHash.
    let mut direct_spawn = fresh_world_state(42);
    let mut recycled_spawn = fresh_world_state(42);
    let temporary_unit = GroundUnitState {
        unit_type_id: slug("infantry_div"),
        owner_nation: major_nation("uk"),
        command_node_id: slug("uk_theater_west"),
        location: GroundUnitLocation::LandHex {
            hex: hex_id_6x4(0, 1),
        },
        strength_bps: BPS_SCALE,
        veterancy: VeterancyXp::ZERO,
        entrenchment: 0,
        movement_points_remaining: 3,
        has_acted: false,
        refit_tier: 0,
    };
    recycled_spawn
        .spawn_ground_unit(slug("temporary_slot_unit"), temporary_unit.clone())
        .expect("spawn temporary unit");
    recycled_spawn
        .destroy_ground_unit(&slug("temporary_slot_unit"))
        .expect("destroy temporary unit to recycle UnitSlot");
    recycled_spawn
        .spawn_ground_unit(slug("uk_infantry_2"), temporary_unit.clone())
        .expect("spawn into recycled slot");
    direct_spawn
        .spawn_ground_unit(slug("uk_infantry_2"), temporary_unit)
        .expect("spawn directly");
    assert_eq!(recycled_spawn.compute_hash(), direct_spawn.compute_hash());

    // Valid and malformed hex parsing on WorldStateHash and DigestHex.
    let valid_hex = expected_baseline.to_hex();
    assert_eq!(
        WorldStateHash::from_hex(&valid_hex).expect("valid WorldStateHash hex"),
        expected_baseline
    );
    assert_eq!(
        DigestHex::from_hex(&valid_hex).expect("valid DigestHex hex"),
        DigestHex(expected_baseline.0)
    );
    for malformed in [
        valid_hex.to_uppercase(),
        "a".repeat(63),
        "a".repeat(65),
        format!("{}g", "0".repeat(63)),
    ] {
        assert_eq!(
            WorldStateHash::from_hex(&malformed)
                .expect_err("malformed WorldStateHash hex rejected")
                .code,
            SimErrorCode::SerializationError
        );
        assert_eq!(
            DigestHex::from_hex(&malformed)
                .expect_err("malformed DigestHex hex rejected")
                .code,
            SimErrorCode::SerializationError
        );
    }
}

/// Verifies `WorldStateHash` changes on mutations to every dynamic domain plus `bundle_hash` (`INV-1`).
#[test]
fn world_state_hash_is_sensitive_to_every_dynamic_domain_and_bundle_hash() {
    let baseline = fresh_world_state(42);
    let baseline_hash = baseline.compute_hash();

    let mut variant_bundle = minimal_canonical_bundle();
    variant_bundle.meta.calendar.max_rounds = 60;
    let variant_bundle_state =
        WorldState::from_scenario(variant_bundle, 42).expect("init variant bundle");
    assert_ne!(variant_bundle_state.compute_hash(), baseline_hash);

    type WorldMutator = fn(&mut WorldState);
    let domain_mutations: &[(&str, WorldMutator)] = &[
        ("turn advance", |state| {
            state
                .advance_turn(2, PlayableSide::Allies, slug("uk"))
                .expect("advance turn");
        }),
        ("active_side and active_power", |state| {
            state
                .advance_turn(1, PlayableSide::Axis, slug("germany"))
                .expect("switch active side");
        }),
        ("action_seq", |state| {
            state.advance_action_seq().expect("advance action_seq");
        }),
        ("next_entity_seq", |state| {
            state.allocate_unit_id().expect("allocate unit id");
        }),
        ("victor", |state| {
            state.set_victor(PlayableSide::Allies).expect("set victor");
        }),
        ("combat_support", |state| {
            state
                .set_combat_support(CombatSupportInput {
                    target_hex: hex_id_6x4(4, 1),
                    attacker_side: PlayableSide::Allies,
                    cas_attack_bonus_bps: 400,
                    cas_defense_penalty_bps: 100,
                    shore_bombardment_attack_bonus_bps: 0,
                    shore_bombardment_defense_penalty_bps: 0,
                    supporting_air_wings: BTreeSet::from([slug("uk_air_wing_1")]),
                    supporting_task_forces: BTreeSet::new(),
                })
                .expect("set combat support");
        }),
        ("hexes", |state| {
            state
                .set_hex_infra_damage(hex_id_6x4(1, 1), 15)
                .expect("set infra damage");
        }),
        ("ground_units", |state| {
            state
                .entrench_ground_unit(&slug("uk_infantry_1"), 2, true)
                .expect("entrench ground unit");
        }),
        ("port_ships", |state| {
            state
                .set_port_ship_hp_and_xp(&slug("uk_destroyer_1"), 8_000, VeterancyXp::ZERO, None)
                .expect("update port ship hp");
        }),
        ("task_forces", |state| {
            state
                .move_task_force(&slug("germany_task_force_1"), hex_id_6x4(3, 1), 4, true)
                .expect("move task force");
        }),
        ("air_wings", |state| {
            state
                .rebase_air_wing(&slug("uk_air_wing_1"), hex_id_6x4(1, 1), true)
                .expect("rebase air wing");
        }),
        ("command_nodes", |state| {
            state
                .move_field_hq(&slug("uk_hq_london"), hex_id_6x4(0, 1))
                .expect("move field hq");
        }),
        ("power_roles and minor_nations", |state| {
            state
                .align_or_spawn_minor_nation(&slug("norway"), &slug("uk"), None)
                .expect("align minor");
        }),
        ("fixed_attachments", |state| {
            state
                .remove_fixed_attachment(&slug("coastal_battery_germany"))
                .expect("remove attachment");
        }),
        ("stockpiles", |state| {
            state
                .set_power_economy(
                    &slug("uk"),
                    PowerEconomyState {
                        materials: material_map(&[("steel", 10)]),
                        fuel: 100,
                        manpower: 4_000,
                        available_ic: 20,
                        last_ic_headroom_bps: 1_000,
                    },
                )
                .expect("set power economy");
        }),
        ("unlocked_tech_tier", |state| {
            state
                .advance_unlocked_tech_tier(&slug("germany"), &slug("armor"), 2)
                .expect("advance tech tier");
        }),
        ("tech_progress_ic", |state| {
            state
                .set_tech_progress_ic(&slug("uk"), &slug("armor"), 40)
                .expect("set tech progress");
        }),
        ("production_queue", |state| {
            state
                .set_production_queue(
                    &slug("uk"),
                    vec![ProductionQueueItem {
                        unit_type_id: slug("infantry_div"),
                        target_hex: hex_id_6x4(0, 1),
                        command_node_id: slug("uk_theater_west"),
                        owner_nation: major_nation("uk"),
                        remaining_ic: 10,
                        total_ic: 10,
                    }],
                )
                .expect("set production queue");
        }),
        ("convoy_interdiction_bps", |state| {
            state
                .set_convoy_interdiction_bps(&slug("atlantic_lend_lease"), 500)
                .expect("set convoy interdiction");
        }),
        ("major_powers", |state| {
            state
                .set_nation_morale_bps(&major_nation("uk"), 7_000)
                .expect("set morale");
        }),
        ("weather_zones", |state| {
            state
                .set_weather_zone_state(&slug("temperate"), WeatherState::MudRain)
                .expect("set weather");
        }),
        ("decision_flags", |state| {
            state
                .set_decision_flag("winter_plan", true)
                .expect("set flag");
        }),
        ("fired_one_shot_events", |state| {
            state
                .mark_one_shot_event_fired(&slug("event_usa_entry"))
                .expect("mark one-shot event");
        }),
        ("pending_decisions", |state| {
            state
                .set_pending_decision(slug("event_usa_entry"), slug("usa"))
                .expect("set pending decision");
        }),
        ("transient_reveals", |state| {
            state
                .apply_transient_reveals(&slug("allies"), &[hex_id_6x4(4, 1)])
                .expect("apply reveal");
        }),
    ];

    let mut observed_hashes = BTreeSet::from([baseline_hash, variant_bundle_state.compute_hash()]);
    for (case_label, apply_mutation) in domain_mutations {
        let mut mutated = fresh_world_state(42);
        apply_mutation(&mut mutated);
        let mutated_hash = mutated.compute_hash();
        assert_eq!(mutated_hash, reference_world_state_hash(&mutated));
        assert_ne!(
            mutated_hash, baseline_hash,
            "mutation `{case_label}` must alter WorldStateHash"
        );
        assert!(
            observed_hashes.insert(mutated_hash),
            "mutation `{case_label}` collided with another hash"
        );
    }
}

/// Verifies `WorldStateHash` stays invariant under canonical map normalization (explicit zero,
/// `false`, or empty reveal clearing restores the exact baseline hash) (`INV-1`).
#[test]
fn world_state_hash_preserves_canonical_map_normalization_equivalence() {
    let mut state = fresh_world_state(77);
    let baseline_hash = state.compute_hash();

    state
        .apply_transient_reveals(&slug("allies"), &[hex_id_6x4(4, 0)])
        .expect("apply reveal");
    state
        .clear_transient_reveals(&slug("allies"))
        .expect("clear reveal");
    assert!(state.transient_reveals().is_empty());
    assert_eq!(state.compute_hash(), baseline_hash);

    state
        .set_decision_flag("temporary_flag", true)
        .expect("set flag");
    state
        .set_decision_flag("temporary_flag", false)
        .expect("clear flag");
    assert!(
        !state
            .diplomacy_weather()
            .decision_flags
            .contains_key("temporary_flag")
    );
    assert_eq!(state.compute_hash(), baseline_hash);

    state
        .set_tech_progress_ic(&slug("uk"), &slug("armor"), 50)
        .expect("set tech progress");
    state
        .set_tech_progress_ic(&slug("uk"), &slug("armor"), 0)
        .expect("clear tech progress");
    assert!(!state.economy().tech_progress_ic.contains_key("uk"));
    assert_eq!(state.compute_hash(), baseline_hash);
}

/// Verifies `WorldDynamicState` checkpoint round-trip preserves rich runtime state, derived
/// spatial/role caches, and `FieldHq` subordinate gating on the restored `WorldState` (`INV-1`, `INV-4`).
#[test]
fn world_dynamic_state_checkpoint_round_trips_rich_state_identically() {
    let original = build_rich_mutated_world_state(9_001);
    let expected_hash = original.compute_hash();
    let full_rect = HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 5,
        max_y: 3,
    };

    let exported = original.to_dynamic_state();
    let encoded_json = serde_json::to_string(&exported).expect("serialize WorldDynamicState");
    let decoded =
        WorldDynamicState::from_json_str(&encoded_json).expect("deserialize WorldDynamicState");
    assert_eq!(decoded, exported);

    let mut restored = WorldState::from_checkpoint(original.static_scenario().clone(), decoded)
        .expect("restore rich checkpoint");
    assert_eq!(restored.compute_hash(), expected_hash);
    assert_eq!(restored.role_topology(), original.role_topology());
    assert_eq!(
        restored.query_viewport_chunks(full_rect),
        original.query_viewport_chunks(full_rect)
    );
    restored
        .verify_cinv6()
        .expect("restored checkpoint passes CINV-6");

    // Rebuilt field_hq_subordinates must still block removing uk_hq_london while embarked uk_infantry_1 exists.
    assert_eq!(
        restored
            .remove_field_hq(&slug("uk_hq_london"))
            .expect_err("restored FieldHq with embarked subordinate must remain protected")
            .code,
        SimErrorCode::CommandTreeViolation
    );
}

/// Verifies `WorldDynamicState::from_json_str` rejects unknown fields without reflecting secrets (`INV-3`).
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

/// Verifies `WorldState::from_checkpoint` fails closed on corrupted metadata, diplomacy, key-set,
/// and hex invariants (`INV-1`, `INV-3`).
#[test]
fn from_checkpoint_rejects_corrupted_meta_diplomacy_and_hex_invariants() {
    let baseline = fresh_world_state(21);
    let static_scenario = baseline.static_scenario().clone();

    type CheckpointMutator = fn(&mut WorldDynamicState);
    let invalid_cases: &[(&str, CheckpointMutator)] = &[
        ("mismatched bundle_hash", |checkpoint| {
            checkpoint.bundle_hash.0[0] ^= 0xff;
        }),
        ("mismatched nation_table", |checkpoint| {
            checkpoint.nation_table.reverse();
        }),
        ("truncated hexes vector", |checkpoint| {
            checkpoint.hexes.pop();
        }),
        ("turn == 0", |checkpoint| {
            checkpoint.turn_meta.turn = 0;
        }),
        ("active_power mismatched with active_side", |checkpoint| {
            checkpoint.turn_meta.active_side = PlayableSide::Allies;
            checkpoint.turn_meta.active_power = slug("germany");
        }),
        ("missing major_powers key", |checkpoint| {
            checkpoint.diplomacy_weather.major_powers.remove("usa");
        }),
        ("missing minor_nations key", |checkpoint| {
            checkpoint.diplomacy_weather.minor_nations.remove("poland");
        }),
        ("missing weather_zones key", |checkpoint| {
            checkpoint
                .diplomacy_weather
                .weather_zones
                .remove("temperate");
        }),
        ("missing economy stockpiles key", |checkpoint| {
            checkpoint.economy.stockpiles.remove("usa");
        }),
        ("missing economy production_queue key", |checkpoint| {
            checkpoint.economy.production_queue.remove("usa");
        }),
        (
            "missing economy convoy_interdiction_bps key",
            |checkpoint| {
                checkpoint
                    .economy
                    .convoy_interdiction_bps
                    .remove("atlantic_lend_lease");
            },
        ),
        ("mutated immutable MajorPower capital_hex", |checkpoint| {
            checkpoint
                .diplomacy_weather
                .major_powers
                .get_mut("uk")
                .expect("uk exists")
                .capital_hex = hex_id_6x4(1, 1);
        }),
        ("mutated immutable MajorPower side_id", |checkpoint| {
            checkpoint
                .diplomacy_weather
                .major_powers
                .get_mut("uk")
                .expect("uk exists")
                .side_id = slug("axis");
        }),
        ("downgraded initial_belligerent major power", |checkpoint| {
            checkpoint
                .diplomacy_weather
                .major_powers
                .get_mut("germany")
                .expect("germany exists")
                .belligerent = false;
        }),
        ("pre-aligned minor controller changed", |checkpoint| {
            checkpoint
                .diplomacy_weather
                .major_powers
                .get_mut("usa")
                .expect("usa exists")
                .belligerent = true;
            let canada = checkpoint
                .diplomacy_weather
                .minor_nations
                .get_mut("canada")
                .expect("canada exists");
            canada.controlling_major_power = Some(slug("usa"));
            canada.default_command_node_id = Some(slug("usa_theater_atlantic"));
            checkpoint
                .entities
                .ground_units
                .get_mut("canada_infantry_1")
                .expect("canada_infantry_1 exists")
                .command_node_id = slug("usa_theater_atlantic");
            checkpoint
                .entities
                .port_ships
                .get_mut("canada_destroyer_1")
                .expect("canada_destroyer_1 exists")
                .command_node_id = slug("usa_theater_atlantic");
        }),
        ("unspawned minor marked belligerent", |checkpoint| {
            checkpoint
                .diplomacy_weather
                .minor_nations
                .get_mut("poland")
                .expect("poland exists")
                .belligerent = true;
        }),
        ("unspawned minor owning a hex", |checkpoint| {
            let poland_slot = checkpoint
                .nation_table
                .iter()
                .position(|nation| *nation == minor_nation("poland"))
                .expect("poland in nation_table");
            checkpoint.hexes[hex_id_6x4(4, 3).0 as usize].owner =
                Some(NationSlot(u16::try_from(poland_slot).expect("fits u16")));
        }),
        ("zero-bps minor alignment", |checkpoint| {
            checkpoint
                .diplomacy_weather
                .minor_nations
                .get_mut("norway")
                .expect("norway exists")
                .alignment = Some(InitialAlignment {
                side: PlayableSide::Allies,
                bps: 0,
            });
        }),
        ("out-of-bounds NationSlot on land hex", |checkpoint| {
            checkpoint.hexes[hex_id_6x4(4, 3).0 as usize].owner = Some(NationSlot(999));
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
        ("non-canonical explicit false decision flag", |checkpoint| {
            checkpoint
                .diplomacy_weather
                .decision_flags
                .insert("stale_false".to_owned(), false);
        }),
        ("empty transient_reveals set", |checkpoint| {
            checkpoint
                .transient_reveals
                .insert(slug("allies"), BTreeSet::new());
        }),
        (
            "unspawned neutral side in transient_reveals",
            |checkpoint| {
                checkpoint
                    .transient_reveals
                    .insert(slug("neutral_poland"), BTreeSet::from([hex_id_6x4(5, 2)]));
            },
        ),
    ];

    for (case_label, mutate_checkpoint) in invalid_cases {
        let mut corrupted = baseline.to_dynamic_state();
        mutate_checkpoint(&mut corrupted);
        assert!(
            WorldState::from_checkpoint(static_scenario.clone(), corrupted).is_err(),
            "corrupted checkpoint case `{case_label}` must fail closed"
        );
    }

    // Isolated aligned minor belligerent mismatch on Norway (initial_belligerent == false)
    // aligned under belligerent UK so initial_belligerent monotonicity is never tripped.
    let mut aligned_norway_state = fresh_world_state(21);
    aligned_norway_state
        .align_or_spawn_minor_nation(&slug("norway"), &slug("uk"), None)
        .expect("align norway under belligerent uk");
    let mut mismatched_minor_checkpoint = aligned_norway_state.to_dynamic_state();
    mismatched_minor_checkpoint
        .diplomacy_weather
        .minor_nations
        .get_mut("norway")
        .expect("norway exists")
        .belligerent = false;
    assert!(
        WorldState::from_checkpoint(static_scenario, mismatched_minor_checkpoint).is_err(),
        "aligned minor belligerent mismatch with controller must fail closed"
    );
}

/// Verifies `WorldState::from_checkpoint` fails closed on isolated embarked-transport, ship
/// conservation, entity, economy, combat support, and `power_roles` defects (`INV-1`, `INV-4`).
#[test]
fn from_checkpoint_rejects_corrupted_entity_embark_economy_and_role_invariants() {
    let mut with_transport = fresh_world_state(22);
    with_transport
        .assemble_task_force(
            slug("uk_transport_tf"),
            major_nation("uk"),
            slug("uk_theater_west"),
            hex_id_6x4(2, 2),
            &[slug("uk_transport_1")],
        )
        .expect("assemble UK capacity-2 transport task force");
    let static_scenario = with_transport.static_scenario().clone();

    type CheckpointMutator = fn(&mut WorldDynamicState);
    let invalid_cases: &[(&str, CheckpointMutator)] = &[
        ("isolated forward broken embarked bijection", |checkpoint| {
            checkpoint
                .entities
                .ground_units
                .get_mut("uk_infantry_1")
                .expect("uk_infantry_1 exists")
                .location = GroundUnitLocation::Embarked {
                task_force_id: slug("uk_transport_tf"),
            };
        }),
        ("isolated reverse broken embarked bijection", |checkpoint| {
            checkpoint
                .entities
                .task_forces
                .get_mut("uk_transport_tf")
                .expect("uk_transport_tf exists")
                .embarked_ground_units
                .insert(slug("uk_infantry_1"));
        }),
        (
            "isolated amphibious capacity overflow (3 units on capacity-2 TF)",
            |checkpoint| {
                let transport_task_force = checkpoint
                    .entities
                    .task_forces
                    .get_mut("uk_transport_tf")
                    .expect("uk_transport_tf exists");
                for extra_slug in ["uk_extra_1", "uk_extra_2", "uk_extra_3"] {
                    transport_task_force
                        .embarked_ground_units
                        .insert(slug(extra_slug));
                    checkpoint.entities.ground_units.insert(
                        slug(extra_slug),
                        GroundUnitState {
                            unit_type_id: slug("infantry_div"),
                            owner_nation: major_nation("uk"),
                            command_node_id: slug("uk_theater_west"),
                            location: GroundUnitLocation::Embarked {
                                task_force_id: slug("uk_transport_tf"),
                            },
                            strength_bps: BPS_SCALE,
                            veterancy: VeterancyXp::ZERO,
                            entrenchment: 0,
                            movement_points_remaining: 0,
                            has_acted: true,
                            refit_tier: 0,
                        },
                    );
                }
            },
        ),
        (
            "isolated diplomatic incompatibility for embarked unit",
            |checkpoint| {
                checkpoint
                    .entities
                    .ground_units
                    .get_mut("usa_infantry_1")
                    .expect("usa_infantry_1 exists")
                    .location = GroundUnitLocation::Embarked {
                    task_force_id: slug("uk_transport_tf"),
                };
                checkpoint
                    .entities
                    .task_forces
                    .get_mut("uk_transport_tf")
                    .expect("uk_transport_tf exists")
                    .embarked_ground_units
                    .insert(slug("usa_infantry_1"));
            },
        ),
        (
            "global ShipId duplication across port_ships and task_forces",
            |checkpoint| {
                let duplicate_port_ship = checkpoint.entities.port_ships["uk_destroyer_1"].clone();
                checkpoint
                    .entities
                    .port_ships
                    .insert(slug("uk_transport_1"), duplicate_port_ship);
            },
        ),
        ("empty task force ships map", |checkpoint| {
            checkpoint
                .entities
                .task_forces
                .get_mut("germany_task_force_1")
                .expect("germany_task_force_1 exists")
                .ships
                .clear();
        }),
        (
            "ground unit attached to NationalHighCommand",
            |checkpoint| {
                checkpoint
                    .entities
                    .ground_units
                    .get_mut("uk_infantry_1")
                    .expect("uk_infantry_1 exists")
                    .command_node_id = slug("uk_high_command");
            },
        ),
        ("ground unit zero active strength", |checkpoint| {
            checkpoint
                .entities
                .ground_units
                .get_mut("uk_infantry_1")
                .expect("uk_infantry_1 exists")
                .strength_bps = 0;
        }),
        (
            "ground unit invalid refit_tier without tech track",
            |checkpoint| {
                checkpoint
                    .entities
                    .ground_units
                    .get_mut("uk_infantry_1")
                    .expect("uk_infantry_1 exists")
                    .refit_tier = 1;
            },
        ),
        ("duplicate primary ground unit on same hex", |checkpoint| {
            let duplicate_unit = checkpoint.entities.ground_units["uk_infantry_1"].clone();
            checkpoint
                .entities
                .ground_units
                .insert(slug("uk_infantry_duplicate"), duplicate_unit);
        }),
        ("FixedAttachmentState map key mismatch", |checkpoint| {
            let attachment =
                checkpoint.entities.fixed_attachments["coastal_battery_germany"].clone();
            checkpoint
                .entities
                .fixed_attachments
                .insert(slug("mismatched_key"), attachment);
        }),
        (
            "FixedAttachmentState inland coastal battery",
            |checkpoint| {
                checkpoint.entities.fixed_attachments.insert(
                    slug("inland_battery"),
                    FixedAttachmentState {
                        id: slug("inland_battery"),
                        owner_power: slug("uk"),
                        hex: hex_id_6x4(0, 1),
                        fort_bonus: 0,
                        aa_rating: 0,
                        coastal_battery: 3,
                    },
                );
            },
        ),
        (
            "ProductionQueueItem remaining_ic exceeds total_ic",
            |checkpoint| {
                checkpoint
                    .economy
                    .production_queue
                    .get_mut("uk")
                    .expect("uk queue exists")
                    .push(ProductionQueueItem {
                        unit_type_id: slug("infantry_div"),
                        target_hex: hex_id_6x4(0, 1),
                        command_node_id: slug("uk_theater_west"),
                        owner_nation: major_nation("uk"),
                        remaining_ic: 15,
                        total_ic: 10,
                    });
            },
        ),
        ("combat_support targeting sea hex", |checkpoint| {
            checkpoint.turn_meta.combat_support = Some(CombatSupportInput {
                target_hex: hex_id_6x4(2, 0),
                attacker_side: PlayableSide::Allies,
                cas_attack_bonus_bps: 100,
                cas_defense_penalty_bps: 0,
                shore_bombardment_attack_bonus_bps: 0,
                shore_bombardment_defense_penalty_bps: 0,
                supporting_air_wings: BTreeSet::new(),
                supporting_task_forces: BTreeSet::new(),
            });
        }),
        (
            "power_roles missing theater commander bijection",
            |checkpoint| {
                checkpoint
                    .entities
                    .power_roles
                    .get_mut("uk")
                    .expect("uk roles exist")
                    .remove("uk_theater_role");
            },
        ),
        ("unlocked_tech_tier above track max_tier", |checkpoint| {
            checkpoint
                .economy
                .unlocked_tech_tier
                .entry(slug("uk"))
                .or_default()
                .insert(slug("armor"), 9);
        }),
        (
            "non-canonical explicit zero tech_progress_ic entry",
            |checkpoint| {
                checkpoint
                    .economy
                    .tech_progress_ic
                    .entry(slug("uk"))
                    .or_default()
                    .insert(slug("armor"), 0);
            },
        ),
        ("negative fuel stockpile", |checkpoint| {
            checkpoint
                .economy
                .stockpiles
                .get_mut("uk")
                .expect("uk stockpile exists")
                .fuel = -1;
        }),
    ];

    for (case_label, mutate_checkpoint) in invalid_cases {
        let mut corrupted = with_transport.to_dynamic_state();
        mutate_checkpoint(&mut corrupted);
        assert!(
            WorldState::from_checkpoint(static_scenario.clone(), corrupted).is_err(),
            "corrupted checkpoint case `{case_label}` must fail closed"
        );
    }
}

/// Verifies `SimRngKey` and `AiRngKey` match the independent SHA-256 reference oracles across all
/// 13 `EntityRngKey` variants, vary on every field, and resist composite slug concatenation collisions (`INV-1`).
#[test]
fn sim_rng_and_ai_rng_match_reference_oracles_and_vary_on_every_field() {
    let entity_keys = [
        EntityRngKey::Unit(slug("uk_infantry_1")),
        EntityRngKey::GroundCombat {
            attacker: slug("uk_infantry_1"),
            defender: slug("germany_armor_1"),
        },
        EntityRngKey::TechResearch {
            major_power: slug("uk"),
            tech_track: slug("armor"),
        },
        EntityRngKey::WeatherZone(slug("temperate")),
        EntityRngKey::SeaZone(slug("sz_west")),
        EntityRngKey::TaskForce(slug("germany_task_force_1")),
        EntityRngKey::AirWing(slug("uk_air_wing_1")),
        EntityRngKey::Ship(slug("uk_destroyer_1")),
        EntityRngKey::NavalEngagement {
            attacker: slug("germany_task_force_1"),
            defender: slug("uk_task_force_1"),
        },
        EntityRngKey::AirEngagement {
            attacker: slug("uk_air_wing_1"),
            defender: slug("germany_air_wing_1"),
        },
        EntityRngKey::ConvoyRoute(slug("atlantic_lend_lease")),
        EntityRngKey::AirSector {
            hex: hex_id_6x4(4, 0),
            side: slug("allies"),
        },
        EntityRngKey::Event(slug("event_usa_entry")),
    ];

    let mut distinct_digests = BTreeSet::new();
    for entity_key in entity_keys {
        let sim_key = SimRngKey {
            match_seed: 123_456,
            turn: 1,
            phase_id: SimPhaseId(100),
            domain_id: SimDomainId::Ground,
            entity_key,
            action_seq: 0,
        };
        let expected_bytes = reference_sim_rng_bytes(&sim_key, 0);
        assert_eq!(sim_key.draw_bytes(0), expected_bytes);
        assert_eq!(sim_key.draw_u64(0), first_u64_be(&expected_bytes));
        assert!(distinct_digests.insert(expected_bytes));
    }

    // Varying every individual SimRngKey field and draw_idx yields distinct digests.
    let base_sim = SimRngKey {
        match_seed: 7,
        turn: 1,
        phase_id: SimPhaseId(100),
        domain_id: SimDomainId::Ground,
        entity_key: EntityRngKey::GroundCombat {
            attacker: slug("ab"),
            defender: slug("c"),
        },
        action_seq: 0,
    };
    let sim_field_variants = [
        (base_sim.clone(), 0),
        (
            SimRngKey {
                match_seed: 8,
                ..base_sim.clone()
            },
            0,
        ),
        (
            SimRngKey {
                turn: 2,
                ..base_sim.clone()
            },
            0,
        ),
        (
            SimRngKey {
                phase_id: SimPhaseId(101),
                ..base_sim.clone()
            },
            0,
        ),
        (
            SimRngKey {
                domain_id: SimDomainId::Economy,
                ..base_sim.clone()
            },
            0,
        ),
        (
            SimRngKey {
                entity_key: EntityRngKey::GroundCombat {
                    attacker: slug("a"),
                    defender: slug("bc"),
                },
                ..base_sim.clone()
            },
            0,
        ),
        (
            SimRngKey {
                action_seq: 1,
                ..base_sim.clone()
            },
            0,
        ),
        (base_sim, 1),
    ];
    let mut sim_variant_set = BTreeSet::new();
    for (variant_key, draw_idx) in sim_field_variants {
        let bytes = variant_key.draw_bytes(draw_idx);
        assert_eq!(bytes, reference_sim_rng_bytes(&variant_key, draw_idx));
        assert!(sim_variant_set.insert(bytes));
    }

    // Varying every individual AiRngKey field, draw_idx, and composite slug boundary ("ab"+"c" vs "a"+"bc").
    let base_ai = AiRngKey {
        match_seed: 7,
        turn: 1,
        major_power_id: slug("ab"),
        role_id: slug("c"),
        ai_step_seq: 0,
    };
    let ai_field_variants = [
        (base_ai.clone(), 0),
        (
            AiRngKey {
                match_seed: 8,
                ..base_ai.clone()
            },
            0,
        ),
        (
            AiRngKey {
                turn: 2,
                ..base_ai.clone()
            },
            0,
        ),
        (
            AiRngKey {
                major_power_id: slug("a"),
                role_id: slug("bc"),
                ..base_ai.clone()
            },
            0,
        ),
        (
            AiRngKey {
                ai_step_seq: 1,
                ..base_ai.clone()
            },
            0,
        ),
        (base_ai, 1),
    ];
    let mut ai_variant_set = BTreeSet::new();
    for (variant_key, draw_idx) in ai_field_variants {
        let bytes = variant_key.draw_bytes(draw_idx);
        assert_eq!(bytes, reference_ai_rng_bytes(&variant_key, draw_idx));
        assert_eq!(variant_key.draw_u64(draw_idx), first_u64_be(&bytes));
        assert!(ai_variant_set.insert(bytes));
        assert!(!sim_variant_set.contains(&bytes));
    }
}

/// Verifies `draw_bounded_u64` and `draw_bps` enforce zero-bound guards, strict-inequality
/// rejection sampling advancing `draw_idx` by `> 1`, and `u32::MAX` overflow checks (`INV-1`).
#[test]
fn prng_bounded_and_bps_draws_enforce_rejection_sampling_and_guards() {
    let sim_key = SimRngKey {
        match_seed: 99,
        turn: 3,
        phase_id: SimPhaseId(200),
        domain_id: SimDomainId::Economy,
        entity_key: EntityRngKey::Unit(slug("uk_infantry_1")),
        action_seq: 5,
    };
    let ai_key = AiRngKey {
        match_seed: 99,
        turn: 3,
        major_power_id: slug("uk"),
        role_id: slug("uk_high_command"),
        ai_step_seq: 5,
    };

    // bound == 0 fails closed without advancing draw_idx on both SimRngKey and AiRngKey.
    let mut sim_zero_cursor = 0_u32;
    assert_eq!(
        sim_key
            .draw_bounded_u64(0, &mut sim_zero_cursor)
            .expect_err("sim zero bound must fail")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(sim_zero_cursor, 0);
    let mut ai_zero_cursor = 7_u32;
    assert_eq!(
        ai_key
            .draw_bounded_u64(0, &mut ai_zero_cursor)
            .expect_err("ai zero bound must fail")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(ai_zero_cursor, 7);

    // Crafted high-rejection bound (u64::MAX / 2 + 2) guarantees ~50% rejection rate on both keys.
    let rejection_bound = u64::MAX / 2 + 2;
    let threshold = u64::MAX - (u64::MAX % rejection_bound);
    let sim_start_index = (0_u32..512)
        .find(|&candidate| {
            let first = first_u64_be(&reference_sim_rng_bytes(&sim_key, candidate));
            let second = first_u64_be(&reference_sim_rng_bytes(&sim_key, candidate + 1));
            first >= threshold && second < threshold
        })
        .expect("oracle finds rejected sim draw followed by accepted draw");
    let sim_expected_accepted =
        first_u64_be(&reference_sim_rng_bytes(&sim_key, sim_start_index + 1)) % rejection_bound;
    let mut sim_rejection_cursor = sim_start_index;
    let sim_sampled = sim_key
        .draw_bounded_u64(rejection_bound, &mut sim_rejection_cursor)
        .expect("sim rejection sampling succeeds on second attempt");
    assert_eq!(sim_sampled, sim_expected_accepted);
    assert_eq!(sim_rejection_cursor, sim_start_index + 2);

    let ai_start_index = (0_u32..512)
        .find(|&candidate| {
            let first = first_u64_be(&reference_ai_rng_bytes(&ai_key, candidate));
            let second = first_u64_be(&reference_ai_rng_bytes(&ai_key, candidate + 1));
            first >= threshold && second < threshold
        })
        .expect("oracle finds rejected ai draw followed by accepted draw");
    let ai_expected_accepted =
        first_u64_be(&reference_ai_rng_bytes(&ai_key, ai_start_index + 1)) % rejection_bound;
    let mut ai_rejection_cursor = ai_start_index;
    let ai_sampled = ai_key
        .draw_bounded_u64(rejection_bound, &mut ai_rejection_cursor)
        .expect("ai rejection sampling succeeds on second attempt");
    assert_eq!(ai_sampled, ai_expected_accepted);
    assert_eq!(ai_rejection_cursor, ai_start_index + 2);

    // draw_bps matches exact oracle outputs and cursor counts on both SimRngKey and AiRngKey.
    let bps_bound = u64::from(BPS_SCALE);
    let bps_threshold = u64::MAX - (u64::MAX % bps_bound);
    let oracle_bps_draw = |mut draw_at: Box<dyn FnMut(u32) -> u64>| -> (u16, u32) {
        let mut cursor = 0_u32;
        loop {
            let sample = draw_at(cursor);
            cursor = cursor.checked_add(1).expect("oracle cursor advances");
            if sample < bps_threshold {
                return (u16::try_from(sample % bps_bound).expect("fits u16"), cursor);
            }
        }
    };
    let (expected_sim_bps, expected_sim_bps_cursor) = oracle_bps_draw(Box::new(|index| {
        first_u64_be(&reference_sim_rng_bytes(&sim_key, index))
    }));
    let (expected_ai_bps, expected_ai_bps_cursor) = oracle_bps_draw(Box::new(|index| {
        first_u64_be(&reference_ai_rng_bytes(&ai_key, index))
    }));
    let mut sim_bps_cursor = 0_u32;
    let mut ai_bps_cursor = 0_u32;
    assert_eq!(
        sim_key.draw_bps(&mut sim_bps_cursor).expect("sim draw_bps"),
        expected_sim_bps
    );
    assert_eq!(sim_bps_cursor, expected_sim_bps_cursor);
    assert_eq!(
        ai_key.draw_bps(&mut ai_bps_cursor).expect("ai draw_bps"),
        expected_ai_bps
    );
    assert_eq!(ai_bps_cursor, expected_ai_bps_cursor);

    // u32::MAX exhaustion fails closed with IntegerOverflow on both key types.
    let mut overflow_cursor = u32::MAX;
    assert_eq!(
        sim_key
            .draw_bounded_u64(10, &mut overflow_cursor)
            .expect_err("sim u32::MAX draw_idx fails")
            .code,
        SimErrorCode::IntegerOverflow
    );
    assert_eq!(
        ai_key
            .draw_bounded_u64(10, &mut overflow_cursor)
            .expect_err("ai u32::MAX draw_idx fails")
            .code,
        SimErrorCode::IntegerOverflow
    );
    assert_eq!(overflow_cursor, u32::MAX);
}

/// Verifies `SafeI64` enforces `±MAX_JS_SAFE_INT` bounds on construction and serde round-trips (`INV-1`, `INV-6`).
#[test]
fn safe_i64_enforces_javascript_safe_integer_bounds() {
    for candidate in [0_i64, 1, -1, MAX_JS_SAFE_INT, -MAX_JS_SAFE_INT] {
        let safe_value = SafeI64::new(candidate).expect("safe integer within JS ceiling");
        assert_eq!(safe_value.get(), candidate);
        let serialized = serde_json::to_string(&safe_value).expect("serialize SafeI64");
        let parsed: SafeI64 = serde_json::from_str(&serialized).expect("deserialize SafeI64");
        assert_eq!(parsed, safe_value);
    }

    for candidate in [
        MAX_JS_SAFE_INT + 1,
        -MAX_JS_SAFE_INT - 1,
        i64::MAX,
        i64::MIN,
    ] {
        assert_eq!(
            SafeI64::new(candidate)
                .expect_err("out-of-range integer must fail")
                .code,
            SimErrorCode::InvalidSafeInteger
        );
        assert!(serde_json::from_str::<SafeI64>(&candidate.to_string()).is_err());
    }
}

/// Verifies `VeterancyXp` bounds, all five tiers, non-saturating & saturating `gain`, serde bounds,
/// and `dilute_with_replacements` edge cases (`INV-1`, `INV-5`).
#[test]
fn veterancy_xp_validates_bounds_tiers_gain_serde_and_dilution() {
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

    assert_eq!(
        VeterancyXp::new(MAX_VETERANCY_XP + 1)
            .expect_err("xp above max fails")
            .code,
        SimErrorCode::OutOfBounds
    );
    assert_eq!(
        serde_json::from_str::<VeterancyXp>("10000")
            .expect("serde max xp")
            .get(),
        MAX_VETERANCY_XP
    );
    assert!(serde_json::from_str::<VeterancyXp>("10001").is_err());

    // Non-saturating and saturating gain.
    assert_eq!(VeterancyXp::ZERO.gain(0).get(), 0);
    let base_xp = VeterancyXp::new(1_000).expect("valid xp");
    assert_eq!(base_xp.gain(500).get(), 1_500);
    assert_eq!(base_xp.gain(9_500).get(), MAX_VETERANCY_XP);
    assert_eq!(base_xp.gain(u32::MAX).get(), MAX_VETERANCY_XP);

    // Dilution: normal blend, truncation, asymmetric zero sides, zero total error, OutOfBounds strength.
    let seasoned = VeterancyXp::new(5_000).expect("valid xp");
    let rookie = VeterancyXp::new(1_000).expect("valid replacement xp");
    assert_eq!(
        seasoned
            .dilute_with_replacements(6_000, 4_000, rookie)
            .expect("normal dilution")
            .get(),
        3_400
    );
    assert_eq!(
        seasoned
            .dilute_with_replacements(1, 2, rookie)
            .expect("truncating dilution")
            .get(),
        2_333
    );
    assert_eq!(
        seasoned
            .dilute_with_replacements(0, 5_000, rookie)
            .expect("zero current strength")
            .get(),
        1_000
    );
    assert_eq!(
        seasoned
            .dilute_with_replacements(5_000, 0, rookie)
            .expect("zero added strength")
            .get(),
        5_000
    );
    assert_eq!(
        seasoned
            .dilute_with_replacements(0, 0, rookie)
            .expect_err("zero total strength fails")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        seasoned
            .dilute_with_replacements(BPS_SCALE + 1, 0, rookie)
            .expect_err("current_strength > BPS_SCALE fails")
            .code,
        SimErrorCode::OutOfBounds
    );
    assert_eq!(
        seasoned
            .dilute_with_replacements(0, BPS_SCALE + 1, rookie)
            .expect_err("added_strength > BPS_SCALE fails")
            .code,
        SimErrorCode::OutOfBounds
    );
}

/// Verifies `MaterialMap` helpers enforce zero-stripping, negative-input rejection, and multi-key
/// atomic rollback on overflow or underflow (`INV-1`, `INV-3`, `INV-5`).
#[test]
fn material_map_helpers_fail_closed_atomically_across_multi_key_operations() {
    let mut stockpile = material_map(&[("steel", 50), ("oil", 20), ("raw_materials", 0)]);
    assert_eq!(material_amount(&stockpile, &slug("steel")), 50);
    assert_eq!(material_amount(&stockpile, &slug("aluminum")), 0);

    normalize_material_map(&mut stockpile).expect("normalize strips explicit zero");
    assert!(!stockpile.contains_key("raw_materials"));

    // Multi-key atomic rollback on checked_add_materials overflow leaves oil untouched.
    let snapshot = stockpile.clone();
    let overflow_delta = material_map(&[("oil", 10), ("steel", i64::MAX)]);
    assert_eq!(
        checked_add_materials(&mut stockpile, &overflow_delta)
            .expect_err("i64 overflow rolls back")
            .code,
        SimErrorCode::IntegerOverflow
    );
    assert_eq!(stockpile, snapshot);

    // Multi-key atomic rollback on checked_sub_materials: first key succeeds, second underflows.
    let underflow_delta = material_map(&[("oil", 10), ("steel", 60)]);
    assert_eq!(
        checked_sub_materials(&mut stockpile, &underflow_delta)
            .expect_err("multi-key underflow rolls back")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(stockpile, snapshot);

    // Negative quantities fail closed across normalize, add, and sub.
    let mut negative_map = material_map(&[("steel", -1)]);
    assert_eq!(
        normalize_material_map(&mut negative_map)
            .expect_err("negative normalize fails")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        checked_add_materials(&mut stockpile, &negative_map)
            .expect_err("negative add delta fails")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        checked_sub_materials(&mut stockpile, &negative_map)
            .expect_err("negative sub delta fails")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(stockpile, snapshot);

    checked_add_materials(&mut stockpile, &material_map(&[("aluminum", 15)])).expect("add ok");
    checked_sub_materials(&mut stockpile, &material_map(&[("steel", 50)])).expect("sub ok");
    assert!(!stockpile.contains_key("steel"));
    assert_eq!(material_amount(&stockpile, &slug("aluminum")), 15);
}

/// Verifies `scale_bps_i64`, `scale_bps_u32`, and `apply_modifier_bps_u16` enforce `i128`/`u128`
/// widening, truncation toward zero, and exact overflow bounds (`INV-1`, `INV-5`).
#[test]
fn basis_point_scaling_helpers_enforce_widening_and_overflow_bounds() {
    let i64_cases = [
        (101_i64, 5_000_i32, Ok(50_i64)),
        (-101, 5_000, Ok(-50)),
        (101, -5_000, Ok(-50)),
        (i64::MAX, 10_000, Ok(i64::MAX)),
        (i64::MIN, 10_000, Ok(i64::MIN)),
        (i64::MAX, 20_000, Err(SimErrorCode::IntegerOverflow)),
        (i64::MIN, 20_000, Err(SimErrorCode::IntegerOverflow)),
        (i64::MIN, -10_000, Err(SimErrorCode::IntegerOverflow)),
    ];
    for (value, bps, expected) in i64_cases {
        assert_eq!(
            scale_bps_i64(value, bps).map_err(|error| error.code),
            expected,
            "scale_bps_i64({value}, {bps}) mismatch"
        );
    }

    let u32_cases = [
        (101_u32, 5_000_u32, Ok(50_u32)),
        (1_000_000, 5_000, Ok(500_000)),
        (u32::MAX, 10_000, Ok(u32::MAX)),
        (u32::MAX, 20_000, Err(SimErrorCode::IntegerOverflow)),
    ];
    for (value, bps, expected) in u32_cases {
        assert_eq!(
            scale_bps_u32(value, bps).map_err(|error| error.code),
            expected,
            "scale_bps_u32({value}, {bps}) mismatch"
        );
    }

    let u16_cases = [
        (100_u16, 1_500_i32, Ok(115_u16)),
        (101, 5_000, Ok(151)),
        (100, -10_000, Ok(0)),
        (u16::MAX, 0, Ok(u16::MAX)),
        (100, -10_001, Ok(0)),
        (10_000, -10_001, Err(SimErrorCode::IntegerOverflow)),
        (100, -10_100, Err(SimErrorCode::IntegerOverflow)),
        (10, i32::MIN, Err(SimErrorCode::IntegerOverflow)),
        (u16::MAX, 10_000, Err(SimErrorCode::IntegerOverflow)),
    ];
    for (base, modifier_bps, expected) in u16_cases {
        assert_eq!(
            apply_modifier_bps_u16(base, modifier_bps).map_err(|error| error.code),
            expected,
            "apply_modifier_bps_u16({base}, {modifier_bps}) mismatch"
        );
    }
}

/// Verifies `WorldState::from_checkpoint` enforces symmetric diplomatic compatibility for
/// cross-power embarked ground units across aligned minors and controllers (`CODE-002`, `INV-4`).
#[test]
fn from_checkpoint_enforces_symmetric_embark_diplomatic_compatibility() {
    // Case 1: capitulated aligned minor unit symmetrically linked on active Allied MajorPower task force.
    let mut minor_on_major_state = fresh_world_state(511);
    minor_on_major_state
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("usa enters war");
    minor_on_major_state
        .add_port_ship(
            slug("usa_checkpoint_transport"),
            PortShipState {
                unit_type_id: slug("transport"),
                owner_nation: major_nation("usa"),
                command_node_id: slug("usa_theater_atlantic"),
                port_hex: hex_id_6x4(1, 0),
                hp_bps: BPS_SCALE,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
            },
        )
        .expect("add usa transport");
    minor_on_major_state
        .assemble_task_force(
            slug("usa_checkpoint_task_force"),
            major_nation("usa"),
            slug("usa_theater_atlantic"),
            hex_id_6x4(2, 0),
            &[slug("usa_checkpoint_transport")],
        )
        .expect("assemble usa transport task force");
    minor_on_major_state
        .embark_ground_unit(
            &slug("canada_infantry_1"),
            &slug("usa_checkpoint_task_force"),
        )
        .expect("embark active canada_infantry_1 onto usa task force");
    let valid_minor_checkpoint = minor_on_major_state.to_dynamic_state();
    let static_scenario = minor_on_major_state.static_scenario().clone();

    WorldState::from_checkpoint(static_scenario.clone(), valid_minor_checkpoint.clone())
        .expect("valid active belligerent allied embark checkpoint loads");

    let mut capitulated_minor_checkpoint = valid_minor_checkpoint;
    capitulated_minor_checkpoint
        .diplomacy_weather
        .minor_nations
        .get_mut("canada")
        .expect("canada exists")
        .capitulated = true;
    assert_eq!(
        WorldState::from_checkpoint(static_scenario.clone(), capitulated_minor_checkpoint)
            .expect_err("capitulated aligned minor embarked on foreign task force must fail")
            .code,
        SimErrorCode::BelligerentRequired
    );

    // Case 2: active belligerent Allied unit symmetrically linked on minor task force whose controller capitulated.
    let mut major_on_minor_state = fresh_world_state(512);
    major_on_minor_state
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("usa enters war");
    major_on_minor_state
        .advance_turn(1, PlayableSide::Allies, slug("usa"))
        .expect("switch active_power to usa");
    major_on_minor_state
        .add_port_ship(
            slug("canada_checkpoint_transport"),
            PortShipState {
                unit_type_id: slug("transport"),
                owner_nation: minor_nation("canada"),
                command_node_id: slug("uk_theater_west"),
                port_hex: hex_id_6x4(1, 2),
                hp_bps: BPS_SCALE,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
            },
        )
        .expect("add canadian transport");
    major_on_minor_state
        .assemble_task_force(
            slug("canada_checkpoint_task_force"),
            minor_nation("canada"),
            slug("uk_theater_west"),
            hex_id_6x4(2, 2),
            &[slug("canada_checkpoint_transport")],
        )
        .expect("assemble canadian transport task force");
    major_on_minor_state
        .embark_ground_unit(
            &slug("usa_infantry_1"),
            &slug("canada_checkpoint_task_force"),
        )
        .expect("embark active usa_infantry_1 onto canadian task force");

    let mut capitulated_controller_checkpoint = major_on_minor_state.to_dynamic_state();
    capitulated_controller_checkpoint
        .diplomacy_weather
        .major_powers
        .get_mut("uk")
        .expect("uk exists")
        .capitulated = true;
    assert_eq!(
        WorldState::from_checkpoint(static_scenario, capitulated_controller_checkpoint)
            .expect_err("embark on minor task force with capitulated controller must fail")
            .code,
        SimErrorCode::BelligerentRequired
    );
}

/// Verifies `WorldState::from_checkpoint` rejects emptied or lowered `unlocked_tech_tier` entries
/// below scenario `tech.initial_tech_tiers` while accepting equal or higher tiers (`CODE-005`, `INV-1`).
#[test]
fn from_checkpoint_rejects_unlocked_tech_tier_regression_below_initial_tiers() {
    let mut bundle = minimal_canonical_bundle();
    let armor_track = bundle
        .tech
        .tracks
        .get_mut("armor")
        .expect("armor track exists");
    armor_track.max_tier = 3;
    armor_track.tier_costs_ic.push(300);
    armor_track.tier_modifiers.push(TechTierModifiers {
        attack_bonus_bps: 1_500,
        defense_bonus_bps: 900,
        movement_bonus: 2,
        range_bonus: 0,
        sensor_bonus: 1,
        ic_efficiency_bps: -200,
    });
    bundle
        .tech
        .initial_tech_tiers
        .entry(slug("germany"))
        .or_default()
        .insert(slug("armor"), 2);

    let baseline = WorldState::from_scenario(bundle, 513).expect("init tier-2 armor scenario");
    let static_scenario = baseline.static_scenario().clone();
    let base_checkpoint = baseline.to_dynamic_state();

    // Emptied unlocked_tech_tier map regresses germany.armor from 2 to 0 -> rejected.
    let mut emptied_checkpoint = base_checkpoint.clone();
    emptied_checkpoint.economy.unlocked_tech_tier.clear();
    assert_eq!(
        WorldState::from_checkpoint(static_scenario.clone(), emptied_checkpoint)
            .expect_err("emptied unlocked_tech_tier below initial_tech_tiers must fail")
            .code,
        SimErrorCode::InvalidStateTransition
    );

    // Lowered positive tier (1 < initial 2) -> rejected.
    let mut lowered_checkpoint = base_checkpoint.clone();
    lowered_checkpoint
        .economy
        .unlocked_tech_tier
        .entry(slug("germany"))
        .or_default()
        .insert(slug("armor"), 1);
    assert_eq!(
        WorldState::from_checkpoint(static_scenario.clone(), lowered_checkpoint)
            .expect_err("lowered unlocked_tech_tier below initial_tech_tiers must fail")
            .code,
        SimErrorCode::InvalidStateTransition
    );

    // Valid neighbors: equal to initial tier (2) and strictly higher tier (3) both succeed.
    WorldState::from_checkpoint(static_scenario.clone(), base_checkpoint.clone())
        .expect("checkpoint matching initial_tech_tiers succeeds");
    let mut advanced_checkpoint = base_checkpoint;
    advanced_checkpoint
        .economy
        .unlocked_tech_tier
        .entry(slug("germany"))
        .or_default()
        .insert(slug("armor"), 3);
    let advanced_state = WorldState::from_checkpoint(static_scenario, advanced_checkpoint)
        .expect("checkpoint above initial_tech_tiers succeeds");
    assert_eq!(
        advanced_state
            .unlocked_tech_tier(&slug("germany"), &slug("armor"))
            .expect("query advanced armor tier"),
        3
    );
}
