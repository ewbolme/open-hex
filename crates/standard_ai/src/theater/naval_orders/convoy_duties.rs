//! The convoy duties of a power at war: which routes it escorts and which it raids.

use std::collections::BTreeSet;

use sim_core::{ConvoyMissionKind, ConvoyRouteDef, ConvoyRouteId, HexCoord, hex_distance};

use crate::planner_input::PlannerInput;
use crate::situation::PowerSituation;
use crate::situation::convoy_status::is_active;
use crate::situation::unit_classes::ShipClass;
use crate::situation::war_status::major_nation;
use crate::tuning::CONVOY_RAID_REACH_DISTANCE;

/// One route that needs a task force of the power.
pub(super) struct ConvoyDuty<'a> {
    /// The convoy route.
    pub(super) route_id: &'a ConvoyRouteId,
    /// What the task force does there.
    pub(super) mission: ConvoyMissionKind,
    /// Class of ship that is suitable for it.
    pub(super) ship_class: ShipClass,
}

/// Lists the duties of the power of `input` in route identifier order.
pub(super) fn convoy_duties<'a>(
    input: &PlannerInput<'a>,
    situation: &PowerSituation<'_>,
) -> Vec<ConvoyDuty<'a>> {
    let fleet_positions = fleet_positions(situation);
    let active_routes = input
        .scenario
        .convoy_routes()
        .iter()
        .filter(|(_, route)| is_active(input.view, &situation.map, route));
    active_routes
        .filter_map(|(route_id, route)| {
            let power = input.major_power_id;
            let (mission, ship_class) = if route.sender == *power || route.receiver == *power {
                (ConvoyMissionKind::Escort, ShipClass::Escort)
            } else if is_hostile(situation, route)
                && is_in_raid_reach(situation, route, &fleet_positions)
            {
                (ConvoyMissionKind::Raid, ShipClass::Raider)
            } else {
                return None;
            };
            Some(ConvoyDuty {
                route_id,
                mission,
                ship_class,
            })
        })
        .collect()
}

/// Collects the ports where the power holds ships and the positions of its task forces.
fn fleet_positions(situation: &PowerSituation<'_>) -> BTreeSet<HexCoord> {
    let forces = situation.theaters.iter().map(|theater| &theater.forces);
    forces
        .flat_map(|forces| {
            let ports = forces.port_ships.iter().map(|ship| ship.port_hex);
            let sea_hexes = forces.task_forces.iter().map(|fleet| fleet.sea_hex);
            ports.chain(sea_hexes)
        })
        .collect()
}

/// Tells whether the power may raid `route` because one of its ends is an enemy.
fn is_hostile(situation: &PowerSituation<'_>, route: &ConvoyRouteDef) -> bool {
    let mut ends = [&route.sender, &route.receiver].into_iter();
    ends.any(|end| situation.war.may_attack(&major_nation(end)))
}

/// Tells whether a sea zone of `route` has a hex within the raid reach of a fleet position.
fn is_in_raid_reach(
    situation: &PowerSituation<'_>,
    route: &ConvoyRouteDef,
    fleet_positions: &BTreeSet<HexCoord>,
) -> bool {
    let zones = route.sea_zone_path.iter();
    let mut route_hexes = zones.flat_map(|zone| situation.convoy_sea_routes.hexes_of_zone(zone));
    route_hexes.any(|&hex| {
        let route_hex = situation.map.coord(hex);
        fleet_positions
            .iter()
            .any(|&position| hex_distance(position, route_hex) <= CONVOY_RAID_REACH_DISTANCE)
    })
}
