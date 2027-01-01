//! Side identifiers read from the live world: the active side, its opponent and a nation's side.

use sim_core::{NationId, SideId, WorldState};

use crate::diplomacy::{opposing_side, side_id_of, side_of_nation};
use crate::error::NavalAirError;

/// Returns the identifier of the side whose power is active.
///
/// # Errors
///
/// Returns `SimCoreError` when the scenario does not define the active side.
pub(crate) fn active_side_id(world: &WorldState) -> Result<SideId, NavalAirError> {
    side_id_of(world.static_scenario(), world.active_side()).ok_or(NavalAirError::new(
        crate::NavalAirErrorCode::SimCoreError,
        "the scenario does not define the active side",
    ))
}

/// Returns the identifier of the playable side that opposes the active side.
///
/// # Errors
///
/// Returns `SimCoreError` when the scenario does not define that side.
pub(crate) fn opposing_side_id(world: &WorldState) -> Result<SideId, NavalAirError> {
    side_id_of(world.static_scenario(), opposing_side(world.active_side())).ok_or(
        NavalAirError::new(
            crate::NavalAirErrorCode::SimCoreError,
            "the scenario does not define the opposing side",
        ),
    )
}

/// Returns the side of `nation`.
///
/// # Errors
///
/// Returns `SimCoreError` when the nation is unknown.
pub(crate) fn side_id_of_nation(
    world: &WorldState,
    nation: &NationId,
) -> Result<SideId, NavalAirError> {
    side_of_nation(world, nation).ok_or(NavalAirError::new(
        crate::NavalAirErrorCode::SimCoreError,
        "a force belongs to an unknown nation",
    ))
}
