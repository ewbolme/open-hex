//! Shared land movement point step costs (`ValidationView`-safe and live authoritative) and
//! deterministic mechanized fuel cost helpers (`G-3`, `G-4`, `INV-1`, `INV-2`).

use fog_of_war::{ValidationError, ValidationErrorCode, ValidationView};
use sim_core::{
    HexDir, HexId, StaticHex, StaticScenario, TerrainType, WeatherState, WorldState,
    odd_q_neighbors,
};

use crate::MAX_AIR_INTERDICTION;
use crate::error::{GroundError, GroundErrorCode, map_sim_error};

/// Returns the base land movement point cost of entering `terrain`.
const fn base_terrain_movement_cost(terrain: TerrainType) -> u8 {
    match terrain {
        TerrainType::Plains | TerrainType::Desert | TerrainType::Urban => 1,
        TerrainType::Forest | TerrainType::Hills | TerrainType::Tundra => 2,
        TerrainType::Marsh | TerrainType::Mountain => 3,
        TerrainType::Coastal | TerrainType::Ocean => 1,
    }
}

/// Returns the destination weather movement point surcharge (`MudRain | SnowBlizzard = +1`).
const fn weather_movement_penalty(weather: WeatherState) -> u8 {
    match weather {
        WeatherState::Clear | WeatherState::RoughSeasStorm => 0,
        WeatherState::MudRain | WeatherState::SnowBlizzard => 1,
    }
}

/// Resolves the [`HexDir`] from `from` to adjacent `to`, returning `None` if not adjacent.
pub(crate) fn direction_between_coordinates(
    scenario: &StaticScenario,
    from: HexId,
    to: HexId,
) -> Result<Option<HexDir>, sim_core::SimError> {
    let from_coordinate = scenario.hex_coord(from)?;
    let to_coordinate = scenario.hex_coord(to)?;
    if from == to {
        return Ok(None);
    }
    for (direction, neighbor_coordinate) in
        odd_q_neighbors(from_coordinate, scenario.map_width(), scenario.map_height())
    {
        if neighbor_coordinate == to_coordinate {
            return Ok(Some(direction));
        }
    }
    Ok(None)
}

/// Shared land step movement point formula applying terrain, road/rail discount, river/strait
/// crossing, destination weather, and clamped destination air interdiction.
pub(crate) fn compute_step_movement_cost(
    from_static: &StaticHex,
    to_static: &StaticHex,
    direction: HexDir,
    to_weather: WeatherState,
    effective_interdiction: u16,
) -> u8 {
    let base_cost = base_terrain_movement_cost(to_static.terrain);
    let both_improved =
        (from_static.rail || from_static.road) && (to_static.rail || to_static.road);
    let discounted_base = if both_improved {
        base_cost.saturating_sub(1).max(1)
    } else {
        base_cost
    };
    let crossing_cost = if from_static.has_river(direction) || from_static.has_strait(direction) {
        1
    } else {
        0
    };
    let weather_cost = weather_movement_penalty(to_weather);
    let interdiction_cost = if effective_interdiction.min(MAX_AIR_INTERDICTION) >= 50 {
        1
    } else {
        0
    };

    discounted_base
        .saturating_add(crossing_cost)
        .saturating_add(weather_cost)
        .saturating_add(interdiction_cost)
        .max(1)
}

/// Computes the single-step land movement point cost from `from` to `to` using strictly allowlisted
/// [`ValidationView`] visibility (treating unseen `air_interdiction` as `0`).
///
/// # Errors
///
/// Returns [`ValidationErrorCode::OutOfBounds`] when either hex is out of scenario bounds,
/// [`ValidationErrorCode::InvalidTarget`] when `from` and `to` are not adjacent,
/// [`ValidationErrorCode::InvalidTerrain`] when either hex is sea, or
/// [`ValidationErrorCode::RuleViolation`] when the destination weather zone is missing.
pub fn step_movement_cost_visible(
    view: &ValidationView<'_>,
    scenario: &StaticScenario,
    from: HexId,
    to: HexId,
) -> Result<u8, ValidationError> {
    let from_static = scenario.static_hex(from).map_err(|_| {
        ValidationError::new(
            ValidationErrorCode::OutOfBounds,
            "origin hex lies outside scenario bounds",
        )
    })?;
    let to_static = scenario.static_hex(to).map_err(|_| {
        ValidationError::new(
            ValidationErrorCode::OutOfBounds,
            "destination hex lies outside scenario bounds",
        )
    })?;
    let direction = direction_between_coordinates(scenario, from, to)
        .map_err(|_| {
            ValidationError::new(
                ValidationErrorCode::OutOfBounds,
                "movement step hex lies outside scenario bounds",
            )
        })?
        .ok_or_else(|| {
            ValidationError::new(
                ValidationErrorCode::InvalidTarget,
                "movement step endpoints are not adjacent",
            )
        })?;
    if !from_static.terrain.is_land() || !to_static.terrain.is_land() {
        return Err(ValidationError::new(
            ValidationErrorCode::InvalidTerrain,
            "ground movement step requires land origin and destination hexes",
        ));
    }

    let weather_zone_id = scenario
        .weather_zone_for_slot(to_static.weather_zone)
        .map_err(|_| {
            ValidationError::new(
                ValidationErrorCode::RuleViolation,
                "destination weather zone slot is invalid",
            )
        })?;
    let destination_weather = view.weather_state(weather_zone_id).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::RuleViolation,
            "destination weather zone state is missing",
        )
    })?;
    let visible_interdiction = view
        .hex_view(to)
        .and_then(|hex_view| hex_view.air_interdiction)
        .unwrap_or(0);

    Ok(compute_step_movement_cost(
        from_static,
        to_static,
        direction,
        destination_weather,
        visible_interdiction,
    ))
}

/// Computes the authoritative single-step land movement point cost on `world`, optionally using a
/// caller-supplied interdiction override (for visible-only Phase 1 checks vs live Phase 1 step
/// simulation).
pub(crate) fn step_movement_cost_world(
    world: &WorldState,
    from: HexId,
    to: HexId,
    interdiction_override: Option<u16>,
) -> Result<u8, GroundError> {
    let scenario = world.static_scenario();
    let from_static = scenario.static_hex(from).map_err(map_sim_error)?;
    let to_static = scenario.static_hex(to).map_err(map_sim_error)?;
    let direction = direction_between_coordinates(scenario, from, to)
        .map_err(map_sim_error)?
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "movement step endpoints are not adjacent",
            )
        })?;
    if !from_static.terrain.is_land() || !to_static.terrain.is_land() {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "ground movement step requires land origin and destination hexes",
        ));
    }

    let weather_zone_id = scenario
        .weather_zone_for_slot(to_static.weather_zone)
        .map_err(map_sim_error)?;
    let destination_weather = world
        .diplomacy_weather()
        .weather_zones
        .get(weather_zone_id)
        .copied()
        .ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "destination weather zone state is missing",
            )
        })?;
    let interdiction = match interdiction_override {
        Some(override_interdiction) => override_interdiction,
        None => {
            world
                .hex_dynamic(to)
                .map_err(map_sim_error)?
                .air_interdiction
        }
    };

    Ok(compute_step_movement_cost(
        from_static,
        to_static,
        direction,
        destination_weather,
        interdiction,
    ))
}

/// Computes deterministic mechanized fuel consumption for moving a ground unit across a path.
///
/// Takes the unit's full-move `fuel_use` from effective ground stats, the movement points
/// actually spent (`mp_spent`), and the unit's per-turn maximum movement allowance (`max_mp`).
///
/// Returns a non-negative `i64` fuel cost computed via total, panic-free integer arithmetic:
/// - Returns `0` when `fuel_use == 0` (non-mechanized unit) or `mp_spent == 0`.
/// - Returns `i64::from(fuel_use)` when `fuel_use > 0`, `mp_spent > 0`, and `max_mp == 0`.
/// - Otherwise applies ceiling proportional rounding
///   `((fuel_use * mp_spent + max_mp - 1) / max_mp).max(1)` so spending a full `max_mp` move
///   consumes exactly `fuel_use` and any positive mechanized movement consumes at least `1` fuel.
pub fn move_fuel_cost(fuel_use: u16, mp_spent: u8, max_mp: u8) -> i64 {
    if fuel_use == 0 || mp_spent == 0 {
        return 0;
    }
    if max_mp == 0 {
        return i64::from(fuel_use);
    }
    let scaled_numerator = i64::from(fuel_use) * i64::from(mp_spent) + i64::from(max_mp) - 1;
    (scaled_numerator / i64::from(max_mp)).max(1)
}

/// Computes deterministic mechanized fuel consumption for executing a deliberate ground attack.
///
/// Takes the attacking unit's full-move `fuel_use` from effective ground stats.
///
/// Returns a non-negative `i64` fuel cost computed via total, panic-free integer arithmetic:
/// - Returns `0` when `fuel_use == 0` (non-mechanized unit).
/// - Otherwise applies ceiling half-rounding `(i64::from(fuel_use) + 1) / 2` so every positive
///   `fuel_use` incurs at least `1` fuel.
pub fn attack_fuel_cost(fuel_use: u16) -> i64 {
    if fuel_use == 0 {
        0
    } else {
        (i64::from(fuel_use) + 1) / 2
    }
}
