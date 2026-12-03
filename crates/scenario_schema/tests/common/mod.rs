#![allow(dead_code)]

//! Target-agnostic synthetic scenario pack builders, minimal PNG generators,
//! deterministic ZIP helpers, and native-only temporary directory helpers.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Write};

use scenario_schema::{
    AirWingId, AirWingPlacement, AirWingTypeDef, AssetManifest, AssetVersion, AtlasDef,
    AttachmentId, CANONICAL_HASH_VERSION, CalendarSpec, CanonicalHexOverride, CommandNodeDef,
    CommandNodeId, CommandNodeKind, ConditionExpr, ConvoyRouteDef, ConvoyRouteId,
    DecisionOptionDef, DecisionOptionId, DecisionSpec, DeclarativeEventDef, DepositDef,
    DepositPlacement, EconomySpec, EventEffect, EventId, EventsSpec, FactionsSpec, FactoryRules,
    FixedAttachmentPlacement, GroundUnitPlacement, GroundUnitTypeDef, HexCoord, HexDir,
    HexOverride, InitialAlignment, MajorPowerDef, MajorPowerId, MapBundle, MaterialId, MaterialMap,
    MinorNationDef, MinorNationId, MobilizationUnitDef, NationEconomyInit, NationId,
    NavalShipClass, NavalShipPlacement, NavalShipTypeDef, OobSpec, PackFiles, PlayableSide,
    PortShipPlacement, RULESET_VERSION, RawEconomySpec, RawMapSpec, RoleArchetype, RoleBindingDef,
    RoleId, RolesSpec, SCHEMA_VERSION, ScenarioBundle, ScenarioBundleHash, ScenarioError,
    ScenarioManifest, ScenarioMeta, ScenarioWarning, SeaZoneDef, SeaZoneId, Season, ShipId,
    SideDef, SideId, SpriteRef, StaffStageDef, StaffStagePhase, StageId, TaskForceId,
    TaskForcePlacement, TechSpec, TechTierModifiers, TechTrackDef, TechTrackId, TerrainType,
    UnitId, UnitTypeId, UnitTypesSpec, WeatherSpec, WeatherState, WeatherZoneDef, WeatherZoneId,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

/// Serialization format for synthetic packs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Json,
    Toml,
}

impl Format {
    pub const fn ext(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Toml => "toml",
        }
    }

    pub const fn manifest_name(self) -> &'static str {
        match self {
            Self::Json => "scenario.json",
            Self::Toml => "scenario.toml",
        }
    }
}

pub fn weather_zone_id(s: &str) -> WeatherZoneId {
    WeatherZoneId::new(s).expect("valid test WeatherZoneId")
}

pub fn sea_zone_id(s: &str) -> SeaZoneId {
    SeaZoneId::new(s).expect("valid test SeaZoneId")
}

pub fn side_id(s: &str) -> SideId {
    SideId::new(s).expect("valid test SideId")
}

pub fn major_id(s: &str) -> MajorPowerId {
    MajorPowerId::new(s).expect("valid test MajorPowerId")
}

pub fn minor_id(s: &str) -> MinorNationId {
    MinorNationId::new(s).expect("valid test MinorNationId")
}

pub fn unit_type_id(s: &str) -> UnitTypeId {
    UnitTypeId::new(s).expect("valid test UnitTypeId")
}

pub fn cmd_id(s: &str) -> CommandNodeId {
    CommandNodeId::new(s).expect("valid test CommandNodeId")
}

pub fn unit_id(s: &str) -> UnitId {
    UnitId::new(s).expect("valid test UnitId")
}

pub fn ship_id(s: &str) -> ShipId {
    ShipId::new(s).expect("valid test ShipId")
}

pub fn tf_id(s: &str) -> TaskForceId {
    TaskForceId::new(s).expect("valid test TaskForceId")
}

pub fn air_id(s: &str) -> AirWingId {
    AirWingId::new(s).expect("valid test AirWingId")
}

pub fn attach_id(s: &str) -> AttachmentId {
    AttachmentId::new(s).expect("valid test AttachmentId")
}

pub fn convoy_id(s: &str) -> ConvoyRouteId {
    ConvoyRouteId::new(s).expect("valid test ConvoyRouteId")
}

pub fn tech_id(s: &str) -> TechTrackId {
    TechTrackId::new(s).expect("valid test TechTrackId")
}

pub fn event_id(s: &str) -> EventId {
    EventId::new(s).expect("valid test EventId")
}

pub fn opt_id(s: &str) -> DecisionOptionId {
    DecisionOptionId::new(s).expect("valid test DecisionOptionId")
}

pub fn stage_id(s: &str) -> StageId {
    StageId::new(s).expect("valid test StageId")
}

pub fn role_id(s: &str) -> RoleId {
    RoleId::new(s).expect("valid test RoleId")
}

pub fn mat_id(s: &str) -> MaterialId {
    MaterialId::new(s).expect("valid test MaterialId")
}

pub fn materials(pairs: &[(&str, i64)]) -> MaterialMap {
    pairs.iter().map(|&(k, v)| (mat_id(k), v)).collect()
}

pub fn major_nation(s: &str) -> NationId {
    NationId::Major { id: major_id(s) }
}

pub fn minor_nation(s: &str) -> NationId {
    NationId::Minor { id: minor_id(s) }
}

/// Converts any `Serialize` value into a TOML string by projecting through `serde_json::Value`
/// -> `toml::Value` (dropping `Null` fields and ordering scalars before sub-tables so
/// `toml::ser::Error::ValueAfterTable` never occurs).
pub fn to_toml_string<T: Serialize>(value: &T) -> String {
    let json_val = serde_json::to_value(value).expect("serialize to json::Value");
    let toml_val = json_to_toml_value(json_val).expect("root value must be non-null");
    toml::to_string_pretty(&toml_val).expect("serialize toml::Value")
}

fn json_to_toml_value(v: serde_json::Value) -> Option<toml::Value> {
    match v {
        serde_json::Value::Null => None,
        serde_json::Value::Bool(b) => Some(toml::Value::Boolean(b)),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(toml::Value::Integer(i))
            } else if let Some(u) = n.as_u64() {
                Some(toml::Value::Integer(
                    i64::try_from(u).expect("u64 fits in i64 for test TOML"),
                ))
            } else {
                panic!("unexpected float in scenario schema test fixture");
            }
        }
        serde_json::Value::String(s) => Some(toml::Value::String(s)),
        serde_json::Value::Array(arr) => Some(toml::Value::Array(
            arr.into_iter().filter_map(json_to_toml_value).collect(),
        )),
        serde_json::Value::Object(map) => {
            let mut tbl = toml::map::Map::new();
            for (k, val) in map {
                if let Some(tv) = json_to_toml_value(val) {
                    tbl.insert(k, tv);
                }
            }
            Some(toml::Value::Table(tbl))
        }
    }
}

pub fn serialize_for_format<T: Serialize>(value: &T, format: Format) -> Vec<u8> {
    match format {
        Format::Json => serde_json::to_vec_pretty(value).expect("serialize json"),
        Format::Toml => to_toml_string(value).into_bytes(),
    }
}

/// Complete mutable synthetic scenario pack fixture.
#[derive(Debug, Clone)]
pub struct PackFixture {
    pub format: Format,
    pub manifest: ScenarioManifest,
    pub map: RawMapSpec,
    pub weather: WeatherSpec,
    pub factions: FactionsSpec,
    pub unit_types: UnitTypesSpec,
    pub oob: OobSpec,
    pub economy: RawEconomySpec,
    pub tech: TechSpec,
    pub events: EventsSpec,
    pub roles: RolesSpec,
    pub assets: Option<AssetManifest>,
    pub png_files: BTreeMap<String, Vec<u8>>,
    pub extra_files: BTreeMap<String, Vec<u8>>,
    pub raw_overrides: BTreeMap<String, Vec<u8>>,
}

impl PackFixture {
    /// Constructs a complete, statically valid baseline scenario pack covering all 9 domain
    /// modules, 3-tier factions (`Allies`/`Axis`, `MajorPower`, aligned/unaligned/`spawnable_midgame`
    /// `MinorNation`), command trees, ground/port/task-force/air/attachment/mobilization OOB,
    /// deposits, convoys, tech affinities, declarative events + decisions, and staff cycles.
    pub fn minimal(format: Format) -> Self {
        let ext = format.ext();
        let manifest = ScenarioManifest {
            scenario_id: "europe_mini".to_owned(),
            display_name: "Europe Mini Test".to_owned(),
            schema_version: SCHEMA_VERSION.to_owned(),
            ruleset_version: RULESET_VERSION.to_owned(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
            license: Some("MIT".to_owned()),
            attribution: Some("Open Hex Test Fixtures".to_owned()),
            calendar: CalendarSpec {
                start_year: 1939,
                start_month: 9,
                start_day: 1,
                days_per_round: 14,
                max_rounds: 52,
            },
            files: PackFiles {
                map: format!("data/map.{ext}"),
                weather: format!("data/weather.{ext}"),
                factions: format!("data/factions.{ext}"),
                unit_types: format!("data/unit_types.{ext}"),
                oob: format!("data/oob.{ext}"),
                economy: format!("data/economy.{ext}"),
                tech: format!("data/tech.{ext}"),
                events: format!("data/events.{ext}"),
                roles: format!("data/roles.{ext}"),
                assets: None,
            },
        };

        let mut transitions = BTreeMap::new();
        transitions.insert(Season::Spring, [5_000, 3_000, 1_000, 1_000]);
        transitions.insert(Season::Summer, [7_000, 2_000, 0, 1_000]);
        transitions.insert(Season::Autumn, [4_000, 4_000, 1_000, 1_000]);
        transitions.insert(Season::Winter, [2_000, 2_000, 4_000, 2_000]);

        let mut weather_zones = BTreeMap::new();
        weather_zones.insert(
            weather_zone_id("temperate"),
            WeatherZoneDef {
                name: "Temperate Europe".to_owned(),
                initial_weather: WeatherState::Clear,
                transitions,
            },
        );
        let weather = WeatherSpec {
            zones: weather_zones,
        };

        let mut sea_zones = BTreeMap::new();
        sea_zones.insert(
            sea_zone_id("sz_west"),
            SeaZoneDef {
                name: "Western Atlantic".to_owned(),
                adjacent_sea_zones: BTreeSet::from([sea_zone_id("sz_east")]),
            },
        );
        sea_zones.insert(
            sea_zone_id("sz_east"),
            SeaZoneDef {
                name: "Eastern Atlantic".to_owned(),
                adjacent_sea_zones: BTreeSet::from([sea_zone_id("sz_west")]),
            },
        );

        let hex_overrides = vec![
            // Column x = 0 (Allies + Neutral land)
            HexOverride {
                terrain: Some(TerrainType::Urban),
                initial_owner: Some(major_nation("usa")),
                city_name: Some("Washington".to_owned()),
                victory_points: 10,
                civilian_factories: 2,
                military_factories: 2,
                airfield_level: 1,
                river_edges: BTreeSet::from([HexDir::SE]),
                ..default_hex_override(0, 0)
            },
            HexOverride {
                terrain: Some(TerrainType::Urban),
                initial_owner: Some(major_nation("uk")),
                city_name: Some("London".to_owned()),
                victory_points: 10,
                civilian_factories: 2,
                military_factories: 2,
                airfield_level: 2,
                ..default_hex_override(0, 1)
            },
            HexOverride {
                terrain: Some(TerrainType::Forest),
                initial_owner: Some(minor_nation("canada")),
                city_name: Some("Ottawa".to_owned()),
                victory_points: 3,
                civilian_factories: 1,
                military_factories: 1,
                ..default_hex_override(0, 2)
            },
            HexOverride {
                terrain: Some(TerrainType::Hills),
                initial_owner: Some(minor_nation("norway")),
                city_name: Some("Oslo".to_owned()),
                victory_points: 2,
                ..default_hex_override(0, 3)
            },
            // Column x = 1 (Allies + Neutral coast)
            HexOverride {
                initial_owner: Some(major_nation("usa")),
                port_level: 2,
                depot_level: 1,
                rail: true,
                road: true,
                river_edges: BTreeSet::from([HexDir::NW]),
                ..default_hex_override(1, 0)
            },
            HexOverride {
                initial_owner: Some(major_nation("uk")),
                fort_level: 1,
                road: true,
                ..default_hex_override(1, 1)
            },
            HexOverride {
                initial_owner: Some(major_nation("uk")),
                port_level: 2,
                rail: true,
                ..default_hex_override(1, 2)
            },
            HexOverride {
                initial_owner: Some(minor_nation("norway")),
                ..default_hex_override(1, 3)
            },
            // Column x = 2 (Coastal sea: top 2 sz_west, bottom 2 sz_east)
            sea_override(2, 0, TerrainType::Coastal, "sz_west"),
            sea_override(2, 1, TerrainType::Coastal, "sz_west"),
            sea_override(2, 2, TerrainType::Coastal, "sz_east"),
            sea_override(2, 3, TerrainType::Coastal, "sz_east"),
            // Column x = 3 (Ocean sea: sz_east)
            sea_override(3, 0, TerrainType::Ocean, "sz_east"),
            sea_override(3, 1, TerrainType::Ocean, "sz_east"),
            sea_override(3, 2, TerrainType::Ocean, "sz_east"),
            sea_override(3, 3, TerrainType::Ocean, "sz_east"),
            // Column x = 4 (Axis coast + unowned (4,3) omitted as default Plains)
            HexOverride {
                initial_owner: Some(major_nation("germany")),
                port_level: 2,
                airfield_level: 2,
                depot_level: 1,
                ..default_hex_override(4, 0)
            },
            HexOverride {
                initial_owner: Some(major_nation("germany")),
                fort_level: 1,
                rail: true,
                road: true,
                strait_edges: BTreeSet::from([HexDir::SE]),
                ..default_hex_override(4, 1)
            },
            HexOverride {
                initial_owner: Some(major_nation("germany")),
                road: true,
                ..default_hex_override(4, 2)
            },
            // Column x = 5 (Axis inland + (5,3) omitted as default Plains)
            HexOverride {
                terrain: Some(TerrainType::Urban),
                initial_owner: Some(major_nation("germany")),
                city_name: Some("Berlin".to_owned()),
                victory_points: 12,
                civilian_factories: 3,
                military_factories: 3,
                rail: true,
                road: true,
                ..default_hex_override(5, 0)
            },
            HexOverride {
                terrain: Some(TerrainType::Forest),
                initial_owner: Some(major_nation("germany")),
                strait_edges: BTreeSet::from([HexDir::NW]),
                ..default_hex_override(5, 1)
            },
            HexOverride {
                terrain: Some(TerrainType::Mountain),
                initial_owner: Some(major_nation("germany")),
                ..default_hex_override(5, 2)
            },
        ];

        let map = RawMapSpec {
            width: 6,
            height: 4,
            default_terrain: TerrainType::Plains,
            default_weather_zone: weather_zone_id("temperate"),
            default_sea_zone_id: None,
            sea_zones,
            hex_overrides,
        };

        let mut sides = BTreeMap::new();
        sides.insert(
            side_id("allies"),
            SideDef::Playable {
                side: PlayableSide::Allies,
            },
        );
        sides.insert(
            side_id("axis"),
            SideDef::Playable {
                side: PlayableSide::Axis,
            },
        );
        sides.insert(side_id("neutral_norway"), SideDef::Neutral);
        sides.insert(side_id("neutral_poland"), SideDef::Neutral);

        let mut major_powers = BTreeMap::new();
        major_powers.insert(
            major_id("uk"),
            MajorPowerDef {
                side_id: side_id("allies"),
                initial_belligerent: true,
                initial_morale_bps: 8_000,
                initial_mobilization_bps: 6_000,
                capitulation_threshold_bps: 2_000,
                capital_hex: HexCoord::new(0, 1),
            },
        );
        major_powers.insert(
            major_id("usa"),
            MajorPowerDef {
                side_id: side_id("allies"),
                initial_belligerent: false,
                initial_morale_bps: 7_500,
                initial_mobilization_bps: 3_000,
                capitulation_threshold_bps: 1_500,
                capital_hex: HexCoord::new(0, 0),
            },
        );
        major_powers.insert(
            major_id("germany"),
            MajorPowerDef {
                side_id: side_id("axis"),
                initial_belligerent: true,
                initial_morale_bps: 8_500,
                initial_mobilization_bps: 8_000,
                capitulation_threshold_bps: 2_000,
                capital_hex: HexCoord::new(5, 0),
            },
        );

        let mut minor_nations = BTreeMap::new();
        minor_nations.insert(
            minor_id("canada"),
            MinorNationDef {
                side_id: side_id("allies"),
                controlling_major_power: Some(major_id("uk")),
                default_command_node_id: Some(cmd_id("uk_theater_west")),
                initial_belligerent: true,
                initial_alignment: None,
                initial_morale_bps: 7_500,
                initial_mobilization_bps: 5_000,
                capitulation_threshold_bps: 2_000,
                capital_hex: HexCoord::new(0, 2),
                spawnable_midgame: false,
            },
        );
        minor_nations.insert(
            minor_id("norway"),
            MinorNationDef {
                side_id: side_id("neutral_norway"),
                controlling_major_power: None,
                default_command_node_id: None,
                initial_belligerent: false,
                initial_alignment: Some(InitialAlignment {
                    side: PlayableSide::Allies,
                    bps: 2_500,
                }),
                initial_morale_bps: 6_000,
                initial_mobilization_bps: 2_000,
                capitulation_threshold_bps: 3_000,
                capital_hex: HexCoord::new(0, 3),
                spawnable_midgame: false,
            },
        );
        minor_nations.insert(
            minor_id("poland"),
            MinorNationDef {
                side_id: side_id("neutral_poland"),
                controlling_major_power: None,
                default_command_node_id: None,
                initial_belligerent: false,
                initial_alignment: None,
                initial_morale_bps: 7_000,
                initial_mobilization_bps: 4_000,
                capitulation_threshold_bps: 2_500,
                capital_hex: HexCoord::new(5, 2),
                spawnable_midgame: true,
            },
        );

        let factions = FactionsSpec {
            sides,
            major_powers,
            minor_nations,
        };

        let mut tracks = BTreeMap::new();
        tracks.insert(
            tech_id("armor"),
            TechTrackDef {
                max_tier: 2,
                tier_costs_ic: vec![100, 200],
                tier_modifiers: vec![
                    TechTierModifiers {
                        attack_bonus_bps: 500,
                        defense_bonus_bps: 300,
                        movement_bonus: 1,
                        range_bonus: 0,
                        sensor_bonus: 0,
                        ic_efficiency_bps: 0,
                    },
                    TechTierModifiers {
                        attack_bonus_bps: 1_000,
                        defense_bonus_bps: 600,
                        movement_bonus: 1,
                        range_bonus: 0,
                        sensor_bonus: 1,
                        ic_efficiency_bps: -200,
                    },
                ],
            },
        );
        tracks.insert(
            tech_id("naval_doctrine"),
            TechTrackDef {
                max_tier: 1,
                tier_costs_ic: vec![120],
                tier_modifiers: vec![TechTierModifiers {
                    attack_bonus_bps: 400,
                    defense_bonus_bps: 400,
                    movement_bonus: 0,
                    range_bonus: 2,
                    sensor_bonus: 1,
                    ic_efficiency_bps: 0,
                }],
            },
        );
        let mut national_affinities = BTreeMap::new();
        national_affinities.insert(
            major_id("germany"),
            BTreeMap::from([(tech_id("armor"), 12_000)]),
        );
        national_affinities.insert(
            major_id("uk"),
            BTreeMap::from([(tech_id("naval_doctrine"), 11_500)]),
        );
        let tech = TechSpec {
            tracks,
            national_affinities,
            initial_tech_tiers: BTreeMap::new(),
        };

        let mut ground = BTreeMap::new();
        ground.insert(
            unit_type_id("infantry_div"),
            GroundUnitTypeDef {
                max_strength: 100,
                soft_attack: 12,
                hard_attack: 4,
                hardness_bps: 1_500,
                defense: 14,
                movement_points: 3,
                sensor_range: 1,
                supply_use: 2,
                fuel_use: 0,
                ic_cost: 10,
                manpower_cost: 1_000,
                material_costs: materials(&[("raw_materials", 5)]),
                refit_material_costs: BTreeMap::new(),
                tech_track: None,
            },
        );
        ground.insert(
            unit_type_id("armor_div"),
            GroundUnitTypeDef {
                max_strength: 100,
                soft_attack: 18,
                hard_attack: 16,
                hardness_bps: 7_000,
                defense: 12,
                movement_points: 5,
                sensor_range: 2,
                supply_use: 4,
                fuel_use: 5,
                ic_cost: 25,
                manpower_cost: 800,
                material_costs: materials(&[("raw_materials", 15), ("steel", 10)]),
                refit_material_costs: materials(&[("steel", 2)]),
                tech_track: Some(tech_id("armor")),
            },
        );
        let mut naval = BTreeMap::new();
        naval.insert(
            unit_type_id("destroyer"),
            NavalShipTypeDef {
                max_hp: 100,
                surface_attack: 10,
                anti_air: 8,
                asw: 15,
                armor: 5,
                speed_knots: 34,
                range_hexes: 12,
                sensor_range: 2,
                fuel_use: 3,
                ship_class: NavalShipClass::Surface,
                amphibious_capacity: 0,
                ic_cost: 20,
                manpower_cost: 300,
                material_costs: materials(&[("steel", 8)]),
                refit_material_costs: BTreeMap::new(),
                tech_track: Some(tech_id("naval_doctrine")),
            },
        );
        let mut air = BTreeMap::new();
        air.insert(
            unit_type_id("fighter_wing"),
            AirWingTypeDef {
                max_strength: 100,
                air_attack: 18,
                ground_attack: 4,
                naval_attack: 2,
                strategic_bombing: 0,
                defense: 14,
                range_hexes: 6,
                sensor_range: 3,
                fuel_use: 4,
                ic_cost: 18,
                manpower_cost: 200,
                material_costs: materials(&[("aluminum", 6)]),
                refit_material_costs: BTreeMap::new(),
                tech_track: None,
            },
        );
        let unit_types = UnitTypesSpec { ground, naval, air };

        let mut command_nodes = BTreeMap::new();
        command_nodes.insert(
            cmd_id("uk_nhc"),
            CommandNodeDef {
                major_power_id: major_id("uk"),
                parent: None,
                kind: CommandNodeKind::NationalHighCommand,
            },
        );
        command_nodes.insert(
            cmd_id("uk_theater_west"),
            CommandNodeDef {
                major_power_id: major_id("uk"),
                parent: Some(cmd_id("uk_nhc")),
                kind: CommandNodeKind::TheaterBranchCommand,
            },
        );
        command_nodes.insert(
            cmd_id("uk_hq_1"),
            CommandNodeDef {
                major_power_id: major_id("uk"),
                parent: Some(cmd_id("uk_theater_west")),
                kind: CommandNodeKind::FieldHq {
                    hex: HexCoord::new(1, 1),
                },
            },
        );
        command_nodes.insert(
            cmd_id("usa_nhc"),
            CommandNodeDef {
                major_power_id: major_id("usa"),
                parent: None,
                kind: CommandNodeKind::NationalHighCommand,
            },
        );
        command_nodes.insert(
            cmd_id("usa_theater_atl"),
            CommandNodeDef {
                major_power_id: major_id("usa"),
                parent: Some(cmd_id("usa_nhc")),
                kind: CommandNodeKind::TheaterBranchCommand,
            },
        );
        command_nodes.insert(
            cmd_id("ger_nhc"),
            CommandNodeDef {
                major_power_id: major_id("germany"),
                parent: None,
                kind: CommandNodeKind::NationalHighCommand,
            },
        );
        command_nodes.insert(
            cmd_id("ger_theater_west"),
            CommandNodeDef {
                major_power_id: major_id("germany"),
                parent: Some(cmd_id("ger_nhc")),
                kind: CommandNodeKind::TheaterBranchCommand,
            },
        );
        command_nodes.insert(
            cmd_id("ger_hq_1"),
            CommandNodeDef {
                major_power_id: major_id("germany"),
                parent: Some(cmd_id("ger_theater_west")),
                kind: CommandNodeKind::FieldHq {
                    hex: HexCoord::new(4, 1),
                },
            },
        );

        let mut ground_units = BTreeMap::new();
        ground_units.insert(
            unit_id("uk_inf_1"),
            GroundUnitPlacement {
                unit_type_id: unit_type_id("infantry_div"),
                owner_nation: major_nation("uk"),
                command_node_id: cmd_id("uk_hq_1"),
                hex: HexCoord::new(0, 1),
                strength_bps: 10_000,
                experience_bps: 2_000,
            },
        );
        ground_units.insert(
            unit_id("can_inf_1"),
            GroundUnitPlacement {
                unit_type_id: unit_type_id("infantry_div"),
                owner_nation: minor_nation("canada"),
                command_node_id: cmd_id("uk_theater_west"),
                hex: HexCoord::new(0, 2),
                strength_bps: 9_000,
                experience_bps: 1_500,
            },
        );
        ground_units.insert(
            unit_id("ger_arm_1"),
            GroundUnitPlacement {
                unit_type_id: unit_type_id("armor_div"),
                owner_nation: major_nation("germany"),
                command_node_id: cmd_id("ger_hq_1"),
                hex: HexCoord::new(5, 0),
                strength_bps: 10_000,
                experience_bps: 3_000,
            },
        );

        let mut port_ships = BTreeMap::new();
        port_ships.insert(
            ship_id("hms_dd_1"),
            PortShipPlacement {
                unit_type_id: unit_type_id("destroyer"),
                owner_nation: major_nation("uk"),
                command_node_id: cmd_id("uk_theater_west"),
                port_hex: HexCoord::new(1, 2),
                hp_bps: 10_000,
            },
        );
        port_ships.insert(
            ship_id("uss_dd_1"),
            PortShipPlacement {
                unit_type_id: unit_type_id("destroyer"),
                owner_nation: major_nation("usa"),
                command_node_id: cmd_id("usa_theater_atl"),
                port_hex: HexCoord::new(1, 0),
                hp_bps: 10_000,
            },
        );

        let mut task_forces = BTreeMap::new();
        task_forces.insert(
            tf_id("tf_home"),
            TaskForcePlacement {
                owner_nation: major_nation("uk"),
                command_node_id: cmd_id("uk_theater_west"),
                sea_hex: HexCoord::new(2, 1),
                ships: BTreeMap::from([(
                    ship_id("hms_dd_2"),
                    NavalShipPlacement {
                        unit_type_id: unit_type_id("destroyer"),
                        hp_bps: 10_000,
                    },
                )]),
            },
        );
        task_forces.insert(
            tf_id("tf_km"),
            TaskForcePlacement {
                owner_nation: major_nation("germany"),
                command_node_id: cmd_id("ger_theater_west"),
                sea_hex: HexCoord::new(3, 1),
                ships: BTreeMap::from([(
                    ship_id("kms_dd_1"),
                    NavalShipPlacement {
                        unit_type_id: unit_type_id("destroyer"),
                        hp_bps: 10_000,
                    },
                )]),
            },
        );

        let mut air_wings = BTreeMap::new();
        air_wings.insert(
            air_id("raf_1"),
            AirWingPlacement {
                unit_type_id: unit_type_id("fighter_wing"),
                owner_nation: major_nation("uk"),
                command_node_id: cmd_id("uk_theater_west"),
                airfield_hex: HexCoord::new(0, 1),
                strength_bps: 10_000,
            },
        );
        air_wings.insert(
            air_id("lw_1"),
            AirWingPlacement {
                unit_type_id: unit_type_id("fighter_wing"),
                owner_nation: major_nation("germany"),
                command_node_id: cmd_id("ger_theater_west"),
                airfield_hex: HexCoord::new(4, 0),
                strength_bps: 10_000,
            },
        );

        let fixed_attachments = vec![
            FixedAttachmentPlacement {
                id: attach_id("ger_fort_1"),
                owner_power: major_id("germany"),
                hex: HexCoord::new(4, 1),
                fort_bonus: 2,
                aa_rating: 5,
                coastal_battery: 4,
            },
            FixedAttachmentPlacement {
                id: attach_id("uk_coastal_1"),
                owner_power: major_id("uk"),
                hex: HexCoord::new(1, 1),
                fort_bonus: 1,
                aa_rating: 4,
                coastal_battery: 6,
            },
        ];

        let mut minor_mobilization_forces = BTreeMap::new();
        minor_mobilization_forces.insert(
            minor_id("norway"),
            vec![MobilizationUnitDef {
                unit_type_id: unit_type_id("infantry_div"),
                hex: HexCoord::new(1, 3),
            }],
        );
        minor_mobilization_forces.insert(
            minor_id("poland"),
            vec![MobilizationUnitDef {
                unit_type_id: unit_type_id("infantry_div"),
                hex: HexCoord::new(5, 2),
            }],
        );

        let oob = OobSpec {
            command_nodes,
            ground_units,
            port_ships,
            task_forces,
            air_wings,
            fixed_attachments,
            minor_mobilization_forces,
        };

        let mut initial_stockpiles = BTreeMap::new();
        initial_stockpiles.insert(
            major_id("uk"),
            NationEconomyInit {
                materials: materials(&[("raw_materials", 500), ("steel", 200)]),
                fuel: 300,
                manpower: 10_000,
            },
        );
        initial_stockpiles.insert(
            major_id("usa"),
            NationEconomyInit {
                materials: materials(&[
                    ("raw_materials", 1_000),
                    ("steel", 500),
                    ("aluminum", 200),
                ]),
                fuel: 800,
                manpower: 20_000,
            },
        );
        initial_stockpiles.insert(
            major_id("germany"),
            NationEconomyInit {
                materials: materials(&[("raw_materials", 400), ("steel", 300)]),
                fuel: 250,
                manpower: 12_000,
            },
        );

        let factory_rules = FactoryRules {
            ic_per_military_factory: 10,
            input_recipe: materials(&[("raw_materials", 2)]),
            conversion_ic_cost: 20,
            min_mobilization_bps_for_conversion: 5_000,
            new_military_factory_ic_cost: 50,
            mine_build_ic_cost: 30,
            infra_repair_ic_cost: 15,
        };

        let deposits = vec![
            DepositPlacement {
                coord: HexCoord::new(4, 0), // HexId(4)
                yield_per_turn: materials(&[("steel", 20)]),
                fuel_yield: 5,
                starts_developed: true,
            },
            DepositPlacement {
                coord: HexCoord::new(4, 1), // HexId(10)
                yield_per_turn: materials(&[("raw_materials", 30)]),
                fuel_yield: 0,
                starts_developed: false,
            },
        ];

        let mut convoy_routes = BTreeMap::new();
        convoy_routes.insert(
            convoy_id("atlantic_lend_lease"),
            ConvoyRouteDef {
                sender: major_id("usa"),
                receiver: major_id("uk"),
                origin_port: HexCoord::new(1, 0),
                dest_port: HexCoord::new(1, 2),
                sea_zone_path: vec![sea_zone_id("sz_west"), sea_zone_id("sz_east")],
                materials: materials(&[("steel", 25)]),
                fuel: 40,
            },
        );

        let economy = RawEconomySpec {
            initial_stockpiles,
            factory_rules,
            deposits,
            convoy_routes,
        };

        let mut event_map = BTreeMap::new();
        let mut decision_options = BTreeMap::new();
        decision_options.insert(
            opt_id("opt_join"),
            DecisionOptionDef {
                label_key: "opt.usa.join".to_owned(),
                effects: vec![
                    EventEffect::SetBelligerent {
                        nation: major_nation("usa"),
                        belligerent: true,
                    },
                    EventEffect::GrantResources {
                        major_power: major_id("uk"),
                        materials: materials(&[("steel", 50)]),
                        fuel: 100,
                        manpower: 0,
                    },
                    EventEffect::TransferHexes {
                        hexes: vec![HexCoord::new(4, 3)],
                        new_owner: major_nation("uk"),
                    },
                ],
            },
        );
        decision_options.insert(
            opt_id("opt_neutral"),
            DecisionOptionDef {
                label_key: "opt.usa.neutral".to_owned(),
                effects: vec![EventEffect::SetDecisionFlag {
                    flag: "usa_stayed_neutral".to_owned(),
                    value: true,
                }],
            },
        );
        event_map.insert(
            event_id("ev_usa_entry"),
            DeclarativeEventDef {
                one_shot: true,
                condition: ConditionExpr::All {
                    conditions: vec![
                        ConditionExpr::TurnAtLeast { turn: 2 },
                        ConditionExpr::DateAtLeast {
                            year: 1940,
                            month: 2,
                            day: 29,
                        },
                    ],
                },
                decision_prompt: Some(DecisionSpec {
                    target_major_power: major_id("usa"),
                    prompt_key: "prompt.usa.entry".to_owned(),
                    default_option_id: opt_id("opt_join"),
                    options: decision_options,
                }),
                effects: vec![EventEffect::AdjustMorale {
                    nation: major_nation("uk"),
                    delta_bps: 500,
                }],
            },
        );
        event_map.insert(
            event_id("ev_norway_align"),
            DeclarativeEventDef {
                one_shot: true,
                condition: ConditionExpr::AlignmentAtLeast {
                    minor_nation: minor_id("norway"),
                    side: PlayableSide::Allies,
                    threshold_bps: 5_000,
                },
                decision_prompt: None,
                effects: vec![
                    EventEffect::AlignMinor {
                        minor_nation: minor_id("norway"),
                        controlling_major_power: major_id("uk"),
                    },
                    EventEffect::SpawnUnit {
                        unit: MobilizationUnitDef {
                            unit_type_id: unit_type_id("infantry_div"),
                            hex: HexCoord::new(0, 3),
                        },
                        owner_nation: minor_nation("norway"),
                        command_node_id: None,
                    },
                ],
            },
        );
        event_map.insert(
            event_id("ev_poland_spawn"),
            DeclarativeEventDef {
                one_shot: true,
                condition: ConditionExpr::HexControlledBy {
                    hex: HexCoord::new(5, 2),
                    side: side_id("allies"),
                },
                decision_prompt: None,
                effects: vec![EventEffect::SpawnMinorNation {
                    minor_nation: minor_id("poland"),
                    controlling_major_power: major_id("uk"),
                }],
            },
        );
        let events = EventsSpec { events: event_map };

        let staff_cycle = vec![
            StaffStageDef {
                stage_id: stage_id("stage_report"),
                phase: StaffStagePhase::Report,
                roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
            },
            StaffStageDef {
                stage_id: stage_id("stage_strat_intel"),
                phase: StaffStagePhase::Strategic,
                roles: BTreeSet::from([
                    RoleArchetype::CivilianLeadership,
                    RoleArchetype::IntelligenceOffice,
                ]),
            },
            StaffStageDef {
                stage_id: stage_id("stage_strat_hc"),
                phase: StaffStagePhase::Strategic,
                roles: BTreeSet::from([RoleArchetype::HighCommand]),
            },
            StaffStageDef {
                stage_id: stage_id("stage_ops"),
                phase: StaffStagePhase::Operational,
                roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
            },
        ];

        let mut power_roles = BTreeMap::new();
        power_roles.insert(
            major_id("uk"),
            BTreeMap::from([
                (
                    role_id("civilian"),
                    RoleBindingDef {
                        archetype: RoleArchetype::CivilianLeadership,
                        command_node_id: cmd_id("uk_nhc"),
                    },
                ),
                (
                    role_id("intel"),
                    RoleBindingDef {
                        archetype: RoleArchetype::IntelligenceOffice,
                        command_node_id: cmd_id("uk_nhc"),
                    },
                ),
                (
                    role_id("high_cmd"),
                    RoleBindingDef {
                        archetype: RoleArchetype::HighCommand,
                        command_node_id: cmd_id("uk_nhc"),
                    },
                ),
                (
                    role_id("theater_west"),
                    RoleBindingDef {
                        archetype: RoleArchetype::TheaterBranchCommander,
                        command_node_id: cmd_id("uk_theater_west"),
                    },
                ),
            ]),
        );
        power_roles.insert(
            major_id("usa"),
            BTreeMap::from([
                (
                    role_id("high_cmd"),
                    RoleBindingDef {
                        archetype: RoleArchetype::HighCommand,
                        command_node_id: cmd_id("usa_nhc"),
                    },
                ),
                (
                    role_id("theater_atl"),
                    RoleBindingDef {
                        archetype: RoleArchetype::TheaterBranchCommander,
                        command_node_id: cmd_id("usa_theater_atl"),
                    },
                ),
            ]),
        );
        power_roles.insert(
            major_id("germany"),
            BTreeMap::from([
                (
                    role_id("high_cmd"),
                    RoleBindingDef {
                        archetype: RoleArchetype::HighCommand,
                        command_node_id: cmd_id("ger_nhc"),
                    },
                ),
                (
                    role_id("theater_west"),
                    RoleBindingDef {
                        archetype: RoleArchetype::TheaterBranchCommander,
                        command_node_id: cmd_id("ger_theater_west"),
                    },
                ),
            ]),
        );
        let roles = RolesSpec {
            staff_cycle,
            power_roles,
        };

        Self {
            format,
            manifest,
            map,
            weather,
            factions,
            unit_types,
            oob,
            economy,
            tech,
            events,
            roles,
            assets: None,
            png_files: BTreeMap::new(),
            extra_files: BTreeMap::new(),
            raw_overrides: BTreeMap::new(),
        }
    }

    /// Attaches a valid `AssetManifest` and a valid 256x256 minimal PNG atlas.
    pub fn with_valid_assets(mut self) -> Self {
        let ext = self.format.ext();
        self.manifest.files.assets = Some(format!("assets/manifest.{ext}"));
        self.assets = Some(AssetManifest {
            asset_manifest_version: AssetVersion { major: 1, minor: 0 },
            atlases: BTreeMap::from([(
                "main".to_owned(),
                AtlasDef {
                    path: "assets/main.png".to_owned(),
                    width: 256,
                    height: 256,
                },
            )]),
            terrain_overrides: BTreeMap::from([(
                "plains".to_owned(),
                SpriteRef {
                    atlas: "main".to_owned(),
                    x: 0,
                    y: 0,
                    w: 32,
                    h: 32,
                },
            )]),
            unit_overrides: BTreeMap::from([(
                "infantry_div".to_owned(),
                SpriteRef {
                    atlas: "main".to_owned(),
                    x: 32,
                    y: 0,
                    w: 32,
                    h: 32,
                },
            )]),
            stamp_overrides: BTreeMap::from([
                (
                    "city".to_owned(),
                    SpriteRef {
                        atlas: "main".to_owned(),
                        x: 64,
                        y: 0,
                        w: 32,
                        h: 32,
                    },
                ),
                (
                    "field_hq".to_owned(),
                    SpriteRef {
                        atlas: "main".to_owned(),
                        x: 96,
                        y: 0,
                        w: 32,
                        h: 32,
                    },
                ),
            ]),
        });
        self.png_files
            .insert("assets/main.png".to_owned(), make_valid_png(256, 256));
        self
    }

    /// Renders all pack files into a canonical `BTreeMap<relpath, bytes>`.
    pub fn render_files(&self) -> BTreeMap<String, Vec<u8>> {
        let mut out = BTreeMap::new();
        out.insert(
            self.format.manifest_name().to_owned(),
            serialize_for_format(&self.manifest, self.format),
        );
        out.insert(
            self.manifest.files.map.clone(),
            serialize_for_format(
                &self.map,
                format_for_path(&self.manifest.files.map, self.format),
            ),
        );
        out.insert(
            self.manifest.files.weather.clone(),
            serialize_for_format(
                &self.weather,
                format_for_path(&self.manifest.files.weather, self.format),
            ),
        );
        out.insert(
            self.manifest.files.factions.clone(),
            serialize_for_format(
                &self.factions,
                format_for_path(&self.manifest.files.factions, self.format),
            ),
        );
        out.insert(
            self.manifest.files.unit_types.clone(),
            serialize_for_format(
                &self.unit_types,
                format_for_path(&self.manifest.files.unit_types, self.format),
            ),
        );
        out.insert(
            self.manifest.files.oob.clone(),
            serialize_for_format(
                &self.oob,
                format_for_path(&self.manifest.files.oob, self.format),
            ),
        );
        out.insert(
            self.manifest.files.economy.clone(),
            serialize_for_format(
                &self.economy,
                format_for_path(&self.manifest.files.economy, self.format),
            ),
        );
        out.insert(
            self.manifest.files.tech.clone(),
            serialize_for_format(
                &self.tech,
                format_for_path(&self.manifest.files.tech, self.format),
            ),
        );
        out.insert(
            self.manifest.files.events.clone(),
            serialize_for_format(
                &self.events,
                format_for_path(&self.manifest.files.events, self.format),
            ),
        );
        out.insert(
            self.manifest.files.roles.clone(),
            serialize_for_format(
                &self.roles,
                format_for_path(&self.manifest.files.roles, self.format),
            ),
        );

        if let (Some(path), Some(assets)) = (&self.manifest.files.assets, &self.assets) {
            out.insert(
                path.clone(),
                serialize_for_format(assets, format_for_path(path, self.format)),
            );
        }

        for (k, v) in &self.png_files {
            out.insert(k.clone(), v.clone());
        }
        for (k, v) in &self.extra_files {
            out.insert(k.clone(), v.clone());
        }
        for (k, v) in &self.raw_overrides {
            out.insert(k.clone(), v.clone());
        }
        out
    }

    /// Serializes the rendered fixture to deterministic in-memory `.openhex` ZIP bytes.
    pub fn to_zip_bytes(&self) -> Vec<u8> {
        let files = self.render_files();
        zip_files_map(&files)
    }

    /// Writes the rendered fixture to an existing directory on disk (native only).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn write_to_dir(&self, dir: &std::path::Path) {
        for (rel, bytes) in self.render_files() {
            let full = dir.join(rel);
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).expect("create parent dirs");
            }
            std::fs::write(full, bytes).expect("write fixture file");
        }
    }

    /// Creates a new RAII `TempDir` containing this fixture (native only).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn to_temp_dir(&self, label: &str) -> TempDir {
        let dir = TempDir::new(label);
        self.write_to_dir(dir.path());
        dir
    }
}

fn format_for_path(path: &str, fallback: Format) -> Format {
    if path.ends_with(".toml") {
        Format::Toml
    } else if path.ends_with(".json") {
        Format::Json
    } else {
        fallback
    }
}

/// Constructs a default (all-empty/zero) [`HexOverride`] at `(x, y)` for struct-update syntax.
pub fn default_hex_override(x: u16, y: u16) -> HexOverride {
    HexOverride {
        coord: HexCoord::new(x, y),
        terrain: None,
        weather_zone_id: None,
        sea_zone_id: None,
        initial_owner: None,
        city_name: None,
        victory_points: 0,
        civilian_factories: 0,
        military_factories: 0,
        port_level: 0,
        airfield_level: 0,
        depot_level: 0,
        fort_level: 0,
        rail: false,
        road: false,
        river_edges: BTreeSet::new(),
        strait_edges: BTreeSet::new(),
    }
}

fn sea_override(x: u16, y: u16, terrain: TerrainType, sz: &str) -> HexOverride {
    HexOverride {
        terrain: Some(terrain),
        sea_zone_id: Some(sea_zone_id(sz)),
        ..default_hex_override(x, y)
    }
}

/// Builds a `target_bytes`-long `"a/a/.../a/<suffix>"` relative path (`CODE-001`).
pub fn make_deep_slash_path(target_bytes: usize, suffix: &str) -> String {
    assert!(
        target_bytes >= suffix.len(),
        "target_bytes must be >= suffix.len()"
    );
    let prefix_bytes = target_bytes - suffix.len();
    let pairs = prefix_bytes / 2;
    let mut out = String::with_capacity(target_bytes);
    for _ in 0..pairs {
        out.push_str("a/");
    }
    if prefix_bytes % 2 == 1 {
        out.push('a');
    }
    out.push_str(suffix);
    assert_eq!(out.len(), target_bytes);
    out
}

/// Returns valid single-field gameplay mutations of `PackFixture::minimal(Format::Json)` used as
/// negative hash-sensitivity controls on both native and `wasm32` (`TEST-006`).
pub fn gameplay_mutation_variants() -> Vec<(&'static str, PackFixture)> {
    let mut scenario_id_variant = PackFixture::minimal(Format::Json);
    scenario_id_variant.manifest.scenario_id = "europe_mini_v2".to_owned();

    let mut calendar_variant = PackFixture::minimal(Format::Json);
    calendar_variant.manifest.calendar.days_per_round = 7;

    let mut hex_vp_variant = PackFixture::minimal(Format::Json);
    hex_vp_variant
        .map
        .hex_overrides
        .iter_mut()
        .find(|ov| ov.coord == HexCoord::new(0, 1))
        .expect("(0,1) hex override")
        .victory_points = 11;

    let mut hex_terrain_variant = PackFixture::minimal(Format::Json);
    hex_terrain_variant
        .map
        .hex_overrides
        .iter_mut()
        .find(|ov| ov.coord == HexCoord::new(0, 2))
        .expect("(0,2) hex override")
        .terrain = Some(TerrainType::Hills);

    let mut unit_stats_variant = PackFixture::minimal(Format::Json);
    unit_stats_variant
        .unit_types
        .ground
        .get_mut(&unit_type_id("infantry_div"))
        .expect("infantry_div")
        .soft_attack = 13;

    let mut stockpile_variant = PackFixture::minimal(Format::Json);
    stockpile_variant
        .economy
        .initial_stockpiles
        .get_mut(&major_id("uk"))
        .expect("uk stockpile")
        .fuel = 301;

    let mut event_effect_variant = PackFixture::minimal(Format::Json);
    event_effect_variant
        .events
        .events
        .get_mut(&event_id("ev_usa_entry"))
        .expect("ev_usa_entry")
        .effects = vec![EventEffect::AdjustMorale {
        nation: major_nation("uk"),
        delta_bps: 600,
    }];

    let mut initial_tech_tiers_variant = PackFixture::minimal(Format::Json);
    initial_tech_tiers_variant
        .tech
        .initial_tech_tiers
        .insert(major_id("uk"), BTreeMap::from([(tech_id("armor"), 1)]));

    vec![
        ("scenario_id", scenario_id_variant),
        ("calendar.days_per_round", calendar_variant),
        ("hex.victory_points", hex_vp_variant),
        ("hex.terrain", hex_terrain_variant),
        ("unit_types.soft_attack", unit_stats_variant),
        ("economy.initial_stockpiles.fuel", stockpile_variant),
        ("events.effects.delta_bps", event_effect_variant),
        ("tech.initial_tech_tiers", initial_tech_tiers_variant),
    ]
}

/// Returns a complete valid `.openhex` ZIP archive in memory for the chosen format.
pub fn minimal_valid_zip_bytes(format: Format) -> Vec<u8> {
    PackFixture::minimal(format).to_zip_bytes()
}

/// Returns the expected canonical `ScenarioBundle` for `PackFixture::minimal(_)`.
pub fn expected_minimal_bundle() -> ScenarioBundle {
    let f = PackFixture::minimal(Format::Json);
    let mut hex_overrides = BTreeMap::new();
    for ov in f.map.hex_overrides {
        let hex_id = ov
            .coord
            .checked_to_hex_id(f.map.width, f.map.height)
            .expect("valid coord");
        let canonical = CanonicalHexOverride {
            terrain: ov.terrain,
            weather_zone_id: ov.weather_zone_id,
            sea_zone_id: ov.sea_zone_id,
            initial_owner: ov.initial_owner,
            city_name: ov.city_name,
            victory_points: ov.victory_points,
            civilian_factories: ov.civilian_factories,
            military_factories: ov.military_factories,
            port_level: ov.port_level,
            airfield_level: ov.airfield_level,
            depot_level: ov.depot_level,
            fort_level: ov.fort_level,
            rail: ov.rail,
            road: ov.road,
            river_edges: ov.river_edges,
            strait_edges: ov.strait_edges,
        };
        hex_overrides.insert(hex_id, canonical);
    }

    let mut deposit_hexes = BTreeMap::new();
    for dep in f.economy.deposits {
        let hex_id = dep
            .coord
            .checked_to_hex_id(f.map.width, f.map.height)
            .expect("valid deposit coord");
        deposit_hexes.insert(
            hex_id,
            DepositDef {
                yield_per_turn: dep.yield_per_turn,
                fuel_yield: dep.fuel_yield,
                starts_developed: dep.starts_developed,
            },
        );
    }

    ScenarioBundle {
        meta: ScenarioMeta {
            scenario_id: f.manifest.scenario_id,
            schema_version: f.manifest.schema_version,
            ruleset_version: f.manifest.ruleset_version,
            canonical_hash_version: f.manifest.canonical_hash_version,
            calendar: f.manifest.calendar,
        },
        map: MapBundle {
            width: f.map.width,
            height: f.map.height,
            default_terrain: f.map.default_terrain,
            default_weather_zone: f.map.default_weather_zone,
            default_sea_zone_id: f.map.default_sea_zone_id,
            sea_zones: f.map.sea_zones,
            hex_overrides,
        },
        weather: f.weather,
        factions: f.factions,
        unit_types: f.unit_types,
        oob: f.oob,
        economy: EconomySpec {
            initial_stockpiles: f.economy.initial_stockpiles,
            factory_rules: f.economy.factory_rules,
            deposit_hexes,
            convoy_routes: f.economy.convoy_routes,
        },
        tech: f.tech,
        events: f.events,
        roles: f.roles,
    }
}

/// Independent reference computation of the canonical bundle hash per `design.md` §2.4:
/// `Sha256(b"open-hex:scenario-bundle:v1\0" || serde_json::to_vec(bundle))`.
pub fn manual_canonical_bundle_hash(bundle: &ScenarioBundle) -> ScenarioBundleHash {
    let json = serde_json::to_vec(bundle).expect("serialize ScenarioBundle");
    let mut hasher = Sha256::new();
    hasher.update(b"open-hex:scenario-bundle:v1\0");
    hasher.update(&json);
    let digest: [u8; 32] = hasher.finalize().into();
    ScenarioBundleHash(digest)
}

/// Pinned canonical SHA-256 digest of [`expected_minimal_bundle`] (`design.md` §2.4),
/// shared across native `x86_64` and `wasm32` parity tests (`INV-1`, `REV-056`).
pub const EXPECTED_MINIMAL_BUNDLE_HASH: &str =
    "51969f71421a98433ddc553633ce7e251bb6ea3486c0921e83d2b66304c7ad2d";

/// Shared native + `wasm32` golden parity assertion (`INV-1`, `REV-056`).
pub fn assert_minimal_loaded_parity(loaded: &scenario_schema::LoadedScenario) {
    let expected_bundle = expected_minimal_bundle();
    assert_eq!(
        loaded.bundle, expected_bundle,
        "loaded ScenarioBundle must match canonical expected minimal bundle"
    );
    let computed = scenario_schema::compute_bundle_hash(&loaded.bundle)
        .expect("compute_bundle_hash on canonical bundle");
    let manual = manual_canonical_bundle_hash(&loaded.bundle);
    assert_eq!(
        loaded.bundle_hash, computed,
        "loaded.bundle_hash must equal compute_bundle_hash(&loaded.bundle)"
    );
    assert_eq!(
        loaded.bundle_hash, manual,
        "loaded.bundle_hash must equal independent Sha256(domain || compact_json)"
    );
    assert_eq!(
        loaded.bundle_hash.to_hex(),
        EXPECTED_MINIMAL_BUNDLE_HASH,
        "loaded.bundle_hash must match cross-target pinned golden vector"
    );
}

/// Deterministic ZIP archive builder from a sorted map of `(path, bytes)`.
pub fn zip_files_map(files: &BTreeMap<String, Vec<u8>>) -> Vec<u8> {
    let entries: Vec<ZipEntrySpec> = files
        .iter()
        .map(|(name, data)| ZipEntrySpec::File {
            name: name.clone(),
            data: data.clone(),
            unix_mode: None,
        })
        .collect();
    build_zip_from_entries(&entries)
}

/// Low-level ZIP entry descriptor for positive and adversarial containment tests.
#[derive(Debug, Clone)]
pub enum ZipEntrySpec {
    File {
        name: String,
        data: Vec<u8>,
        unix_mode: Option<u32>,
    },
    Dir {
        name: String,
        unix_mode: Option<u32>,
    },
    DirWithPayload {
        name: String,
        data: Vec<u8>,
    },
    Symlink {
        name: String,
        target: String,
    },
}

/// Writes an explicit sequence of ZIP entries (preserving caller ordering & duplicates for tests).
pub fn build_zip_from_entries(entries: &[ZipEntrySpec]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut cursor);
        for entry in entries {
            match entry {
                ZipEntrySpec::File {
                    name,
                    data,
                    unix_mode,
                } => {
                    let opts = SimpleFileOptions::default()
                        .compression_method(CompressionMethod::Deflated)
                        .compression_level(Some(6))
                        .unix_permissions(unix_mode.unwrap_or(0o644))
                        .last_modified_time(DateTime::default());
                    writer.start_file(name, opts).expect("start zip file");
                    writer.write_all(data).expect("write zip file");
                }
                ZipEntrySpec::Dir { name, unix_mode } => {
                    let opts = SimpleFileOptions::default()
                        .compression_method(CompressionMethod::Stored)
                        .unix_permissions(unix_mode.unwrap_or(0o755))
                        .last_modified_time(DateTime::default());
                    writer.add_directory(name, opts).expect("add zip dir");
                }
                ZipEntrySpec::DirWithPayload { name, data } => {
                    let opts = SimpleFileOptions::default()
                        .compression_method(CompressionMethod::Stored)
                        .unix_permissions(0o755)
                        .last_modified_time(DateTime::default());
                    writer
                        .start_file(name, opts)
                        .expect("start zip dir with payload");
                    writer.write_all(data).expect("write zip dir payload");
                }
                ZipEntrySpec::Symlink { name, target } => {
                    let opts = SimpleFileOptions::default()
                        .compression_method(CompressionMethod::Stored)
                        .unix_permissions(0o120_777)
                        .last_modified_time(DateTime::default());
                    writer
                        .add_symlink(name, target, opts)
                        .expect("add zip symlink");
                }
            }
        }
        writer.finish().expect("finish zip");
    }
    cursor.into_inner()
}

/// Builds a raw single-entry Stored (method 0) ZIP archive without `ZipWriter`'s 64 KiB
/// local-header+name ceiling, allowing exact `65_535`-byte entry names (`CODE-001`).
pub fn build_single_stored_zip_raw(name: &[u8], payload: &[u8]) -> Vec<u8> {
    let name_len = u16::try_from(name.len()).expect("ZIP entry name fits in u16");
    let payload_len = u32::try_from(payload.len()).expect("ZIP payload fits in u32");
    let checksum = crc32(payload);
    let cd_offset = u32::try_from(30 + name.len() + payload.len()).expect("cd offset fits in u32");
    let cd_size = u32::try_from(46 + name.len()).expect("cd size fits in u32");

    let mut out = Vec::with_capacity(30 + name.len() + payload.len() + 46 + name.len() + 22);

    // Local File Header (30 bytes + name + payload)
    out.extend_from_slice(b"PK\x03\x04");
    out.extend_from_slice(&20u16.to_le_bytes()); // version needed
    out.extend_from_slice(&0u16.to_le_bytes()); // flags
    out.extend_from_slice(&0u16.to_le_bytes()); // method = Stored
    out.extend_from_slice(&0u16.to_le_bytes()); // mod time
    out.extend_from_slice(&0x0021u16.to_le_bytes()); // mod date (1980-01-01)
    out.extend_from_slice(&checksum.to_le_bytes());
    out.extend_from_slice(&payload_len.to_le_bytes());
    out.extend_from_slice(&payload_len.to_le_bytes());
    out.extend_from_slice(&name_len.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // extra len
    out.extend_from_slice(name);
    out.extend_from_slice(payload);

    // Central Directory Header (46 bytes + name)
    out.extend_from_slice(b"PK\x01\x02");
    out.extend_from_slice(&0x0314u16.to_le_bytes()); // made by Unix 2.0
    out.extend_from_slice(&20u16.to_le_bytes()); // version needed
    out.extend_from_slice(&0u16.to_le_bytes()); // flags
    out.extend_from_slice(&0u16.to_le_bytes()); // method = Stored
    out.extend_from_slice(&0u16.to_le_bytes()); // mod time
    out.extend_from_slice(&0x0021u16.to_le_bytes()); // mod date
    out.extend_from_slice(&checksum.to_le_bytes());
    out.extend_from_slice(&payload_len.to_le_bytes());
    out.extend_from_slice(&payload_len.to_le_bytes());
    out.extend_from_slice(&name_len.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // extra len
    out.extend_from_slice(&0u16.to_le_bytes()); // comment len
    out.extend_from_slice(&0u16.to_le_bytes()); // disk number start
    out.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
    out.extend_from_slice(&(0o100_644u32 << 16).to_le_bytes()); // external Unix regular file attrs
    out.extend_from_slice(&0u32.to_le_bytes()); // local header offset
    out.extend_from_slice(name);

    // End of Central Directory (22 bytes)
    out.extend_from_slice(b"PK\x05\x06");
    out.extend_from_slice(&0u16.to_le_bytes()); // this disk
    out.extend_from_slice(&0u16.to_le_bytes()); // cd start disk
    out.extend_from_slice(&1u16.to_le_bytes()); // disk entries
    out.extend_from_slice(&1u16.to_le_bytes()); // total entries
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment len

    out
}

/// Computes standard IEEE 802.3 CRC-32 for minimal PNG chunk construction.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

/// Builds a configurable minimal PNG buffer:
/// - `include_iend = true`: 8-byte sig + 25-byte `IHDR` chunk + 12-byte `IEND` chunk = **45 bytes**.
/// - `include_iend = false`: 8-byte sig + 25-byte `IHDR` chunk = **33 bytes** (exact minimum floor).
#[allow(clippy::too_many_arguments)]
pub fn make_png(
    width: u32,
    height: u32,
    bit_depth: u8,
    color_type: u8,
    compression: u8,
    filter: u8,
    interlace: u8,
    include_iend: bool,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(if include_iend { 45 } else { 33 });
    // 8-byte PNG signature
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    // 13-byte IHDR chunk payload
    let mut ihdr_type_and_data = Vec::with_capacity(17);
    ihdr_type_and_data.extend_from_slice(b"IHDR");
    ihdr_type_and_data.extend_from_slice(&width.to_be_bytes());
    ihdr_type_and_data.extend_from_slice(&height.to_be_bytes());
    ihdr_type_and_data.push(bit_depth);
    ihdr_type_and_data.push(color_type);
    ihdr_type_and_data.push(compression);
    ihdr_type_and_data.push(filter);
    ihdr_type_and_data.push(interlace);

    out.extend_from_slice(&13u32.to_be_bytes());
    out.extend_from_slice(&ihdr_type_and_data);
    out.extend_from_slice(&crc32(&ihdr_type_and_data).to_be_bytes());

    if include_iend {
        out.extend_from_slice(&0u32.to_be_bytes());
        out.extend_from_slice(b"IEND");
        out.extend_from_slice(&crc32(b"IEND").to_be_bytes());
    }
    out
}

/// Builds a valid 45-byte RGBA8 minimal PNG with the requested dimensions.
pub fn make_valid_png(width: u32, height: u32) -> Vec<u8> {
    make_png(width, height, 8, 6, 0, 0, 0, true)
}

/// Builds a 33-byte IHDR-only PNG (exact `design.md` §2.4 / `REV-015` minimum length floor).
pub fn make_ihdr_only_png(width: u32, height: u32) -> Vec<u8> {
    make_png(width, height, 8, 6, 0, 0, 0, false)
}

/// Builds a 32-byte truncated PNG (`< 33`-byte floor).
pub fn make_truncated_png() -> Vec<u8> {
    let mut bytes = make_ihdr_only_png(64, 64);
    bytes.truncate(32);
    bytes
}

/// Asserts that none of the canary secret substrings appear anywhere in `text`.
pub fn assert_no_canary_in_str(context: &str, text: &str, canaries: &[&str]) {
    for canary in canaries {
        assert!(
            !text.contains(canary),
            "INV-2/CINV-3 violation: canary `{canary}` leaked in {context}: {text}"
        );
    }
}

/// Asserts that none of the canary secret substrings appear in `ScenarioError`'s
/// `Display`, `Debug`, or serialized JSON representations.
pub fn assert_no_canary_in_error(err: &ScenarioError, canaries: &[&str]) {
    let display = err.to_string();
    let debug = format!("{err:?}");
    let json = serde_json::to_string(err).expect("serialize ScenarioError");
    assert_no_canary_in_str("ScenarioError::Display", &display, canaries);
    assert_no_canary_in_str("ScenarioError::Debug", &debug, canaries);
    assert_no_canary_in_str("ScenarioError::JSON", &json, canaries);
}

/// Asserts that none of the canary secret substrings appear in `ScenarioWarning`s.
pub fn assert_no_canary_in_warnings(warnings: &[ScenarioWarning], canaries: &[&str]) {
    let debug = format!("{warnings:?}");
    let json = serde_json::to_string(warnings).expect("serialize ScenarioWarning");
    assert_no_canary_in_str("ScenarioWarning::Debug", &debug, canaries);
    assert_no_canary_in_str("ScenarioWarning::JSON", &json, canaries);
}

/// Native-only RAII temporary directory inside `std::env::temp_dir()`.
#[cfg(not(target_arch = "wasm32"))]
pub struct TempDir {
    path: std::path::PathBuf,
}

#[cfg(not(target_arch = "wasm32"))]
impl TempDir {
    pub fn new(label: &str) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("open_hex_schema_test_{pid}_{n}_{label}"));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temp test dir");
        Self { path }
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}
