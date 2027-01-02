//! Builds the `ScenarioReferenceDto` of a scenario bundle.

use scenario_schema::{
    AirWingTypeDef, GroundUnitTypeDef, HexCoord, MajorPowerId, MaterialMap, NationId,
    NavalShipTypeDef, ScenarioBundle, TechTrackDef, TechTrackId, UnitTypeId,
};
use sim_core::SafeI64;

use crate::BridgeError;
use crate::dto::error::BridgeErrorCode;
use crate::dto::scenario_reference::{
    AirUnitTypeDto, CityDto, DecisionDto, DecisionOptionDto, GroundUnitTypeDto,
    MaterialQuantitiesDto, NationDto, NavalUnitTypeDto, ScenarioReferenceDto, SeaZoneDto,
    TechTierModifiersDto, TechTrackDto, WeatherZoneDto,
};

/// Builds the reference data of `bundle`.
///
/// # Errors
///
/// `SCENARIO_LOAD_FAILED` when a figure of a unit type or a tech track lies outside the range a
/// JavaScript number holds exactly.
pub(crate) fn build_scenario_reference(
    bundle: &ScenarioBundle,
) -> Result<ScenarioReferenceDto, BridgeError> {
    let unit_types = &bundle.unit_types;
    Ok(ScenarioReferenceDto {
        nations: nations(bundle),
        ground_unit_types: collect_entries(&unit_types.ground, ground_unit_type)?,
        naval_unit_types: collect_entries(&unit_types.naval, naval_unit_type)?,
        air_unit_types: collect_entries(&unit_types.air, air_unit_type)?,
        tech_tracks: collect_entries(&bundle.tech.tracks, tech_track)?,
        cities: cities(bundle),
        sea_zones: sea_zones(bundle),
        weather_zones: weather_zones(bundle),
        decisions: decisions(bundle),
    })
}

/// Converts every definition of a map with `convert`, in identifier order.
fn collect_entries<'definitions, Identifier: 'definitions, Definition: 'definitions, Entry>(
    definitions: impl IntoIterator<Item = (&'definitions Identifier, &'definitions Definition)>,
    convert: fn(&Identifier, &Definition) -> Result<Entry, BridgeError>,
) -> Result<Vec<Entry>, BridgeError> {
    definitions
        .into_iter()
        .map(|(identifier, definition)| convert(identifier, definition))
        .collect()
}

/// Converts a signed 64-bit figure of a pack to the form JavaScript holds exactly.
fn safe_figure(figure: i64) -> Result<SafeI64, BridgeError> {
    SafeI64::new(figure).map_err(|_| {
        BridgeError::with_message(
            BridgeErrorCode::ScenarioLoadFailed,
            "a figure of the scenario lies outside the range a JavaScript number holds exactly",
        )
    })
}

/// Converts the quantities of a material map.
fn material_quantities(materials: &MaterialMap) -> Result<MaterialQuantitiesDto, BridgeError> {
    materials
        .iter()
        .map(|(material_id, quantity)| Ok((material_id.clone(), safe_figure(*quantity)?)))
        .collect()
}

/// Lists the nations, major powers first; a major power controls itself.
fn nations(bundle: &ScenarioBundle) -> Vec<NationDto> {
    let factions = &bundle.factions;
    let major_powers = factions
        .major_powers
        .iter()
        .map(|(major_power_id, definition)| NationDto {
            nation: NationId::Major {
                id: major_power_id.clone(),
            },
            side_id: definition.side_id.clone(),
            controlling_major_power_id: Some(major_power_id.clone()),
            capital_hex: definition.capital_hex,
            spawnable_midgame: false,
        });
    let minor_nations = factions
        .minor_nations
        .iter()
        .map(|(minor_nation_id, definition)| NationDto {
            nation: NationId::Minor {
                id: minor_nation_id.clone(),
            },
            side_id: definition.side_id.clone(),
            controlling_major_power_id: definition.controlling_major_power.clone(),
            capital_hex: definition.capital_hex,
            spawnable_midgame: definition.spawnable_midgame,
        });
    major_powers.chain(minor_nations).collect()
}

/// Converts one ground unit type.
fn ground_unit_type(
    unit_type_id: &UnitTypeId,
    definition: &GroundUnitTypeDef,
) -> Result<GroundUnitTypeDto, BridgeError> {
    Ok(GroundUnitTypeDto {
        unit_type_id: unit_type_id.clone(),
        max_strength: definition.max_strength,
        soft_attack: definition.soft_attack,
        hard_attack: definition.hard_attack,
        hardness_bps: definition.hardness_bps,
        defense: definition.defense,
        movement_points: definition.movement_points,
        sensor_range: definition.sensor_range,
        supply_use: definition.supply_use,
        fuel_use: definition.fuel_use,
        ic_cost: safe_figure(definition.ic_cost)?,
        manpower_cost: safe_figure(definition.manpower_cost)?,
        material_costs: material_quantities(&definition.material_costs)?,
        refit_material_costs: material_quantities(&definition.refit_material_costs)?,
        tech_track: definition.tech_track.clone(),
    })
}

/// Converts one ship type.
fn naval_unit_type(
    unit_type_id: &UnitTypeId,
    definition: &NavalShipTypeDef,
) -> Result<NavalUnitTypeDto, BridgeError> {
    Ok(NavalUnitTypeDto {
        unit_type_id: unit_type_id.clone(),
        max_hp: definition.max_hp,
        surface_attack: definition.surface_attack,
        anti_air: definition.anti_air,
        asw: definition.asw,
        armor: definition.armor,
        speed_knots: definition.speed_knots,
        range_hexes: definition.range_hexes,
        sensor_range: definition.sensor_range,
        fuel_use: definition.fuel_use,
        ship_class: definition.ship_class.into(),
        amphibious_capacity: definition.amphibious_capacity,
        ic_cost: safe_figure(definition.ic_cost)?,
        manpower_cost: safe_figure(definition.manpower_cost)?,
        material_costs: material_quantities(&definition.material_costs)?,
        refit_material_costs: material_quantities(&definition.refit_material_costs)?,
        tech_track: definition.tech_track.clone(),
    })
}

/// Converts one air wing type.
fn air_unit_type(
    unit_type_id: &UnitTypeId,
    definition: &AirWingTypeDef,
) -> Result<AirUnitTypeDto, BridgeError> {
    Ok(AirUnitTypeDto {
        unit_type_id: unit_type_id.clone(),
        max_strength: definition.max_strength,
        air_attack: definition.air_attack,
        ground_attack: definition.ground_attack,
        naval_attack: definition.naval_attack,
        strategic_bombing: definition.strategic_bombing,
        defense: definition.defense,
        range_hexes: definition.range_hexes,
        sensor_range: definition.sensor_range,
        fuel_use: definition.fuel_use,
        ic_cost: safe_figure(definition.ic_cost)?,
        manpower_cost: safe_figure(definition.manpower_cost)?,
        material_costs: material_quantities(&definition.material_costs)?,
        refit_material_costs: material_quantities(&definition.refit_material_costs)?,
        tech_track: definition.tech_track.clone(),
    })
}

/// Converts one tech track.
fn tech_track(
    tech_track_id: &TechTrackId,
    definition: &TechTrackDef,
) -> Result<TechTrackDto, BridgeError> {
    let tier_costs: Result<Vec<SafeI64>, BridgeError> = definition
        .tier_costs_ic
        .iter()
        .map(|cost| safe_figure(*cost))
        .collect();
    let tier_modifiers = definition
        .tier_modifiers
        .iter()
        .map(|modifiers| TechTierModifiersDto {
            attack_bonus_bps: modifiers.attack_bonus_bps,
            defense_bonus_bps: modifiers.defense_bonus_bps,
            movement_bonus: modifiers.movement_bonus,
            range_bonus: modifiers.range_bonus,
            sensor_bonus: modifiers.sensor_bonus,
            ic_efficiency_bps: modifiers.ic_efficiency_bps,
        });
    Ok(TechTrackDto {
        tech_track_id: tech_track_id.clone(),
        max_tier: definition.max_tier,
        tier_costs_ic: tier_costs?,
        tier_modifiers: tier_modifiers.collect(),
    })
}

/// Lists the hexes that have a city name.
fn cities(bundle: &ScenarioBundle) -> Vec<CityDto> {
    let map_width = u32::from(bundle.map.width).max(1);
    let hex_overrides = bundle.map.hex_overrides.iter();
    hex_overrides
        .filter_map(|(hex_id, hex_override)| {
            let name = hex_override.city_name.clone()?;
            // A hex identifier counts the hexes row by row from the north-west corner.
            let column = u16::try_from(hex_id.0 % map_width).ok()?;
            let row = u16::try_from(hex_id.0 / map_width).ok()?;
            Some(CityDto {
                hex: HexCoord::new(column, row),
                name,
            })
        })
        .collect()
}

/// Lists the sea zones with their neighbors.
fn sea_zones(bundle: &ScenarioBundle) -> Vec<SeaZoneDto> {
    let zones = bundle.map.sea_zones.iter();
    zones
        .map(|(sea_zone_id, zone)| SeaZoneDto {
            sea_zone_id: sea_zone_id.clone(),
            name: zone.name.clone(),
            adjacent_sea_zone_ids: zone.adjacent_sea_zones.clone(),
        })
        .collect()
}

/// Lists the weather zones.
fn weather_zones(bundle: &ScenarioBundle) -> Vec<WeatherZoneDto> {
    let zones = bundle.weather.zones.iter();
    zones
        .map(|(weather_zone_id, zone)| WeatherZoneDto {
            weather_zone_id: weather_zone_id.clone(),
            name: zone.name.clone(),
        })
        .collect()
}

/// Lists the events that ask a power to decide, without their conditions and effects.
fn decisions(bundle: &ScenarioBundle) -> Vec<DecisionDto> {
    let events = bundle.events.events.iter();
    events
        .filter_map(|(event_id, event)| {
            let prompt = event.decision_prompt.as_ref()?;
            let options = prompt
                .options
                .iter()
                .map(|(option_id, option)| DecisionOptionDto {
                    decision_option_id: option_id.clone(),
                    label_key: option.label_key.clone(),
                });
            Some(DecisionDto {
                event_id: event_id.clone(),
                major_power_id: MajorPowerId::clone(&prompt.target_major_power),
                prompt_key: prompt.prompt_key.clone(),
                default_option_id: prompt.default_option_id.clone(),
                options: options.collect(),
            })
        })
        .collect()
}
