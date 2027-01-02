//! White-box tests of `MatchSession::last_clean_turn_save_bytes` (`wasm_bridge` design §2.6.1): a
//! checkpoint that is missing or belongs to an older turn, which no public call can produce.

use sim_core::StaticScenario;

use crate::unit_tests::fixtures::minimal_two_power_bundle;
use crate::{MatchProtocolErrorCode, MatchSession};

/// Starts a match, closes its first turn and opens the second.
fn session_with_an_open_second_turn() -> MatchSession {
    let scenario =
        StaticScenario::from_bundle(minimal_two_power_bundle()).expect("fixture: valid scenario");
    let mut session =
        MatchSession::new(scenario, "last-clean-turn", 1939).expect("fixture: the match starts");
    session
        .end_turn("turn-1")
        .expect("fixture: the turn closes");
    session.begin_stage2().expect("fixture: the stage opens");
    session
}

/// Asserts that the last clean turn of `session` cannot be written.
fn assert_boundary_is_refused(session: &MatchSession) {
    let error = session
        .last_clean_turn_save_bytes()
        .expect_err("there is no checkpoint of the boundary");
    assert_eq!(error.code, MatchProtocolErrorCode::InvalidBoundary);
}

/// A session without any checkpoint is refused.
#[test]
fn missing_checkpoint_is_refused() {
    let mut session = session_with_an_open_second_turn();
    session.checkpoints.clear();
    assert_boundary_is_refused(&session);
}

/// A session whose newest checkpoint is older than its last closed turn is refused.
#[test]
fn stale_checkpoint_is_refused() {
    let mut session = session_with_an_open_second_turn();
    session.checkpoints.truncate(1);
    assert_boundary_is_refused(&session);
}
