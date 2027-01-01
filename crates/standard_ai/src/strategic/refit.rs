//! Rule 6: new equipment for forces that are behind the unlocked technology.

use std::collections::BTreeSet;

use sim_core::HexId;

use crate::planner_input::PlannerInput;
use crate::situation::PowerSituation;
use crate::tuning::MAX_REFIT_CANDIDATES;

use super::cost::Cost;
use super::maintenance::MaintainableForce;
use super::spending::Spending;
use super::technology::unlocked_tier;

/// Chooses the forces to refit in identifier order and pays for them. A force of `restored_forces`
/// is left out, because being restored is its action of the turn.
pub(super) fn choose_forces<'list, 'a>(
    input: &PlannerInput<'_>,
    situation: &PowerSituation<'_>,
    forces: &'list [MaintainableForce<'a>],
    restored_forces: &[&MaintainableForce<'a>],
    spending: &mut Spending,
) -> Vec<&'list MaintainableForce<'a>> {
    let endangered_hexes = hexes_beside_enemies(situation);
    let mut outdated_forces: Vec<&MaintainableForce<'a>> = forces
        .iter()
        .filter(|force| is_outdated(input, force) && !endangered_hexes.contains(&force.hex))
        .filter(|force| {
            !restored_forces
                .iter()
                .any(|restored| restored.is_same_force(force))
        })
        .collect();
    outdated_forces.sort_by_key(|force| force.name());
    outdated_forces
        .into_iter()
        .filter(|force| spending.try_pay(&Cost::of_refit(&force.unit_type)))
        .take(MAX_REFIT_CANDIDATES)
        .collect()
}

/// Tells whether the power has unlocked a newer tier for the type of `force`.
fn is_outdated(input: &PlannerInput<'_>, force: &MaintainableForce<'_>) -> bool {
    let tech_track = force.unit_type.tech_track;
    tech_track.is_some_and(|track| force.refit_tier < unlocked_tier(input, track))
}

/// Lists the hexes next to a spotted enemy.
fn hexes_beside_enemies(situation: &PowerSituation<'_>) -> BTreeSet<HexId> {
    let grid = situation.map.grid();
    let enemy_units = situation.enemies.spotted_units().iter();
    enemy_units
        .filter_map(|unit| grid.id(unit.hex))
        .flat_map(|hex| grid.neighbors(hex))
        .collect()
}
