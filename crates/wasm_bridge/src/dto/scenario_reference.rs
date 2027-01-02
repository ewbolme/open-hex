//! The constant public data of a scenario that a screen needs to explain what it shows.

use std::collections::{BTreeMap, BTreeSet};

use scenario_schema::{
    DecisionOptionId, EventId, HexCoord, MajorPowerId, MaterialId, NationId, SeaZoneId, SideId,
    TechTrackId, UnitTypeId, WeatherZoneId,
};
use serde::Serialize;
use sim_core::SafeI64;

/// Quantities of materials by material, with figures that JavaScript can hold.
pub type MaterialQuantitiesDto = BTreeMap<MaterialId, SafeI64>;

/// One nation at the start of the scenario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct NationDto {
    /// The nation: a major power or a minor nation.
    pub nation: NationId,
    /// The side it starts on.
    pub side_id: SideId,
    /// The major power that controls it at the start: itself for a major power, `null` for a
    /// minor nation that no major power controls.
    pub controlling_major_power_id: Option<MajorPowerId>,
    /// Its capital.
    pub capital_hex: HexCoord,
    /// Whether it can enter the game after the start.
    pub spawnable_midgame: bool,
}

/// A ground unit type: its identifier and every field of `GroundUnitTypeDef`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
#[allow(missing_docs)]
pub struct GroundUnitTypeDto {
    pub unit_type_id: UnitTypeId,
    pub max_strength: u16,
    pub soft_attack: u16,
    pub hard_attack: u16,
    pub hardness_bps: u16,
    pub defense: u16,
    pub movement_points: u8,
    pub sensor_range: u8,
    pub supply_use: u16,
    pub fuel_use: u16,
    pub ic_cost: SafeI64,
    pub manpower_cost: SafeI64,
    pub material_costs: MaterialQuantitiesDto,
    pub refit_material_costs: MaterialQuantitiesDto,
    pub tech_track: Option<TechTrackId>,
}

/// The classes of ships, as in `scenario_schema::NavalShipClass`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum NavalShipClassDto {
    Surface,
    Capital,
    Carrier,
    Submarine,
    Transport,
}

impl From<scenario_schema::NavalShipClass> for NavalShipClassDto {
    fn from(ship_class: scenario_schema::NavalShipClass) -> Self {
        use scenario_schema::NavalShipClass as Upstream;
        match ship_class {
            Upstream::Surface => Self::Surface,
            Upstream::Capital => Self::Capital,
            Upstream::Carrier => Self::Carrier,
            Upstream::Submarine => Self::Submarine,
            Upstream::Transport => Self::Transport,
        }
    }
}

/// A ship type: its identifier and every field of `NavalShipTypeDef`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
#[allow(missing_docs)]
pub struct NavalUnitTypeDto {
    pub unit_type_id: UnitTypeId,
    pub max_hp: u16,
    pub surface_attack: u16,
    pub anti_air: u16,
    pub asw: u16,
    pub armor: u16,
    pub speed_knots: u8,
    pub range_hexes: u16,
    pub sensor_range: u8,
    pub fuel_use: u16,
    pub ship_class: NavalShipClassDto,
    pub amphibious_capacity: u8,
    pub ic_cost: SafeI64,
    pub manpower_cost: SafeI64,
    pub material_costs: MaterialQuantitiesDto,
    pub refit_material_costs: MaterialQuantitiesDto,
    pub tech_track: Option<TechTrackId>,
}

/// An air wing type: its identifier and every field of `AirWingTypeDef`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
#[allow(missing_docs)]
pub struct AirUnitTypeDto {
    pub unit_type_id: UnitTypeId,
    pub max_strength: u16,
    pub air_attack: u16,
    pub ground_attack: u16,
    pub naval_attack: u16,
    pub strategic_bombing: u16,
    pub defense: u16,
    pub range_hexes: u16,
    pub sensor_range: u8,
    pub fuel_use: u16,
    pub ic_cost: SafeI64,
    pub manpower_cost: SafeI64,
    pub material_costs: MaterialQuantitiesDto,
    pub refit_material_costs: MaterialQuantitiesDto,
    pub tech_track: Option<TechTrackId>,
}

/// What one tier of a tech track changes, as in `scenario_schema::TechTierModifiers`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
#[allow(missing_docs)]
pub struct TechTierModifiersDto {
    pub attack_bonus_bps: i32,
    pub defense_bonus_bps: i32,
    pub movement_bonus: i8,
    pub range_bonus: i16,
    pub sensor_bonus: i8,
    pub ic_efficiency_bps: i32,
}

/// A tech track: its identifier and every field of `TechTrackDef`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct TechTrackDto {
    /// Identifier of the track.
    pub tech_track_id: TechTrackId,
    /// Number of tiers.
    pub max_tier: u8,
    /// Cost of each tier in industrial capacity.
    pub tier_costs_ic: Vec<SafeI64>,
    /// What each tier changes.
    pub tier_modifiers: Vec<TechTierModifiersDto>,
}

/// A hex that has a city name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct CityDto {
    /// Where the city is.
    pub hex: HexCoord,
    /// Its name.
    pub name: String,
}

/// A sea zone with its neighbors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct SeaZoneDto {
    /// Identifier of the zone.
    pub sea_zone_id: SeaZoneId,
    /// Its name.
    pub name: String,
    /// The zones next to it.
    pub adjacent_sea_zone_ids: BTreeSet<SeaZoneId>,
}

/// A weather zone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct WeatherZoneDto {
    /// Identifier of the zone.
    pub weather_zone_id: WeatherZoneId,
    /// Its name.
    pub name: String,
}

/// One answer a power can give to a decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct DecisionOptionDto {
    /// Identifier of the answer.
    pub decision_option_id: DecisionOptionId,
    /// The English text of the answer.
    pub label_key: String,
}

/// An event that asks a power to decide, without its conditions and effects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct DecisionDto {
    /// Identifier of the event.
    pub event_id: EventId,
    /// The power that is asked.
    pub major_power_id: MajorPowerId,
    /// The English text of the question.
    pub prompt_key: String,
    /// The answer taken when the power gives none.
    pub default_option_id: DecisionOptionId,
    /// The answers, in identifier order.
    pub options: Vec<DecisionOptionDto>,
}

/// `ScenarioReferenceDto` of design §2.7.1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct ScenarioReferenceDto {
    /// Every nation, major powers first, in identifier order.
    pub nations: Vec<NationDto>,
    /// Every ground unit type.
    pub ground_unit_types: Vec<GroundUnitTypeDto>,
    /// Every ship type.
    pub naval_unit_types: Vec<NavalUnitTypeDto>,
    /// Every air wing type.
    pub air_unit_types: Vec<AirUnitTypeDto>,
    /// Every tech track.
    pub tech_tracks: Vec<TechTrackDto>,
    /// Every hex with a city name.
    pub cities: Vec<CityDto>,
    /// Every sea zone.
    pub sea_zones: Vec<SeaZoneDto>,
    /// Every weather zone.
    pub weather_zones: Vec<WeatherZoneDto>,
    /// Every event that asks a power to decide.
    pub decisions: Vec<DecisionDto>,
}
