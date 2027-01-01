//! Split of the free units among the capture targets of a theatre.

use std::collections::BTreeMap;

use crate::situation::PowerSituation;
use crate::situation::capture_targets::CaptureTarget;
use crate::situation::routes::{ANY_LENGTH, RouteField};
use crate::situation::theaters::LandUnit;

use super::objective_list::{GroundTask, ObjectiveList};

/// Capture target with the land routes that lead to it.
struct TargetWithRoutes {
    /// Hostile hex to take.
    target: CaptureTarget,
    /// Land routes of any length to it.
    routes: RouteField,
}

/// Sends each unit to a target of `targets`, which are sorted best first. Every target gets the
/// nearest unit still free, the best target first; each further unit goes to the target nearest to
/// it. A unit with no land route to any target holds where it stands.
pub(super) fn capture_targets(
    situation: &PowerSituation<'_>,
    targets: &[CaptureTarget],
    free_units: &[LandUnit<'_>],
    objectives: &mut ObjectiveList,
) {
    let targets: Vec<TargetWithRoutes> = targets
        .iter()
        .map(|&target| TargetWithRoutes {
            target,
            routes: situation.land_routes([target.hex], ANY_LENGTH),
        })
        .collect();
    let spearheads = choose_spearheads(&targets, free_units);
    for (unit_index, unit) in free_units.iter().enumerate() {
        let coord = situation.map.coord(unit.hex);
        let rank = spearheads
            .get(&unit_index)
            .copied()
            .or_else(|| nearest_target(&targets, unit));
        let task = rank
            .and_then(|rank| Some((rank, targets.get(rank)?)))
            .map_or(GroundTask::Hold { hex: coord }, |(rank, chosen)| {
                GroundTask::Capture {
                    target: situation.map.coord(chosen.target.hex),
                    rank: u8::try_from(rank).unwrap_or(u8::MAX),
                }
            });
        objectives.assign(unit, coord, task);
    }
}

/// Picks for each target the nearest unit that no better target has taken, so that no target goes
/// unattacked while units last. Returns the rank of the target by position of the unit.
fn choose_spearheads(
    targets: &[TargetWithRoutes],
    free_units: &[LandUnit<'_>],
) -> BTreeMap<usize, usize> {
    let mut rank_by_unit = BTreeMap::new();
    for (rank, target) in targets.iter().enumerate() {
        let nearest_unit = free_units
            .iter()
            .enumerate()
            .filter(|(unit_index, _)| !rank_by_unit.contains_key(unit_index))
            .filter_map(|(unit_index, unit)| {
                Some((target.routes.steps_from(unit.hex)?, unit_index))
            })
            .min();
        if let Some((_, unit_index)) = nearest_unit {
            rank_by_unit.insert(unit_index, rank);
        }
    }
    rank_by_unit
}

/// Finds the rank of the target with the shortest land route from `unit`, ties by hex.
fn nearest_target(targets: &[TargetWithRoutes], unit: &LandUnit<'_>) -> Option<usize> {
    targets
        .iter()
        .enumerate()
        .filter_map(|(rank, target)| {
            let steps = target.routes.steps_from(unit.hex)?;
            Some((steps, target.target.hex, rank))
        })
        .min()
        .map(|(_, _, rank)| rank)
}
