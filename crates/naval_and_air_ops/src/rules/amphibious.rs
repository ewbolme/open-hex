//! Rules of embarking, disembarking and amphibious assault.

use fog_of_war::ValidationErrorCode;
use sim_core::{HexCoord, HexId, TaskForceId, UnitId};

use super::naval::ship_stats;
use super::{
    RuleBreach, RuleResult, acting_ground_unit, acting_task_force, has_friendly_owner, on_map,
    require_adjacent, require_fuel, require_land, require_no_storm,
};
use crate::diplomacy::{Stance, is_hostile, stance};
use crate::facts::{GroundUnitFacts, RuleFacts, UnitPlace};
use ground_and_supply::attack_fuel_cost;

/// Checks `EmbarkGroundUnit`.
pub(super) fn check_embarkation(
    facts: &impl RuleFacts,
    unit_id: &UnitId,
    task_force_id: &TaskForceId,
) -> RuleResult {
    let task_force = acting_task_force(facts, task_force_id, true)?;
    let unit = acting_ground_unit(facts, unit_id)?;
    let UnitPlace::Ashore(unit_hex) = unit.place else {
        return Err(RuleBreach::new(
            ValidationErrorCode::InvalidTarget,
            "the unit is not ashore",
        ));
    };
    require_adjacent(
        unit_hex,
        task_force.sea_hex,
        "the unit is not adjacent to the task force",
    )?;
    require_no_storm(
        facts,
        on_map(facts, unit_hex)?,
        on_map(facts, task_force.sea_hex)?,
    )?;
    let berths: usize = ship_stats(facts, &task_force.ships)?
        .iter()
        .map(|ship| usize::from(ship.amphibious_capacity))
        .sum();
    if task_force.embarked_ground_units.len() < berths {
        Ok(())
    } else {
        Err(RuleBreach::new(
            ValidationErrorCode::RuleViolation,
            "the task force has no spare amphibious capacity",
        ))
    }
}

/// A validated landing: the unit, and the target hex adjacent to its Task Force.
struct Landing {
    /// Unit that lands.
    unit: GroundUnitFacts,
    /// Land hex the unit goes ashore on.
    target: HexId,
}

/// Checks the rules that disembarking and assault share, up to the storm rule.
fn check_landing(
    facts: &impl RuleFacts,
    task_force_id: &TaskForceId,
    unit_id: &UnitId,
    target_hex: HexCoord,
) -> RuleResult<Landing> {
    let task_force = acting_task_force(facts, task_force_id, true)?;
    let unit = acting_ground_unit(facts, unit_id)?;
    let target = on_map(facts, target_hex)?;
    require_land(facts, target)?;
    if unit.place != UnitPlace::Aboard(task_force_id.clone()) {
        return Err(RuleBreach::new(
            ValidationErrorCode::InvalidTarget,
            "the unit is not aboard the task force",
        ));
    }
    require_adjacent(
        task_force.sea_hex,
        target_hex,
        "the target is not adjacent to the task force",
    )?;
    require_no_storm(facts, on_map(facts, task_force.sea_hex)?, target)?;
    Ok(Landing { unit, target })
}

/// Checks `DisembarkGroundUnit`.
pub(super) fn check_disembarkation(
    facts: &impl RuleFacts,
    task_force_id: &TaskForceId,
    unit_id: &UnitId,
    target_hex: HexCoord,
) -> RuleResult {
    let landing = check_landing(facts, task_force_id, unit_id, target_hex)?;
    if !has_friendly_owner(facts, landing.target) {
        return Err(RuleBreach::new(
            ValidationErrorCode::InvalidTarget,
            "the target coast is not friendly",
        ));
    }
    if facts.seen_ground_unit_owner_at(landing.target).is_some() {
        return Err(RuleBreach::new(
            ValidationErrorCode::TargetOccupied,
            "the target hex is occupied",
        ));
    }
    Ok(())
}

/// Checks `AmphibiousAssault`.
pub(super) fn check_assault(
    facts: &impl RuleFacts,
    task_force_id: &TaskForceId,
    unit_id: &UnitId,
    target_hex: HexCoord,
) -> RuleResult {
    let landing = check_landing(facts, task_force_id, unit_id, target_hex)?;
    let active_power = facts.active_power();
    match facts
        .hex_owner(landing.target)
        .map(|owner| stance(facts, active_power, &owner))
    {
        None | Some(Stance::Hostile) => {}
        Some(Stance::Friendly) => {
            return Err(RuleBreach::new(
                ValidationErrorCode::InvalidTarget,
                "a friendly coast cannot be assaulted",
            ));
        }
        Some(Stance::Neutral) => {
            return Err(RuleBreach::new(
                ValidationErrorCode::BelligerentRequired,
                "the owner of the coast is not at war with the active power",
            ));
        }
    }
    let has_visible_bystander = facts
        .seen_ground_unit_owner_at(landing.target)
        .is_some_and(|owner| !is_hostile(facts, active_power, &owner));
    if has_visible_bystander {
        return Err(RuleBreach::new(
            ValidationErrorCode::TargetOccupied,
            "a unit that is not hostile holds the target hex",
        ));
    }
    let unit_stats = facts
        .scenario()
        .effective_ground_stats(&landing.unit.unit_type_id, landing.unit.refit_tier)?;
    require_fuel(facts, attack_fuel_cost(unit_stats.fuel_use))
}
