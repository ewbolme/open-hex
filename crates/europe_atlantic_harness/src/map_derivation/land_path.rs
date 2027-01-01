//! The hexes that a rail or road line runs through.

use std::collections::{BTreeMap, VecDeque};
use std::iter;

use scenario_schema::{HexCoord, odd_q_neighbors};

use super::MapDerivationError;
use crate::map_source::{MapSource, TransportLine};

/// Returns the hexes of a line in order, along a shortest land path between its waypoints.
pub(super) fn line_hexes(
    source: &MapSource,
    line: &TransportLine,
) -> Result<Vec<HexCoord>, MapDerivationError> {
    if let Some(waypoint) = line
        .waypoints
        .iter()
        .find(|waypoint| !source.is_land(**waypoint))
    {
        return Err(MapDerivationError::WaypointOnSea {
            line_name: line.name.clone(),
            waypoint: *waypoint,
        });
    }
    let mut hexes: Vec<HexCoord> = line.waypoints.first().copied().into_iter().collect();
    for (from, to) in line.waypoints.iter().zip(line.waypoints.iter().skip(1)) {
        let path = land_path(source, *from, *to).ok_or_else(|| MapDerivationError::NoLandPath {
            line_name: line.name.clone(),
            from: *from,
            to: *to,
        })?;
        // The path's first hex is the last one of the path before it.
        hexes.extend(path.into_iter().skip(1));
    }
    Ok(hexes)
}

/// Returns a shortest path over land with both ends included, or `None` when there is none.
///
/// Of equally short paths it always takes the same one, because the search visits neighbours in
/// the fixed order of `odd_q_neighbors`.
fn land_path(source: &MapSource, start: HexCoord, goal: HexCoord) -> Option<Vec<HexCoord>> {
    let mut previous_hexes: BTreeMap<HexCoord, Option<HexCoord>> = [(start, None)].into();
    let mut frontier = VecDeque::from([start]);
    while !previous_hexes.contains_key(&goal) {
        let current = frontier.pop_front()?;
        for (_, neighbour) in odd_q_neighbors(current, source.width, source.height) {
            if source.is_land(neighbour) && !previous_hexes.contains_key(&neighbour) {
                previous_hexes.insert(neighbour, Some(current));
                frontier.push_back(neighbour);
            }
        }
    }
    let mut path: Vec<HexCoord> =
        iter::successors(Some(goal), |hex| previous_hexes.get(hex).copied().flatten()).collect();
    path.reverse();
    Some(path)
}
