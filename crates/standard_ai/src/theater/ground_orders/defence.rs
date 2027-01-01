//! Defence: which own hexes the free units of a theatre hold.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use fog_of_war::FowView;
use sim_core::{HexId, hex_distance};
use tactical_executor::MAX_PLAN_OBJECTIVES;

use crate::situation::PowerSituation;
use crate::situation::theaters::{LandUnit, land_coord};
use crate::tuning::ADVANCE_STEP_DISTANCE;

use super::objective_list::{GroundTask, ObjectiveList};

/// Gives each unit one own hex to hold, one unit per hex: threatened victory hexes first, then the
/// hexes nearest to the enemy. A unit for which no such hex is left holds where it stands, and units
/// beyond the cap of objectives are left out.
///
/// `free_units` are sorted by distance to the enemy, nearest first.
pub(super) fn defend_nearest_hexes(
    view: &FowView,
    situation: &PowerSituation<'_>,
    free_units: &[LandUnit<'_>],
    objectives: &mut ObjectiveList,
) {
    let defender_count = free_units.len().min(MAX_PLAN_OBJECTIVES);
    let (defenders, left_out) = free_units.split_at(defender_count);
    let hexes = hexes_to_hold(view, situation, defenders);
    let held_hexes = match_hexes_to_defenders(situation, &hexes, defenders);
    for (unit, held_hex) in defenders.iter().zip(held_hexes) {
        let hex = situation.map.coord(held_hex.unwrap_or(unit.hex));
        objectives.assign(
            unit,
            situation.map.coord(unit.hex),
            GroundTask::Hold { hex },
        );
    }
    for _ in left_out {
        objectives.leave_out_one();
    }
}

/// Lists the own hexes within one march of the defenders on which no other unit stands, in the
/// order in which they are to be held.
fn hexes_to_hold(
    view: &FowView,
    situation: &PowerSituation<'_>,
    defenders: &[LandUnit<'_>],
) -> Vec<HexId> {
    let taken_hexes = hexes_of_other_units(view, situation, defenders);
    let defender_hexes = defenders.iter().map(|unit| unit.hex);
    let marches = situation.land_routes(defender_hexes, ADVANCE_STEP_DISTANCE);
    let mut hexes: Vec<(HexId, u32)> = marches
        .reached()
        .filter(|(hex, _)| situation.map.is_own(*hex) && !taken_hexes.contains(hex))
        .collect();
    hexes.sort_by_cached_key(|&(hex, steps)| {
        (
            Reverse(situation.is_threatened_victory_hex(hex)),
            situation.enemies.distance_from(hex),
            steps,
            hex,
        )
    });
    hexes.into_iter().map(|(hex, _)| hex).collect()
}

/// Collects the hexes of all visible ground units except `defenders`; only one unit fits on a hex.
fn hexes_of_other_units(
    view: &FowView,
    situation: &PowerSituation<'_>,
    defenders: &[LandUnit<'_>],
) -> BTreeSet<HexId> {
    let friendly_units = view.friendly_ground_units.values();
    let friendly_coords = friendly_units.filter_map(land_coord);
    let spotted_coords = view.spotted_ground_units.values().map(|unit| unit.hex);
    let mut taken_hexes: BTreeSet<HexId> = friendly_coords
        .chain(spotted_coords)
        .filter_map(|coord| situation.map.grid().id(coord))
        .collect();
    for defender in defenders {
        taken_hexes.remove(&defender.hex);
    }
    taken_hexes
}

/// Gives each of `hexes`, in order, to the nearest defender without a hex that has a land route to
/// it. Returns the hex of each defender, in the order of `defenders`.
fn match_hexes_to_defenders(
    situation: &PowerSituation<'_>,
    hexes: &[HexId],
    defenders: &[LandUnit<'_>],
) -> Vec<Option<HexId>> {
    let mut held_hexes = vec![None; defenders.len()];
    let mut waiting_count = defenders.len();
    for &hex in hexes {
        if waiting_count == 0 {
            break;
        }
        let coord = situation.map.coord(hex);
        let nearest_slot = held_hexes
            .iter_mut()
            .zip(defenders)
            .filter(|(held_hex, unit)| {
                held_hex.is_none() && situation.has_land_route(unit.hex, hex)
            })
            .min_by_key(|(_, unit)| {
                let distance = hex_distance(situation.map.coord(unit.hex), coord);
                (distance, &unit.unit.unit_id)
            });
        if let Some((held_hex, _)) = nearest_slot {
            *held_hex = Some(hex);
            waiting_count -= 1;
        }
    }
    held_hexes
}
