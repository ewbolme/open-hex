//! Crate-internal unit tests verifying `TurnEngine::run_write_fenced` latches `SessionPoisoned`
//! on post-write `PreconditionFailed` errors mapped to `FowErrorCode::SimCoreError` (`G-7`,
//! `INV-3`).

use campaign_and_events::{CampaignError, CampaignErrorCode};
use fog_of_war::{FowError, FowErrorCode, SimulationEngine, ValidationErrorCode};
use ground_and_supply::{GroundError, GroundErrorCode};
use sim_core::{GroundAction, TurnAction};

use super::attack_and_reconciliation::compact_unit_test_world;
use crate::{TurnEngine, TurnEngineErrorCode};

/// Verifies `TurnEngine::run_write_fenced` preserves unpoisoned state on `Ok` and latches
/// `SessionPoisoned` on post-write `PreconditionFailed` faults from `ground_and_supply`
/// (`apply_action`) and `campaign_and_events` (`end_turn` Step 1) (`G-7`, `INV-3`).
#[test]
fn run_write_fenced_latches_poison_on_post_write_precondition_errors() {
    let ground_precondition = FowError::from(GroundError::new(
        GroundErrorCode::PreconditionFailed,
        "simulated post-write ground precondition fault",
    ));
    let campaign_precondition = FowError::from(CampaignError::new(
        CampaignErrorCode::PreconditionFailed,
        "simulated post-write step 1 campaign precondition fault",
    ));

    let fault_cases = [
        ("apply_action_ground_precondition", ground_precondition),
        (
            "end_turn_step_1_campaign_precondition",
            campaign_precondition,
        ),
    ];

    for (case_label, injected_error) in fault_cases {
        let mut engine = TurnEngine::from_world_unmodified(compact_unit_test_world(704));
        assert_eq!(
            engine
                .run_write_fenced::<()>(Ok(()))
                .expect("Ok outcome must pass through"),
            ()
        );
        assert!(!engine.is_poisoned(), "{case_label}: Ok must not poison");

        let returned = engine
            .run_write_fenced::<()>(Err(injected_error))
            .expect_err(case_label);
        assert_eq!(returned.code, FowErrorCode::SimCoreError, "{case_label}");
        assert!(engine.is_poisoned(), "{case_label}: must latch poisoned");
        assert_eq!(
            engine.world().expect_err(case_label).code,
            TurnEngineErrorCode::SessionPoisoned
        );
        assert_eq!(
            engine.victory_points().expect_err(case_label).code,
            TurnEngineErrorCode::SessionPoisoned
        );
        let probe = TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: "uk_attacker".parse().expect("valid unit id"),
            },
        };
        assert_eq!(
            engine.validate_action(&probe).expect_err(case_label).code(),
            ValidationErrorCode::RuleViolation
        );
        assert_eq!(
            engine.end_turn().expect_err(case_label).code,
            FowErrorCode::SimCoreError
        );
    }
}
