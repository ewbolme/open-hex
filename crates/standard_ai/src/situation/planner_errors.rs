//! The errors that a planner returns to its caller.

use sim_core::{CommandNodeId, MajorPowerId};

use crate::error::{StandardAiError, StandardAiErrorCode};
use crate::failure::failure;

/// Reports that a caller asked for a plan of a power whose turn it is not.
pub(crate) fn not_active_power(
    planned_power: &MajorPowerId,
    active_power: &MajorPowerId,
) -> StandardAiError {
    failure(
        StandardAiErrorCode::NotActivePower,
        format!("cannot plan for {planned_power}: the active power of the view is {active_power}"),
    )
}

/// Reports that a directive names a command node that is no theatre of the power.
pub(crate) fn unknown_theater(command_node_id: &CommandNodeId) -> StandardAiError {
    failure(
        StandardAiErrorCode::UnknownTheater,
        format!("{command_node_id} is not a theatre of the active power"),
    )
}

/// Reports that the calculation of `quantity` left the range of its number type.
pub(crate) fn integer_overflow(quantity: &str) -> StandardAiError {
    failure(
        StandardAiErrorCode::IntegerOverflow,
        format!("the calculation of {quantity} overflowed"),
    )
}

/// Reports that the view names a unit type or tier that the scenario does not define.
pub(crate) fn unknown_unit_type(unit_type: &str) -> StandardAiError {
    failure(
        StandardAiErrorCode::EngineFault,
        format!("the view shows a unit of type {unit_type} that the scenario cannot resolve"),
    )
}
