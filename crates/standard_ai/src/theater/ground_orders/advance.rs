//! Advance of a theatre that has nothing to capture in reach.

use sim_core::HexId;

use crate::situation::PowerSituation;
use crate::situation::routes::ANY_LENGTH;
use crate::situation::theaters::LandUnit;
use crate::tuning::ADVANCE_STEP_DISTANCE;

use super::objective_list::{GroundTask, ObjectiveList};

/// Sends each unit to a point ahead on its own route to the shared target. A unit without a route,
/// and every unit when there is no target, holds where it stands.
pub(super) fn advance_to_target(
    situation: &PowerSituation<'_>,
    shared_target: Option<HexId>,
    free_units: &[LandUnit<'_>],
    objectives: &mut ObjectiveList,
) {
    // One search from the target gives the routes of all units.
    let routes = situation.land_routes(shared_target, ANY_LENGTH);
    for unit in free_units {
        let coord = situation.map.coord(unit.hex);
        let task = match routes.point_ahead(unit.hex, ADVANCE_STEP_DISTANCE) {
            Some(point) => GroundTask::March {
                point: situation.map.coord(point),
            },
            None => GroundTask::Hold { hex: coord },
        };
        objectives.assign(unit, coord, task);
    }
}
