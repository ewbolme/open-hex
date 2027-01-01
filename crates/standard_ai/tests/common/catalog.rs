//! The unit, weather and staff catalogue of the small scenarios.
//!
//! Every unit type costs at least as much industrial capacity as the engine spends on one item per
//! turn, so queue lengths follow from the capacity alone.

use std::collections::{BTreeMap, BTreeSet};

use sim_core::{
    AirWingTypeDef, BPS_SCALE, GroundUnitTypeDef, NavalShipClass, NavalShipTypeDef, RoleArchetype,
    Season, StaffStageDef, StaffStagePhase, UnitTypesSpec, WeatherSpec, WeatherState,
    WeatherZoneDef,
};

use super::scenario::{materials, slug};

/// Cheaper ground unit type; it needs no steel.
pub const INFANTRY: &str = "ground_type_1";
/// Costlier ground unit type; it needs steel.
pub const ARMOR: &str = "ground_type_2";
// The names of the ship and wing types carry no class: §2.3.2 reads classes from statistics only.
/// Warship of the escort class.
pub const DESTROYER: &str = "ship_type_1";
/// Warship that raids convoys.
pub const SUBMARINE: &str = "ship_type_2";
/// Costliest warship.
pub const BATTLESHIP: &str = "ship_type_3";
/// Unarmed ship that neither escorts nor raids.
pub const TRANSPORT: &str = "ship_type_4";
/// Wing whose strongest value is its attack on aircraft.
pub const FIGHTER: &str = "wing_type_1";
/// Wing whose strongest value is its attack on ground units.
pub const TACTICAL_BOMBER: &str = "wing_type_2";
/// Wing whose strongest value is strategic bombing.
pub const STRATEGIC_BOMBER: &str = "wing_type_3";
/// Wing whose strongest value is its attack on ships.
pub const NAVAL_PATROL: &str = "wing_type_4";
/// Mission range of every wing type; the ferry range is three times as long.
pub const WING_RANGE: u32 = 6;

/// Builds one weather zone that is clear in every season, so that no weather roll changes a test.
pub fn clear_weather() -> WeatherSpec {
    let seasons = [
        Season::Spring,
        Season::Summer,
        Season::Autumn,
        Season::Winter,
    ];
    let zone = WeatherZoneDef {
        name: "Temperate".to_owned(),
        initial_weather: WeatherState::Clear,
        transitions: seasons.map(|season| (season, [BPS_SCALE, 0, 0, 0])).into(),
    };
    WeatherSpec {
        zones: BTreeMap::from([(slug("temperate"), zone)]),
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
    let stages = [
        ("report", StaffStagePhase::Report, commanders.clone()),
        ("strategic", StaffStagePhase::Strategic, leaders),
        ("operational", StaffStagePhase::Operational, commanders),
    ];
    stages
        .into_iter()
        .map(|(name, phase, roles)| StaffStageDef {
            stage_id: slug(name),
            phase,
            roles,
        })
        .collect()
}

/// Builds the unit catalogue.
pub fn unit_types() -> UnitTypesSpec {
    let transport = NavalShipTypeDef {
        surface_attack: 0,
        ..ship_type(NavalShipClass::Transport, 0, 65)
    };
    UnitTypesSpec {
        ground: BTreeMap::from([
            (slug(INFANTRY), ground_type(60, &[("coal", 1)])),
            (slug(ARMOR), ground_type(80, &[("steel", 1)])),
        ]),
        naval: BTreeMap::from([
            (slug(DESTROYER), ship_type(NavalShipClass::Surface, 12, 60)),
            (slug(SUBMARINE), ship_type(NavalShipClass::Submarine, 0, 70)),
            (slug(BATTLESHIP), ship_type(NavalShipClass::Capital, 0, 90)),
            (slug(TRANSPORT), transport),
        ]),
        air: BTreeMap::from([
            (slug(FIGHTER), wing_type([20, 2, 2, 2])),
            (slug(TACTICAL_BOMBER), wing_type([2, 20, 2, 2])),
            (slug(STRATEGIC_BOMBER), wing_type([2, 2, 2, 20])),
            (slug(NAVAL_PATROL), wing_type([2, 2, 20, 2])),
        ]),
    }
}

/// Builds a ground unit type; both types fight equally well.
fn ground_type(ic_cost: i64, material_costs: &[(&str, i64)]) -> GroundUnitTypeDef {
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
        ic_cost,
        manpower_cost: 100,
        material_costs: materials(material_costs),
        refit_material_costs: BTreeMap::new(),
        tech_track: None,
    }
}

/// Builds a ship type of the class `ship_class`; only `asw` and the class tell its duty.
fn ship_type(ship_class: NavalShipClass, asw: u16, ic_cost: i64) -> NavalShipTypeDef {
    NavalShipTypeDef {
        max_hp: 100,
        surface_attack: 10,
        anti_air: 4,
        asw,
        armor: 6,
        speed_knots: 6,
        range_hexes: 8,
        sensor_range: 2,
        fuel_use: 1,
        ship_class,
        amphibious_capacity: 0,
        ic_cost,
        manpower_cost: 100,
        material_costs: materials(&[("steel", 1)]),
        refit_material_costs: BTreeMap::new(),
        tech_track: None,
    }
}

/// Builds a wing type from its attack on aircraft, ground units and ships and its strategic
/// bombing, in this order.
fn wing_type(
    [air_attack, ground_attack, naval_attack, strategic_bombing]: [u16; 4],
) -> AirWingTypeDef {
    AirWingTypeDef {
        max_strength: 100,
        air_attack,
        ground_attack,
        naval_attack,
        strategic_bombing,
        defense: 10,
        range_hexes: WING_RANGE as u16,
        sensor_range: 1,
        fuel_use: 1,
        ic_cost: 60,
        manpower_cost: 100,
        material_costs: materials(&[("coal", 1)]),
        refit_material_costs: BTreeMap::new(),
        tech_track: None,
    }
}
