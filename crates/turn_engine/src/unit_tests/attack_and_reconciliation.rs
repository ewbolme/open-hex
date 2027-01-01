//! Crate-internal unit tests for deliberate `AttackHex` read-only pre-checks, error-path
//! unconditional `combat_support` teardown after real CAS air combat, and
//! `reconcile_captured_facilities` (`owner.is_none()` skip and deduplicated ascending `HexId`
//! order) (`G-3`, `G-7`, `INV-4`, `INV-6`).

use fog_of_war::FowErrorCode;
use sim_core::{DomainEvent, HexCoord, NationId};

use super::fixtures::{
    build_spent_supported_attack_world, compact_unit_test_world, slug,
    support_air_combat_mutated_wings,
};
use crate::{execute_attack_hex_step, precheck_attack_hex_inputs, reconcile_captured_facilities};

/// Verifies `precheck_attack_hex_inputs` accepts valid combatants and rejects out-of-bounds
/// targets, missing attackers, and unoccupied target hexes with `FowErrorCode::SimCoreError`
/// (`G-3`, `G-7`, `INV-6`).
#[test]
fn precheck_attack_hex_inputs_validates_read_only_combatant_preconditions() {
    let world = compact_unit_test_world(701);
    let expected_target_id = world.hex_id(HexCoord::new(3, 0)).expect("target hex id");

    assert_eq!(
        precheck_attack_hex_inputs(&world, &slug("uk_attacker"), HexCoord::new(3, 0))
            .expect("valid AttackHex pre-check must succeed"),
        expected_target_id
    );

    let invalid_cases = [
        ("out_of_bounds_target", "uk_attacker", HexCoord::new(99, 99)),
        ("missing_attacker", "missing_unit", HexCoord::new(3, 0)),
        ("unoccupied_target_hex", "uk_attacker", HexCoord::new(1, 0)),
    ];
    for (case_label, attacker_slug, target_coordinate) in invalid_cases {
        let error = precheck_attack_hex_inputs(&world, &slug(attacker_slug), target_coordinate)
            .expect_err(case_label);
        assert_eq!(error.code, FowErrorCode::SimCoreError, "{case_label}");
    }
}

/// Verifies `execute_attack_hex_step` commits real CAS interception combat before
/// `execute_ground_action` fails on a spent attacker (`PreconditionFailed`) and still
/// unconditionally clears `turn_meta.combat_support` (`G-3`, `INV-6`).
#[test]
fn execute_attack_hex_step_clears_combat_support_on_post_support_ground_error() {
    let mut world = build_spent_supported_attack_world(702);
    let hash_before = world.compute_hash();

    let error = execute_attack_hex_step(&mut world, &slug("uk_attacker"), HexCoord::new(3, 0))
        .expect_err("spent attacker must fail execute_ground_action");
    assert_eq!(error.code, FowErrorCode::SimCoreError);
    assert_ne!(
        world.compute_hash(),
        hash_before,
        "resolve_ground_attack_support must commit real air combat before ground combat fails"
    );
    assert!(
        support_air_combat_mutated_wings(&world),
        "CAS interception must damage or destroy at least one participating air wing"
    );
    assert!(
        world.turn_meta().combat_support.is_none(),
        "combat_support must be unconditionally cleared even when execute_ground_action fails"
    );
}

/// Verifies `reconcile_captured_facilities` skips facility hexes whose live owner is `None`
/// cleanly without returning an error (`G-3`, `INV-4`).
#[test]
fn reconcile_captured_facilities_skips_unowned_hex_without_error() {
    let mut world = compact_unit_test_world(703);
    let uk = NationId::Major { id: slug("uk") };
    let germany = NationId::Major {
        id: slug("germany"),
    };
    let hex_3_0 = world.hex_id(HexCoord::new(3, 0)).expect("(3, 0)");

    world
        .set_hex_owner(hex_3_0, None)
        .expect("clear owner on (3, 0)");
    let unowned_events = vec![DomainEvent::HexCaptured {
        hex: HexCoord::new(3, 0),
        old_owner: Some(germany),
        new_owner: uk,
        has_port: false,
        has_airfield: true,
    }];
    let skipped = reconcile_captured_facilities(&mut world, &unowned_events)
        .expect("owner.is_none() facility hex must skip without error");
    assert!(skipped.is_empty());
}

/// Verifies `reconcile_captured_facilities` deduplicates repeated `HexCaptured` events and
/// reconciles captured facilities in strictly ascending `HexId` order (`G-3`, `INV-4`).
#[test]
fn reconcile_captured_facilities_deduplicates_in_ascending_hex_id_order() {
    let mut world = compact_unit_test_world(704);
    let uk = NationId::Major { id: slug("uk") };
    let germany = NationId::Major {
        id: slug("germany"),
    };
    let hex_3_0 = world.hex_id(HexCoord::new(3, 0)).expect("(3, 0)");
    let hex_4_1 = world.hex_id(HexCoord::new(4, 1)).expect("(4, 1)");
    world
        .set_hex_owner(hex_3_0, Some(uk.clone()))
        .expect("UK owns (3, 0)");
    world
        .set_hex_owner(hex_4_1, Some(uk.clone()))
        .expect("UK owns (4, 1)");

    let events = vec![
        DomainEvent::HexCaptured {
            hex: HexCoord::new(4, 1),
            old_owner: Some(germany.clone()),
            new_owner: uk.clone(),
            has_port: false,
            has_airfield: true,
        },
        DomainEvent::HexCaptured {
            hex: HexCoord::new(3, 0),
            old_owner: Some(germany.clone()),
            new_owner: uk.clone(),
            has_port: false,
            has_airfield: true,
        },
        DomainEvent::HexCaptured {
            hex: HexCoord::new(4, 1),
            old_owner: Some(germany),
            new_owner: uk,
            has_port: false,
            has_airfield: true,
        },
    ];
    let reconciled =
        reconcile_captured_facilities(&mut world, &events).expect("reconcile captured airfields");
    let reconciled_hexes: Vec<HexCoord> = reconciled
        .iter()
        .filter_map(|annotated| match annotated.event {
            DomainEvent::FacilityReconciled { hex, .. } => Some(hex),
            _ => None,
        })
        .collect();
    assert_eq!(
        reconciled_hexes,
        vec![HexCoord::new(3, 0), HexCoord::new(4, 1)],
        "captured facilities must reconcile once each in ascending HexId order"
    );
}
