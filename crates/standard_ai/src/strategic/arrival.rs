//! Where new forces arrive.

use std::cmp::Reverse;

use sim_core::{HexCoord, HexId};

use crate::planner_input::PlannerInput;
use crate::situation::PowerSituation;
use crate::situation::hex_map::HexMap;

use super::unit_catalogue::ForceClass;

/// Finds the arrival hex of new forces of `class`, or `None` when the power has no suitable hex in
/// supply.
pub(super) fn arrival_hex(
    input: &PlannerInput<'_>,
    situation: &PowerSituation<'_>,
    class: ForceClass,
) -> Option<HexCoord> {
    let map = &situation.map;
    match class {
        ForceClass::Ground => mustering_city(input, map),
        ForceClass::Air => largest_facility(map, |hex| map.airfield_level(hex)),
        ForceClass::Naval => largest_facility(map, |hex| map.port_level(hex)),
    }
}

/// Finds the capital or, when the power has lost it or supply does not reach it, the supplied own
/// city nearest to it, ties by hex.
fn mustering_city(input: &PlannerInput<'_>, map: &HexMap<'_>) -> Option<HexCoord> {
    let power = input
        .view
        .diplomacy
        .major_powers
        .get(input.major_power_id)?;
    let capital = power.capital_hex;
    let capital_hex = map.grid().id(capital);
    let supplied_cities = map
        .own_hexes()
        .filter(|&hex| Some(hex) == capital_hex || map.has_city(hex))
        .filter(|&hex| map.is_supplied(hex));
    map.nearest_to(capital, supplied_cities)
}

/// Finds the supplied own hex with the highest `level` of a facility, ties by hex. Level 0 means that
/// the hex has none.
fn largest_facility(map: &HexMap<'_>, level: impl Fn(HexId) -> u8) -> Option<HexCoord> {
    map.own_hexes()
        .map(|hex| (level(hex), Reverse(hex)))
        .filter(|(level, Reverse(hex))| *level > 0 && map.is_supplied(*hex))
        .max()
        .map(|(_, Reverse(hex))| map.coord(hex))
}
