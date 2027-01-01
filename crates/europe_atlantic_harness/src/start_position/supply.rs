//! Supply of the start position: the capitals and ground units that are in supply.

use std::collections::BTreeMap;

use ground_and_supply::recompute_supply;
use scenario_schema::{HexId, MajorPowerId, MinorNationId, NationId};
use sim_core::{GroundUnitLocation, SimError, WeatherState, WorldState};

use super::StartPositionError;

/// Supply level from which a hex is in supply: combat has no penalty and refit is allowed.
const IN_SUPPLY_LEVEL: u16 = 50;

/// Ground units of one major power and the minor nations aligned to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UnitsInSupply {
    /// Units on a hex with a supply level of at least 50.
    pub in_supply: u32,
    /// All units on the map.
    pub total: u32,
}

/// Supply of the start position under one weather.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SupplyReport {
    /// Whether the capital of each major power and each aligned minor nation is in supply.
    pub capitals: BTreeMap<NationId, bool>,
    /// Ground units in supply, by major power.
    pub ground_units: BTreeMap<MajorPowerId, UnitsInSupply>,
}

/// Computes supply under the pack's initial weather and reports on it.
pub(super) fn examine_initial_supply(
    start_world: &WorldState,
) -> Result<SupplyReport, StartPositionError> {
    examine_supply(start_world.clone(), "the initial weather")
}

/// Sets every weather zone to snow, computes supply and reports on it.
pub(super) fn examine_snow_supply(
    start_world: &WorldState,
) -> Result<SupplyReport, StartPositionError> {
    let mut snow_world = start_world.clone();
    for zone in start_world.diplomacy_weather().weather_zones.keys() {
        snow_world
            .set_weather_zone_state(zone, WeatherState::SnowBlizzard)
            .map_err(|source| StartPositionError::Snow {
                zone: zone.clone(),
                source,
            })?;
    }
    examine_supply(snow_world, "snow in every weather zone")
}

/// Computes supply in `world` and reports on it; `weather` names its weather in an error.
fn examine_supply(
    mut world: WorldState,
    weather: &'static str,
) -> Result<SupplyReport, StartPositionError> {
    recompute_supply(&mut world)
        .map_err(|source| StartPositionError::Supply { weather, source })?;
    Ok(SupplyReport {
        capitals: capitals_in_supply(&world)?,
        ground_units: ground_units_in_supply(&world)?,
    })
}

/// Tells for the capital of each major power and aligned minor nation whether it is in supply.
fn capitals_in_supply(world: &WorldState) -> Result<BTreeMap<NationId, bool>, StartPositionError> {
    let scenario = world.static_scenario();
    let major_capitals = scenario
        .major_power_defs()
        .iter()
        .map(|(power, definition)| {
            (
                NationId::Major { id: power.clone() },
                definition.capital_hex,
            )
        });
    let aligned_minor_capitals = scenario
        .minor_nation_defs()
        .iter()
        .filter(|(nation, _)| protector_of(world, nation).is_some())
        .map(|(nation, definition)| {
            let nation = NationId::Minor { id: nation.clone() };
            (nation, definition.capital_hex)
        });
    major_capitals
        .chain(aligned_minor_capitals)
        .map(|(nation, capital)| {
            let in_supply = world
                .hex_id(capital)
                .and_then(|hex| is_in_supply(world, hex))
                .map_err(|source| StartPositionError::CapitalHex {
                    nation: nation.clone(),
                    column: capital.x,
                    row: capital.y,
                    source,
                })?;
            Ok((nation, in_supply))
        })
        .collect()
}

/// Counts the ground units of each major power together with those of its aligned minor nations.
fn ground_units_in_supply(
    world: &WorldState,
) -> Result<BTreeMap<MajorPowerId, UnitsInSupply>, StartPositionError> {
    let major_powers = world.static_scenario().major_power_defs().keys();
    let mut counts: BTreeMap<MajorPowerId, UnitsInSupply> = major_powers
        .map(|power| (power.clone(), UnitsInSupply::default()))
        .collect();
    for (unit, state) in &world.entities().ground_units {
        let power = match &state.owner_nation {
            NationId::Major { id } => Some(id),
            NationId::Minor { id } => protector_of(world, id),
        };
        // Units of unaligned nations count for no power, and embarked units stand on no hex.
        let (Some(power), GroundUnitLocation::LandHex { hex }) = (power, &state.location) else {
            continue;
        };
        let in_supply =
            is_in_supply(world, *hex).map_err(|source| StartPositionError::UnitHex {
                unit: unit.clone(),
                hex: *hex,
                map_width: world.static_scenario().map_width(),
                source,
            })?;
        let count = counts.entry(power.clone()).or_default();
        count.total += 1;
        count.in_supply += u32::from(in_supply);
    }
    Ok(counts)
}

/// Returns the major power that a minor nation is aligned to, if any.
fn protector_of<'world>(
    world: &'world WorldState,
    nation: &MinorNationId,
) -> Option<&'world MajorPowerId> {
    let minor_nations = &world.diplomacy_weather().minor_nations;
    minor_nations.get(nation)?.controlling_major_power.as_ref()
}

/// Tells whether a hex has the supply level of a hex in supply.
fn is_in_supply(world: &WorldState, hex: HexId) -> Result<bool, SimError> {
    Ok(world.hex_dynamic(hex)?.supply_level >= IN_SUPPLY_LEVEL)
}
