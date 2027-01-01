//! Which theatre a new force joins.

use sim_core::{CommandNodeId, HexCoord, hex_distance};
use tactical_executor::MAX_PLAN_OBJECTIVES;

use crate::situation::PowerSituation;
use crate::situation::theaters::TheaterForces;

use super::unit_catalogue::ForceClass;

/// Number of units of one class from which a theatre gets no more of them. The executor orders at
/// most so many in one plan.
const FULL_THEATER_UNITS: usize = MAX_PLAN_OBJECTIVES;

/// Chooses, among the theatres with room for another force of `class`, the one whose forces of that
/// class are nearest to `arrival`. Theatres without such forces come after all others and are
/// compared by their other forces. Ties go to the lower command node.
pub(super) fn theater_for<'a>(
    situation: &PowerSituation<'a>,
    class: ForceClass,
    arrival: HexCoord,
) -> Option<&'a CommandNodeId> {
    let theaters = situation.theaters.iter().map(|theater| &theater.forces);
    theaters
        .map(|forces| (forces, unit_hexes(situation, forces, class)))
        .filter(|(_, class_hexes)| class_hexes.len() < FULL_THEATER_UNITS)
        .min_by_key(|(forces, class_hexes)| {
            let all_classes = [ForceClass::Ground, ForceClass::Air, ForceClass::Naval];
            let all_hexes = all_classes
                .into_iter()
                .flat_map(|class| unit_hexes(situation, forces, class));
            (
                nearest_distance(arrival, class_hexes.iter().copied()),
                nearest_distance(arrival, all_hexes),
                forces.command_node_id,
            )
        })
        .map(|(forces, _)| forces.command_node_id)
}

/// Lists the position of every unit, wing or ship of `class` in a theatre; ships that sail together
/// repeat theirs.
fn unit_hexes(
    situation: &PowerSituation<'_>,
    forces: &TheaterForces<'_>,
    class: ForceClass,
) -> Vec<HexCoord> {
    match class {
        ForceClass::Ground => {
            let units = forces.ground_units.iter();
            units.map(|unit| situation.map.coord(unit.hex)).collect()
        }
        ForceClass::Air => {
            let wings = forces.air_wings.iter();
            wings.map(|wing| wing.airfield_hex).collect()
        }
        ForceClass::Naval => {
            let ships_at_sea = forces.task_forces.iter().flat_map(|task_force| {
                let ships = task_force.ships.iter();
                ships.map(|_| task_force.sea_hex)
            });
            let ships_in_port = forces.port_ships.iter().map(|ship| ship.port_hex);
            ships_in_port.chain(ships_at_sea).collect()
        }
    }
}

/// Measures the distance from `arrival` to the nearest of `hexes`; with none it is the greatest
/// number, so that such a theatre loses every comparison.
fn nearest_distance(arrival: HexCoord, hexes: impl Iterator<Item = HexCoord>) -> u32 {
    hexes
        .map(|hex| hex_distance(arrival, hex))
        .min()
        .unwrap_or(u32::MAX)
}
