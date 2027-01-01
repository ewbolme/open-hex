//! Crate-internal unit tests driving real `TurnEngine::apply_action_with_validator` through
//! read-only `AttackHex` pre-checks (unpoisoned, zero CAS engagement) and post-write / executor
//! `PreconditionFailed` faults across `AttackHex` and all four simulation domains (`Campaign`,
//! `Ground`, `Economy`, and `NavalAir`, poisoning `TurnEngine`) (`G-3`, `G-7`, `INV-3`, `INV-6`).

use fog_of_war::{
    ApplyActionError, DomainActionValidator, FowErrorCode, SimulationEngine, ValidationError,
    ValidationView,
};
use sim_core::{
    CampaignAction, EconomyAction, GroundAction, HexCoord, NavalAirAction, SafeI64, StaticScenario,
    TurnAction, WorldState,
};

use super::fixtures::{
    build_spent_supported_attack_world, compact_unit_test_world, slug,
    support_air_combat_mutated_wings,
};
use crate::{TurnEngine, TurnEngineErrorCode};

/// Test-only pass-through [`DomainActionValidator`] that admits every action so crate-internal
/// tests can drive `TurnEngine::apply_action_with_validator`'s read-only pre-checks and
/// write-fence directly without duplicating production execution paths.
struct AcceptAllValidator;

impl DomainActionValidator for AcceptAllValidator {
    /// Unconditionally returns `Ok(())` to bypass domain pre-validation in white-box fault tests.
    fn validate(
        &self,
        _view: &ValidationView<'_>,
        _scenario: &StaticScenario,
        _action: &TurnAction,
    ) -> Result<(), ValidationError> {
        Ok(())
    }
}

/// Builds a supported compact world with a fresh `uk_attacker` (`has_acted == false`) and
/// `radius_hexes: 2` on both `uk_cas_wing` and `germany_airfield_wing_first` so both `(3, 0)` and
/// unoccupied `(1, 0)` lie inside active CAS/interception sectors.
fn build_fresh_supported_attack_world(match_seed: u64) -> WorldState {
    let base_world = build_spent_supported_attack_world(match_seed);
    let mut dynamic = base_world.to_dynamic_state();
    dynamic
        .entities
        .ground_units
        .get_mut("uk_attacker")
        .expect("uk_attacker")
        .has_acted = false;
    for wing_slug in ["uk_cas_wing", "germany_airfield_wing_first"] {
        dynamic
            .entities
            .air_wings
            .get_mut(wing_slug)
            .expect(wing_slug)
            .directive
            .as_mut()
            .expect("active air directive")
            .radius_hexes = 2;
    }
    WorldState::from_checkpoint(base_world.static_scenario().clone(), dynamic)
        .expect("fresh supported checkpoint")
}

/// Asserts that `engine` latched `SessionPoisoned` and fails closed on `world()`,
/// `victory_points()`, and `end_turn()`.
fn assert_unit_engine_poisoned(engine: &mut TurnEngine, case_label: &str) {
    assert!(
        engine.is_poisoned(),
        "{case_label}: engine must latch poisoned"
    );
    assert_eq!(
        engine.world().expect_err(case_label).code,
        TurnEngineErrorCode::SessionPoisoned,
        "{case_label}: world() must fail with SessionPoisoned"
    );
    assert_eq!(
        engine.victory_points().expect_err(case_label).code,
        TurnEngineErrorCode::SessionPoisoned,
        "{case_label}: victory_points() must fail with SessionPoisoned"
    );
    assert_eq!(
        engine.end_turn().expect_err(case_label).code,
        FowErrorCode::SimCoreError,
        "{case_label}: end_turn() must fail with SimCoreError"
    );
}

/// Verifies `AttackHex` read-only pre-checks reject out-of-bounds targets, missing attackers, and
/// unoccupied target hexes with `FowErrorCode::SimCoreError`, zero state mutation, zero CAS
/// sortie combat, and `!is_poisoned()` (`G-3`, `G-7`, `INV-3`, `INV-6`).
#[test]
fn apply_action_attack_hex_read_only_precheck_rejects_without_poisoning() {
    let cases = [
        ("out_of_bounds_target", "uk_attacker", HexCoord::new(99, 99)),
        ("missing_attacker", "missing_unit", HexCoord::new(3, 0)),
        ("unoccupied_target_hex", "uk_attacker", HexCoord::new(1, 0)),
    ];

    for (case_label, attacker_slug, target_hex) in cases {
        let mut engine = TurnEngine::from_world_unmodified(build_fresh_supported_attack_world(710));
        let hash_before = engine.state_hash();

        let error = engine
            .apply_action_with_validator(
                &AcceptAllValidator,
                &TurnAction::Ground {
                    action: GroundAction::AttackHex {
                        attacker_id: slug(attacker_slug),
                        target_hex,
                    },
                },
            )
            .expect_err(case_label);

        assert!(
            matches!(
                error,
                ApplyActionError::Engine(ref fow_error)
                    if fow_error.code == FowErrorCode::SimCoreError
            ),
            "{case_label}: expected Engine(SimCoreError), got {error:?}"
        );
        assert!(!engine.is_poisoned(), "{case_label}");
        assert_eq!(engine.state_hash(), hash_before, "{case_label}");
        assert!(
            !support_air_combat_mutated_wings(engine.session.world()),
            "{case_label}: read-only pre-check must reject before CAS air combat runs"
        );
    }
}

/// Verifies `AttackHex` failing in `execute_ground_action` after `resolve_ground_attack_support`
/// commits real air combat clears `combat_support`, returns `FowErrorCode::SimCoreError`, and
/// latches `SessionPoisoned` (`G-3`, `G-7`, `INV-3`, `INV-6`).
#[test]
fn apply_action_attack_hex_post_support_fault_clears_support_and_poisons_session() {
    let mut engine = TurnEngine::from_world_unmodified(build_spent_supported_attack_world(711));
    let hash_before = engine.state_hash();

    let error = engine
        .apply_action_with_validator(
            &AcceptAllValidator,
            &TurnAction::Ground {
                action: GroundAction::AttackHex {
                    attacker_id: slug("uk_attacker"),
                    target_hex: HexCoord::new(3, 0),
                },
            },
        )
        .expect_err("spent attacker must fail execute_ground_action after support commits");

    assert!(matches!(
        error,
        ApplyActionError::Engine(ref fow_error) if fow_error.code == FowErrorCode::SimCoreError
    ));
    assert_ne!(
        engine.session.world().compute_hash(),
        hash_before,
        "resolve_ground_attack_support must commit real air combat before ground combat fails"
    );
    assert!(
        support_air_combat_mutated_wings(engine.session.world()),
        "CAS interception must damage or destroy at least one participating air wing"
    );
    assert!(
        engine.session.world().turn_meta().combat_support.is_none(),
        "combat_support must be unconditionally cleared on post-support AttackHex error"
    );
    assert_unit_engine_poisoned(&mut engine, "attack_hex_post_support_fault");
}

/// Verifies `apply_action_with_validator` latches `SessionPoisoned` when any of the four domain
/// executors (`Campaign`, `Ground`, `Economy`, or `NavalAir`) returns `PreconditionFailed`
/// (`G-7`, `INV-3`).
#[test]
fn apply_action_precondition_faults_across_all_four_domains_latch_poisoned() {
    let base_world = compact_unit_test_world(712);
    let mut spent_dynamic = base_world.to_dynamic_state();
    spent_dynamic
        .entities
        .ground_units
        .get_mut("uk_attacker")
        .expect("uk_attacker")
        .has_acted = true;
    let spent_world =
        WorldState::from_checkpoint(base_world.static_scenario().clone(), spent_dynamic)
            .expect("spent checkpoint");

    let cases = [
        (
            "campaign_respond_decision_missing_event",
            base_world.clone(),
            false,
            TurnAction::Campaign {
                action: CampaignAction::RespondDecision {
                    event_id: slug("nonexistent_decision_event"),
                    option_id: slug("missing_option"),
                },
            },
        ),
        (
            "ground_entrench_spent_unit",
            spent_world,
            false,
            TurnAction::Ground {
                action: GroundAction::EntrenchUnit {
                    unit_id: slug("uk_attacker"),
                },
            },
        ),
        (
            "economy_invest_unknown_track",
            base_world.clone(),
            true,
            TurnAction::Economy {
                action: EconomyAction::InvestResearch {
                    tech_track_id: slug("nonexistent_track"),
                    ic_spend: SafeI64::new(10).expect("valid safe integer"),
                },
            },
        ),
        (
            "naval_air_rebase_missing_wing",
            base_world,
            false,
            TurnAction::NavalAir {
                action: NavalAirAction::RebaseAirWing {
                    air_wing_id: slug("missing_air_wing"),
                    target_airfield_hex: HexCoord::new(0, 0),
                },
            },
        ),
    ];

    for (case_label, world, use_stage2, action) in cases {
        let mut engine = TurnEngine::from_world_unmodified(world);
        if use_stage2 {
            engine.begin_stage2().expect("enter Stage 2");
        }
        let error = engine
            .apply_action_with_validator(&AcceptAllValidator, &action)
            .expect_err(case_label);
        assert!(
            matches!(
                error,
                ApplyActionError::Engine(ref fow_error)
                    if fow_error.code == FowErrorCode::SimCoreError
            ),
            "{case_label}: expected Engine(SimCoreError), got {error:?}"
        );
        assert_unit_engine_poisoned(&mut engine, case_label);
    }
}
