//! Air and naval support for one ground attack or contested landing (design section 2.7.4).

use std::collections::BTreeSet;

use fog_of_war::CombatDomain;
use sim_core::{
    ActiveAirDirectiveKind, AirWingId, CombatSupportInput, HexId, MajorPowerId, NavalShipClass,
    TaskForceId, WorldState, hex_distance,
};

use crate::diplomacy::{is_active_nation, is_friendly};
use crate::error::{NavalAirError, map_sim_error};
use crate::exchange::FULL_BPS;
use crate::facts_world::hex_owner;
use crate::fleet::Squadron;
use crate::geometry::sector_covers;
use crate::reports::{ReportSide, engagement_report};
use crate::sides::{active_side_id, opposing_side_id};
use crate::sortie::Sortie;
use crate::types::NavalAirOutcome;
use crate::weather::is_storm_at;
use crate::{
    BOMBARDMENT_ATTACK_BPS_PER_POINT, CAS_ATTACK_BPS_PER_POINT, MAX_BOMBARDMENT_ATTACK_BPS,
    MAX_CAS_ATTACK_BPS,
};

/// Returns the friendly CAS wings of active nations whose sector covers `target` and that are
/// not grounded by a storm.
fn close_air_support_wings(
    world: &WorldState,
    power: &MajorPowerId,
    target: HexId,
) -> Result<Vec<AirWingId>, NavalAirError> {
    let mut wings = Vec::new();
    if is_storm_at(world, target) {
        return Ok(wings);
    }
    let target_coordinate = world.hex_coord(target).map_err(map_sim_error)?;
    for (air_wing_id, wing) in &world.entities().air_wings {
        let Some(directive) = &wing.directive else {
            continue;
        };
        let center = world
            .hex_coord(directive.target_hex)
            .map_err(map_sim_error)?;
        let supports = directive.directive == ActiveAirDirectiveKind::CloseAirSupport
            && sector_covers(center, directive.radius_hexes, target_coordinate)
            && is_active_nation(world, &wing.owner_nation)
            && is_friendly(world, power, &wing.owner_nation)
            && !is_storm_at(world, wing.airfield_hex);
        if supports {
            wings.push(air_wing_id.clone());
        }
    }
    Ok(wings)
}

/// Returns the sum of `coastal_battery` over attachments on `target` friendly to its owner.
pub(crate) fn coastal_battery_total(world: &WorldState, target: HexId) -> u32 {
    let Some(owner) = hex_owner(world, target) else {
        return 0;
    };
    world
        .entities()
        .fixed_attachments
        .values()
        .filter(|attachment| {
            attachment.hex == target && is_friendly(world, &attachment.owner_power, &owner)
        })
        .map(|attachment| u32::from(attachment.coastal_battery))
        .sum()
}

/// Friendly Task Forces that bombard a target, with their undivided gun total.
struct Bombardment {
    /// Task Forces with at least one ship that fires.
    task_forces: BTreeSet<TaskForceId>,
    /// Sum of `surface_attack x hp_bps` over the ships that fire.
    gun_total: u128,
}

/// Collects the friendly Task Forces adjacent to `target` whose surface ships can fire.
fn bombardment(
    world: &WorldState,
    power: &MajorPowerId,
    target: HexId,
) -> Result<Bombardment, NavalAirError> {
    let mut fire = Bombardment {
        task_forces: BTreeSet::new(),
        gun_total: 0,
    };
    if is_storm_at(world, target) {
        return Ok(fire);
    }
    let target_coordinate = world.hex_coord(target).map_err(map_sim_error)?;
    for (task_force_id, task_force) in &world.entities().task_forces {
        let position = world.hex_coord(task_force.sea_hex).map_err(map_sim_error)?;
        let bombards = hex_distance(position, target_coordinate) == 1
            && is_active_nation(world, &task_force.owner_nation)
            && is_friendly(world, power, &task_force.owner_nation)
            && !is_storm_at(world, task_force.sea_hex);
        if !bombards {
            continue;
        }
        let squadron = Squadron::of_task_force(world, task_force_id)?;
        let guns: u128 = squadron
            .ships
            .iter()
            .filter(|ship| {
                matches!(
                    ship.stats.ship_class,
                    NavalShipClass::Surface | NavalShipClass::Capital | NavalShipClass::Carrier
                )
            })
            .map(|ship| u128::from(ship.stats.surface_attack) * u128::from(ship.hp_bps))
            .sum();
        if guns > 0 {
            fire.task_forces.insert(task_force_id.clone());
            fire.gun_total += guns;
        }
    }
    Ok(fire)
}

/// Returns the capped shore bombardment attack bonus of `gun_total` against `battery_total`.
fn bombardment_bonus_bps(gun_total: u128, battery_total: u32) -> i32 {
    let net_guns = gun_total.saturating_sub(u128::from(battery_total) * FULL_BPS);
    let per_point = u128::try_from(BOMBARDMENT_ATTACK_BPS_PER_POINT).unwrap_or(0);
    let bonus = per_point.saturating_mul(net_guns) / FULL_BPS;
    i32::try_from(bonus)
        .unwrap_or(MAX_BOMBARDMENT_ATTACK_BPS)
        .min(MAX_BOMBARDMENT_ATTACK_BPS)
}

/// Returns the capped CAS attack bonus of a joint sortie's ground attack yield.
fn close_air_support_bonus_bps(ground_attack_yield: u32) -> i32 {
    i32::try_from(ground_attack_yield)
        .unwrap_or(MAX_CAS_ATTACK_BPS)
        .saturating_mul(CAS_ATTACK_BPS_PER_POINT)
        .min(MAX_CAS_ATTACK_BPS)
}

/// Commits the joint CAS sortie and returns the wings that still support, with the sortie's
/// report if it met interceptors or fire.
fn commit_air_support(
    world: &mut WorldState,
    sortie: &Sortie,
    target: HexId,
) -> Result<(BTreeSet<AirWingId>, NavalAirOutcome), NavalAirError> {
    let own_side = active_side_id(world)?;
    let defender_side = opposing_side_id(world)?;
    let report_hex = world.hex_coord(target).map_err(map_sim_error)?;
    let result = sortie.commit(world)?;
    let mut outcome = NavalAirOutcome::default();
    if sortie.has_exchanged() {
        outcome.combat_reports.push(engagement_report(
            world,
            CombatDomain::Air,
            report_hex,
            ReportSide::of(own_side, result.attackers),
            ReportSide::of(defender_side, result.defenders),
            0,
        ));
    }
    Ok((sortie.flying_strike_wings().cloned().collect(), outcome))
}

/// Gathers CAS and shore bombardment for an attack by the active power on `target`, commits the
/// CAS wings' losses, and sets or clears the world's combat support.
///
/// The caller has checked that the match runs, that the active power is active and that `target`
/// is a land hex on the map.
///
/// # Errors
///
/// Returns `IntegerOverflow` when a total leaves its range, and `SimCoreError` when a mutator
/// rejects a write, which is an internal fault.
pub(crate) fn support_ground_attack(
    world: &mut WorldState,
    target: HexId,
) -> Result<NavalAirOutcome, NavalAirError> {
    let power = world.active_power().clone();
    let wings = close_air_support_wings(world, &power, target)?;
    let sortie = if wings.is_empty() {
        None
    } else {
        let mut sortie = Sortie::fly(world, &power, &wings, target)?;
        sortie.take_ground_fire(world, &power)?;
        Some(sortie)
    };
    let shore_fire = bombardment(world, &power, target)?;
    let ship_bonus =
        bombardment_bonus_bps(shore_fire.gun_total, coastal_battery_total(world, target));
    let air_bonus = sortie.as_ref().map_or(0, |sortie| {
        close_air_support_bonus_bps(sortie.mission_yield(|stats| stats.ground_attack))
    });
    let attacker_side = world.active_side();

    let (flying_wings, outcome) = match &sortie {
        Some(sortie) => commit_air_support(world, sortie, target)?,
        None => (BTreeSet::new(), NavalAirOutcome::default()),
    };
    if air_bonus == 0 && ship_bonus == 0 {
        world.clear_combat_support();
        return Ok(outcome);
    }
    let supporting_air_wings = if air_bonus > 0 {
        flying_wings
    } else {
        BTreeSet::new()
    };
    let supporting_task_forces = if ship_bonus > 0 {
        shore_fire.task_forces
    } else {
        BTreeSet::new()
    };
    world
        .set_combat_support(CombatSupportInput {
            target_hex: target,
            attacker_side,
            cas_attack_bonus_bps: air_bonus,
            cas_defense_penalty_bps: air_bonus / 2,
            shore_bombardment_attack_bonus_bps: ship_bonus,
            shore_bombardment_defense_penalty_bps: ship_bonus / 2,
            supporting_air_wings,
            supporting_task_forces,
        })
        .map_err(map_sim_error)?;
    Ok(outcome)
}
