//! Crate-internal unit tests for deliberate `AttackHex` read-only pre-checks, error-path
//! unconditional `combat_support` teardown after real CAS air combat, and
//! `reconcile_captured_facilities` (`owner.is_none()` skip and deduplicated ascending `HexId`
//! order) (`G-3`, `G-7`, `INV-4`, `INV-6`).

use fog_of_war::{AnnotatedDomainEvent, FowError, FowErrorCode, RawCombatReport};
use sim_core::{DomainEvent, HexCoord, NationId, UnitId, WorldState};

use super::fixtures::{
    build_spent_supported_attack_world, compact_unit_test_world, slug,
    support_air_combat_mutated_wings,
};
use crate::{execute_attack_hex_fenced, precheck_attack_hex_inputs, reconcile_captured_facilities};

/// Local test helper delegating to `execute_attack_hex_fenced` and discarding its poison flag.
fn execute_attack_hex_step(
    world: &mut WorldState,
    attacker_id: &UnitId,
    target_hex: HexCoord,
) -> Result<(Vec<AnnotatedDomainEvent>, Vec<RawCombatReport>), FowError> {
    execute_attack_hex_fenced(world, attacker_id, target_hex).map_err(|(error, _)| error)
}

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

/// Verifies `reconcile_captured_facilities` rejects an out-of-bounds `HexCaptured` coordinate
/// with `FowErrorCode::SimCoreError` instead of silently skipping it (`G-3`, `G-7`, `INV-4`).
#[test]
fn reconcile_captured_facilities_rejects_out_of_bounds_hex_captured() {
    let mut world = compact_unit_test_world(705);
    let capturing_nation = NationId::Major { id: slug("uk") };
    let previous_owner = NationId::Major {
        id: slug("germany"),
    };
    let out_of_bounds_events = vec![DomainEvent::HexCaptured {
        hex: HexCoord::new(99, 99),
        old_owner: Some(previous_owner),
        new_owner: capturing_nation,
        has_port: false,
        has_airfield: true,
    }];

    let reconciliation_error = reconcile_captured_facilities(&mut world, &out_of_bounds_events)
        .expect_err("out-of-bounds HexCaptured must fail with SimCoreError");
    assert_eq!(reconciliation_error.code, FowErrorCode::SimCoreError);
}

/// Verifies `execute_attack_hex_fenced` clears stale `combat_support` without latching poison
/// when `resolve_ground_attack_support` fails with `PreconditionFailed` (`G-3`, `G-7`, `INV-3`,
/// `INV-6`).
#[test]
fn execute_attack_hex_fenced_clears_support_without_poison_on_support_precondition_failed() {
    use std::collections::BTreeSet;

    use sim_core::{CombatSupportInput, PlayableSide};

    use crate::execute_attack_hex_fenced;

    let mut world = compact_unit_test_world(706);
    let target_hex = HexCoord::new(3, 0);
    let target_hex_id = world.hex_id(target_hex).expect("target hex id");
    world
        .set_combat_support(CombatSupportInput {
            target_hex: target_hex_id,
            attacker_side: PlayableSide::Allies,
            cas_attack_bonus_bps: 500,
            cas_defense_penalty_bps: 250,
            shore_bombardment_attack_bonus_bps: 0,
            shore_bombardment_defense_penalty_bps: 0,
            supporting_air_wings: BTreeSet::new(),
            supporting_task_forces: BTreeSet::new(),
        })
        .expect("seed stale combat_support");
    world
        .set_victor(PlayableSide::Allies)
        .expect("declare victor to trigger support PreconditionFailed");
    assert!(
        world.turn_meta().combat_support.is_some(),
        "stale combat_support must remain present before execute_attack_hex_fenced"
    );

    let (fow_error, should_poison) =
        execute_attack_hex_fenced(&mut world, &slug("uk_attacker"), target_hex)
            .expect_err("support PreconditionFailed must fail execute_attack_hex_fenced");
    assert_eq!(fow_error.code, FowErrorCode::SimCoreError);
    assert!(
        !should_poison,
        "support PreconditionFailed must not latch session poison"
    );
    assert!(
        world.turn_meta().combat_support.is_none(),
        "stale combat_support must be cleared on support PreconditionFailed"
    );
}
