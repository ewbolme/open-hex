//! The order of a task force that has a duty: the convoy mission, or a leg of the way to it.

use fog_of_war::DetailedTaskForceView;
use sim_core::{ConvoyRouteId, HexId, StaticScenario};
use tactical_executor::{MAX_STRATEGIC_RADIUS_HEXES, NavalObjective};

use crate::situation::hex_map::HexMap;
use crate::situation::routes::RouteField;
use crate::situation::sea_routes::sea_zone_of;

use super::convoy_duties::ConvoyDuty;

/// Leg of a task force that needs several turns for it.
///
/// For a goal beyond the movement of the task force the executor searches at most
/// `tactical_executor::MAX_STRATEGIC_SEARCH_NODES` hexes around the goal. In open water that covers
/// every hex within 12 of the goal and not all at 13, so a farther goal could leave the task force
/// without guidance around a coast.
const GUIDED_LEG_DISTANCE: u32 = 12;
/// Longest way on which the executor surely finds the convoy route in one turn: its search of
/// `tactical_executor::MAX_FORWARD_ASTAR_NODES` hexes covers every hex within 25 in open water.
const LONGEST_APPROACH_DISTANCE: u32 = 25;

/// Orders `task_force` to its `duty`. `routes` are the sea routes to the convoy route.
///
/// The task force gets the convoy mission when it can take it up this turn. Otherwise it sails along
/// its traced route, because the executor approaches a convoy route in a straight line and could stop
/// at a coast. Returns `None` when no sea route exists.
pub(super) fn order_to_duty(
    scenario: &StaticScenario,
    map: &HexMap<'_>,
    routes: &RouteField,
    task_force: &DetailedTaskForceView,
    duty: &ConvoyDuty<'_>,
) -> Option<NavalObjective> {
    let task_force_id = task_force.task_force_id.clone();
    let sea_hex = map.grid().id(task_force.sea_hex)?;
    let steps = routes.steps_from(sea_hex)?;
    let is_on_route = steps == 0;
    let movement = u32::from(task_force.movement_points_remaining);
    let arrives_this_turn = steps <= movement.min(LONGEST_APPROACH_DISTANCE)
        && is_beside_route(scenario, sea_hex, duty.route_id);
    if is_on_route || arrives_this_turn {
        return Some(NavalObjective::ConvoyMission {
            task_force_id,
            route_id: duty.route_id.clone(),
            mission: duty.mission,
        });
    }
    let leg_distance = movement.clamp(GUIDED_LEG_DISTANCE, u32::from(MAX_STRATEGIC_RADIUS_HEXES));
    let leg_end = routes.point_ahead(sea_hex, leg_distance)?;
    Some(NavalObjective::PatrolOrMove {
        task_force_id,
        target_hex: map.coord(leg_end),
    })
}

/// Tells whether the sea zone of `sea_hex` borders a zone of the convoy route. The executor refuses
/// a convoy mission to a task force that is neither in such a zone nor in one of the route.
fn is_beside_route(scenario: &StaticScenario, sea_hex: HexId, route_id: &ConvoyRouteId) -> bool {
    let route_zones = scenario.convoy_route_sea_zones(route_id).unwrap_or(&[]);
    sea_zone_of(scenario, sea_hex).is_some_and(|zone| {
        let mut route_zones = route_zones.iter();
        route_zones.any(|route_zone| scenario.are_sea_zones_adjacent(zone, route_zone))
    })
}
