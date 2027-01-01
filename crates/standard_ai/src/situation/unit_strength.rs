//! Fighting strength of ground units, weighted by their combat values.

use fog_of_war::SpottedGroundUnitView;
use sim_core::{EffectiveGroundStats, StaticScenario, UnitTypeId};

use crate::error::StandardAiError;

use super::planner_errors::{integer_overflow, unknown_unit_type};
use super::theaters::LandUnit;

/// Refit tier assumed for an enemy unit, because the view does not show its equipment.
const ASSUMED_ENEMY_TIER: u8 = 0;

/// Weighted strength of an own unit at its present equipment.
pub(crate) fn own_unit_strength(
    scenario: &StaticScenario,
    unit: &LandUnit<'_>,
) -> Result<u64, StandardAiError> {
    let unit = unit.unit;
    weighted_strength(
        scenario,
        &unit.unit_type_id,
        unit.refit_tier,
        unit.strength_bps,
    )
}

/// Weighted strength of a spotted unit, as far as the view tells it.
pub(crate) fn spotted_unit_strength(
    scenario: &StaticScenario,
    unit: &SpottedGroundUnitView,
) -> Result<u64, StandardAiError> {
    weighted_strength(
        scenario,
        &unit.unit_type_id,
        ASSUMED_ENEMY_TIER,
        unit.strength_bps,
    )
}

/// Adds up strengths.
pub(crate) fn total_strength(
    strengths: impl IntoIterator<Item = Result<u64, StandardAiError>>,
) -> Result<u64, StandardAiError> {
    strengths.into_iter().try_fold(0_u64, |total, strength| {
        total
            .checked_add(strength?)
            .ok_or_else(|| integer_overflow("the strength of a theatre"))
    })
}

/// Multiplies `strength_bps` by the combat values of the unit type.
fn weighted_strength(
    scenario: &StaticScenario,
    unit_type_id: &UnitTypeId,
    refit_tier: u8,
    strength_bps: u16,
) -> Result<u64, StandardAiError> {
    let stats = scenario
        .effective_ground_stats(unit_type_id, refit_tier)
        .map_err(|_| unknown_unit_type(unit_type_id.as_str()))?;
    Ok(u64::from(strength_bps) * combat_value(&stats))
}

/// Combat value of a unit type: the mean of both attack values plus the defence, doubled to stay a
/// whole number.
fn combat_value(stats: &EffectiveGroundStats) -> u64 {
    u64::from(stats.soft_attack) + u64::from(stats.hard_attack) + 2 * u64::from(stats.defense)
}
