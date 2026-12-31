//! Rules of convoy missions and the test for an active route.

use fog_of_war::ValidationErrorCode;
use sim_core::{
    ActiveConvoyMissionKind, ConvoyMissionKind, ConvoyRouteDef, ConvoyRouteId, HexId, NationId,
    TaskForceId,
};

use super::naval::ship_stats;
use super::{RuleBreach, RuleResult, acting_task_force, on_map, require_fuel};
use crate::diplomacy::{is_friendly, is_hostile};
use crate::facts::RuleFacts;
use crate::fuel::task_force_attack_fuel;

/// Whether a convoy route currently ships goods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RouteState {
    /// Sender and receiver are friendly and both ports are in friendly hands.
    Active,
    /// Sender and receiver are not distinct powers that are friendly to each other.
    PowersNotFriendly,
    /// A port is not held by a nation friendly to its end of the route.
    PortLost,
}

/// Names a major power as a nation.
fn major(power: &sim_core::MajorPowerId) -> NationId {
    NationId::Major { id: power.clone() }
}

/// Classifies a route exactly as `economy_and_production` decides whether to ship goods.
pub(crate) fn route_state(facts: &impl RuleFacts, route: &ConvoyRouteDef) -> RouteState {
    let are_friendly_powers = route.sender != route.receiver
        && is_friendly(facts, &route.sender, &major(&route.receiver));
    if !are_friendly_powers {
        return RouteState::PowersNotFriendly;
    }
    let is_port_held = |port_coordinate, power| {
        facts
            .scenario()
            .hex_id(port_coordinate)
            .ok()
            .and_then(|port| facts.hex_owner(port))
            .is_some_and(|owner| is_friendly(facts, power, &owner))
    };
    if is_port_held(route.origin_port, &route.sender)
        && is_port_held(route.dest_port, &route.receiver)
    {
        RouteState::Active
    } else {
        RouteState::PortLost
    }
}

/// Returns `true` when the sea zone of `sea_hex` is one of the route's zones.
pub(crate) fn is_on_route(
    facts: &impl RuleFacts,
    route_id: &ConvoyRouteId,
    sea_hex: HexId,
) -> RuleResult<bool> {
    let scenario = facts.scenario();
    let Some(sea_zone_slot) = scenario.static_hex(sea_hex)?.sea_zone else {
        return Ok(false);
    };
    let sea_zone = scenario.sea_zone_for_slot(sea_zone_slot)?;
    Ok(scenario
        .convoy_route_sea_zones(route_id)?
        .contains(sea_zone))
}

/// Returns `true` when `power` may raid the route: its sender or receiver is hostile.
pub(crate) fn may_raid(
    facts: &impl RuleFacts,
    power: &sim_core::MajorPowerId,
    route: &ConvoyRouteDef,
) -> bool {
    is_hostile(facts, power, &major(&route.sender))
        || is_hostile(facts, power, &major(&route.receiver))
}

/// Returns `true` when `power` may escort the route: its sender is friendly.
pub(crate) fn may_escort(
    facts: &impl RuleFacts,
    power: &sim_core::MajorPowerId,
    route: &ConvoyRouteDef,
) -> bool {
    is_friendly(facts, power, &major(&route.sender))
}

/// Requires a route that currently ships goods.
fn require_active_route(facts: &impl RuleFacts, route: &ConvoyRouteDef) -> RuleResult {
    match route_state(facts, route) {
        RouteState::Active => Ok(()),
        RouteState::PowersNotFriendly => Err(RuleBreach::new(
            ValidationErrorCode::BelligerentRequired,
            "the powers of the route are not friendly to each other",
        )),
        RouteState::PortLost => Err(RuleBreach::new(
            ValidationErrorCode::InvalidTarget,
            "the convoy route is not active",
        )),
    }
}

/// Requires the active power to be at war with the route for a raid, or friendly to its sender
/// for an escort.
fn require_permitted_mission(
    facts: &impl RuleFacts,
    route: &ConvoyRouteDef,
    mission: ActiveConvoyMissionKind,
) -> RuleResult {
    let is_permitted = match mission {
        ActiveConvoyMissionKind::Raid => may_raid(facts, facts.active_power(), route),
        ActiveConvoyMissionKind::Escort => may_escort(facts, facts.active_power(), route),
    };
    if is_permitted {
        Ok(())
    } else {
        Err(RuleBreach::new(
            ValidationErrorCode::BelligerentRequired,
            "the mission does not match the active power's relations with the route",
        ))
    }
}

/// Checks `SetConvoyMission`: the route exists; clearing needs nothing more and may be ordered to
/// a spent Task Force. A raid or escort needs an unspent Task Force in a sea zone of an active
/// route, the matching relations with the route's powers, and fuel.
pub(super) fn check_convoy_mission(
    facts: &impl RuleFacts,
    task_force_id: &TaskForceId,
    route_id: &ConvoyRouteId,
    mission: ConvoyMissionKind,
) -> RuleResult {
    let active_mission = match mission {
        ConvoyMissionKind::Clear => None,
        ConvoyMissionKind::Raid => Some(ActiveConvoyMissionKind::Raid),
        ConvoyMissionKind::Escort => Some(ActiveConvoyMissionKind::Escort),
    };
    let task_force = acting_task_force(facts, task_force_id, active_mission.is_some())?;
    let route = facts
        .scenario()
        .convoy_routes()
        .get(route_id)
        .ok_or(RuleBreach::new(
            ValidationErrorCode::InvalidTarget,
            "the convoy route does not exist",
        ))?;
    let Some(active_mission) = active_mission else {
        return Ok(());
    };
    require_active_route(facts, route)?;
    let sea_hex = on_map(facts, task_force.sea_hex)?;
    if facts.scenario().static_hex(sea_hex)?.sea_zone.is_none() {
        return Err(RuleBreach::new(
            ValidationErrorCode::InvalidTerrain,
            "the task force is not in a sea zone",
        ));
    }
    if !is_on_route(facts, route_id, sea_hex)? {
        return Err(RuleBreach::new(
            ValidationErrorCode::InvalidTarget,
            "the task force is not in a sea zone of the route",
        ));
    }
    require_permitted_mission(facts, route, active_mission)?;
    let stats = ship_stats(facts, &task_force.ships)?;
    require_fuel(facts, task_force_attack_fuel(&stats))
}
