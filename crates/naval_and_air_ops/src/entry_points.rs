//! Red-phase stubs of the engine entry points.

use sim_core::{HexId, MajorPowerId, NationId, NavalAirAction, PlayableSide, WorldState};

use crate::error::NavalAirError;
use crate::types::NavalAirOutcome;

/// Executes one naval or air action for the active power; never advances `action_seq`.
///
/// # Errors
///
/// Returns `PreconditionFailed` without mutation when the action breaks a non-hidden rule.
#[expect(clippy::todo, reason = "red-phase stub")]
pub fn execute_naval_air_action(
    _world: &mut WorldState,
    _action: &NavalAirAction,
) -> Result<NavalAirOutcome, NavalAirError> {
    todo!("red-phase stub: execute_naval_air_action")
}

/// Resolves CAS sorties and shore bombardment for the active power's attack on `target_hex`, then
/// sets or clears `combat_support`.
///
/// # Errors
///
/// Returns `PreconditionFailed` without mutation when `target_hex` is not in-bounds land, a victor
/// is declared, or the active power has capitulated.
#[expect(clippy::todo, reason = "red-phase stub")]
pub fn resolve_ground_attack_support(
    _world: &mut WorldState,
    _target_hex: HexId,
) -> Result<NavalAirOutcome, NavalAirError> {
    todo!("red-phase stub: resolve_ground_attack_support")
}

/// Sets `combat_support` to `None`; works after a victory too.
#[expect(clippy::todo, reason = "red-phase stub")]
pub fn clear_ground_attack_support(_world: &mut WorldState) {
    todo!("red-phase stub: clear_ground_attack_support")
}

/// Fights raider and escort engagements and overwrites the interdiction of every route.
///
/// # Errors
///
/// Returns `PreconditionFailed` without mutation after a victor is declared.
#[expect(clippy::todo, reason = "red-phase stub")]
pub fn resolve_convoy_operations(
    _world: &mut WorldState,
) -> Result<NavalAirOutcome, NavalAirError> {
    todo!("red-phase stub: resolve_convoy_operations")
}

/// Clears every air directive and convoy mission of `power` and the minor nations it controls.
///
/// # Errors
///
/// Returns `PreconditionFailed` without mutation when `power` does not exist.
#[expect(clippy::todo, reason = "red-phase stub")]
pub fn expire_power_missions(
    _world: &mut WorldState,
    _power: &MajorPowerId,
) -> Result<(), NavalAirError> {
    todo!("red-phase stub: expire_power_missions")
}

/// Clears `air_interdiction` on every land hex not owned by an active nation of `starting_side`.
///
/// # Errors
///
/// Returns an error only on an internal fault.
#[expect(clippy::todo, reason = "red-phase stub")]
pub fn expire_air_interdiction(
    _world: &mut WorldState,
    _starting_side: PlayableSide,
) -> Result<(), NavalAirError> {
    todo!("red-phase stub: expire_air_interdiction")
}

/// Relocates or destroys the ships and wings that may not stay at `hex` under `new_owner`.
///
/// # Errors
///
/// Returns `PreconditionFailed` without mutation when `hex` is not in-bounds land.
#[expect(clippy::todo, reason = "red-phase stub")]
pub fn reconcile_captured_facility(
    _world: &mut WorldState,
    _hex: HexId,
    _new_owner: &NationId,
) -> Result<NavalAirOutcome, NavalAirError> {
    todo!("red-phase stub: reconcile_captured_facility")
}
