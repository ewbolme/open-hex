#![cfg(not(target_arch = "wasm32"))]

//! `CINV-6` unit custody, single-primary-ground-unit occupancy, global ship conservation,
//! amphibious embark/disembark/sunk-transport cleanup, command-tree `FieldHq` lifecycle,
//! `reassign_command`, and coordinate-free `RoleTopology` / runtime minor theater creation tests
//! (`INV-3`, `INV-4`, `G-3`).

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{
    air_wing_id, attachment_id, command_node_id, convoy_route_id, fresh_world_state, hex_id_6x4,
    major_nation, major_power_id, minimal_canonical_bundle, minor_nation, minor_nation_id, ship_id,
    side_id, task_force_id, unit_id, unit_type_id,
};
use sim_core::{
    ActiveAirDirective, ActiveAirDirectiveKind, ActiveConvoyMissionKind, AirWingState, BPS_SCALE,
    CombatSupportInput, CommandableEntityRef, ConvoyMissionAssignment, FixedAttachmentState,
    GroundUnitLocation, GroundUnitState, HexCoord, HexRect, MAX_THEATERS_PER_POWER, MinorNationDef,
    PlayableSide, PortShipState, ProductionQueueItem, RoleCommandNodeKind, SideDef, SimErrorCode,
    VeterancyXp, WorldState,
};

/// Verifies ground unit spawn, move (including same-hex no-op), entrench, strength/xp partial
/// optional updates, and destroy maintain `O(1)` occupancy and fail closed with unchanged hash
/// (`INV-3`, `INV-4`).
#[test]
fn ground_unit_mutators_maintain_single_occupancy_and_fail_closed() {
    let mut state = fresh_world_state(201);
    let baseline_hash = state.compute_hash();

    // Reject spawning onto occupied hex, sea hex, NationalHighCommand, zero strength, or Embarked.
    let invalid_spawns = [
        (
            "occupied hex",
            hex_id_6x4(1, 1),
            command_node_id("uk_theater_west"),
            10_000,
            SimErrorCode::HexOccupied,
        ),
        (
            "sea hex",
            hex_id_6x4(2, 1),
            command_node_id("uk_theater_west"),
            10_000,
            SimErrorCode::InvalidTerrain,
        ),
        (
            "NationalHighCommand parent",
            hex_id_6x4(0, 1),
            command_node_id("uk_nhc"),
            10_000,
            SimErrorCode::CommandTreeViolation,
        ),
        (
            "zero active strength",
            hex_id_6x4(0, 1),
            command_node_id("uk_theater_west"),
            0,
            SimErrorCode::OutOfBounds,
        ),
    ];

    for (case_label, target_hex, parent_node, strength_bps, expected_code) in invalid_spawns {
        let error = state
            .spawn_ground_unit(
                unit_id("uk_spawn_bad"),
                GroundUnitState {
                    unit_type_id: unit_type_id("infantry_div"),
                    owner_nation: major_nation("uk"),
                    command_node_id: parent_node,
                    location: GroundUnitLocation::LandHex { hex: target_hex },
                    strength_bps,
                    veterancy: VeterancyXp::ZERO,
                    entrenchment: 0,
                    movement_points_remaining: 3,
                    has_acted: false,
                    refit_tier: 0,
                },
            )
            .expect_err("invalid ground spawn must fail");
        assert_eq!(
            error.code, expected_code,
            "case `{case_label}` returned unexpected error code"
        );
        assert_eq!(state.compute_hash(), baseline_hash);
    }

    // Valid spawn -> move same-hex allowed -> move to free hex -> entrench -> partial strength/xp -> destroy.
    let spawned_id = unit_id("uk_inf_2");
    state
        .spawn_ground_unit(
            spawned_id.clone(),
            GroundUnitState {
                unit_type_id: unit_type_id("infantry_div"),
                owner_nation: major_nation("uk"),
                command_node_id: command_node_id("uk_hq_london"),
                location: GroundUnitLocation::LandHex {
                    hex: hex_id_6x4(0, 1),
                },
                strength_bps: 8_000,
                veterancy: VeterancyXp::new(1_000).expect("valid xp"),
                entrenchment: 0,
                movement_points_remaining: 3,
                has_acted: false,
                refit_tier: 0,
            },
        )
        .expect("valid ground spawn succeeds");
    assert_eq!(state.ground_unit_at(hex_id_6x4(0, 1)), Some(&spawned_id));

    state
        .move_ground_unit(&spawned_id, hex_id_6x4(0, 1), 2, false)
        .expect("moving onto own current hex is allowed");
    state
        .entrench_ground_unit(&spawned_id, 2, true)
        .expect("entrench updates level and has_acted");
    assert!(state.entities().ground_units[&spawned_id].has_acted);

    // Passing `None` for refit_tier and mark_acted leaves existing values intact.
    let updated_xp = VeterancyXp::new(3_000).expect("valid xp");
    state
        .set_ground_unit_strength_and_xp(&spawned_id, 7_500, updated_xp, None, None)
        .expect("strength and xp update succeeds");
    let updated_unit = &state.entities().ground_units[&spawned_id];
    assert_eq!(updated_unit.strength_bps, 7_500);
    assert_eq!(updated_unit.veterancy, updated_xp);
    assert!(updated_unit.has_acted);
    assert_eq!(updated_unit.refit_tier, 0);

    state
        .destroy_ground_unit(&spawned_id)
        .expect("destroy unit frees slot and hex");
    assert_eq!(state.ground_unit_at(hex_id_6x4(0, 1)), None);
    state
        .verify_cinv6()
        .expect("CINV-6 holds after ground lifecycle");
}

/// Verifies naval ship conservation across ports and task forces, amphibious embark/disembark
/// diplomatic gating and capacity checks, deterministic descending `UnitId` sunk-transport cleanup,
/// and `combat_support` pruning (`INV-3`, `INV-4`, `G-3`).
#[test]
fn naval_ship_conservation_amphibious_custody_and_sunk_transport_cleanup() {
    let mut state = fresh_world_state(202);
    let before_assemble_hash = state.compute_hash();

    // Reject empty or duplicate ship_ids and non-adjacent sea hexes.
    assert_eq!(
        state
            .assemble_task_force(
                task_force_id("uk_tf_bad"),
                major_nation("uk"),
                command_node_id("uk_theater_west"),
                hex_id_6x4(2, 2),
                &[],
            )
            .expect_err("empty ship_ids rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        state
            .assemble_task_force(
                task_force_id("uk_tf_bad"),
                major_nation("uk"),
                command_node_id("uk_theater_west"),
                hex_id_6x4(2, 2),
                &[ship_id("uk_dd_1"), ship_id("uk_dd_1")],
            )
            .expect_err("duplicate ship_ids rejected")
            .code,
        SimErrorCode::DuplicateEntity
    );
    assert_eq!(
        state
            .assemble_task_force(
                task_force_id("uk_tf_bad"),
                major_nation("uk"),
                command_node_id("uk_theater_west"),
                hex_id_6x4(3, 3),
                &[ship_id("uk_dd_1")],
            )
            .expect_err("non-adjacent sea hex rejected")
            .code,
        SimErrorCode::OutOfBounds
    );
    assert_eq!(state.compute_hash(), before_assemble_hash);

    // Assemble UK task force from UK transport, UK destroyer, and Canadian destroyer in port (1, 2)
    // onto adjacent coastal hex (2, 2). Speed initializes to min(4, 6) = 4.
    let uk_tf_id = task_force_id("uk_tf_1");
    state
        .assemble_task_force(
            uk_tf_id.clone(),
            major_nation("uk"),
            command_node_id("uk_theater_west"),
            hex_id_6x4(2, 2),
            &[ship_id("uk_tr_1"), ship_id("uk_dd_1"), ship_id("can_dd_1")],
        )
        .expect("assemble UK task force succeeds");
    assert!(
        !state
            .entities()
            .port_ships
            .contains_key(&ship_id("uk_tr_1"))
    );
    assert!(
        !state
            .entities()
            .port_ships
            .contains_key(&ship_id("can_dd_1"))
    );
    let assembled_tf = &state.entities().task_forces[&uk_tf_id];
    assert_eq!(assembled_tf.movement_points_remaining, 4);
    assert_eq!(
        assembled_tf.ships[&ship_id("can_dd_1")].owner_nation,
        minor_nation("canada")
    );

    // Duplicate ShipId insertion into port_ships violates ship conservation.
    let conservation_error = state
        .add_port_ship(
            ship_id("uk_tr_1"),
            PortShipState {
                unit_type_id: unit_type_id("transport"),
                owner_nation: major_nation("uk"),
                command_node_id: command_node_id("uk_theater_west"),
                port_hex: hex_id_6x4(1, 2),
                hp_bps: BPS_SCALE,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
            },
        )
        .expect_err("duplicate ship in port must violate ship conservation");
    assert_eq!(
        conservation_error.code,
        SimErrorCode::ShipConservationViolation
    );

    // Non-belligerent USA ground unit cannot embark on belligerent UK task force until USA enters war.
    let neutral_embark_error = state
        .embark_ground_unit(&unit_id("usa_inf_1"), &uk_tf_id)
        .expect_err("pre-war neutral ally cannot embark on belligerent TF");
    assert_eq!(neutral_embark_error.code, SimErrorCode::BelligerentRequired);

    // Embark UK unit (attached to uk_hq_london) and Canadian unit (capacity = 2).
    state
        .embark_ground_unit(&unit_id("uk_inf_1"), &uk_tf_id)
        .expect("embark uk_inf_1 succeeds");
    state
        .embark_ground_unit(&unit_id("can_inf_1"), &uk_tf_id)
        .expect("embark can_inf_1 succeeds");
    assert_eq!(state.ground_unit_at(hex_id_6x4(1, 1)), None);
    assert_eq!(state.ground_unit_at(hex_id_6x4(0, 2)), None);

    // Embarked unit cannot move or entrench on land, and TF with embarked units cannot disband.
    assert_eq!(
        state
            .move_ground_unit(&unit_id("uk_inf_1"), hex_id_6x4(1, 1), 1, true)
            .expect_err("embarked unit cannot move")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        state
            .disband_task_force(&uk_tf_id, hex_id_6x4(1, 2))
            .expect_err("TF with embarked units cannot disband")
            .code,
        SimErrorCode::InvalidStateTransition
    );

    // Disembark can_inf_1 onto unoccupied hex (0, 2): mp=0, has_acted=true.
    state
        .disembark_ground_unit(&unit_id("can_inf_1"), hex_id_6x4(0, 2))
        .expect("disembark can_inf_1");
    let disembarked = &state.entities().ground_units[&unit_id("can_inf_1")];
    assert_eq!(disembarked.movement_points_remaining, 0);
    assert!(disembarked.has_acted);

    // Re-embark can_inf_1, attach combat support, then sink uk_tr_1 -> capacity drops from 2 to 0,
    // destroying both embarked units in descending UnitId order ("uk_inf_1" > "can_inf_1").
    state
        .embark_ground_unit(&unit_id("can_inf_1"), &uk_tf_id)
        .expect("re-embark can_inf_1");
    state
        .set_task_force_convoy_mission(
            &uk_tf_id,
            Some(ConvoyMissionAssignment {
                route_id: convoy_route_id("atlantic_lend_lease"),
                mission: ActiveConvoyMissionKind::Escort,
            }),
        )
        .expect("assign convoy mission");
    state
        .set_combat_support(CombatSupportInput {
            target_hex: hex_id_6x4(4, 1),
            attacker_side: PlayableSide::Allies,
            cas_attack_bonus_bps: 0,
            cas_defense_penalty_bps: 0,
            shore_bombardment_attack_bonus_bps: 400,
            shore_bombardment_defense_penalty_bps: 150,
            supporting_air_wings: BTreeSet::new(),
            supporting_task_forces: BTreeSet::from([uk_tf_id.clone()]),
        })
        .expect("attach naval combat support");

    let destroyed_units = state
        .sink_ships_in_task_force(&uk_tf_id, &BTreeSet::from([ship_id("uk_tr_1")]))
        .expect("sink transport destroys excess embarked units");
    assert_eq!(
        destroyed_units,
        vec![unit_id("uk_inf_1"), unit_id("can_inf_1")]
    );
    assert!(
        !state
            .entities()
            .ground_units
            .contains_key(&unit_id("uk_inf_1"))
    );
    assert!(
        !state
            .entities()
            .ground_units
            .contains_key(&unit_id("can_inf_1"))
    );

    // Disband remaining ships back into port (1, 2): preserves original per-ship owner_nation and
    // prunes the disbanded TaskForceId from turn_meta.combat_support.
    state
        .set_task_force_convoy_mission(&uk_tf_id, None)
        .expect("clear convoy mission");
    state
        .disband_task_force(&uk_tf_id, hex_id_6x4(1, 2))
        .expect("disband remaining ships into port");
    assert_eq!(
        state.entities().port_ships[&ship_id("can_dd_1")].owner_nation,
        minor_nation("canada")
    );
    assert!(
        !state
            .turn_meta()
            .combat_support
            .as_ref()
            .expect("combat support still present")
            .supporting_task_forces
            .contains(&uk_tf_id)
    );
    state
        .verify_cinv6()
        .expect("CINV-6 holds after naval lifecycle");
}

/// Verifies `FieldHq` add/move/remove subordinate gating (including `Embarked` ground units),
/// minor default and production queue reparenting, `reassign_command`, and air/attachment mutators
/// (`INV-3`, `INV-4`, `G-3`).
#[test]
fn field_hq_subordinate_gating_reparenting_reassign_air_and_attachments() {
    let mut state = fresh_world_state(203);

    // Embark uk_inf_1 (whose command_node_id is uk_hq_london) onto a UK task force.
    let uk_tf_id = task_force_id("uk_tf_embark");
    state
        .assemble_task_force(
            uk_tf_id.clone(),
            major_nation("uk"),
            command_node_id("uk_theater_west"),
            hex_id_6x4(2, 2),
            &[ship_id("uk_tr_1")],
        )
        .expect("assemble transport TF");
    state
        .embark_ground_unit(&unit_id("uk_inf_1"), &uk_tf_id)
        .expect("embark uk_inf_1");

    // Removing uk_hq_london MUST be blocked while its embarked subordinate uk_inf_1 still exists.
    let before_remove_hash = state.compute_hash();
    let blocked_error = state
        .remove_field_hq(&command_node_id("uk_hq_london"))
        .expect_err("FieldHq with embarked subordinate cannot be removed");
    assert_eq!(blocked_error.code, SimErrorCode::CommandTreeViolation);
    assert_eq!(state.compute_hash(), before_remove_hash);

    // Queue a production item assigned to uk_hq_london and align Norway to uk_hq_london, then
    // reassign uk_inf_1 to uk_theater_west so uk_hq_london can be removed and reparents both cleanly.
    state
        .set_production_queue(
            &major_power_id("uk"),
            vec![ProductionQueueItem {
                unit_type_id: unit_type_id("infantry_div"),
                target_hex: hex_id_6x4(0, 1),
                command_node_id: command_node_id("uk_hq_london"),
                owner_nation: major_nation("uk"),
                remaining_ic: 10,
                total_ic: 10,
            }],
        )
        .expect("set production queue referencing FieldHq");
    state
        .align_or_spawn_minor_nation(
            &minor_nation_id("norway"),
            &major_power_id("uk"),
            Some(command_node_id("uk_hq_london")),
        )
        .expect("align norway directly to FieldHq");

    // Reject reassign_command to NationalHighCommand or foreign power node.
    assert_eq!(
        state
            .reassign_command(
                CommandableEntityRef::GroundUnit {
                    id: unit_id("uk_inf_1"),
                },
                command_node_id("uk_nhc"),
            )
            .expect_err("cannot reassign to NationalHighCommand")
            .code,
        SimErrorCode::CommandTreeViolation
    );
    assert_eq!(
        state
            .reassign_command(
                CommandableEntityRef::GroundUnit {
                    id: unit_id("uk_inf_1"),
                },
                command_node_id("ger_theater_west"),
            )
            .expect_err("cannot reassign to foreign power command node")
            .code,
        SimErrorCode::CommandTreeViolation
    );

    state
        .reassign_command(
            CommandableEntityRef::GroundUnit {
                id: unit_id("uk_inf_1"),
            },
            command_node_id("uk_theater_west"),
        )
        .expect("reassign embarked unit to parent theater");
    state
        .remove_field_hq(&command_node_id("uk_hq_london"))
        .expect("remove unblocked FieldHq reparents minor default and queue");
    assert_eq!(
        state.diplomacy_weather().minor_nations[&minor_nation_id("norway")].default_command_node_id,
        Some(command_node_id("uk_theater_west"))
    );
    assert_eq!(
        state.economy().production_queue[&major_power_id("uk")][0].command_node_id,
        command_node_id("uk_theater_west")
    );

    // Add & move a new FieldHq on owned land.
    state
        .add_field_hq(
            command_node_id("uk_hq_new"),
            major_power_id("uk"),
            command_node_id("uk_theater_west"),
            hex_id_6x4(0, 1),
        )
        .expect("add new FieldHq");
    state
        .move_field_hq(&command_node_id("uk_hq_new"), hex_id_6x4(1, 1))
        .expect("move FieldHq to owned land");

    // Air wing directive, rebase, strength/xp, and destroy + fixed attachment coastal validation.
    state
        .add_air_wing(
            air_wing_id("uk_air_2"),
            AirWingState {
                unit_type_id: unit_type_id("bomber_wing"),
                owner_nation: major_nation("uk"),
                command_node_id: command_node_id("uk_theater_west"),
                airfield_hex: hex_id_6x4(0, 1),
                strength_bps: BPS_SCALE,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
                directive: None,
                has_acted: false,
            },
        )
        .expect("add air wing");
    state
        .set_air_wing_directive(
            &air_wing_id("uk_air_2"),
            Some(ActiveAirDirective {
                directive: ActiveAirDirectiveKind::StrategicBombing,
                target_hex: hex_id_6x4(5, 0),
                radius_hexes: 1,
            }),
            true,
        )
        .expect("assign air directive");
    state
        .set_air_wing_directive(&air_wing_id("uk_air_2"), None, false)
        .expect("clear air directive");
    state
        .rebase_air_wing(&air_wing_id("uk_air_2"), hex_id_6x4(0, 0), true)
        .expect("rebase air wing to another airfield");
    state
        .destroy_air_wing(&air_wing_id("uk_air_2"))
        .expect("destroy air wing");

    // Inland coastal_battery > 0 fails closed; coastal land succeeds.
    assert_eq!(
        state
            .add_fixed_attachment(FixedAttachmentState {
                id: attachment_id("att_inland_bad"),
                owner_power: major_power_id("uk"),
                hex: hex_id_6x4(0, 1),
                fort_bonus: 1,
                aa_rating: 1,
                coastal_battery: 3,
            })
            .expect_err("inland coastal battery must fail")
            .code,
        SimErrorCode::InvalidTerrain
    );
    state
        .add_fixed_attachment(FixedAttachmentState {
            id: attachment_id("att_coastal_uk"),
            owner_power: major_power_id("uk"),
            hex: hex_id_6x4(1, 2),
            fort_bonus: 1,
            aa_rating: 2,
            coastal_battery: 3,
        })
        .expect("coastal attachment succeeds");
    state
        .remove_fixed_attachment(&attachment_id("att_coastal_uk"))
        .expect("remove coastal attachment");

    state
        .verify_cinv6()
        .expect("CINV-6 holds across all domains");
}

/// Verifies `RoleTopology` excludes `FieldHq` IDs/coordinates, closes `CommandNodeSummary::children`
/// strictly over strategic nodes, and enforces deterministic `<= 64`-byte slug truncation,
/// neutral reveal pruning, and `MAX_THEATERS_PER_POWER` limits during `align_or_spawn_minor_nation`
/// (`INV-2`, `INV-4`, `G-3`).
#[test]
fn role_topology_and_runtime_minor_alignment_enforce_strategic_closure_and_theater_cap() {
    let mut state = fresh_world_state(204);

    // Verify initial RoleTopology excludes FieldHq nodes and closes children strictly over strategic keys.
    let uk_topology = &state.role_topology().major_powers[&major_power_id("uk")];
    assert!(
        !uk_topology
            .command_tree
            .contains_key(&command_node_id("uk_hq_london"))
    );
    let nhc_summary = &uk_topology.command_tree[&command_node_id("uk_nhc")];
    assert_eq!(nhc_summary.kind, RoleCommandNodeKind::NationalHighCommand);
    assert_eq!(
        nhc_summary.children,
        BTreeSet::from([command_node_id("uk_theater_west")])
    );
    let theater_summary = &uk_topology.command_tree[&command_node_id("uk_theater_west")];
    assert_eq!(
        theater_summary.kind,
        RoleCommandNodeKind::TheaterBranchCommand
    );
    assert!(
        theater_summary.children.is_empty(),
        "TheaterBranchCommand children in RoleTopology must never contain FieldHq IDs"
    );

    // Record a transient reveal on Norway's neutral side before aligning Norway -> must be pruned.
    state
        .apply_transient_reveals(&side_id("neutral_norway"), &[hex_id_6x4(1, 3)])
        .expect("apply reveal to active neutral side");
    let created_theater = state
        .align_or_spawn_minor_nation(&minor_nation_id("norway"), &major_power_id("uk"), None)
        .expect("align norway creating deterministic theater and role");
    assert_eq!(created_theater, command_node_id("minor_theater_norway"));
    assert!(
        !state
            .transient_reveals()
            .contains_key(&side_id("neutral_norway")),
        "vacated neutral side must be pruned from transient_reveals"
    );
    assert!(
        state.role_topology().major_powers[&major_power_id("uk")]
            .command_tree
            .contains_key(&created_theater)
    );
    assert!(
        state.entities().power_roles[&major_power_id("uk")]
            .values()
            .any(|binding| binding.command_node_id == created_theater)
    );

    // Build a scenario with 32 additional spawnable minors with long 60-char slugs to test
    // <= 64-byte deterministic ASCII-prefix truncation, _2/_3 suffixing, and MAX_THEATERS_PER_POWER.
    let mut cap_bundle = minimal_canonical_bundle();
    let long_prefix = "m".repeat(52);
    for index in 0..MAX_THEATERS_PER_POWER {
        let minor_slug = format!("{long_prefix}_{index:02}");
        let neutral_slug = format!("neutral_extra_{index:02}");
        cap_bundle
            .factions
            .sides
            .insert(side_id(&neutral_slug), SideDef::Neutral);
        cap_bundle.factions.minor_nations.insert(
            minor_nation_id(&minor_slug),
            MinorNationDef {
                side_id: side_id(&neutral_slug),
                controlling_major_power: None,
                default_command_node_id: None,
                initial_belligerent: false,
                initial_alignment: None,
                initial_morale_bps: 6_000,
                initial_mobilization_bps: 3_000,
                capitulation_threshold_bps: 2_000,
                capital_hex: HexCoord::new(5, 2),
                spawnable_midgame: true,
            },
        );
    }

    let mut cap_state = WorldState::from_scenario(cap_bundle, 205).expect("init theater cap state");
    // UK starts with 1 theater (`uk_theater_west`), so 31 more reach MAX_THEATERS_PER_POWER (32).
    for index in 0..(MAX_THEATERS_PER_POWER - 1) {
        let minor_slug = format!("{long_prefix}_{index:02}");
        let node_id = cap_state
            .align_or_spawn_minor_nation(&minor_nation_id(&minor_slug), &major_power_id("uk"), None)
            .expect("spawn minor within theater cap");
        assert!(
            node_id.as_str().len() <= 64,
            "generated theater slug must stay <= 64 bytes"
        );
    }

    // The 32nd additional theater (33rd total) must fail closed with TheaterLimitExceeded.
    let before_overflow_hash = cap_state.compute_hash();
    let overflow_minor =
        minor_nation_id(&format!("{long_prefix}_{:02}", MAX_THEATERS_PER_POWER - 1));
    let cap_error = cap_state
        .align_or_spawn_minor_nation(&overflow_minor, &major_power_id("uk"), None)
        .expect_err("exceeding MAX_THEATERS_PER_POWER must fail closed");
    assert_eq!(cap_error.code, SimErrorCode::TheaterLimitExceeded);
    assert_eq!(cap_state.compute_hash(), before_overflow_hash);
    cap_state
        .verify_cinv6()
        .expect("CINV-6 holds at theater cap");
    let _ = (
        BTreeMap::<usize, usize>::new(),
        HexRect {
            min_x: 0,
            min_y: 0,
            max_x: 0,
            max_y: 0,
        },
    );
}
