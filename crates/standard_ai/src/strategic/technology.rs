//! Technology that the power has unlocked.

use sim_core::TechTrackId;

use crate::planner_input::PlannerInput;

/// Tier of `tech_track` that the power has unlocked; the view leaves tier 0 out.
pub(super) fn unlocked_tier(input: &PlannerInput<'_>, tech_track: &TechTrackId) -> u8 {
    let unlocked_tiers = input
        .view
        .economy
        .unlocked_tech_tier
        .get(input.major_power_id);
    unlocked_tiers
        .and_then(|tiers| tiers.get(tech_track).copied())
        .unwrap_or(0)
}
