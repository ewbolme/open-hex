//! Fuel costs of Task Forces and the single checked deduction from a power's stockpile.

use ground_and_supply::{attack_fuel_cost, move_fuel_cost};
use sim_core::{EffectiveNavalStats, MajorPowerId, WorldState};

use crate::error::{NavalAirError, map_sim_error};

/// Returns the speed of the slowest ship, which is a Task Force's full movement allowance.
pub(crate) fn slowest_speed(ships: &[EffectiveNavalStats]) -> u8 {
    ships.iter().map(|ship| ship.speed_knots).min().unwrap_or(0)
}

/// Returns the fuel a Task Force burns to sail `steps` hexes.
pub(crate) fn task_force_move_fuel(ships: &[EffectiveNavalStats], steps: u8) -> i64 {
    let full_speed = slowest_speed(ships);
    ships
        .iter()
        .map(|ship| move_fuel_cost(ship.fuel_use, steps, full_speed))
        .sum()
}

/// Returns the fuel a Task Force burns in a naval attack, meeting engagement or convoy mission.
pub(crate) fn task_force_attack_fuel(ships: &[EffectiveNavalStats]) -> i64 {
    ships
        .iter()
        .map(|ship| attack_fuel_cost(ship.fuel_use))
        .sum()
}

/// Returns the fuel stockpile of `power`.
///
/// # Errors
///
/// Returns `PreconditionFailed` when the power has no stockpile.
pub(crate) fn fuel_of(world: &WorldState, power: &MajorPowerId) -> Result<i64, NavalAirError> {
    world
        .economy()
        .stockpiles
        .get(power)
        .map(|stockpile| stockpile.fuel)
        .ok_or(NavalAirError::precondition(
            "the power has no fuel stockpile",
        ))
}

/// Takes `cost` fuel from the stockpile of `power` and leaves every other field unchanged.
///
/// # Errors
///
/// Returns `PreconditionFailed` without mutation when the stockpile is missing or too small.
pub(crate) fn spend_fuel(
    world: &mut WorldState,
    power: &MajorPowerId,
    cost: i64,
) -> Result<(), NavalAirError> {
    if cost == 0 {
        return Ok(());
    }
    let mut stockpile =
        world
            .economy()
            .stockpiles
            .get(power)
            .cloned()
            .ok_or(NavalAirError::precondition(
                "the power has no fuel stockpile",
            ))?;
    let remaining_fuel = stockpile
        .fuel
        .checked_sub(cost)
        .filter(|remaining| *remaining >= 0)
        .ok_or(NavalAirError::precondition(
            "the power lacks the fuel for the action",
        ))?;
    stockpile.fuel = remaining_fuel;
    world
        .set_power_economy(power, stockpile)
        .map_err(map_sim_error)
}
