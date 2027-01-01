//! The posture that the situation of a theatre calls for (design §2.3.2).

use sim_core::{HexCoord, StaticScenario, hex_distance};
use tactical_executor::OperationalPosture;

use crate::error::StandardAiError;
use crate::tuning::{
    BALANCED_STRENGTH_RATIO_PERCENT, ENEMY_STRENGTH_DISTANCE, OFFENSIVE_STRENGTH_RATIO_PERCENT,
};

use super::enemies::EnemyPresence;
use super::hex_map::HexMap;
use super::routes::RouteField;
use super::theaters::TheaterForces;
use super::unit_strength::{own_unit_strength, spotted_unit_strength, total_strength};

/// Chooses the posture of a theatre of a power at war that has a hostile hex in reach.
///
/// `routes_to_hostile_land` holds the land routes within reach of every hostile hex of the map.
pub(crate) fn posture_in_contact(
    scenario: &StaticScenario,
    map: &HexMap<'_>,
    enemies: &EnemyPresence<'_>,
    routes_to_hostile_land: &RouteField,
    theater: &TheaterForces<'_>,
) -> Result<OperationalPosture, StandardAiError> {
    let Some(enemy_strength) = nearby_enemy_strength(scenario, map, enemies, theater)? else {
        return Ok(OperationalPosture::Offensive);
    };
    let own_strength = total_strength(
        theater
            .ground_units
            .iter()
            .filter(|unit| routes_to_hostile_land.steps_from(unit.hex).is_some())
            .map(|unit| own_unit_strength(scenario, unit)),
    )?;
    Ok(posture_at_ratio(own_strength, enemy_strength))
}

/// Adds up the spotted hostile ground units near the units of `theater`; `None` when there is none.
fn nearby_enemy_strength(
    scenario: &StaticScenario,
    map: &HexMap<'_>,
    enemies: &EnemyPresence<'_>,
    theater: &TheaterForces<'_>,
) -> Result<Option<u64>, StandardAiError> {
    let unit_coords: Vec<HexCoord> = theater
        .ground_units
        .iter()
        .map(|unit| map.coord(unit.hex))
        .collect();
    let mut nearby_units = enemies
        .spotted_units()
        .iter()
        .filter(|enemy| {
            unit_coords
                .iter()
                .any(|&coord| hex_distance(coord, enemy.hex) <= ENEMY_STRENGTH_DISTANCE)
        })
        .peekable();
    if nearby_units.peek().is_none() {
        return Ok(None);
    }
    total_strength(nearby_units.map(|enemy| spotted_unit_strength(scenario, enemy))).map(Some)
}

/// Compares the ratio of own to enemy strength with the limits of the table.
fn posture_at_ratio(own_strength: u64, enemy_strength: u64) -> OperationalPosture {
    // In 128 bits neither product can overflow.
    let is_at_least = |ratio_percent: u32| {
        u128::from(own_strength) * 100 >= u128::from(enemy_strength) * u128::from(ratio_percent)
    };
    if is_at_least(OFFENSIVE_STRENGTH_RATIO_PERCENT) {
        OperationalPosture::Offensive
    } else if is_at_least(BALANCED_STRENGTH_RATIO_PERCENT) {
        OperationalPosture::Balanced
    } else {
        OperationalPosture::Defensive
    }
}
