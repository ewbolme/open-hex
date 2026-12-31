//! Where a ship or air wing flees when its base is captured (design section 2.9).

use std::collections::BTreeSet;

use sim_core::{HexId, MajorPowerId, WorldState, odd_q_neighbors};

use crate::MAX_SHIP_EVACUATION_SEA_HEXES;
use crate::diplomacy::is_friendly;
use crate::error::{NavalAirError, map_sim_error};
use crate::facts_world::hex_owner;
use crate::geometry::hexes_within;

/// Returns the on-map neighbours of `hex`.
fn neighbors(world: &WorldState, hex: HexId) -> Result<Vec<HexId>, NavalAirError> {
    let scenario = world.static_scenario();
    let coordinate = scenario.hex_coord(hex).map_err(map_sim_error)?;
    odd_q_neighbors(coordinate, scenario.map_width(), scenario.map_height())
        .map(|(_, neighbor)| scenario.hex_id(neighbor).map_err(map_sim_error))
        .collect()
}

/// Returns `true` when `hex` is land that `power` may use and that has the facility that
/// `has_facility` looks for.
fn is_refuge(
    world: &WorldState,
    power: &MajorPowerId,
    hex: HexId,
    has_facility: fn(&sim_core::StaticHex) -> bool,
) -> Result<bool, NavalAirError> {
    let static_hex = world
        .static_scenario()
        .static_hex(hex)
        .map_err(map_sim_error)?;
    Ok(!static_hex.terrain.is_sea()
        && has_facility(static_hex)
        && hex_owner(world, hex).is_some_and(|owner| is_friendly(world, power, &owner)))
}

/// Finds the friendly port that a ship leaving `port` reaches through the fewest sea hexes, at
/// most `MAX_SHIP_EVACUATION_SEA_HEXES`; ties go to the lowest `HexId`.
///
/// # Errors
///
/// Returns `SimCoreError` when a hex cannot be read.
pub(crate) fn nearest_port_by_sea(
    world: &WorldState,
    power: &MajorPowerId,
    port: HexId,
) -> Result<Option<HexId>, NavalAirError> {
    let scenario = world.static_scenario();
    let mut visited = BTreeSet::new();
    let mut frontier = BTreeSet::from([port]);
    for _ in 0..MAX_SHIP_EVACUATION_SEA_HEXES {
        let mut next_frontier = BTreeSet::new();
        for hex in &frontier {
            for neighbor in neighbors(world, *hex)? {
                let is_sea = scenario
                    .static_hex(neighbor)
                    .map_err(map_sim_error)?
                    .terrain
                    .is_sea();
                if is_sea && visited.insert(neighbor) {
                    next_frontier.insert(neighbor);
                }
            }
        }
        let mut reachable_ports = BTreeSet::new();
        for sea_hex in &next_frontier {
            for neighbor in neighbors(world, *sea_hex)? {
                if is_refuge(world, power, neighbor, |hex| hex.port_level > 0)? {
                    reachable_ports.insert(neighbor);
                }
            }
        }
        if let Some(nearest_port) = reachable_ports.first() {
            return Ok(Some(*nearest_port));
        }
        if next_frontier.is_empty() {
            return Ok(None);
        }
        frontier = next_frontier;
    }
    Ok(None)
}

/// Finds the friendly airfield nearest to `airfield` within `range_hexes`; ties go to the
/// lowest `HexId`.
///
/// # Errors
///
/// Returns `SimCoreError` when a hex cannot be read.
pub(crate) fn nearest_airfield(
    world: &WorldState,
    power: &MajorPowerId,
    airfield: HexId,
    range_hexes: u16,
) -> Result<Option<HexId>, NavalAirError> {
    let scenario = world.static_scenario();
    let origin = scenario.hex_coord(airfield).map_err(map_sim_error)?;
    let mut nearest: Option<(u32, HexId)> = None;
    for hex in hexes_within(scenario, origin, range_hexes) {
        if hex == airfield || !is_refuge(world, power, hex, |hex| hex.airfield_level > 0)? {
            continue;
        }
        let coordinate = scenario.hex_coord(hex).map_err(map_sim_error)?;
        let candidate = (sim_core::hex_distance(origin, coordinate), hex);
        if nearest.is_none_or(|best| candidate < best) {
            nearest = Some(candidate);
        }
    }
    Ok(nearest.map(|(_, hex)| hex))
}
