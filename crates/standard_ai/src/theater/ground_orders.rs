//! Ground orders of one theatre (design §2.3.2): garrisons, and the objectives of the free units by
//! the posture of the theatre.

mod advance;
mod capture;
mod defence;
mod objective_list;

use sim_core::{GroundAction, TurnAction};
use tactical_executor::{GroundObjective, OperationalPosture};

use crate::planner_input::PlannerInput;
use crate::situation::theaters::LandUnit;
use crate::situation::{FreeUnitTask, PowerSituation, TheaterSituation};

use self::advance::advance_to_target;
use self::capture::capture_targets;
use self::defence::defend_nearest_hexes;
use self::objective_list::ObjectiveList;

/// Objectives of the ground units of one theatre.
#[derive(Debug, Default)]
pub(super) struct GroundOrders {
    /// Objectives within the caps of the executor, each with the units it is for; empty when every
    /// unit only holds where it stands.
    pub(super) objectives: Vec<GroundObjective>,
    /// Free units beyond the caps.
    pub(super) units_without_orders: u32,
}

/// Entrenches the garrisons of `theater` where they stand. One that the view shows as unable to
/// entrench this turn gets no action, because the engine would refuse it, and stays a garrison.
pub(super) fn entrench_garrisons(theater: &TheaterSituation<'_>) -> Vec<TurnAction> {
    theater
        .garrisons()
        .filter(|garrison| garrison.can_entrench())
        .map(|garrison| TurnAction::Ground {
            action: GroundAction::EntrenchUnit {
                unit_id: garrison.unit.unit_id.clone(),
            },
        })
        .collect()
}

/// Gives every free unit of `theater` an objective under `posture`, nearest to the enemy first. A
/// power not at war holds under any posture.
pub(super) fn plan_ground_orders(
    input: &PlannerInput<'_>,
    situation: &PowerSituation<'_>,
    theater: &TheaterSituation<'_>,
    posture: OperationalPosture,
) -> GroundOrders {
    let task = theater.free_unit_task(posture);
    if !situation.war.is_at_war() || matches!(task, FreeUnitTask::Hold) {
        return GroundOrders::default();
    }
    let free_units = free_units_nearest_enemy_first(situation, theater);
    let mut objectives = ObjectiveList::default();
    match task {
        FreeUnitTask::Hold => {}
        FreeUnitTask::Defend => {
            defend_nearest_hexes(input.view, situation, &free_units, &mut objectives);
        }
        FreeUnitTask::Advance => {
            let target = theater.advance_target;
            advance_to_target(situation, target, &free_units, &mut objectives);
        }
        FreeUnitTask::Capture(targets) => {
            capture_targets(situation, targets, &free_units, &mut objectives);
        }
    }
    objectives.into_orders()
}

/// Lists the free units of `theater` in order of distance to the enemy, ties by identifier.
fn free_units_nearest_enemy_first<'a>(
    situation: &PowerSituation<'_>,
    theater: &TheaterSituation<'a>,
) -> Vec<LandUnit<'a>> {
    let mut free_units: Vec<LandUnit<'a>> = theater.free_units().copied().collect();
    // The sort is stable and the units come in identifier order, which settles the ties.
    free_units.sort_by_key(|unit| situation.enemies.distance_from(unit.hex));
    free_units
}
