//! Which units garrison a threatened victory hex.

use std::collections::{BTreeMap, BTreeSet};

use sim_core::{HexId, UnitId};

use crate::tuning::GARRISON_THREAT_DISTANCE;

use super::enemies::EnemyPresence;
use super::hex_map::HexMap;
use super::theaters::TheaterForces;

/// Tells whether `hex` is an own hex with victory points and the enemy near it.
pub(crate) fn is_threatened_victory_hex(
    map: &HexMap<'_>,
    enemies: &EnemyPresence<'_>,
    hex: HexId,
) -> bool {
    map.is_own(hex)
        && map.victory_points(hex) > 0
        && enemies
            .distance_from(hex)
            .is_some_and(|distance| distance <= GARRISON_THREAT_DISTANCE)
}

/// Finds the unit that stands on each threatened victory hex of the power; of several units on one
/// hex the one with the lowest identifier.
pub(crate) fn find_garrisons<'a>(
    map: &HexMap<'_>,
    enemies: &EnemyPresence<'_>,
    theaters: &[TheaterForces<'a>],
) -> BTreeSet<&'a UnitId> {
    let mut garrison_by_hex: BTreeMap<HexId, &UnitId> = BTreeMap::new();
    for land_unit in theaters.iter().flat_map(|theater| &theater.ground_units) {
        if is_threatened_victory_hex(map, enemies, land_unit.hex) {
            let unit_id = &land_unit.unit.unit_id;
            garrison_by_hex
                .entry(land_unit.hex)
                .and_modify(|garrison| *garrison = (*garrison).min(unit_id))
                .or_insert(unit_id);
        }
    }
    garrison_by_hex.into_values().collect()
}
