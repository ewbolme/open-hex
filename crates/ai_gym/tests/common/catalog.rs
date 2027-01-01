//! Unit types, weather and staff cycle of the border war.

use std::collections::{BTreeMap, BTreeSet};

use sim_core::{
    AirWingTypeDef, BPS_SCALE, GroundUnitTypeDef, NavalShipClass, NavalShipTypeDef, RoleArchetype,
    Season, StaffStageDef, StaffStagePhase, UnitTypesSpec, WeatherSpec, WeatherState,
    WeatherZoneDef,
};

use super::scenario::{materials, slug};

/// The only ground unit type: four movement points and a cost of 50 capacity.
pub const INFANTRY: &str = "infantry";
/// Ship that carries one ground unit.
pub const TRANSPORT: &str = "transport";
/// Wing with a ground-attack value of 2.
pub const FIGHTER: &str = "fighter";
/// Wing with a ground-attack value of 20.
pub const BOMBER: &str = "bomber";
/// Weather zone of every hex that names no other one. It is always clear there.
pub const CLEAR_ZONE: &str = "clear";
/// Weather zone with a storm that never ends.
pub const STORM_ZONE: &str = "stormy";
/// Weather zone that is clear in the first round and has a storm in every later one.
pub const TURNING_ZONE: &str = "turning";

/// Builds the unit catalogue.
pub fn unit_types() -> UnitTypesSpec {
    UnitTypesSpec {
        ground: BTreeMap::from([(slug(INFANTRY), infantry())]),
        naval: BTreeMap::from([(slug(TRANSPORT), transport())]),
        air: BTreeMap::from([(slug(FIGHTER), wing(20, 2)), (slug(BOMBER), wing(2, 20))]),
    }
}

/// Builds the ground unit type. One item costs what the engine spends on an item in one turn.
fn infantry() -> GroundUnitTypeDef {
    GroundUnitTypeDef {
        max_strength: 100,
        soft_attack: 12,
        hard_attack: 12,
        hardness_bps: 2_000,
        defense: 12,
        movement_points: 4,
        sensor_range: 4,
        supply_use: 1,
        fuel_use: 0,
        ic_cost: 50,
        manpower_cost: 100,
        material_costs: materials(&[("coal", 1)]),
        refit_material_costs: BTreeMap::new(),
        tech_track: None,
    }
}

/// Builds the ship type.
fn transport() -> NavalShipTypeDef {
    NavalShipTypeDef {
        max_hp: 100,
        surface_attack: 0,
        anti_air: 1,
        asw: 0,
        armor: 1,
        speed_knots: 6,
        range_hexes: 12,
        sensor_range: 2,
        fuel_use: 1,
        ship_class: NavalShipClass::Transport,
        amphibious_capacity: 1,
        ic_cost: 50,
        manpower_cost: 100,
        material_costs: materials(&[("coal", 1)]),
        refit_material_costs: BTreeMap::new(),
        tech_track: None,
    }
}

/// Builds a wing type from its attack on aircraft and on ground units.
fn wing(air_attack: u16, ground_attack: u16) -> AirWingTypeDef {
    AirWingTypeDef {
        max_strength: 100,
        air_attack,
        ground_attack,
        naval_attack: 1,
        strategic_bombing: 1,
        defense: 10,
        range_hexes: 12,
        sensor_range: 1,
        fuel_use: 1,
        ic_cost: 50,
        manpower_cost: 100,
        material_costs: materials(&[("coal", 1)]),
        refit_material_costs: BTreeMap::new(),
        tech_track: None,
    }
}

/// Builds the weather: one zone that is always clear, one that always has a storm and one that
/// turns from the one to the other.
pub fn weather() -> WeatherSpec {
    WeatherSpec {
        zones: BTreeMap::from([
            (
                slug(CLEAR_ZONE),
                zone(WeatherState::Clear, [BPS_SCALE, 0, 0, 0]),
            ),
            (
                slug(STORM_ZONE),
                zone(WeatherState::SnowBlizzard, [0, 0, BPS_SCALE, 0]),
            ),
            (
                slug(TURNING_ZONE),
                zone(WeatherState::Clear, [0, 0, BPS_SCALE, 0]),
            ),
        ]),
    }
}

/// Builds a zone whose weather starts as `weather` and is drawn with the given chances, in the
/// order of the weather states, in every later round.
fn zone(weather: WeatherState, chances: [u16; 4]) -> WeatherZoneDef {
    let seasons = [
        Season::Spring,
        Season::Summer,
        Season::Autumn,
        Season::Winter,
    ];
    WeatherZoneDef {
        name: "Region".to_owned(),
        initial_weather: weather,
        transitions: seasons.map(|season| (season, chances)).into(),
    }
}

/// Builds the staff cycle that the schema asks of every scenario.
pub fn staff_cycle() -> Vec<StaffStageDef> {
    let commanders = BTreeSet::from([RoleArchetype::TheaterBranchCommander]);
    let leaders = BTreeSet::from([
        RoleArchetype::CivilianLeadership,
        RoleArchetype::IntelligenceOffice,
        RoleArchetype::HighCommand,
    ]);
    [
        ("report", StaffStagePhase::Report, commanders.clone()),
        ("strategic", StaffStagePhase::Strategic, leaders),
        ("operational", StaffStagePhase::Operational, commanders),
    ]
    .into_iter()
    .map(|(name, phase, roles)| StaffStageDef {
        stage_id: slug(name),
        phase,
        roles,
    })
    .collect()
}
