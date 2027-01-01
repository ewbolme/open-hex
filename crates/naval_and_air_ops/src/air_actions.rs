//! Execution of rebasing and of setting an air mission (design sections 2.7.1 and 2.7.3).

use fog_of_war::{CombatDomain, RawCombatReport, apply_recon_sweep_radius};
use ground_and_supply::{MAX_AIR_INTERDICTION, MAX_INFRA_DAMAGE, attack_fuel_cost};
use sim_core::{
    ActiveAirDirective, ActiveAirDirectiveKind, AirDirectiveKind, AirWingId, HexCoord, HexId,
    MajorPowerId, SideId, WorldState,
};

use crate::air_wings::WingInBattle;
use crate::diplomacy::is_hostile;
use crate::error::{NavalAirError, map_fow_error, map_sim_error};
use crate::exchange::{DrawContext, FULL_BPS};
use crate::facts_world::hex_owner;
use crate::fleet::{Squadron, muster, plan_air_strike};
use crate::fleet_losses::commit_fleet;
use crate::fuel::spend_fuel;
use crate::geometry::sector_hexes;
use crate::reports::{ReportSide, engagement_report};
use crate::sea::contacts_at;
use crate::sides::{active_side_id, opposing_side_id, side_id_of_nation};
use crate::sortie::Sortie;
use crate::types::NavalAirOutcome;
use crate::{PHASE_ANTI_SHIP_STRIKE, STRATEGIC_BOMBING_YIELD_BPS};

/// Moves a wing to another airfield, which ends its mission and spends its action.
///
/// # Errors
///
/// Returns `PreconditionFailed` when the wing is missing or the power cannot pay, and
/// `SimCoreError` when a mutator rejects a validated rebase.
pub(crate) fn rebase_air_wing(
    world: &mut WorldState,
    air_wing_id: &AirWingId,
    target_airfield_hex: HexCoord,
) -> Result<NavalAirOutcome, NavalAirError> {
    let destination = world.hex_id(target_airfield_hex).map_err(map_sim_error)?;
    let wing = WingInBattle::of_wing(world, air_wing_id)?;
    let power = world.active_power().clone();
    spend_fuel(world, &power, attack_fuel_cost(wing.stats.fuel_use))?;
    world
        .set_air_wing_directive(air_wing_id, None, true)
        .map_err(map_sim_error)?;
    world
        .rebase_air_wing(air_wing_id, destination, true)
        .map_err(map_sim_error)?;
    Ok(NavalAirOutcome::default())
}

/// Fields of a validated `SetAirDirective` action.
pub(crate) struct MissionOrder<'action> {
    /// Wing that flies.
    pub air_wing_id: &'action AirWingId,
    /// Mission to fly.
    pub directive: AirDirectiveKind,
    /// Target of the mission.
    pub target_hex: HexCoord,
    /// Radius of the mission's sector.
    pub radius_hexes: u8,
}

/// Everything a mission will change, drawn before the first write.
struct MissionPlan {
    /// The sortie with its planned losses.
    sortie: Sortie,
    /// New `air_interdiction` values of hexes in the sector.
    interdicted: Vec<(HexId, u16)>,
    /// New `infra_damage` of the target and how much it rose.
    bombed: Option<(u16, u16)>,
    /// Radius of the sector to reveal, when the patrol got through.
    revealed_radius: Option<u8>,
    /// Hostile Task Forces that fired on a patrol.
    fleet: Vec<Squadron>,
    /// Whether the patrol struck the fleet.
    struck_fleet: bool,
}

impl MissionPlan {
    /// Starts a plan that has only flown through interception.
    const fn after_interception(sortie: Sortie) -> Self {
        Self {
            sortie,
            interdicted: Vec::new(),
            bombed: None,
            revealed_radius: None,
            fleet: Vec::new(),
            struck_fleet: false,
        }
    }
}

/// Returns `existing` raised by `addition` up to `limit`, never lowered.
fn capped_addition(existing: u16, addition: u32, limit: u16) -> u16 {
    let raised = u32::from(existing)
        .saturating_add(addition)
        .min(u32::from(limit));
    existing.max(u16::try_from(raised).unwrap_or(limit))
}

/// Plans Interdiction: ground fire, then `air_interdiction` on hostile land in the sector.
fn plan_interdiction(
    world: &WorldState,
    power: &MajorPowerId,
    mut sortie: Sortie,
    order: &MissionOrder<'_>,
) -> Result<MissionPlan, NavalAirError> {
    sortie.take_ground_fire(world, power)?;
    let addition =
        sortie.mission_yield(|stats| stats.ground_attack) / (u32::from(order.radius_hexes) + 1);
    let mut plan = MissionPlan::after_interception(sortie);
    for hex in sector_hexes(
        world.static_scenario(),
        order.target_hex,
        order.radius_hexes,
    ) {
        let is_land = !world
            .static_scenario()
            .static_hex(hex)
            .map_err(map_sim_error)?
            .terrain
            .is_sea();
        let is_hostile_land =
            is_land && hex_owner(world, hex).is_some_and(|owner| is_hostile(world, power, &owner));
        if !is_hostile_land {
            continue;
        }
        let existing = world
            .hex_dynamic(hex)
            .map_err(map_sim_error)?
            .air_interdiction;
        let raised = capped_addition(existing, addition, MAX_AIR_INTERDICTION);
        if raised != existing {
            plan.interdicted.push((hex, raised));
        }
    }
    Ok(plan)
}

/// Plans Strategic Bombing: ground fire, then `infra_damage` on the target hex.
fn plan_bombing(
    world: &WorldState,
    power: &MajorPowerId,
    mut sortie: Sortie,
) -> Result<MissionPlan, NavalAirError> {
    sortie.take_ground_fire(world, power)?;
    let bombing_yield = sortie.mission_yield(|stats| stats.strategic_bombing);
    let addition = bombing_yield.saturating_mul(u32::from(STRATEGIC_BOMBING_YIELD_BPS)) / 10_000;
    let existing = world
        .hex_dynamic(sortie.target)
        .map_err(map_sim_error)?
        .infra_damage;
    let raised = capped_addition(existing, addition, MAX_INFRA_DAMAGE);
    let mut plan = MissionPlan::after_interception(sortie);
    if raised != existing {
        plan.bombed = Some((raised, raised.saturating_sub(existing)));
    }
    Ok(plan)
}

/// Plans Recon/Naval Patrol: reveal the sector, then take the fire of hostile Task Forces in the
/// target hex and strike them as one fleet.
fn plan_patrol(
    world: &WorldState,
    power: &MajorPowerId,
    sortie: Sortie,
    radius_hexes: u8,
) -> Result<MissionPlan, NavalAirError> {
    let target = sortie.target;
    let mut plan = MissionPlan::after_interception(sortie);
    if !plan.sortie.has_strike_survivors() {
        return Ok(plan);
    }
    plan.revealed_radius = Some(radius_hexes);
    plan.fleet = muster(world, &contacts_at(world, power, target).hostile)?;
    if plan.fleet.is_empty() {
        return Ok(plan);
    }
    plan.sortie.take_ship_fire(&plan.fleet)?;
    if plan.sortie.has_strike_survivors() {
        let attack = plan.sortie.strike_attack(|stats| stats.naval_attack);
        let context = DrawContext::of_action(world);
        plan_air_strike(
            &context,
            PHASE_ANTI_SHIP_STRIKE,
            &mut plan.fleet,
            attack,
            FULL_BPS,
        )?;
        plan.struck_fleet = true;
    }
    Ok(plan)
}

/// Flies the sortie of `order` and plans its effect without changing the world.
fn plan_mission(
    world: &WorldState,
    power: &MajorPowerId,
    mission: ActiveAirDirectiveKind,
    order: &MissionOrder<'_>,
) -> Result<MissionPlan, NavalAirError> {
    let target = world.hex_id(order.target_hex).map_err(map_sim_error)?;
    let sortie = Sortie::fly(
        world,
        power,
        std::slice::from_ref(order.air_wing_id),
        target,
    )?;
    match mission {
        ActiveAirDirectiveKind::AirSuperiority | ActiveAirDirectiveKind::CloseAirSupport => {
            Ok(MissionPlan::after_interception(sortie))
        }
        ActiveAirDirectiveKind::Interdiction => plan_interdiction(world, power, sortie, order),
        ActiveAirDirectiveKind::StrategicBombing => plan_bombing(world, power, sortie),
        ActiveAirDirectiveKind::ReconNavalPatrol => {
            plan_patrol(world, power, sortie, order.radius_hexes)
        }
    }
}

/// Maps the mission of an action to its stored form; `StandDown` has none.
const fn stored_mission(directive: AirDirectiveKind) -> Option<ActiveAirDirectiveKind> {
    match directive {
        AirDirectiveKind::AirSuperiority => Some(ActiveAirDirectiveKind::AirSuperiority),
        AirDirectiveKind::CloseAirSupport => Some(ActiveAirDirectiveKind::CloseAirSupport),
        AirDirectiveKind::Interdiction => Some(ActiveAirDirectiveKind::Interdiction),
        AirDirectiveKind::StrategicBombing => Some(ActiveAirDirectiveKind::StrategicBombing),
        AirDirectiveKind::ReconNavalPatrol => Some(ActiveAirDirectiveKind::ReconNavalPatrol),
        AirDirectiveKind::StandDown => None,
    }
}

/// Assigns a mission to a wing and flies its immediate part, or stands the wing down.
///
/// # Errors
///
/// Returns `PreconditionFailed` when the wing is missing or the power cannot pay,
/// `IntegerOverflow` when a total leaves its range, and `SimCoreError` or a `fog_of_war` code
/// when a mutator rejects a validated mission.
pub(crate) fn set_air_directive(
    world: &mut WorldState,
    order: &MissionOrder<'_>,
) -> Result<NavalAirOutcome, NavalAirError> {
    let Some(mission) = stored_mission(order.directive) else {
        return stand_down(world, order.air_wing_id);
    };
    let power = world.active_power().clone();
    let wing = WingInBattle::of_wing(world, order.air_wing_id)?;
    let flies_now = mission != ActiveAirDirectiveKind::CloseAirSupport;
    let plan = if flies_now {
        Some(plan_mission(world, &power, mission, order)?)
    } else {
        None
    };
    let target = world.hex_id(order.target_hex).map_err(map_sim_error)?;
    let sides = mission_sides(world, mission, target)?;
    let directive = ActiveAirDirective {
        directive: mission,
        target_hex: target,
        radius_hexes: order.radius_hexes,
    };

    spend_fuel(world, &power, i64::from(wing.stats.fuel_use))?;
    let Some(plan) = plan else {
        world
            .set_air_wing_directive(order.air_wing_id, Some(directive), true)
            .map_err(map_sim_error)?;
        return Ok(NavalAirOutcome::default());
    };
    let report = commit_mission(world, &plan, mission, sides)?;
    if plan.sortie.is_flying(order.air_wing_id) {
        world
            .set_air_wing_directive(order.air_wing_id, Some(directive), true)
            .map_err(map_sim_error)?;
    }
    Ok(NavalAirOutcome {
        events: Vec::new(),
        combat_reports: report.into_iter().collect(),
    })
}

/// Returns the acting side and the side that defends against `mission`: the owner's side when a
/// mission damages a hex, otherwise the other playable side.
fn mission_sides(
    world: &WorldState,
    mission: ActiveAirDirectiveKind,
    target: HexId,
) -> Result<(SideId, SideId), NavalAirError> {
    let damages_hex = matches!(
        mission,
        ActiveAirDirectiveKind::Interdiction | ActiveAirDirectiveKind::StrategicBombing
    );
    let defender_side = match hex_owner(world, target) {
        Some(owner) if damages_hex => side_id_of_nation(world, &owner)?,
        Some(_) | None => opposing_side_id(world)?,
    };
    Ok((active_side_id(world)?, defender_side))
}

/// Clears a wing's mission without changing its readiness.
fn stand_down(
    world: &mut WorldState,
    air_wing_id: &AirWingId,
) -> Result<NavalAirOutcome, NavalAirError> {
    let has_acted = world
        .entities()
        .air_wings
        .get(air_wing_id)
        .ok_or(NavalAirError::precondition("the air wing does not exist"))?
        .has_acted;
    world
        .set_air_wing_directive(air_wing_id, None, has_acted)
        .map_err(map_sim_error)?;
    Ok(NavalAirOutcome::default())
}

/// Writes a planned mission and returns its report, if there was an exchange or damage.
fn commit_mission(
    world: &mut WorldState,
    plan: &MissionPlan,
    mission: ActiveAirDirectiveKind,
    (own_side, defender_side): (SideId, SideId),
) -> Result<Option<RawCombatReport>, NavalAirError> {
    let target = plan.sortie.target;
    let report_hex = world.hex_coord(target).map_err(map_sim_error)?;
    let result = plan.sortie.commit(world)?;
    let mut defenders = result.defenders;
    defenders.merge(commit_fleet(world, &plan.fleet, plan.struck_fleet)?);
    for (hex, air_interdiction) in &plan.interdicted {
        world
            .set_hex_air_interdiction(*hex, *air_interdiction)
            .map_err(map_sim_error)?;
    }
    let mut infra_damage_delta = 0;
    if let Some((infra_damage, delta)) = plan.bombed {
        world
            .set_hex_infra_damage(target, infra_damage)
            .map_err(map_sim_error)?;
        infra_damage_delta = delta;
    }
    if let Some(radius_hexes) = plan.revealed_radius {
        apply_recon_sweep_radius(world, &own_side, target, radius_hexes).map_err(map_fow_error)?;
    }
    let is_reported =
        plan.sortie.has_exchanged() || !plan.fleet.is_empty() || infra_damage_delta > 0;
    if !is_reported {
        return Ok(None);
    }
    let domain = if mission == ActiveAirDirectiveKind::StrategicBombing {
        CombatDomain::StrategicBombing
    } else {
        CombatDomain::Air
    };
    Ok(Some(engagement_report(
        world,
        domain,
        report_hex,
        ReportSide::of(own_side, result.attackers),
        ReportSide::of(defender_side, defenders),
        infra_damage_delta,
    )))
}
