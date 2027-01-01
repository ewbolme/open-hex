//! The between-turn convoy step: raiders fight escorts on every active route, and the survivors
//! set the route's interdiction (design section 2.8).

use sim_core::{
    ActiveAirDirectiveKind, ActiveConvoyMissionKind, AirWingId, ConvoyRouteDef, ConvoyRouteId,
    HexId, MajorPowerId, NationId, TaskForceId, WorldState,
};

use crate::diplomacy::{controlling_power, is_active_nation};
use crate::error::{NavalAirError, map_sim_error};
use crate::exchange::{DrawContext, FULL_BPS};
use crate::facts_world::WorldFacts;
use crate::fleet::{Squadron, muster};
use crate::rules::{RouteState, is_on_route, may_escort, may_raid, route_state};
use crate::sea_battle::{PlannedSeaBattle, SeaBattleSetting, commit_sea_battle, plan_sea_battle};
use crate::sides::side_id_of_nation;
use crate::types::NavalAirOutcome;
use crate::weather::is_storm_at;
use crate::{
    CONVOY_INTERDICTION_BPS_PER_POINT, MAX_CONVOY_INTERDICTION_BPS, PHASE_CONVOY_OPERATIONS,
};

/// The forces that count on one active route.
#[derive(Debug, Clone, Default)]
struct RouteForces {
    /// Raiding Task Forces in identifier order.
    raiders: Vec<TaskForceId>,
    /// Escorting Task Forces in identifier order.
    escorts: Vec<TaskForceId>,
    /// Patrol wings of powers that may raid the route.
    raiding_wings: Vec<AirWingId>,
    /// Patrol wings of powers that may escort the route.
    escorting_wings: Vec<AirWingId>,
}

/// Returns the power that controls an active nation, or `None` for a force that is skipped.
fn active_controller(world: &WorldState, owner: &NationId) -> Option<MajorPowerId> {
    if is_active_nation(world, owner) {
        controlling_power(world, owner)
    } else {
        None
    }
}

/// Collects the Task Forces and patrol wings that still meet the rules of their mission on
/// `route`.
///
/// # Errors
///
/// Returns `SimCoreError` when a scenario lookup fails.
fn route_forces(
    facts: &WorldFacts<'_>,
    world: &WorldState,
    route_id: &ConvoyRouteId,
    route: &ConvoyRouteDef,
) -> Result<RouteForces, NavalAirError> {
    let mut forces = RouteForces::default();
    for (task_force_id, task_force) in &world.entities().task_forces {
        let Some(assignment) = &task_force.convoy_mission else {
            continue;
        };
        let Some(power) = active_controller(world, &task_force.owner_nation) else {
            continue;
        };
        let is_in_place =
            &assignment.route_id == route_id && lies_on_route(facts, route_id, task_force.sea_hex)?;
        match assignment.mission {
            ActiveConvoyMissionKind::Raid if is_in_place && may_raid(facts, &power, route) => {
                forces.raiders.push(task_force_id.clone());
            }
            ActiveConvoyMissionKind::Escort if is_in_place && may_escort(facts, &power, route) => {
                forces.escorts.push(task_force_id.clone());
            }
            ActiveConvoyMissionKind::Raid | ActiveConvoyMissionKind::Escort => {}
        }
    }
    for (air_wing_id, wing) in &world.entities().air_wings {
        let patrol_target = wing.directive.as_ref().and_then(|directive| {
            (directive.directive == ActiveAirDirectiveKind::ReconNavalPatrol)
                .then_some(directive.target_hex)
        });
        let patrols_route = match patrol_target {
            Some(target_hex) => lies_on_route(facts, route_id, target_hex)?,
            None => false,
        };
        if !patrols_route || is_storm_at(world, wing.airfield_hex) {
            continue;
        }
        let Some(power) = active_controller(world, &wing.owner_nation) else {
            continue;
        };
        if may_raid(facts, &power, route) {
            forces.raiding_wings.push(air_wing_id.clone());
        } else if may_escort(facts, &power, route) {
            forces.escorting_wings.push(air_wing_id.clone());
        }
    }
    Ok(forces)
}

/// Returns `true` when `sea_hex` lies in a sea zone of the route. A failed scenario lookup is an
/// internal fault here, where the rule check would only refuse the action.
fn lies_on_route(
    facts: &WorldFacts<'_>,
    route_id: &ConvoyRouteId,
    sea_hex: HexId,
) -> Result<bool, NavalAirError> {
    is_on_route(facts, route_id, sea_hex).map_err(|breach| {
        NavalAirError::new(crate::NavalAirErrorCode::SimCoreError, breach.message)
    })
}

/// One route's part of the step, drawn before the first write.
struct RoutePlan {
    /// Route the plan belongs to.
    route_id: ConvoyRouteId,
    /// Forces on the route; empty when the route is inactive.
    forces: RouteForces,
    /// Engagement between raiding and escorting Task Forces, when both are present.
    battle: Option<PlannedSeaBattle>,
}

/// Plans the engagement of one route, if raiders and escorts are both present.
fn plan_route_battle(
    world: &WorldState,
    forces: &RouteForces,
) -> Result<Option<PlannedSeaBattle>, NavalAirError> {
    let (Some(first_raider), Some(first_escort)) = (forces.raiders.first(), forces.escorts.first())
    else {
        return Ok(None);
    };
    let raiders = muster(world, &forces.raiders)?;
    let first_escort = Squadron::of_task_force(world, first_escort)?;
    let first_raider = Squadron::of_task_force(world, first_raider)?;
    let raider_side = side_id_of_nation(world, &first_raider.owner_nation)?;
    let escort_side = side_id_of_nation(world, &first_escort.owner_nation)?;
    let setting = SeaBattleSetting {
        context: DrawContext::of_convoy_operations(world),
        phase_id: PHASE_CONVOY_OPERATIONS,
        all_ships_fire: true,
        report_hex: first_raider.sea_hex,
        attacker_side: &raider_side,
        defender_side: &escort_side,
    };
    plan_sea_battle(world, &setting, raiders, &forces.escorts).map(Some)
}

/// Sums `stat x hp_bps` over the ships of the listed Task Forces that are still afloat.
fn ship_strength(
    world: &WorldState,
    task_force_ids: &[TaskForceId],
    stat: fn(&sim_core::EffectiveNavalStats) -> u16,
) -> Result<u128, NavalAirError> {
    let mut strength = 0;
    for task_force_id in task_force_ids {
        if !world.entities().task_forces.contains_key(task_force_id) {
            continue;
        }
        let squadron = Squadron::of_task_force(world, task_force_id)?;
        strength += squadron
            .ships
            .iter()
            .map(|ship| u128::from(stat(&ship.stats)) * u128::from(ship.hp_bps))
            .sum::<u128>();
    }
    Ok(strength)
}

/// Sums `naval_attack x strength_bps` over the listed patrol wings.
fn wing_strength(world: &WorldState, wings: &[AirWingId]) -> Result<u128, NavalAirError> {
    let mut strength = 0;
    for air_wing_id in wings {
        let Some(wing) = world.entities().air_wings.get(air_wing_id) else {
            continue;
        };
        let stats = world
            .static_scenario()
            .effective_air_stats(&wing.unit_type_id, wing.refit_tier)
            .map_err(map_sim_error)?;
        strength += u128::from(stats.naval_attack) * u128::from(wing.strength_bps);
    }
    Ok(strength)
}

/// Returns the interdiction that the surviving raiders achieve against the surviving escorts.
fn interdiction_bps(world: &WorldState, forces: &RouteForces) -> Result<u16, NavalAirError> {
    let raid = ship_strength(world, &forces.raiders, |stats| stats.surface_attack)?
        + wing_strength(world, &forces.raiding_wings)?;
    let escort = ship_strength(world, &forces.escorts, |stats| {
        stats.surface_attack.max(stats.asw)
    })? + wing_strength(world, &forces.escorting_wings)?;
    if raid == 0 {
        return Ok(0);
    }
    let overflow = NavalAirError::overflow("a convoy total left its integer range");
    let numerator = raid
        .checked_mul(raid)
        .and_then(|squared| squared.checked_mul(u128::from(CONVOY_INTERDICTION_BPS_PER_POINT)))
        .ok_or(overflow.clone())?;
    let denominator = (raid + escort).checked_mul(FULL_BPS).ok_or(overflow)?;
    let unlimited = numerator / denominator;
    Ok(u16::try_from(unlimited)
        .unwrap_or(MAX_CONVOY_INTERDICTION_BPS)
        .min(MAX_CONVOY_INTERDICTION_BPS))
}

/// Fights the raider and escort engagements of every active route and overwrites every route's
/// interdiction.
///
/// The caller has checked that the match runs.
///
/// # Errors
///
/// Returns `IntegerOverflow` when a total leaves its range, and `SimCoreError` when a draw or a
/// mutator fails.
pub(crate) fn resolve_routes(world: &mut WorldState) -> Result<NavalAirOutcome, NavalAirError> {
    let scenario = world.static_scenario().clone();
    let mut plans = Vec::new();
    for (route_id, route) in scenario.convoy_routes() {
        let facts = WorldFacts::new(world);
        let forces = if route_state(&facts, route) == RouteState::Active {
            route_forces(&facts, world, route_id, route)?
        } else {
            RouteForces::default()
        };
        let battle = plan_route_battle(world, &forces)?;
        plans.push(RoutePlan {
            route_id: route_id.clone(),
            forces,
            battle,
        });
    }

    let mut outcome = NavalAirOutcome::default();
    for plan in plans {
        if let Some(battle) = plan.battle {
            outcome
                .combat_reports
                .push(commit_sea_battle(world, battle)?);
        }
        let interdiction = interdiction_bps(world, &plan.forces)?;
        world
            .set_convoy_interdiction_bps(&plan.route_id, interdiction)
            .map_err(map_sim_error)?;
    }
    Ok(outcome)
}
