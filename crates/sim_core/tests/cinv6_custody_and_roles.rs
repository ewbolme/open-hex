#![cfg(not(target_arch = "wasm32"))]

//! `CINV-6` unit custody, single-primary-ground-unit occupancy, global ship conservation,
//! amphibious embark/disembark/sink/destroy cleanup, command-tree `FieldHq` lifecycle,
//! `reassign_command`, air wings, fixed attachments, and coordinate-free `RoleTopology` /
//! runtime minor theater creation tests (`INV-3`, `INV-4`, `G-3`).

mod common;

use std::collections::BTreeSet;

use common::{
    fresh_world_state, hex_id_6x4, major_nation, minimal_canonical_bundle, minor_nation, slug,
};
use sim_core::{
    ActiveAirDirective, ActiveAirDirectiveKind, ActiveConvoyMissionKind, AirWingState, BPS_SCALE,
    CombatSupportInput, CommandNodeKind, CommandableEntityRef, ConvoyMissionAssignment,
    FixedAttachmentState, GroundUnitLocation, GroundUnitState, HexCoord, HexId,
    MAX_THEATERS_PER_POWER, MinorNationDef, PlayableSide, PortShipState, ProductionQueueItem,
    RoleCommandNodeKind, SideDef, SimErrorCode, UnitId, VeterancyXp, WorldState,
};

/// Verifies `spawn_ground_unit` and `move_ground_unit` maintain `O(1)` hex occupancy, update
/// `location`/`movement_points_remaining`/`has_acted`, allow same-hex moves, and fail closed (`INV-4`).
#[test]
fn ground_unit_spawn_and_movement_maintain_occupancy_and_fail_closed() {
    let mut state = fresh_world_state(201);
    let baseline_hash = state.compute_hash();

    let invalid_spawns = [
        (
            "occupied hex",
            hex_id_6x4(1, 1),
            "uk_theater_west",
            BPS_SCALE,
            SimErrorCode::HexOccupied,
        ),
        (
            "sea hex",
            hex_id_6x4(2, 1),
            "uk_theater_west",
            BPS_SCALE,
            SimErrorCode::InvalidTerrain,
        ),
        (
            "NationalHighCommand parent",
            hex_id_6x4(0, 1),
            "uk_high_command",
            BPS_SCALE,
            SimErrorCode::CommandTreeViolation,
        ),
        (
            "zero active strength",
            hex_id_6x4(0, 1),
            "uk_theater_west",
            0,
            SimErrorCode::OutOfBounds,
        ),
    ];
    for (case_label, target_hex, parent_node, strength_bps, expected_code) in invalid_spawns {
        let error = state
            .spawn_ground_unit(
                slug("uk_spawn_invalid"),
                GroundUnitState {
                    unit_type_id: slug("infantry_div"),
                    owner_nation: major_nation("uk"),
                    command_node_id: slug(parent_node),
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
        assert_eq!(error.code, expected_code, "case `{case_label}` mismatch");
        assert_eq!(state.compute_hash(), baseline_hash);
    }

    let spawned_unit_id: UnitId = slug("uk_infantry_2");
    state
        .spawn_ground_unit(
            spawned_unit_id.clone(),
            GroundUnitState {
                unit_type_id: slug("infantry_div"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_hq_london"),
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
    assert_eq!(
        state.ground_unit_at(hex_id_6x4(0, 1)),
        Some(&spawned_unit_id)
    );

    // Move to same hex allowed, then move to a distinct unoccupied land hex (1, 2).
    state
        .move_ground_unit(&spawned_unit_id, hex_id_6x4(0, 1), 2, false)
        .expect("same-hex move allowed");
    state
        .move_ground_unit(&spawned_unit_id, hex_id_6x4(1, 2), 1, true)
        .expect("move to distinct unoccupied land hex succeeds");
    assert_eq!(state.ground_unit_at(hex_id_6x4(0, 1)), None);
    assert_eq!(
        state.ground_unit_at(hex_id_6x4(1, 2)),
        Some(&spawned_unit_id)
    );
    let moved_unit = &state.entities().ground_units[&spawned_unit_id];
    assert_eq!(
        moved_unit.location,
        GroundUnitLocation::LandHex {
            hex: hex_id_6x4(1, 2),
        }
    );
    assert_eq!(moved_unit.movement_points_remaining, 1);
    assert!(moved_unit.has_acted);

    // Invalid moves fail closed: occupied hex, sea hex, out-of-bounds hex.
    let before_bad_move_hash = state.compute_hash();
    assert_eq!(
        state
            .move_ground_unit(&spawned_unit_id, hex_id_6x4(1, 1), 0, true)
            .expect_err("occupied destination fails")
            .code,
        SimErrorCode::HexOccupied
    );
    assert_eq!(
        state
            .move_ground_unit(&spawned_unit_id, hex_id_6x4(2, 2), 0, true)
            .expect_err("sea destination fails")
            .code,
        SimErrorCode::InvalidTerrain
    );
    assert_eq!(
        state
            .move_ground_unit(&spawned_unit_id, HexId(999), 0, true)
            .expect_err("out-of-bounds destination fails")
            .code,
        SimErrorCode::OutOfBounds
    );
    assert_eq!(state.compute_hash(), before_bad_move_hash);
    state
        .verify_cinv6()
        .expect("CINV-6 holds after ground movement");
}

/// Verifies `entrench_ground_unit`, `set_ground_unit_strength_and_xp` (`Some` and `None` options),
/// and `destroy_ground_unit` on both `LandHex` and `Embarked` units (`INV-3`, `INV-4`).
#[test]
fn ground_unit_entrench_strength_xp_and_destroy_handle_land_and_embarked_states() {
    let mut state = fresh_world_state(202);
    let armor_id: UnitId = slug("germany_armor_1");

    state
        .entrench_ground_unit(&armor_id, 3, true)
        .expect("entrench land unit");
    assert_eq!(state.entities().ground_units[&armor_id].entrenchment, 3);
    assert!(state.entities().ground_units[&armor_id].has_acted);

    // Passing `None` preserves refit_tier (1) and has_acted (true); passing `Some` updates both.
    let next_xp = VeterancyXp::new(6_500).expect("valid xp");
    state
        .set_ground_unit_strength_and_xp(&armor_id, 7_500, next_xp, None, None)
        .expect("partial None update succeeds");
    assert_eq!(state.entities().ground_units[&armor_id].refit_tier, 1);
    assert!(state.entities().ground_units[&armor_id].has_acted);

    state
        .set_ground_unit_strength_and_xp(&armor_id, 9_200, next_xp, Some(2), Some(false))
        .expect("explicit Some(refit_tier) and Some(mark_acted) succeed");
    let updated_armor = &state.entities().ground_units[&armor_id];
    assert_eq!(updated_armor.strength_bps, 9_200);
    assert_eq!(updated_armor.refit_tier, 2);
    assert!(!updated_armor.has_acted);

    // Embark uk_infantry_1 (owned by uk_hq_london), verify entrench fails, then destroy_ground_unit
    // clears embarked_ground_units and frees uk_hq_london for removal.
    state
        .assemble_task_force(
            slug("uk_task_force_embark"),
            major_nation("uk"),
            slug("uk_theater_west"),
            hex_id_6x4(2, 2),
            &[slug("uk_transport_1")],
        )
        .expect("assemble transport TF");
    state
        .embark_ground_unit(&slug("uk_infantry_1"), &slug("uk_task_force_embark"))
        .expect("embark uk_infantry_1");
    assert_eq!(
        state
            .entrench_ground_unit(&slug("uk_infantry_1"), 1, true)
            .expect_err("embarked unit cannot entrench")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    state
        .destroy_ground_unit(&slug("uk_infantry_1"))
        .expect("destroy embarked ground unit");
    assert!(
        state.entities().task_forces["uk_task_force_embark"]
            .embarked_ground_units
            .is_empty()
    );
    state
        .remove_field_hq(&slug("uk_hq_london"))
        .expect("destroyed embarked subordinate no longer blocks FieldHq removal");
    state
        .verify_cinv6()
        .expect("CINV-6 holds after embarked destruction");
}

/// Verifies `add_port_ship`, `relocate_port_ship`, `set_port_ship_hp_and_xp`, and
/// `remove_port_ship` enforce port terrain, ship conservation, and HP/tier updates (`INV-3`, `INV-4`).
#[test]
fn port_ship_mutators_enforce_port_terrain_and_global_conservation() {
    let mut bundle = minimal_canonical_bundle();
    bundle
        .map
        .hex_overrides
        .get_mut(&hex_id_6x4(1, 1))
        .expect("uk coastal hex (1, 1) override exists")
        .port_level = 1;
    let mut state = WorldState::from_scenario(bundle, 203).expect("init dual-port UK state");

    // Positive add_port_ship on coastal port (1, 2).
    let added_ship_id = slug("uk_cruiser_new");
    state
        .add_port_ship(
            added_ship_id,
            PortShipState {
                unit_type_id: slug("destroyer"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_west"),
                port_hex: hex_id_6x4(1, 2),
                hp_bps: 9_000,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
            },
        )
        .expect("add new port ship succeeds");
    assert!(state.entities().port_ships.contains_key("uk_cruiser_new"));

    // Duplicate ShipId matching a sea task-force ship violates ship conservation.
    let duplicate_sea_ship_error = state
        .add_port_ship(
            slug("germany_destroyer_1"),
            PortShipState {
                unit_type_id: slug("destroyer"),
                owner_nation: major_nation("germany"),
                command_node_id: slug("germany_theater_west"),
                port_hex: hex_id_6x4(4, 0),
                hp_bps: BPS_SCALE,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
            },
        )
        .expect_err("duplicate sea ship in port violates conservation");
    assert!(matches!(
        duplicate_sea_ship_error.code,
        SimErrorCode::ShipConservationViolation | SimErrorCode::DuplicateEntity
    ));

    // Relocate port ship to friendly UK coastal port (1, 1) succeeds; inland non-port (0, 1) fails closed.
    state
        .relocate_port_ship(&slug("uk_cruiser_new"), hex_id_6x4(1, 1))
        .expect("relocate port ship to friendly UK coastal port (1, 1)");
    assert_eq!(
        state.entities().port_ships["uk_cruiser_new"].port_hex,
        hex_id_6x4(1, 1)
    );
    assert_eq!(
        state
            .relocate_port_ship(&slug("uk_cruiser_new"), hex_id_6x4(0, 1))
            .expect_err("relocating ship to non-port hex fails")
            .code,
        SimErrorCode::InvalidTerrain
    );

    // Update HP, veterancy, and refit_tier (`Some(1)` then `None` preserving `1`).
    let ship_xp = VeterancyXp::new(2_100).expect("valid xp");
    state
        .set_port_ship_hp_and_xp(&slug("uk_cruiser_new"), 7_500, ship_xp, Some(1))
        .expect("update port ship hp and tier");
    state
        .set_port_ship_hp_and_xp(&slug("uk_cruiser_new"), 8_000, ship_xp, None)
        .expect("update port ship hp leaving tier intact");
    let updated_ship = &state.entities().port_ships["uk_cruiser_new"];
    assert_eq!(updated_ship.hp_bps, 8_000);
    assert_eq!(updated_ship.veterancy, ship_xp);
    assert_eq!(updated_ship.refit_tier, 1);

    let removed_ship = state
        .remove_port_ship(&slug("uk_cruiser_new"))
        .expect("remove port ship returns state");
    assert_eq!(removed_ship.hp_bps, 8_000);
    assert!(!state.entities().port_ships.contains_key("uk_cruiser_new"));
    state
        .verify_cinv6()
        .expect("CINV-6 holds after port ship lifecycle");
}

/// Verifies `assemble_task_force`, `move_task_force`, `set_task_force_ship_hp_and_xp`,
/// `set_task_force_convoy_mission`, and `disband_task_force` conserve ships, restore original
/// per-ship `owner_nation`, and prune `combat_support` (`INV-3`, `INV-4`).
#[test]
fn task_force_assembly_movement_missions_and_disband_conserve_ships() {
    let mut state = fresh_world_state(204);
    let before_assemble_hash = state.compute_hash();

    // Contract-compliant error checks on empty, duplicate, and non-adjacent assembly.
    assert_eq!(
        state
            .assemble_task_force(
                slug("uk_task_force_bad"),
                major_nation("uk"),
                slug("uk_theater_west"),
                hex_id_6x4(2, 2),
                &[],
            )
            .expect_err("empty ship_ids rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    let duplicate_error = state
        .assemble_task_force(
            slug("uk_task_force_bad"),
            major_nation("uk"),
            slug("uk_theater_west"),
            hex_id_6x4(2, 2),
            &[slug("uk_destroyer_1"), slug("uk_destroyer_1")],
        )
        .expect_err("duplicate ship_ids rejected");
    assert!(matches!(
        duplicate_error.code,
        SimErrorCode::DuplicateEntity | SimErrorCode::ShipConservationViolation
    ));
    let non_adjacent_error = state
        .assemble_task_force(
            slug("uk_task_force_bad"),
            major_nation("uk"),
            slug("uk_theater_west"),
            hex_id_6x4(3, 3),
            &[slug("uk_destroyer_1")],
        )
        .expect_err("non-adjacent sea hex rejected");
    assert!(matches!(
        non_adjacent_error.code,
        SimErrorCode::InvalidStateTransition
            | SimErrorCode::InvalidTerrain
            | SimErrorCode::OutOfBounds
    ));
    assert_eq!(state.compute_hash(), before_assemble_hash);

    // Assemble UK TF with UK transport, UK destroyer, and Canadian destroyer onto sea (2, 2).
    let uk_task_force_id = slug("uk_task_force_1");
    state
        .assemble_task_force(
            uk_task_force_id,
            major_nation("uk"),
            slug("uk_theater_west"),
            hex_id_6x4(2, 2),
            &[
                slug("uk_transport_1"),
                slug("uk_destroyer_1"),
                slug("canada_destroyer_1"),
            ],
        )
        .expect("assemble UK task force");
    let assembled_task_force = &state.entities().task_forces["uk_task_force_1"];
    assert_eq!(assembled_task_force.movement_points_remaining, 4);
    assert_eq!(
        assembled_task_force.ships["canada_destroyer_1"].owner_nation,
        minor_nation("canada")
    );

    // Move TF to sea (2, 3) and reject land hex (1, 2).
    state
        .move_task_force(&slug("uk_task_force_1"), hex_id_6x4(2, 3), 3, true)
        .expect("move task force to sea hex");
    assert_eq!(
        state.entities().task_forces["uk_task_force_1"].sea_hex,
        hex_id_6x4(2, 3)
    );
    assert_eq!(
        state
            .move_task_force(&slug("uk_task_force_1"), hex_id_6x4(1, 2), 2, true)
            .expect_err("task force cannot move onto land hex")
            .code,
        SimErrorCode::InvalidTerrain
    );

    // Update individual ship HP/XP/refit_tier inside the task force.
    let veteran_xp = VeterancyXp::new(4_500).expect("valid xp");
    state
        .set_task_force_ship_hp_and_xp(
            &slug("uk_task_force_1"),
            &slug("uk_destroyer_1"),
            7_200,
            veteran_xp,
            Some(1),
        )
        .expect("update task force ship");
    let updated_ship = &state.entities().task_forces["uk_task_force_1"].ships["uk_destroyer_1"];
    assert_eq!(updated_ship.hp_bps, 7_200);
    assert_eq!(updated_ship.veterancy, veteran_xp);
    assert_eq!(updated_ship.refit_tier, 1);

    // Assign and clear convoy mission asserting post-state field both times.
    let escort_assignment = ConvoyMissionAssignment {
        route_id: slug("atlantic_lend_lease"),
        mission: ActiveConvoyMissionKind::Escort,
    };
    state
        .set_task_force_convoy_mission(&slug("uk_task_force_1"), Some(escort_assignment.clone()))
        .expect("assign convoy escort");
    assert_eq!(
        state.entities().task_forces["uk_task_force_1"].convoy_mission,
        Some(escort_assignment)
    );
    state
        .set_task_force_convoy_mission(&slug("uk_task_force_1"), None)
        .expect("clear convoy escort");
    assert_eq!(
        state.entities().task_forces["uk_task_force_1"].convoy_mission,
        None
    );

    // Negative disband_task_force guards fail closed with unchanged hash:
    // (1) non-empty embarked_ground_units, (2) adjacent non-port, (3) non-adjacent port, (4) hostile port.
    state
        .move_task_force(&slug("uk_task_force_1"), hex_id_6x4(2, 2), 3, false)
        .expect("position task force adjacent to UK port (1, 2) and non-port (1, 1)");
    state
        .embark_ground_unit(&slug("uk_infantry_1"), &slug("uk_task_force_1"))
        .expect("embark unit to test non-empty embarked guard");
    let embarked_hash = state.compute_hash();
    assert!(
        state
            .disband_task_force(&slug("uk_task_force_1"), hex_id_6x4(1, 2))
            .is_err()
    );
    assert_eq!(state.compute_hash(), embarked_hash);
    state
        .disembark_ground_unit(&slug("uk_infantry_1"), hex_id_6x4(1, 1))
        .expect("disembark unit back to (1, 1)");

    let non_port_hash = state.compute_hash();
    assert!(
        state
            .disband_task_force(&slug("uk_task_force_1"), hex_id_6x4(1, 1))
            .is_err()
    );
    assert_eq!(state.compute_hash(), non_port_hash);

    state
        .move_task_force(&slug("uk_task_force_1"), hex_id_6x4(2, 0), 2, false)
        .expect("move away from UK port (1, 2)");
    let non_adjacent_hash = state.compute_hash();
    assert!(
        state
            .disband_task_force(&slug("uk_task_force_1"), hex_id_6x4(1, 2))
            .is_err()
    );
    assert_eq!(state.compute_hash(), non_adjacent_hash);

    state
        .move_task_force(&slug("uk_task_force_1"), hex_id_6x4(3, 0), 1, false)
        .expect("move adjacent to hostile German port (4, 0)");
    let hostile_port_hash = state.compute_hash();
    assert!(
        state
            .disband_task_force(&slug("uk_task_force_1"), hex_id_6x4(4, 0))
            .is_err()
    );
    assert_eq!(state.compute_hash(), hostile_port_hash);

    // Move back to (2, 3), attach combat_support alongside a surviving air wing, then disband into adjacent port (1, 2).
    state
        .move_task_force(&slug("uk_task_force_1"), hex_id_6x4(2, 3), 1, false)
        .expect("return task force adjacent to friendly UK port (1, 2)");
    state
        .set_combat_support(CombatSupportInput {
            target_hex: hex_id_6x4(4, 1),
            attacker_side: PlayableSide::Allies,
            cas_attack_bonus_bps: 200,
            cas_defense_penalty_bps: 100,
            shore_bombardment_attack_bonus_bps: 400,
            shore_bombardment_defense_penalty_bps: 150,
            supporting_air_wings: BTreeSet::from([slug("uk_air_wing_1")]),
            supporting_task_forces: BTreeSet::from([slug("uk_task_force_1")]),
        })
        .expect("attach combined combat support");
    state
        .disband_task_force(&slug("uk_task_force_1"), hex_id_6x4(1, 2))
        .expect("disband task force into adjacent friendly port");
    assert_eq!(
        state.entities().port_ships["canada_destroyer_1"].owner_nation,
        minor_nation("canada")
    );
    assert!(
        state
            .turn_meta()
            .combat_support
            .as_ref()
            .is_none_or(|support| !support.supporting_task_forces.contains("uk_task_force_1"))
    );
    state
        .verify_cinv6()
        .expect("CINV-6 holds after task force disband");
}

/// Verifies amphibious `embark_ground_unit`, `disembark_ground_unit`, partial and full
/// `sink_ships_in_task_force` (descending `UnitId` cleanup), and `destroy_task_force` (`INV-4`).
#[test]
fn amphibious_embark_disembark_sink_and_destroy_enforce_capacity_and_custody() {
    let mut state = fresh_world_state(205);
    // Add a second transport ship so we can test partial lift reduction (capacity 4 -> 2 -> 0).
    state
        .add_port_ship(
            slug("uk_transport_2"),
            PortShipState {
                unit_type_id: slug("transport"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_west"),
                port_hex: hex_id_6x4(1, 2),
                hp_bps: BPS_SCALE,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
            },
        )
        .expect("add second UK transport");
    state
        .assemble_task_force(
            slug("uk_amphib_tf"),
            major_nation("uk"),
            slug("uk_theater_west"),
            hex_id_6x4(2, 2),
            &[slug("uk_transport_1"), slug("uk_transport_2")],
        )
        .expect("assemble capacity-4 amphibious task force");

    // Pre-war neutral USA cannot embark on belligerent UK TF; hostile German unit also rejected.
    let neutral_embark_error = state
        .embark_ground_unit(&slug("usa_infantry_1"), &slug("uk_amphib_tf"))
        .expect_err("pre-war neutral ally cannot embark on belligerent TF");
    assert!(matches!(
        neutral_embark_error.code,
        SimErrorCode::BelligerentRequired | SimErrorCode::InvalidStateTransition
    ));
    assert!(
        state
            .embark_ground_unit(&slug("germany_armor_1"), &slug("uk_amphib_tf"))
            .is_err()
    );

    // Once USA enters war, cross-power belligerent allied embark succeeds!
    state
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("usa enters war");
    state
        .embark_ground_unit(&slug("canada_infantry_1"), &slug("uk_amphib_tf"))
        .expect("embark canada_infantry_1");
    state
        .embark_ground_unit(&slug("uk_infantry_1"), &slug("uk_amphib_tf"))
        .expect("embark uk_infantry_1");
    state
        .embark_ground_unit(&slug("usa_infantry_1"), &slug("uk_amphib_tf"))
        .expect("embark belligerent ally usa_infantry_1");

    // Already-embarked unit rejected; disembark restores land hex with mp=0, has_acted=true.
    assert_eq!(
        state
            .embark_ground_unit(&slug("uk_infantry_1"), &slug("uk_amphib_tf"))
            .expect_err("already embarked unit rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    state
        .disembark_ground_unit(&slug("canada_infantry_1"), hex_id_6x4(0, 2))
        .expect("disembark canada_infantry_1");
    let disembarked = &state.entities().ground_units["canada_infantry_1"];
    assert_eq!(disembarked.movement_points_remaining, 0);
    assert!(disembarked.has_acted);
    state
        .embark_ground_unit(&slug("canada_infantry_1"), &slug("uk_amphib_tf"))
        .expect("re-embark canada_infantry_1");

    // Partial sink: sinking uk_transport_2 drops lift capacity from 4 to 2 with 3 embarked units
    // ("canada_infantry_1" < "uk_infantry_1" < "usa_infantry_1") -> destroys only highest UnitId ("usa_infantry_1").
    let partial_destroyed = state
        .sink_ships_in_task_force(
            &slug("uk_amphib_tf"),
            &BTreeSet::from([slug("uk_transport_2")]),
        )
        .expect("partial sink removes excess embarked unit");
    assert_eq!(partial_destroyed, vec![slug::<UnitId>("usa_infantry_1")]);
    assert!(!state.entities().ground_units.contains_key("usa_infantry_1"));
    assert!(state.entities().ground_units.contains_key("uk_infantry_1"));
    assert!(
        state
            .entities()
            .ground_units
            .contains_key("canada_infantry_1")
    );

    // Capacity is now full (2/2): spawning & attempting to embark another UK unit fails closed.
    state
        .spawn_ground_unit(
            slug("uk_infantry_extra"),
            GroundUnitState {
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
            },
        )
        .expect("spawn extra UK unit");
    assert_eq!(
        state
            .embark_ground_unit(&slug("uk_infantry_extra"), &slug("uk_amphib_tf"))
            .expect_err("capacity exhaustion rejects embark")
            .code,
        SimErrorCode::InvalidStateTransition
    );

    // Empty and unknown ship sets fail closed on sink_ships_in_task_force.
    assert!(
        state
            .sink_ships_in_task_force(&slug("uk_amphib_tf"), &BTreeSet::new())
            .is_err()
    );
    assert_eq!(
        state
            .sink_ships_in_task_force(
                &slug("uk_amphib_tf"),
                &BTreeSet::from([slug("unknown_ship")]),
            )
            .expect_err("unknown ship fails")
            .code,
        SimErrorCode::UnknownEntity
    );

    // destroy_task_force removes TF, ships, embarked units (descending UnitId), field_hq_subordinates, and combat_support.
    state
        .set_combat_support(CombatSupportInput {
            target_hex: hex_id_6x4(4, 1),
            attacker_side: PlayableSide::Allies,
            cas_attack_bonus_bps: 0,
            cas_defense_penalty_bps: 0,
            shore_bombardment_attack_bonus_bps: 300,
            shore_bombardment_defense_penalty_bps: 100,
            supporting_air_wings: BTreeSet::new(),
            supporting_task_forces: BTreeSet::from([slug("uk_amphib_tf")]),
        })
        .expect("attach naval combat support");
    let destroyed_by_task_force = state
        .destroy_task_force(&slug("uk_amphib_tf"))
        .expect("destroy_task_force removes TF and embarked units");
    assert_eq!(
        destroyed_by_task_force,
        vec![
            slug::<UnitId>("uk_infantry_1"),
            slug::<UnitId>("canada_infantry_1"),
        ]
    );
    assert!(!state.entities().task_forces.contains_key("uk_amphib_tf"));
    assert!(
        state
            .turn_meta()
            .combat_support
            .as_ref()
            .is_none_or(|support| !support.supporting_task_forces.contains("uk_amphib_tf"))
    );
    // Purged embarked subordinate uk_infantry_1 allows removing uk_hq_london.
    state
        .remove_field_hq(&slug("uk_hq_london"))
        .expect("uk_hq_london now has zero subordinates");
    state
        .verify_cinv6()
        .expect("CINV-6 holds after destroy_task_force");

    // Full-sink sink_ships_in_task_force removes the TF, destroys embarked units in descending
    // UnitId order, purges field_hq_subordinates, and prunes combat_support.
    let mut full_sink_state = fresh_world_state(210);
    full_sink_state
        .assemble_task_force(
            slug("uk_full_sink_tf"),
            major_nation("uk"),
            slug("uk_theater_west"),
            hex_id_6x4(2, 2),
            &[slug("uk_transport_1")],
        )
        .expect("assemble single-ship transport task force");
    full_sink_state
        .embark_ground_unit(&slug("uk_infantry_1"), &slug("uk_full_sink_tf"))
        .expect("embark uk_infantry_1");
    full_sink_state
        .embark_ground_unit(&slug("canada_infantry_1"), &slug("uk_full_sink_tf"))
        .expect("embark canada_infantry_1");
    full_sink_state
        .set_combat_support(CombatSupportInput {
            target_hex: hex_id_6x4(4, 1),
            attacker_side: PlayableSide::Allies,
            cas_attack_bonus_bps: 0,
            cas_defense_penalty_bps: 0,
            shore_bombardment_attack_bonus_bps: 250,
            shore_bombardment_defense_penalty_bps: 100,
            supporting_air_wings: BTreeSet::new(),
            supporting_task_forces: BTreeSet::from([slug("uk_full_sink_tf")]),
        })
        .expect("attach combat support for full-sink task force");
    let full_sink_destroyed = full_sink_state
        .sink_ships_in_task_force(
            &slug("uk_full_sink_tf"),
            &BTreeSet::from([slug("uk_transport_1")]),
        )
        .expect("full sink removes task force and all embarked units");
    assert_eq!(
        full_sink_destroyed,
        vec![
            slug::<UnitId>("uk_infantry_1"),
            slug::<UnitId>("canada_infantry_1"),
        ]
    );
    assert!(
        !full_sink_state
            .entities()
            .task_forces
            .contains_key("uk_full_sink_tf")
    );
    assert!(
        full_sink_state
            .turn_meta()
            .combat_support
            .as_ref()
            .is_none_or(|support| !support.supporting_task_forces.contains("uk_full_sink_tf"))
    );
    full_sink_state
        .remove_field_hq(&slug("uk_hq_london"))
        .expect("full sink purged embarked subordinate uk_infantry_1 from uk_hq_london");
    full_sink_state
        .verify_cinv6()
        .expect("CINV-6 holds after full-sink task force removal");
}

/// Verifies `add_field_hq`, `move_field_hq`, `remove_field_hq` (subordinate gating + reparenting),
/// and `reassign_command` across all four `CommandableEntityRef` variants (`INV-3`, `INV-4`).
#[test]
fn field_hq_lifecycle_and_reassign_command_cover_all_commandable_domains() {
    let mut state = fresh_world_state(206);

    // Add a new UK FieldHq on owned land (0, 1) and reject sea/unowned/NationalHighCommand parent.
    state
        .add_field_hq(
            slug("uk_hq_north"),
            slug("uk"),
            slug("uk_theater_west"),
            hex_id_6x4(0, 1),
        )
        .expect("add UK FieldHq");
    assert!(
        state
            .add_field_hq(
                slug("uk_hq_bad_sea"),
                slug("uk"),
                slug("uk_theater_west"),
                hex_id_6x4(2, 1),
            )
            .is_err()
    );
    assert_eq!(
        state
            .add_field_hq(
                slug("uk_hq_bad_parent"),
                slug("uk"),
                slug("uk_high_command"),
                hex_id_6x4(1, 2),
            )
            .expect_err("FieldHq cannot parent directly under NationalHighCommand")
            .code,
        SimErrorCode::CommandTreeViolation
    );

    // Move FieldHq and assert updated CommandNodeKind::FieldHq coordinate.
    state
        .move_field_hq(&slug("uk_hq_north"), hex_id_6x4(1, 2))
        .expect("move FieldHq to owned port hex");
    assert_eq!(
        state.entities().command_nodes["uk_hq_north"].kind,
        CommandNodeKind::FieldHq {
            hex: HexCoord::new(1, 2),
        }
    );

    // Assemble a UK TF so all 4 CommandableEntityRef variants exist and reassign each to uk_hq_north.
    state
        .assemble_task_force(
            slug("uk_task_force_reassign"),
            major_nation("uk"),
            slug("uk_theater_west"),
            hex_id_6x4(2, 2),
            &[slug("uk_transport_1")],
        )
        .expect("assemble UK TF");
    let all_targets = [
        CommandableEntityRef::GroundUnit {
            id: slug("uk_infantry_1"),
        },
        CommandableEntityRef::PortShip {
            id: slug("uk_destroyer_1"),
        },
        CommandableEntityRef::TaskForce {
            id: slug("uk_task_force_reassign"),
        },
        CommandableEntityRef::AirWing {
            id: slug("uk_air_wing_1"),
        },
    ];
    for target in &all_targets {
        state
            .reassign_command(target.clone(), slug("uk_hq_north"))
            .expect("reassign each commandable domain to uk_hq_north");
    }
    assert_eq!(
        state.entities().ground_units["uk_infantry_1"].command_node_id,
        slug("uk_hq_north")
    );
    assert_eq!(
        state.entities().port_ships["uk_destroyer_1"].command_node_id,
        slug("uk_hq_north")
    );
    assert_eq!(
        state.entities().task_forces["uk_task_force_reassign"].command_node_id,
        slug("uk_hq_north")
    );
    assert_eq!(
        state.entities().air_wings["uk_air_wing_1"].command_node_id,
        slug("uk_hq_north")
    );

    // NationalHighCommand and foreign power targets rejected by reassign_command.
    assert_eq!(
        state
            .reassign_command(all_targets[0].clone(), slug("uk_high_command"))
            .expect_err("cannot reassign to NationalHighCommand")
            .code,
        SimErrorCode::CommandTreeViolation
    );
    assert_eq!(
        state
            .reassign_command(all_targets[0].clone(), slug("germany_theater_west"))
            .expect_err("cannot reassign to foreign command node")
            .code,
        SimErrorCode::CommandTreeViolation
    );

    // Embark uk_infantry_1 and move other subordinates back to theater: embarked subordinate still blocks remove_field_hq.
    state
        .embark_ground_unit(&slug("uk_infantry_1"), &slug("uk_task_force_reassign"))
        .expect("embark uk_infantry_1");
    for target in &all_targets[1..] {
        state
            .reassign_command(target.clone(), slug("uk_theater_west"))
            .expect("reassign non-embarked targets to theater");
    }
    assert_eq!(
        state.entities().port_ships["uk_destroyer_1"].command_node_id,
        slug("uk_theater_west")
    );
    assert_eq!(
        state.entities().task_forces["uk_task_force_reassign"].command_node_id,
        slug("uk_theater_west")
    );
    assert_eq!(
        state.entities().air_wings["uk_air_wing_1"].command_node_id,
        slug("uk_theater_west")
    );
    assert_eq!(
        state
            .remove_field_hq(&slug("uk_hq_north"))
            .expect_err("embarked subordinate still blocks remove_field_hq")
            .code,
        SimErrorCode::CommandTreeViolation
    );

    // Attach production queue & aligned minor default to uk_hq_north, reassign embarked unit, then remove -> reparents both.
    state
        .set_production_queue(
            &slug("uk"),
            vec![ProductionQueueItem {
                unit_type_id: slug("infantry_div"),
                target_hex: hex_id_6x4(0, 1),
                command_node_id: slug("uk_hq_north"),
                owner_nation: major_nation("uk"),
                remaining_ic: 10,
                total_ic: 10,
            }],
        )
        .expect("queue referencing uk_hq_north");
    state
        .align_or_spawn_minor_nation(&slug("norway"), &slug("uk"), Some(slug("uk_hq_north")))
        .expect("align norway to uk_hq_north");
    state
        .reassign_command(all_targets[0].clone(), slug("uk_theater_west"))
        .expect("reassign embarked ground unit to theater");
    state
        .remove_field_hq(&slug("uk_hq_north"))
        .expect("remove unblocked FieldHq reparents minor default and queue");
    assert_eq!(
        state.diplomacy_weather().minor_nations["norway"].default_command_node_id,
        Some(slug("uk_theater_west"))
    );
    assert_eq!(
        state.economy().production_queue["uk"][0].command_node_id,
        slug("uk_theater_west")
    );
    state
        .verify_cinv6()
        .expect("CINV-6 holds after FieldHq lifecycle");
}

/// Verifies `add_air_wing`, `set_air_wing_directive`, `set_air_wing_strength_and_xp`,
/// `rebase_air_wing`, `destroy_air_wing`, `add_fixed_attachment`, and `remove_fixed_attachment` (`INV-4`).
#[test]
fn air_wing_and_fixed_attachment_mutators_enforce_facility_and_coastal_rules() {
    let mut state = fresh_world_state(207);

    // Non-airfield hex (1, 2) rejected for add_air_wing; valid UK airfield (0, 1) succeeds.
    assert_eq!(
        state
            .add_air_wing(
                slug("uk_air_invalid"),
                AirWingState {
                    unit_type_id: slug("bomber_wing"),
                    owner_nation: major_nation("uk"),
                    command_node_id: slug("uk_theater_west"),
                    airfield_hex: hex_id_6x4(1, 2),
                    strength_bps: BPS_SCALE,
                    veterancy: VeterancyXp::ZERO,
                    refit_tier: 0,
                    directive: None,
                    has_acted: false,
                },
            )
            .expect_err("non-airfield hex fails")
            .code,
        SimErrorCode::InvalidTerrain
    );

    state
        .add_air_wing(
            slug("uk_air_wing_2"),
            AirWingState {
                unit_type_id: slug("fighter_wing"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_west"),
                airfield_hex: hex_id_6x4(0, 1),
                strength_bps: BPS_SCALE,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
                directive: None,
                has_acted: false,
            },
        )
        .expect("add UK air wing on airfield (0, 1)");

    let bombing_directive = ActiveAirDirective {
        directive: ActiveAirDirectiveKind::StrategicBombing,
        target_hex: hex_id_6x4(5, 0),
        radius_hexes: 1,
    };
    state
        .set_air_wing_directive(
            &slug("uk_air_wing_2"),
            Some(bombing_directive.clone()),
            true,
        )
        .expect("assign air directive");
    assert_eq!(
        state.entities().air_wings["uk_air_wing_2"].directive,
        Some(bombing_directive)
    );
    assert!(state.entities().air_wings["uk_air_wing_2"].has_acted);
    state
        .set_air_wing_directive(&slug("uk_air_wing_2"), None, false)
        .expect("clear air directive");
    assert_eq!(state.entities().air_wings["uk_air_wing_2"].directive, None);
    assert!(!state.entities().air_wings["uk_air_wing_2"].has_acted);

    // Update air wing strength, XP, refit_tier, and mark_acted.
    let wing_xp = VeterancyXp::new(3_100).expect("valid xp");
    state
        .set_air_wing_strength_and_xp(&slug("uk_air_wing_2"), 8_400, wing_xp, Some(1), Some(true))
        .expect("update air wing strength and tier");
    let updated_wing = &state.entities().air_wings["uk_air_wing_2"];
    assert_eq!(updated_wing.strength_bps, 8_400);
    assert_eq!(updated_wing.veterancy, wing_xp);
    assert_eq!(updated_wing.refit_tier, 1);
    assert!(updated_wing.has_acted);

    // Rebase onto second friendly UK-owned airfield (1, 1); non-airfield (1, 2) rejected.
    state
        .rebase_air_wing(&slug("uk_air_wing_2"), hex_id_6x4(1, 1), true)
        .expect("rebase air wing to friendly UK airfield (1, 1)");
    assert_eq!(
        state.entities().air_wings["uk_air_wing_2"].airfield_hex,
        hex_id_6x4(1, 1)
    );
    assert_eq!(
        state
            .rebase_air_wing(&slug("uk_air_wing_2"), hex_id_6x4(1, 2), true)
            .expect_err("rebase to non-airfield fails")
            .code,
        SimErrorCode::InvalidTerrain
    );

    // Destroy air wing prunes it from combat_support.
    state
        .set_combat_support(CombatSupportInput {
            target_hex: hex_id_6x4(4, 1),
            attacker_side: PlayableSide::Allies,
            cas_attack_bonus_bps: 300,
            cas_defense_penalty_bps: 100,
            shore_bombardment_attack_bonus_bps: 0,
            shore_bombardment_defense_penalty_bps: 0,
            supporting_air_wings: BTreeSet::from([slug("uk_air_wing_1"), slug("uk_air_wing_2")]),
            supporting_task_forces: BTreeSet::new(),
        })
        .expect("attach air combat support");
    state
        .destroy_air_wing(&slug("uk_air_wing_2"))
        .expect("destroy air wing");
    assert!(
        !state
            .turn_meta()
            .combat_support
            .as_ref()
            .expect("combat support retained for uk_air_wing_1")
            .supporting_air_wings
            .contains("uk_air_wing_2")
    );

    // Fixed attachments: inland coastal_battery > 0 rejected; coastal land succeeds and removes cleanly.
    assert_eq!(
        state
            .add_fixed_attachment(FixedAttachmentState {
                id: slug("inland_battery_bad"),
                owner_power: slug("uk"),
                hex: hex_id_6x4(0, 1),
                fort_bonus: 1,
                aa_rating: 1,
                coastal_battery: 3,
            })
            .expect_err("inland coastal battery fails")
            .code,
        SimErrorCode::InvalidTerrain
    );
    state
        .add_fixed_attachment(FixedAttachmentState {
            id: slug("coastal_battery_uk"),
            owner_power: slug("uk"),
            hex: hex_id_6x4(1, 2),
            fort_bonus: 1,
            aa_rating: 2,
            coastal_battery: 3,
        })
        .expect("coastal attachment succeeds");
    let removed = state
        .remove_fixed_attachment(&slug("coastal_battery_uk"))
        .expect("remove coastal attachment");
    assert_eq!(removed.coastal_battery, 3);
    state
        .verify_cinv6()
        .expect("CINV-6 holds after air and attachment updates");
}

/// Verifies `RoleTopology` strategic-key closure, runtime `align_or_spawn_minor_nation` negative
/// guards, exact `<= 64`-byte ASCII-prefix slug truncation & `_2`/`_10` suffixing across both
/// `CommandNodeId` and `RoleId`, neutral reveal pruning, and `MAX_THEATERS_PER_POWER` cap (`INV-2`, `INV-4`).
#[test]
fn role_topology_and_runtime_minor_alignment_enforce_strategic_closure_and_truncation() {
    let mut state = fresh_world_state(208);

    // Initial RoleTopology excludes FieldHq nodes and closes children strictly over strategic keys.
    let uk_topology = &state.role_topology().major_powers["uk"];
    assert!(!uk_topology.command_tree.contains_key("uk_hq_london"));
    let high_command_summary = &uk_topology.command_tree["uk_high_command"];
    assert_eq!(
        high_command_summary.kind,
        RoleCommandNodeKind::NationalHighCommand
    );
    assert_eq!(
        high_command_summary.children,
        BTreeSet::from([slug("uk_theater_west")])
    );
    assert!(
        uk_topology.command_tree["uk_theater_west"]
            .children
            .is_empty()
    );

    // Negative guards on align_or_spawn_minor_nation: already aligned, NationalHighCommand, foreign node.
    assert_eq!(
        state
            .align_or_spawn_minor_nation(&slug("canada"), &slug("uk"), None)
            .expect_err("already aligned minor rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        state
            .align_or_spawn_minor_nation(
                &slug("norway"),
                &slug("uk"),
                Some(slug("uk_high_command"))
            )
            .expect_err("NationalHighCommand target rejected")
            .code,
        SimErrorCode::CommandTreeViolation
    );
    assert_eq!(
        state
            .align_or_spawn_minor_nation(
                &slug("norway"),
                &slug("uk"),
                Some(slug("germany_theater_west")),
            )
            .expect_err("foreign target command node rejected")
            .code,
        SimErrorCode::CommandTreeViolation
    );

    // Align Norway creating deterministic theater/role and pruning vacated neutral SideId from reveals.
    state
        .apply_transient_reveals(&slug("neutral_norway"), &[hex_id_6x4(1, 3)])
        .expect("apply neutral reveal");
    let created_theater = state
        .align_or_spawn_minor_nation(&slug("norway"), &slug("uk"), None)
        .expect("align norway creating new theater");
    assert_eq!(created_theater, slug("minor_theater_norway"));
    assert!(!state.transient_reveals().contains_key("neutral_norway"));
    assert!(state.entities().power_roles["uk"].contains_key("minor_role_norway"));

    // Capitulated minor or controller rejected.
    state
        .capitulate_nation(&major_nation("germany"))
        .expect("capitulate germany");
    assert_eq!(
        state
            .align_or_spawn_minor_nation(&slug("poland"), &slug("germany"), None)
            .expect_err("capitulated controller rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );

    // Verify exact 64-byte ASCII-prefix truncation, _2 / _10 collision probing, RoleId uniqueness,
    // and MAX_THEATERS_PER_POWER = 32 ceiling.
    let mut theater_cap_bundle = minimal_canonical_bundle();
    let long_prefix = "m".repeat(52);
    for index in 0..MAX_THEATERS_PER_POWER {
        let minor_slug = format!("{long_prefix}_{index:02}");
        let neutral_slug = format!("neutral_extra_{index:02}");
        theater_cap_bundle
            .factions
            .sides
            .insert(slug(&neutral_slug), SideDef::Neutral);
        theater_cap_bundle.factions.minor_nations.insert(
            slug(&minor_slug),
            MinorNationDef {
                side_id: slug(&neutral_slug),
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

    let mut theater_cap_state =
        WorldState::from_scenario(theater_cap_bundle, 209).expect("init theater cap state");
    let mut created_nodes = Vec::new();
    for index in 0..(MAX_THEATERS_PER_POWER - 1) {
        let minor_slug = format!("{long_prefix}_{index:02}");
        let node_id = theater_cap_state
            .align_or_spawn_minor_nation(&slug(&minor_slug), &slug("uk"), None)
            .expect("spawn minor within theater cap");
        assert!(node_id.as_str().len() <= 64);
        created_nodes.push(node_id);
    }
    assert_eq!(
        created_nodes[0].as_str(),
        format!("minor_theater_{}", "m".repeat(50))
    );
    assert_eq!(
        created_nodes[1].as_str(),
        format!("minor_theater_{}_2", "m".repeat(48))
    );
    assert_eq!(
        created_nodes[9].as_str(),
        format!("minor_theater_{}_10", "m".repeat(47))
    );

    let uk_role_keys: BTreeSet<&str> = theater_cap_state.entities().power_roles["uk"]
        .keys()
        .map(|role_id| role_id.as_str())
        .collect();
    assert!(uk_role_keys.contains(format!("minor_role_{}_", "m".repeat(52)).as_str()));
    assert!(uk_role_keys.contains(format!("minor_role_{}_2", "m".repeat(51)).as_str()));
    assert!(uk_role_keys.contains(format!("minor_role_{}_10", "m".repeat(50)).as_str()));
    assert!(uk_role_keys.iter().all(|role_slug| role_slug.len() <= 64));

    let before_overflow_hash = theater_cap_state.compute_hash();
    let overflow_minor_slug = format!("{long_prefix}_{:02}", MAX_THEATERS_PER_POWER - 1);
    let theater_cap_error = theater_cap_state
        .align_or_spawn_minor_nation(&slug(&overflow_minor_slug), &slug("uk"), None)
        .expect_err("exceeding MAX_THEATERS_PER_POWER fails closed");
    assert_eq!(theater_cap_error.code, SimErrorCode::TheaterLimitExceeded);
    assert_eq!(theater_cap_state.compute_hash(), before_overflow_hash);
    theater_cap_state
        .verify_cinv6()
        .expect("CINV-6 holds at theater cap");
}

/// Verifies `capitulate_nation` fails closed on active cross-power embarked ground units until
/// disembarked or destroyed, preserving `verify_cinv6` and `from_checkpoint` (`CODE-001`, `INV-4`).
#[test]
fn capitulate_nation_rejects_cross_power_embarked_units_until_disembarked_or_destroyed() {
    // Case A: belligerent UK ground unit embarked on a belligerent USA transport task force.
    let mut major_pair_state = fresh_world_state(501);
    major_pair_state
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("usa enters war");
    major_pair_state
        .add_port_ship(
            slug("usa_transport_1"),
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
        .expect("add usa transport ship");
    major_pair_state
        .assemble_task_force(
            slug("usa_transport_task_force"),
            major_nation("usa"),
            slug("usa_theater_atlantic"),
            hex_id_6x4(2, 0),
            &[slug("usa_transport_1")],
        )
        .expect("assemble usa transport task force");
    major_pair_state
        .embark_ground_unit(&slug("uk_infantry_1"), &slug("usa_transport_task_force"))
        .expect("embark uk_infantry_1 onto usa transport task force");

    let embarked_major_hash = major_pair_state.compute_hash();
    assert_eq!(
        major_pair_state
            .capitulate_nation(&major_nation("uk"))
            .expect_err("capitulating embarked unit owner must fail closed")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(major_pair_state.compute_hash(), embarked_major_hash);
    assert_eq!(
        major_pair_state
            .capitulate_nation(&major_nation("usa"))
            .expect_err("capitulating carrying task force owner must fail closed")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(major_pair_state.compute_hash(), embarked_major_hash);

    major_pair_state
        .disembark_ground_unit(&slug("uk_infantry_1"), hex_id_6x4(0, 1))
        .expect("disembark uk_infantry_1 onto friendly UK land");
    major_pair_state
        .capitulate_nation(&major_nation("uk"))
        .expect("capitulate uk succeeds once cross-power embarked unit disembarks");
    major_pair_state
        .verify_cinv6()
        .expect("CINV-6 holds after disembark and uk capitulation");
    WorldState::from_checkpoint(
        major_pair_state.static_scenario().clone(),
        major_pair_state.to_dynamic_state(),
    )
    .expect("checkpoint reload succeeds after disembark and uk capitulation");

    // Case B: aligned minor Canada unit embarked on a foreign Allied USA transport task force.
    let mut minor_pair_state = fresh_world_state(502);
    minor_pair_state
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("usa enters war");
    minor_pair_state
        .add_port_ship(
            slug("usa_transport_2"),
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
        .expect("add usa transport ship");
    minor_pair_state
        .assemble_task_force(
            slug("usa_minor_transport_task_force"),
            major_nation("usa"),
            slug("usa_theater_atlantic"),
            hex_id_6x4(2, 0),
            &[slug("usa_transport_2")],
        )
        .expect("assemble usa transport task force");
    minor_pair_state
        .embark_ground_unit(
            &slug("canada_infantry_1"),
            &slug("usa_minor_transport_task_force"),
        )
        .expect("embark canada_infantry_1 onto usa transport task force");

    let embarked_minor_hash = minor_pair_state.compute_hash();
    for blocked_nation in [
        minor_nation("canada"),
        major_nation("uk"),
        major_nation("usa"),
    ] {
        assert_eq!(
            minor_pair_state
                .capitulate_nation(&blocked_nation)
                .expect_err("capitulating nation linked to cross-power embarked unit fails closed")
                .code,
            SimErrorCode::InvalidStateTransition
        );
        assert_eq!(minor_pair_state.compute_hash(), embarked_minor_hash);
    }

    minor_pair_state
        .destroy_ground_unit(&slug("canada_infantry_1"))
        .expect("destroy cross-power embarked minor unit");
    minor_pair_state
        .capitulate_nation(&minor_nation("canada"))
        .expect("capitulate canada succeeds once embarked unit is destroyed");
    minor_pair_state
        .verify_cinv6()
        .expect("CINV-6 holds after destroying embarked unit and capitulating canada");
    WorldState::from_checkpoint(
        minor_pair_state.static_scenario().clone(),
        minor_pair_state.to_dynamic_state(),
    )
    .expect("checkpoint reload succeeds after destroying embarked unit and capitulating canada");
}

/// Verifies `embark_ground_unit` enforces symmetric diplomatic compatibility across aligned minor
/// owners and controlling major powers (`CODE-002`, `INV-2`, `INV-4`).
#[test]
fn embark_ground_unit_enforces_symmetric_aligned_minor_and_controller_diplomacy() {
    // Case 1: capitulated aligned minor Canada unit cannot embark on active Allied USA task force.
    let mut capitulated_minor_state = fresh_world_state(503);
    capitulated_minor_state
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("usa enters war");
    capitulated_minor_state
        .add_port_ship(
            slug("usa_transport_1"),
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
    capitulated_minor_state
        .assemble_task_force(
            slug("usa_transport_task_force"),
            major_nation("usa"),
            slug("usa_theater_atlantic"),
            hex_id_6x4(2, 0),
            &[slug("usa_transport_1")],
        )
        .expect("assemble usa transport task force");
    capitulated_minor_state
        .capitulate_nation(&minor_nation("canada"))
        .expect("capitulate canada while uk and usa remain active");

    let before_minor_embark_hash = capitulated_minor_state.compute_hash();
    assert_eq!(
        capitulated_minor_state
            .embark_ground_unit(
                &slug("canada_infantry_1"),
                &slug("usa_transport_task_force")
            )
            .expect_err("capitulated aligned minor unit cannot embark on foreign allied task force")
            .code,
        SimErrorCode::BelligerentRequired
    );
    assert_eq!(
        capitulated_minor_state.compute_hash(),
        before_minor_embark_hash
    );

    // Case 2: active belligerent USA unit cannot embark on Canada task force whose controller UK capitulated.
    let mut capitulated_controller_state = fresh_world_state(504);
    capitulated_controller_state
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("usa enters war");
    capitulated_controller_state
        .add_port_ship(
            slug("canada_transport_1"),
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
    capitulated_controller_state
        .assemble_task_force(
            slug("canada_transport_task_force"),
            minor_nation("canada"),
            slug("uk_theater_west"),
            hex_id_6x4(2, 2),
            &[slug("canada_transport_1")],
        )
        .expect("assemble canadian transport task force");
    capitulated_controller_state
        .capitulate_nation(&major_nation("uk"))
        .expect("capitulate uk while canada and usa remain active");

    let before_controller_embark_hash = capitulated_controller_state.compute_hash();
    assert_eq!(
        capitulated_controller_state
            .embark_ground_unit(
                &slug("usa_infantry_1"),
                &slug("canada_transport_task_force"),
            )
            .expect_err(
                "active allied unit cannot embark on minor task force with capitulated controller",
            )
            .code,
        SimErrorCode::BelligerentRequired
    );
    assert_eq!(
        capitulated_controller_state.compute_hash(),
        before_controller_embark_hash
    );

    // Valid neighbor: active belligerent allied minor and active belligerent controllers succeed.
    let mut active_allied_state = fresh_world_state(505);
    active_allied_state
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("usa enters war");
    active_allied_state
        .add_port_ship(
            slug("canada_transport_active"),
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
        .expect("add active canadian transport");
    active_allied_state
        .assemble_task_force(
            slug("canada_transport_active_task_force"),
            minor_nation("canada"),
            slug("uk_theater_west"),
            hex_id_6x4(2, 2),
            &[slug("canada_transport_active")],
        )
        .expect("assemble active canadian transport task force");
    active_allied_state
        .embark_ground_unit(
            &slug("usa_infantry_1"),
            &slug("canada_transport_active_task_force"),
        )
        .expect("active belligerent usa unit embarks on active belligerent canadian task force");
    active_allied_state
        .verify_cinv6()
        .expect("CINV-6 holds for valid active allied minor embark");
}

/// Verifies `disband_task_force` rejects capitulated or non-belligerent aligned minor task-force
/// owners while permitting active belligerent aligned minor disbands (`CODE-004`, `INV-2`, `INV-4`).
#[test]
fn disband_task_force_rejects_capitulated_or_non_belligerent_aligned_minor_owner() {
    // Case 1: capitulated Canada task force cannot disband into controller UK port or Allied USA port.
    let mut capitulated_minor_state = fresh_world_state(508);
    capitulated_minor_state
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("usa enters war");
    capitulated_minor_state
        .assemble_task_force(
            slug("canada_task_force"),
            minor_nation("canada"),
            slug("uk_theater_west"),
            hex_id_6x4(2, 2),
            &[slug("canada_destroyer_1")],
        )
        .expect("assemble canadian task force");
    capitulated_minor_state
        .capitulate_nation(&minor_nation("canada"))
        .expect("capitulate canada");

    let before_controller_port_hash = capitulated_minor_state.compute_hash();
    assert!(
        capitulated_minor_state
            .disband_task_force(&slug("canada_task_force"), hex_id_6x4(1, 2))
            .is_err(),
        "capitulated aligned minor task force cannot disband into controller port"
    );
    assert_eq!(
        capitulated_minor_state.compute_hash(),
        before_controller_port_hash
    );

    capitulated_minor_state
        .move_task_force(&slug("canada_task_force"), hex_id_6x4(2, 0), 3, false)
        .expect("move canadian task force adjacent to usa port (1, 0)");
    let before_allied_port_hash = capitulated_minor_state.compute_hash();
    assert!(
        capitulated_minor_state
            .disband_task_force(&slug("canada_task_force"), hex_id_6x4(1, 0))
            .is_err(),
        "capitulated aligned minor task force cannot disband into foreign allied port"
    );
    assert_eq!(
        capitulated_minor_state.compute_hash(),
        before_allied_port_hash
    );

    // Case 2: non-belligerent aligned minor Norway (under pre-war USA) cannot disband into UK port.
    let mut non_belligerent_minor_state = fresh_world_state(509);
    non_belligerent_minor_state
        .align_or_spawn_minor_nation(&slug("norway"), &slug("usa"), None)
        .expect("align norway under non-belligerent usa");
    non_belligerent_minor_state
        .add_port_ship(
            slug("norway_destroyer_1"),
            PortShipState {
                unit_type_id: slug("destroyer"),
                owner_nation: minor_nation("norway"),
                command_node_id: slug("usa_theater_atlantic"),
                port_hex: hex_id_6x4(1, 0),
                hp_bps: BPS_SCALE,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
            },
        )
        .expect("add norwegian destroyer at usa port");
    non_belligerent_minor_state
        .assemble_task_force(
            slug("norway_task_force"),
            minor_nation("norway"),
            slug("usa_theater_atlantic"),
            hex_id_6x4(2, 0),
            &[slug("norway_destroyer_1")],
        )
        .expect("assemble norwegian task force");
    non_belligerent_minor_state
        .move_task_force(&slug("norway_task_force"), hex_id_6x4(2, 2), 4, false)
        .expect("move norwegian task force adjacent to uk port (1, 2)");
    let before_non_belligerent_hash = non_belligerent_minor_state.compute_hash();
    assert!(
        non_belligerent_minor_state
            .disband_task_force(&slug("norway_task_force"), hex_id_6x4(1, 2))
            .is_err(),
        "non-belligerent aligned minor task force cannot disband into foreign allied port"
    );
    assert_eq!(
        non_belligerent_minor_state.compute_hash(),
        before_non_belligerent_hash
    );

    // Valid neighbor: active belligerent aligned minor Canada disbands into controller and allied ports.
    let mut active_minor_state = fresh_world_state(510);
    active_minor_state
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("usa enters war");
    active_minor_state
        .assemble_task_force(
            slug("canada_active_task_force"),
            minor_nation("canada"),
            slug("uk_theater_west"),
            hex_id_6x4(2, 2),
            &[slug("canada_destroyer_1")],
        )
        .expect("assemble active canadian task force");
    active_minor_state
        .disband_task_force(&slug("canada_active_task_force"), hex_id_6x4(1, 2))
        .expect("active belligerent canadian task force disbands into controller UK port");
    active_minor_state
        .assemble_task_force(
            slug("canada_allied_task_force"),
            minor_nation("canada"),
            slug("uk_theater_west"),
            hex_id_6x4(2, 2),
            &[slug("canada_destroyer_1")],
        )
        .expect("reassemble active canadian task force");
    active_minor_state
        .move_task_force(
            &slug("canada_allied_task_force"),
            hex_id_6x4(2, 0),
            4,
            false,
        )
        .expect("move active canadian task force adjacent to usa port (1, 0)");
    active_minor_state
        .disband_task_force(&slug("canada_allied_task_force"), hex_id_6x4(1, 0))
        .expect("active belligerent canadian task force disbands into foreign allied USA port");
    active_minor_state
        .verify_cinv6()
        .expect("CINV-6 holds after active allied minor disband");
}
