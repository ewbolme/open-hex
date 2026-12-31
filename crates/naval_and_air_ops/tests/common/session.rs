//! Drives actions through a real `FowSession`, following the `action_seq` rule of design
//! section 2.2.3.

use std::fmt::Debug;

use fog_of_war::{
    CompositeActionValidator, FowError, FowErrorCode, FowSession, ValidationErrorCode,
};
use naval_and_air_ops::{
    NavalAirActionValidator, NavalAirError, NavalAirErrorCode, NavalAirOutcome,
    execute_naval_air_action,
};
use sim_core::{NavalAirAction, TurnAction, WorldState};

/// One rejection case: its label, a change to the starting world, the action, and the code the
/// validator must return.
pub type RejectionCase = (
    &'static str,
    fn(&mut WorldState),
    NavalAirAction,
    ValidationErrorCode,
);

/// Leaves the starting world of a rejection case unchanged.
pub fn unchanged(_world: &mut WorldState) {}

/// Mounts the validator under test the way `turn_engine` will.
fn validator() -> CompositeActionValidator {
    CompositeActionValidator::new().with_naval_air(NavalAirActionValidator)
}

/// Runs an accepted action through `session` and returns its unfiltered outcome.
pub fn run_in_session(session: &mut FowSession, action: &NavalAirAction) -> NavalAirOutcome {
    let mut unfiltered = NavalAirOutcome::default();
    let turn_action = TurnAction::NavalAir {
        action: action.clone(),
    };
    session
        .execute_action(&validator(), &turn_action, |world| {
            let overflow = FowError {
                code: FowErrorCode::IntegerOverflow,
                message: "action_seq is exhausted",
            };
            if world.turn_meta().action_seq == u64::MAX {
                return Err(overflow);
            }
            unfiltered = execute_naval_air_action(world, action)?;
            world.advance_action_seq().map_err(|_| overflow)?;
            Ok((unfiltered.events.clone(), unfiltered.combat_reports.clone()))
        })
        .expect("a validated action executes");
    session
        .world()
        .verify_cinv6()
        .expect("ships and units are conserved (INV-4)");
    unfiltered
}

/// Runs one accepted action and returns the resulting world with the unfiltered outcome.
pub fn execute(world: &WorldState, action: &NavalAirAction) -> (WorldState, NavalAirOutcome) {
    let mut session = FowSession::new(world.clone());
    let outcome = run_in_session(&mut session, action);
    (session.world().clone(), outcome)
}

/// Returns the validator's verdict on `action` for the active power.
pub fn validate(world: &WorldState, action: &NavalAirAction) -> Result<(), ValidationErrorCode> {
    let turn_action = TurnAction::NavalAir {
        action: action.clone(),
    };
    FowSession::new(world.clone())
        .validate_action(&validator(), &turn_action)
        .map_err(|error| error.code())
}

/// Checks that a call fails its precondition and leaves the world unchanged (INV-3).
pub fn assert_precondition_failure<T: Debug>(
    label: &str,
    mut world: WorldState,
    call: impl FnOnce(&mut WorldState) -> Result<T, NavalAirError>,
) {
    let hash_before = world.compute_hash();
    let error = call(&mut world).expect_err(label);
    assert_eq!(error.code, NavalAirErrorCode::PreconditionFailed, "{label}");
    assert_eq!(world.compute_hash(), hash_before, "{label}");
}

/// Checks that each case is rejected by the validator with its code, and by a direct call without
/// any mutation (INV-3).
pub fn assert_rejected(starting_world: &WorldState, cases: Vec<RejectionCase>) {
    for (label, prepare, action, expected_code) in cases {
        let mut world = starting_world.clone();
        prepare(&mut world);
        assert_eq!(validate(&world, &action), Err(expected_code), "{label}");
        assert_precondition_failure(label, world, |world| {
            execute_naval_air_action(world, &action)
        });
    }
}
