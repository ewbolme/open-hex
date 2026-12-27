//! Shared target-agnostic (`native` and `wasm32`) scenario builders, `.openhex` archive/base64
//! helpers, and plan-request utilities for `tactical_executor` integration tests.

#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::str::FromStr;

use scenario_schema::{
    AirWingPlacement, CanonicalHexOverride, CommandNodeDef, ConvoyRouteDef, EconomySpec,
    FactionsSpec, GroundUnitPlacement, HexOverride, MapBundle, NationEconomyInit, OobSpec,
    PackFiles, PortShipPlacement, RawEconomySpec, RawMapSpec, RolesSpec, ScenarioManifest,
};
use sim_core::{
    AirWingId, AirWingTypeDef, CANONICAL_HASH_VERSION, CalendarSpec, CommandNodeId,
    CommandNodeKind, EventsSpec, FactoryRules, GroundUnitLocation, GroundUnitState,
    GroundUnitTypeDef, HexCoord, HexId, InitialAlignment, MajorPowerDef, MaterialMap,
    MinorNationDef, NationId, NavalShipClass, NavalShipTypeDef, PlayableSide, RULESET_VERSION,
    RoleArchetype, RoleBindingDef, RoleId, SCHEMA_VERSION, ScenarioBundle, ScenarioMeta,
    SeaZoneDef, SeaZoneId, Season, ShipId, SideDef, StaffStageDef, StaffStagePhase, TechSpec,
    TechTierModifiers, TechTrackDef, TerrainType, UnitId, UnitTypesSpec, VeterancyXp, WeatherSpec,
    WeatherState, WeatherZoneDef, WorldState,
};
use tactical_executor::{
    FallbackPolicyMode, MatchSeedHex, TacticalExecuteRequest, TheaterPlanBundle,
};

/// Map width of the canonical `12x6` Cut 5 sandbox scenario.
pub const SANDBOX_WIDTH: u16 = 12;
/// Map height of the canonical `12x6` Cut 5 sandbox scenario.
pub const SANDBOX_HEIGHT: u16 = 6;

/// Parses a validated identifier newtype from a static test slug.
pub fn slug<T>(raw_slug: &str) -> T
where
    T: FromStr,
    T::Err: Debug,
{
    raw_slug.parse().expect("valid test identifier slug")
}

/// Constructs a `NationId::Major` reference.
pub fn major_nation(power_slug: &str) -> NationId {
    NationId::Major {
        id: slug(power_slug),
    }
}

/// Constructs a `NationId::Minor` reference.
pub fn minor_nation(minor_slug: &str) -> NationId {
    NationId::Minor {
        id: slug(minor_slug),
    }
}

/// Constructs a `MaterialMap` from `(material_slug, quantity)` pairs.
pub fn material_map(entries: &[(&str, i64)]) -> MaterialMap {
    entries
        .iter()
        .map(|&(material_slug, quantity)| (slug(material_slug), quantity))
        .collect()
}

/// Computes row-major [`HexId`] on a map of `width` columns.
pub const fn hex_id_for(width: u16, column: u16, row: u16) -> HexId {
    HexId((row as u32) * (width as u32) + (column as u32))
}

/// Computes row-major [`HexId`] on the standard `12x6` sandbox map.
pub const fn sandbox_hex_id(column: u16, row: u16) -> HexId {
    hex_id_for(SANDBOX_WIDTH, column, row)
}

/// Builds canonical four-season weather transition tables across `temperate` and `continental`.
fn sandbox_weather() -> WeatherSpec {
    let transitions = BTreeMap::from([
        (Season::Spring, [5_000, 3_000, 1_000, 1_000]),
        (Season::Summer, [7_000, 2_000, 0, 1_000]),
        (Season::Autumn, [4_000, 4_000, 1_000, 1_000]),
        (Season::Winter, [2_000, 2_000, 4_000, 2_000]),
    ]);
    WeatherSpec {
        zones: BTreeMap::from([
            (
                slug("temperate"),
                WeatherZoneDef {
                    name: "Temperate West".to_owned(),
                    initial_weather: WeatherState::Clear,
                    transitions: transitions.clone(),
                },
            ),
            (
                slug("continental"),
                WeatherZoneDef {
                    name: "Continental East".to_owned(),
                    initial_weather: WeatherState::Clear,
                    transitions,
                },
            ),
        ]),
    }
}

/// Builds the 3-stage `Report -> Strategic -> Operational` staff cycle.
fn sandbox_staff_cycle() -> Vec<StaffStageDef> {
    vec![
        StaffStageDef {
            stage_id: slug("stage_report"),
            phase: StaffStagePhase::Report,
            roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
        },
        StaffStageDef {
            stage_id: slug("stage_strategic"),
            phase: StaffStagePhase::Strategic,
            roles: BTreeSet::from([
                RoleArchetype::CivilianLeadership,
                RoleArchetype::IntelligenceOffice,
                RoleArchetype::HighCommand,
            ]),
        },
        StaffStageDef {
            stage_id: slug("stage_operational"),
            phase: StaffStagePhase::Operational,
            roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
        },
    ]
}

/// Builds canonical high-command and theater role bindings for one major power.
pub fn power_roles(
    prefix: &str,
    high_command_node: &str,
    theater_nodes: &[(&str, &str)],
) -> BTreeMap<RoleId, RoleBindingDef> {
    let high_command_id: CommandNodeId = slug(high_command_node);
    let mut roles = BTreeMap::from([
        (
            slug(&format!("{prefix}_civilian")),
            RoleBindingDef {
                archetype: RoleArchetype::CivilianLeadership,
                command_node_id: high_command_id.clone(),
            },
        ),
        (
            slug(&format!("{prefix}_intel")),
            RoleBindingDef {
                archetype: RoleArchetype::IntelligenceOffice,
                command_node_id: high_command_id.clone(),
            },
        ),
        (
            slug(&format!("{prefix}_high_command")),
            RoleBindingDef {
                archetype: RoleArchetype::HighCommand,
                command_node_id: high_command_id,
            },
        ),
    ]);
    for &(role_slug, theater_slug) in theater_nodes {
        roles.insert(
            slug(role_slug),
            RoleBindingDef {
                archetype: RoleArchetype::TheaterBranchCommander,
                command_node_id: slug(theater_slug),
            },
        );
    }
    roles
}

/// Builds the four-zone sea channel graph (`sz_west` - `sz_mid` - `sz_east` - `sz_far`).
fn sandbox_sea_zones() -> BTreeMap<SeaZoneId, SeaZoneDef> {
    BTreeMap::from([
        (
            slug("sz_west"),
            SeaZoneDef {
                name: "West Channel".to_owned(),
                adjacent_sea_zones: BTreeSet::from([slug("sz_mid")]),
            },
        ),
        (
            slug("sz_mid"),
            SeaZoneDef {
                name: "Mid Channel".to_owned(),
                adjacent_sea_zones: BTreeSet::from([slug("sz_west"), slug("sz_east")]),
            },
        ),
        (
            slug("sz_east"),
            SeaZoneDef {
                name: "East Channel".to_owned(),
                adjacent_sea_zones: BTreeSet::from([slug("sz_mid"), slug("sz_far")]),
            },
        ),
        (
            slug("sz_far"),
            SeaZoneDef {
                name: "Far Channel".to_owned(),
                adjacent_sea_zones: BTreeSet::from([slug("sz_east")]),
            },
        ),
    ])
}

/// Populates baseline weather-zone and Allied/Axis land-ownership overrides across the `12x6` grid.
fn sandbox_base_hex_overrides() -> BTreeMap<HexId, CanonicalHexOverride> {
    let mut hex_overrides = BTreeMap::new();
    for row in 0..SANDBOX_HEIGHT {
        for column in 0..SANDBOX_WIDTH {
            let weather_zone_id = (column >= 6).then(|| slug("continental"));
            let initial_owner = if row < 4 && column <= 3 {
                Some(major_nation("uk"))
            } else if row < 4 && column >= 8 {
                Some(major_nation("germany"))
            } else {
                None
            };
            if weather_zone_id.is_some() || initial_owner.is_some() {
                hex_overrides.insert(
                    sandbox_hex_id(column, row),
                    CanonicalHexOverride {
                        weather_zone_id,
                        initial_owner,
                        ..CanonicalHexOverride::default()
                    },
                );
            }
        }
    }
    hex_overrides
}

/// Returns Allied, USA, Canada, and Norway landmark, airfield, and coastal port hex overrides.
fn sandbox_allied_hex_overrides() -> Vec<(HexId, CanonicalHexOverride)> {
    let east_zone = || Some(slug("continental"));
    vec![
        (
            sandbox_hex_id(0, 0),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Urban),
                initial_owner: Some(major_nation("uk")),
                city_name: Some("London".to_owned()),
                victory_points: 10,
                airfield_level: 2,
                civilian_factories: 2,
                military_factories: 2,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            sandbox_hex_id(2, 0),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                airfield_level: 1,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            sandbox_hex_id(0, 2),
            CanonicalHexOverride {
                initial_owner: Some(minor_nation("canada")),
                city_name: Some("Ottawa".to_owned()),
                victory_points: 2,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            sandbox_hex_id(5, 3),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("usa")),
                port_level: 2,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            sandbox_hex_id(6, 3),
            CanonicalHexOverride {
                weather_zone_id: east_zone(),
                initial_owner: Some(major_nation("uk")),
                port_level: 2,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            sandbox_hex_id(7, 3),
            CanonicalHexOverride {
                weather_zone_id: east_zone(),
                initial_owner: Some(major_nation("uk")),
                port_level: 2,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            sandbox_hex_id(0, 4),
            CanonicalHexOverride {
                initial_owner: Some(minor_nation("norway")),
                city_name: Some("Oslo".to_owned()),
                victory_points: 2,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            sandbox_hex_id(1, 4),
            CanonicalHexOverride {
                initial_owner: Some(minor_nation("norway")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            sandbox_hex_id(2, 4),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            sandbox_hex_id(3, 4),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            sandbox_hex_id(0, 5),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Urban),
                initial_owner: Some(major_nation("usa")),
                city_name: Some("Washington".to_owned()),
                victory_points: 10,
                civilian_factories: 2,
                military_factories: 2,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            sandbox_hex_id(1, 5),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("usa")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            sandbox_hex_id(2, 5),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            sandbox_hex_id(3, 5),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                port_level: 2,
                ..CanonicalHexOverride::default()
            },
        ),
    ]
}

/// Returns sea-channel and Axis coastal/capital hex overrides for the `12x6` sandbox map.
fn sandbox_sea_and_axis_hex_overrides() -> Vec<(HexId, CanonicalHexOverride)> {
    let east_zone = || Some(slug("continental"));
    let mut overrides = Vec::new();
    let sea_tiles = [
        (4, 4, TerrainType::Coastal, false, "sz_west"),
        (4, 5, TerrainType::Coastal, false, "sz_west"),
        (5, 4, TerrainType::Ocean, false, "sz_mid"),
        (5, 5, TerrainType::Ocean, false, "sz_mid"),
        (6, 4, TerrainType::Ocean, true, "sz_east"),
        (6, 5, TerrainType::Ocean, true, "sz_east"),
        (7, 4, TerrainType::Coastal, true, "sz_far"),
        (7, 5, TerrainType::Coastal, true, "sz_far"),
        (8, 4, TerrainType::Coastal, true, "sz_far"),
        (8, 5, TerrainType::Coastal, true, "sz_far"),
    ];
    for (column, row, terrain, in_east_zone, sea_zone_name) in sea_tiles {
        overrides.push((
            sandbox_hex_id(column, row),
            CanonicalHexOverride {
                terrain: Some(terrain),
                weather_zone_id: in_east_zone.then(|| slug("continental")),
                sea_zone_id: Some(slug(sea_zone_name)),
                ..CanonicalHexOverride::default()
            },
        ));
    }
    for (column, row, port_level) in [(9, 4, 0), (9, 5, 2), (10, 4, 0), (10, 5, 0), (11, 4, 0)] {
        overrides.push((
            sandbox_hex_id(column, row),
            CanonicalHexOverride {
                weather_zone_id: east_zone(),
                initial_owner: Some(major_nation("germany")),
                port_level,
                ..CanonicalHexOverride::default()
            },
        ));
    }
    overrides.push((
        sandbox_hex_id(11, 0),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Urban),
            weather_zone_id: east_zone(),
            initial_owner: Some(major_nation("germany")),
            city_name: Some("Berlin".to_owned()),
            victory_points: 12,
            airfield_level: 2,
            civilian_factories: 3,
            military_factories: 3,
            ..CanonicalHexOverride::default()
        },
    ));
    overrides
}

/// Builds the `12x6` multi-domain sandbox map with Allied west land, Axis east land, airfields,
/// coastal ports, and a four-zone sea channel (`sz_west` - `sz_mid` - `sz_east` - `sz_far`).
fn sandbox_map() -> MapBundle {
    let mut hex_overrides = sandbox_base_hex_overrides();
    for (target_hex_id, hex_override) in sandbox_allied_hex_overrides()
        .into_iter()
        .chain(sandbox_sea_and_axis_hex_overrides())
    {
        hex_overrides.insert(target_hex_id, hex_override);
    }

    MapBundle {
        width: SANDBOX_WIDTH,
        height: SANDBOX_HEIGHT,
        default_terrain: TerrainType::Plains,
        default_weather_zone: slug("temperate"),
        default_sea_zone_id: None,
        sea_zones: sandbox_sea_zones(),
        hex_overrides,
    }
}

/// Builds canonical factions (`uk`, pre-war `usa`, `germany`, aligned `canada`, neutral `norway`,
/// and mid-game spawnable `poland`).
fn sandbox_factions() -> FactionsSpec {
    FactionsSpec {
        sides: BTreeMap::from([
            (
                slug("allies"),
                SideDef::Playable {
                    side: PlayableSide::Allies,
                },
            ),
            (
                slug("axis"),
                SideDef::Playable {
                    side: PlayableSide::Axis,
                },
            ),
            (slug("neutral_norway"), SideDef::Neutral),
            (slug("neutral_poland"), SideDef::Neutral),
        ]),
        major_powers: BTreeMap::from([
            (
                slug("uk"),
                MajorPowerDef {
                    side_id: slug("allies"),
                    initial_belligerent: true,
                    initial_morale_bps: 8_000,
                    initial_mobilization_bps: 6_000,
                    capitulation_threshold_bps: 2_000,
                    capital_hex: HexCoord::new(0, 0),
                },
            ),
            (
                slug("usa"),
                MajorPowerDef {
                    side_id: slug("allies"),
                    initial_belligerent: false,
                    initial_morale_bps: 7_500,
                    initial_mobilization_bps: 3_000,
                    capitulation_threshold_bps: 1_500,
                    capital_hex: HexCoord::new(0, 5),
                },
            ),
            (
                slug("germany"),
                MajorPowerDef {
                    side_id: slug("axis"),
                    initial_belligerent: true,
                    initial_morale_bps: 8_500,
                    initial_mobilization_bps: 8_000,
                    capitulation_threshold_bps: 2_000,
                    capital_hex: HexCoord::new(11, 0),
                },
            ),
        ]),
        minor_nations: BTreeMap::from([
            (
                slug("canada"),
                MinorNationDef {
                    side_id: slug("allies"),
                    controlling_major_power: Some(slug("uk")),
                    default_command_node_id: Some(slug("uk_theater_west")),
                    initial_belligerent: true,
                    initial_alignment: None,
                    initial_morale_bps: 7_500,
                    initial_mobilization_bps: 5_000,
                    capitulation_threshold_bps: 2_000,
                    capital_hex: HexCoord::new(0, 2),
                    spawnable_midgame: false,
                },
            ),
            (
                slug("norway"),
                MinorNationDef {
                    side_id: slug("neutral_norway"),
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
                    capital_hex: HexCoord::new(0, 4),
                    spawnable_midgame: false,
                },
            ),
            (
                slug("poland"),
                MinorNationDef {
                    side_id: slug("neutral_poland"),
                    controlling_major_power: None,
                    default_command_node_id: None,
                    initial_belligerent: false,
                    initial_alignment: None,
                    initial_morale_bps: 7_000,
                    initial_mobilization_bps: 4_000,
                    capitulation_threshold_bps: 2_500,
                    capital_hex: HexCoord::new(11, 5),
                    spawnable_midgame: true,
                },
            ),
        ]),
    }
}

/// Builds baseline hardware tech tracks (`armor` with 2 tiers).
fn sandbox_tech() -> TechSpec {
    TechSpec {
        tracks: BTreeMap::from([(
            slug("armor"),
            TechTrackDef {
                max_tier: 2,
                tier_costs_ic: vec![100, 200],
                tier_modifiers: vec![
                    TechTierModifiers {
                        attack_bonus_bps: 2_000,
                        defense_bonus_bps: 1_000,
                        movement_bonus: 1,
                        range_bonus: 0,
                        sensor_bonus: 0,
                        ic_efficiency_bps: 0,
                    },
                    TechTierModifiers {
                        attack_bonus_bps: 4_000,
                        defense_bonus_bps: 2_000,
                        movement_bonus: 2,
                        range_bonus: 0,
                        sensor_bonus: 1,
                        ic_efficiency_bps: 0,
                    },
                ],
            },
        )]),
        national_affinities: BTreeMap::new(),
        initial_tech_tiers: BTreeMap::new(),
    }
}

/// Builds ground, naval, and air unit templates used across Cut 5 tests.
fn sandbox_unit_types() -> UnitTypesSpec {
    UnitTypesSpec {
        ground: BTreeMap::from([
            (
                slug("infantry_div"),
                GroundUnitTypeDef {
                    max_strength: 100,
                    soft_attack: 12,
                    hard_attack: 4,
                    hardness_bps: 1_500,
                    defense: 14,
                    movement_points: 4,
                    sensor_range: 1,
                    supply_use: 2,
                    fuel_use: 0,
                    ic_cost: 10,
                    manpower_cost: 1_000,
                    material_costs: material_map(&[("raw_materials", 5)]),
                    refit_material_costs: BTreeMap::new(),
                    tech_track: None,
                },
            ),
            (
                slug("armor_div"),
                GroundUnitTypeDef {
                    max_strength: 100,
                    soft_attack: 20,
                    hard_attack: 16,
                    hardness_bps: 7_000,
                    defense: 12,
                    movement_points: 5,
                    sensor_range: 2,
                    supply_use: 4,
                    fuel_use: 4,
                    ic_cost: 25,
                    manpower_cost: 800,
                    material_costs: material_map(&[("raw_materials", 10)]),
                    refit_material_costs: material_map(&[("raw_materials", 3)]),
                    tech_track: Some(slug("armor")),
                },
            ),
        ]),
        naval: BTreeMap::from([
            (
                slug("destroyer"),
                NavalShipTypeDef {
                    max_hp: 100,
                    surface_attack: 10,
                    anti_air: 8,
                    asw: 12,
                    armor: 5,
                    speed_knots: 6,
                    range_hexes: 8,
                    sensor_range: 2,
                    fuel_use: 2,
                    ship_class: NavalShipClass::Surface,
                    amphibious_capacity: 0,
                    ic_cost: 20,
                    manpower_cost: 300,
                    material_costs: material_map(&[("raw_materials", 8)]),
                    refit_material_costs: BTreeMap::new(),
                    tech_track: None,
                },
            ),
            (
                slug("transport"),
                NavalShipTypeDef {
                    max_hp: 80,
                    surface_attack: 2,
                    anti_air: 2,
                    asw: 0,
                    armor: 2,
                    speed_knots: 4,
                    range_hexes: 10,
                    sensor_range: 1,
                    fuel_use: 1,
                    ship_class: NavalShipClass::Transport,
                    amphibious_capacity: 2,
                    ic_cost: 12,
                    manpower_cost: 150,
                    material_costs: material_map(&[("raw_materials", 4)]),
                    refit_material_costs: BTreeMap::new(),
                    tech_track: None,
                },
            ),
        ]),
        air: BTreeMap::from([(
            slug("fighter_wing"),
            AirWingTypeDef {
                max_strength: 100,
                air_attack: 18,
                ground_attack: 6,
                naval_attack: 4,
                strategic_bombing: 2,
                defense: 14,
                range_hexes: 4,
                sensor_range: 2,
                fuel_use: 2,
                ic_cost: 18,
                manpower_cost: 200,
                material_costs: material_map(&[("raw_materials", 6)]),
                refit_material_costs: BTreeMap::new(),
                tech_track: None,
            },
        )]),
    }
}

/// Builds the baseline command hierarchy across UK, USA, and Germany.
fn sandbox_command_nodes() -> BTreeMap<CommandNodeId, CommandNodeDef> {
    BTreeMap::from([
        (
            slug("uk_high_command"),
            CommandNodeDef {
                major_power_id: slug("uk"),
                parent: None,
                kind: CommandNodeKind::NationalHighCommand,
            },
        ),
        (
            slug("uk_theater_west"),
            CommandNodeDef {
                major_power_id: slug("uk"),
                parent: Some(slug("uk_high_command")),
                kind: CommandNodeKind::TheaterBranchCommand,
            },
        ),
        (
            slug("uk_theater_reserve"),
            CommandNodeDef {
                major_power_id: slug("uk"),
                parent: Some(slug("uk_high_command")),
                kind: CommandNodeKind::TheaterBranchCommand,
            },
        ),
        (
            slug("uk_hq_west"),
            CommandNodeDef {
                major_power_id: slug("uk"),
                parent: Some(slug("uk_theater_west")),
                kind: CommandNodeKind::FieldHq {
                    hex: HexCoord::new(1, 1),
                },
            },
        ),
        (
            slug("usa_high_command"),
            CommandNodeDef {
                major_power_id: slug("usa"),
                parent: None,
                kind: CommandNodeKind::NationalHighCommand,
            },
        ),
        (
            slug("usa_theater_atlantic"),
            CommandNodeDef {
                major_power_id: slug("usa"),
                parent: Some(slug("usa_high_command")),
                kind: CommandNodeKind::TheaterBranchCommand,
            },
        ),
        (
            slug("germany_high_command"),
            CommandNodeDef {
                major_power_id: slug("germany"),
                parent: None,
                kind: CommandNodeKind::NationalHighCommand,
            },
        ),
        (
            slug("germany_theater_west"),
            CommandNodeDef {
                major_power_id: slug("germany"),
                parent: Some(slug("germany_high_command")),
                kind: CommandNodeKind::TheaterBranchCommand,
            },
        ),
        (
            slug("germany_hq_front"),
            CommandNodeDef {
                major_power_id: slug("germany"),
                parent: Some(slug("germany_theater_west")),
                kind: CommandNodeKind::FieldHq {
                    hex: HexCoord::new(10, 1),
                },
            },
        ),
    ])
}

/// Builds baseline ground-unit placements with clear initial FoW separation.
fn sandbox_ground_units() -> BTreeMap<UnitId, GroundUnitPlacement> {
    let entries = [
        (
            "uk_infantry_1",
            "infantry_div",
            major_nation("uk"),
            "uk_hq_west",
            HexCoord::new(2, 1),
        ),
        (
            "uk_armor_1",
            "armor_div",
            major_nation("uk"),
            "uk_theater_west",
            HexCoord::new(2, 2),
        ),
        (
            "uk_reserve_1",
            "infantry_div",
            major_nation("uk"),
            "uk_theater_reserve",
            HexCoord::new(0, 1),
        ),
        (
            "canada_infantry_1",
            "infantry_div",
            minor_nation("canada"),
            "uk_theater_west",
            HexCoord::new(0, 2),
        ),
        (
            "usa_infantry_1",
            "infantry_div",
            major_nation("usa"),
            "usa_theater_atlantic",
            HexCoord::new(1, 5),
        ),
        (
            "germany_infantry_1",
            "infantry_div",
            major_nation("germany"),
            "germany_hq_front",
            HexCoord::new(9, 1),
        ),
        (
            "germany_armor_1",
            "armor_div",
            major_nation("germany"),
            "germany_theater_west",
            HexCoord::new(9, 2),
        ),
    ];
    entries
        .into_iter()
        .map(
            |(unit_name, unit_type_name, owner_nation, command_node_name, hex)| {
                (
                    slug(unit_name),
                    GroundUnitPlacement {
                        unit_type_id: slug(unit_type_name),
                        owner_nation,
                        command_node_id: slug(command_node_name),
                        hex,
                        strength_bps: 10_000,
                        experience_bps: 0,
                    },
                )
            },
        )
        .collect()
}

/// Builds baseline docked port ships and stationed air wings for the sandbox scenario.
fn sandbox_port_ships_and_air_wings() -> (
    BTreeMap<ShipId, PortShipPlacement>,
    BTreeMap<AirWingId, AirWingPlacement>,
) {
    let port_ships = BTreeMap::from([
        (
            slug("uk_destroyer_1"),
            PortShipPlacement {
                unit_type_id: slug("destroyer"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_west"),
                port_hex: HexCoord::new(3, 5),
                hp_bps: 10_000,
            },
        ),
        (
            slug("uk_transport_1"),
            PortShipPlacement {
                unit_type_id: slug("transport"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_west"),
                port_hex: HexCoord::new(3, 5),
                hp_bps: 10_000,
            },
        ),
        (
            slug("uk_reserve_destroyer"),
            PortShipPlacement {
                unit_type_id: slug("destroyer"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_reserve"),
                port_hex: HexCoord::new(3, 5),
                hp_bps: 10_000,
            },
        ),
    ]);
    let air_wings = BTreeMap::from([
        (
            slug("uk_air_wing_1"),
            AirWingPlacement {
                unit_type_id: slug("fighter_wing"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_west"),
                airfield_hex: HexCoord::new(0, 0),
                strength_bps: 10_000,
            },
        ),
        (
            slug("uk_air_wing_2"),
            AirWingPlacement {
                unit_type_id: slug("fighter_wing"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_west"),
                airfield_hex: HexCoord::new(2, 0),
                strength_bps: 10_000,
            },
        ),
        (
            slug("germany_air_wing_1"),
            AirWingPlacement {
                unit_type_id: slug("fighter_wing"),
                owner_nation: major_nation("germany"),
                command_node_id: slug("germany_theater_west"),
                airfield_hex: HexCoord::new(11, 0),
                strength_bps: 10_000,
            },
        ),
    ]);
    (port_ships, air_wings)
}

/// Builds command trees and baseline forces positioned with clear FoW separation.
fn sandbox_oob() -> OobSpec {
    let (port_ships, air_wings) = sandbox_port_ships_and_air_wings();
    OobSpec {
        command_nodes: sandbox_command_nodes(),
        ground_units: sandbox_ground_units(),
        port_ships,
        task_forces: BTreeMap::new(),
        air_wings,
        fixed_attachments: Vec::new(),
        minor_mobilization_forces: BTreeMap::new(),
    }
}

/// Builds baseline national stockpiles, factory rules, and multi-zone sea convoy routes.
fn sandbox_economy() -> EconomySpec {
    EconomySpec {
        initial_stockpiles: BTreeMap::from([
            (
                slug("uk"),
                NationEconomyInit {
                    materials: material_map(&[("raw_materials", 100), ("steel", 60)]),
                    fuel: 200,
                    manpower: 5_000,
                },
            ),
            (
                slug("usa"),
                NationEconomyInit {
                    materials: material_map(&[("raw_materials", 200), ("steel", 150)]),
                    fuel: 400,
                    manpower: 9_000,
                },
            ),
            (
                slug("germany"),
                NationEconomyInit {
                    materials: material_map(&[("raw_materials", 90), ("steel", 100)]),
                    fuel: 150,
                    manpower: 6_000,
                },
            ),
        ]),
        factory_rules: FactoryRules {
            ic_per_military_factory: 10,
            input_recipe: material_map(&[("raw_materials", 2)]),
            conversion_ic_cost: 20,
            min_mobilization_bps_for_conversion: 4_000,
            new_military_factory_ic_cost: 50,
            mine_build_ic_cost: 30,
            infra_repair_ic_cost: 10,
        },
        deposit_hexes: BTreeMap::new(),
        convoy_routes: BTreeMap::from([
            (
                slug("convoy_mid_east"),
                ConvoyRouteDef {
                    sender: slug("usa"),
                    receiver: slug("uk"),
                    origin_port: HexCoord::new(5, 3),
                    dest_port: HexCoord::new(6, 3),
                    sea_zone_path: vec![slug("sz_mid"), slug("sz_east")],
                    materials: material_map(&[("raw_materials", 10)]),
                    fuel: 5,
                },
            ),
            (
                slug("convoy_east_far"),
                ConvoyRouteDef {
                    sender: slug("usa"),
                    receiver: slug("uk"),
                    origin_port: HexCoord::new(6, 3),
                    dest_port: HexCoord::new(7, 3),
                    sea_zone_path: vec![slug("sz_east"), slug("sz_far")],
                    materials: material_map(&[("raw_materials", 5)]),
                    fuel: 2,
                },
            ),
        ]),
    }
}

/// Builds baseline staff cycle and role bindings matching `sandbox_oob`.
fn sandbox_roles() -> RolesSpec {
    RolesSpec {
        staff_cycle: sandbox_staff_cycle(),
        power_roles: BTreeMap::from([
            (
                slug("uk"),
                power_roles(
                    "uk",
                    "uk_high_command",
                    &[
                        ("uk_theater_west_role", "uk_theater_west"),
                        ("uk_theater_reserve_role", "uk_theater_reserve"),
                    ],
                ),
            ),
            (
                slug("usa"),
                power_roles(
                    "usa",
                    "usa_high_command",
                    &[("usa_theater_role", "usa_theater_atlantic")],
                ),
            ),
            (
                slug("germany"),
                power_roles(
                    "germany",
                    "germany_high_command",
                    &[("germany_theater_role", "germany_theater_west")],
                ),
            ),
        ]),
    }
}

/// Constructs a complete, canonically normalized `12x6` [`ScenarioBundle`] for Cut 5 tests.
pub fn sandbox_bundle() -> ScenarioBundle {
    ScenarioBundle {
        meta: ScenarioMeta {
            scenario_id: "tactical_executor_sandbox".to_owned(),
            schema_version: SCHEMA_VERSION.to_owned(),
            ruleset_version: RULESET_VERSION.to_owned(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
            calendar: CalendarSpec {
                start_year: 1939,
                start_month: 9,
                start_day: 1,
                days_per_round: 14,
                max_rounds: 52,
            },
        },
        map: sandbox_map(),
        weather: sandbox_weather(),
        factions: sandbox_factions(),
        unit_types: sandbox_unit_types(),
        oob: sandbox_oob(),
        economy: sandbox_economy(),
        tech: sandbox_tech(),
        events: EventsSpec {
            events: BTreeMap::new(),
        },
        roles: sandbox_roles(),
    }
}

/// Initializes a fresh `12x6` [`WorldState`] from [`sandbox_bundle`] with `match_seed`.
pub fn sandbox_world(match_seed: u64) -> WorldState {
    WorldState::from_scenario(sandbox_bundle(), match_seed)
        .expect("sandbox bundle must initialize WorldState")
}

/// Spawns a fresh land-deployed ground unit on `world` at `coordinate`.
#[allow(clippy::too_many_arguments)]
pub fn spawn_land_unit(
    world: &mut WorldState,
    unit_slug: &str,
    unit_type_slug: &str,
    owner_nation: NationId,
    command_node_slug: &str,
    coordinate: HexCoord,
    strength_bps: u16,
    entrenchment: u8,
) {
    let target_hex = world.hex_id(coordinate).expect("valid land coordinate");
    let stats = world
        .static_scenario()
        .effective_ground_stats(&slug(unit_type_slug), 0)
        .expect("valid ground unit type");
    world
        .spawn_ground_unit(
            slug(unit_slug),
            GroundUnitState {
                unit_type_id: slug(unit_type_slug),
                owner_nation,
                command_node_id: slug(command_node_slug),
                location: GroundUnitLocation::LandHex { hex: target_hex },
                strength_bps,
                veterancy: VeterancyXp::ZERO,
                entrenchment,
                movement_points_remaining: stats.movement_points,
                has_acted: false,
                refit_tier: 0,
            },
        )
        .expect("spawn_land_unit must succeed");
}

/// Constructs a baseline UK `uk_theater_west` [`TacticalExecuteRequest`] for `plan`.
pub fn uk_west_request(
    match_seed: u64,
    plan: Option<TheaterPlanBundle>,
    fallback_mode: FallbackPolicyMode,
    prior_plan: Option<TheaterPlanBundle>,
) -> TacticalExecuteRequest {
    TacticalExecuteRequest {
        match_seed: MatchSeedHex::from_u64(match_seed),
        major_power_id: slug("uk"),
        role_id: slug("uk_theater_west_role"),
        theater_command_id: slug("uk_theater_west"),
        plan,
        fallback_mode,
        prior_plan,
    }
}

/// Encodes `input_bytes` into strict standard RFC 4648 base64 (`A-Z`, `a-z`, `0-9`, `+`, `/`, `=`).
pub fn encode_base64(input_bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut encoded = String::with_capacity(input_bytes.len().div_ceil(3) * 4);
    for chunk in input_bytes.chunks(3) {
        let first = u32::from(chunk[0]);
        let second = u32::from(chunk.get(1).copied().unwrap_or(0));
        let third = u32::from(chunk.get(2).copied().unwrap_or(0));
        let triple = (first << 16) | (second << 8) | third;
        encoded.push(ALPHABET[((triple >> 18) & 0x3f) as usize] as char);
        encoded.push(ALPHABET[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            encoded.push(ALPHABET[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            encoded.push('=');
        }
        if chunk.len() > 2 {
            encoded.push(ALPHABET[(triple & 0x3f) as usize] as char);
        } else {
            encoded.push('=');
        }
    }
    encoded
}

/// Computes IEEE 802.3 CRC-32 for building uncompressed STORED `.openhex` test archives.
fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffff_u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

/// Encodes `(relative_path -> bytes)` into a deterministic STORED ZIP archive loadable on both
/// native and `wasm32` targets without extra Cargo dependencies.
pub fn build_stored_zip_bytes(entries: &BTreeMap<String, Vec<u8>>) -> Vec<u8> {
    let mut archive = Vec::new();
    let mut central_directory = Vec::new();
    let entry_count = u16::try_from(entries.len()).expect("test archive entry count fits in u16");

    for (path, payload) in entries {
        let path_bytes = path.as_bytes();
        let path_len = u16::try_from(path_bytes.len()).expect("entry path fits in u16");
        let payload_len = u32::try_from(payload.len()).expect("entry payload fits in u32");
        let checksum = crc32_ieee(payload);
        let local_offset = u32::try_from(archive.len()).expect("archive offset fits in u32");

        // Local file header (30 bytes + filename + stored payload).
        archive.extend_from_slice(&0x0403_4b50_u32.to_le_bytes());
        archive.extend_from_slice(&20_u16.to_le_bytes());
        archive.extend_from_slice(&0_u16.to_le_bytes());
        archive.extend_from_slice(&0_u16.to_le_bytes());
        archive.extend_from_slice(&0_u16.to_le_bytes());
        archive.extend_from_slice(&0x0021_u16.to_le_bytes());
        archive.extend_from_slice(&checksum.to_le_bytes());
        archive.extend_from_slice(&payload_len.to_le_bytes());
        archive.extend_from_slice(&payload_len.to_le_bytes());
        archive.extend_from_slice(&path_len.to_le_bytes());
        archive.extend_from_slice(&0_u16.to_le_bytes());
        archive.extend_from_slice(path_bytes);
        archive.extend_from_slice(payload);

        // Central directory header (46 bytes + filename).
        central_directory.extend_from_slice(&0x0201_4b50_u32.to_le_bytes());
        central_directory.extend_from_slice(&0x0314_u16.to_le_bytes());
        central_directory.extend_from_slice(&20_u16.to_le_bytes());
        central_directory.extend_from_slice(&0_u16.to_le_bytes());
        central_directory.extend_from_slice(&0_u16.to_le_bytes());
        central_directory.extend_from_slice(&0_u16.to_le_bytes());
        central_directory.extend_from_slice(&0x0021_u16.to_le_bytes());
        central_directory.extend_from_slice(&checksum.to_le_bytes());
        central_directory.extend_from_slice(&payload_len.to_le_bytes());
        central_directory.extend_from_slice(&payload_len.to_le_bytes());
        central_directory.extend_from_slice(&path_len.to_le_bytes());
        central_directory.extend_from_slice(&0_u16.to_le_bytes());
        central_directory.extend_from_slice(&0_u16.to_le_bytes());
        central_directory.extend_from_slice(&0_u16.to_le_bytes());
        central_directory.extend_from_slice(&0_u16.to_le_bytes());
        central_directory.extend_from_slice(&(0o100_644_u32 << 16).to_le_bytes());
        central_directory.extend_from_slice(&local_offset.to_le_bytes());
        central_directory.extend_from_slice(path_bytes);
    }

    let central_offset = u32::try_from(archive.len()).expect("central dir offset fits in u32");
    let central_size =
        u32::try_from(central_directory.len()).expect("central dir size fits in u32");
    archive.extend_from_slice(&central_directory);

    // End of central directory record (22 bytes).
    archive.extend_from_slice(&0x0605_4b50_u32.to_le_bytes());
    archive.extend_from_slice(&0_u16.to_le_bytes());
    archive.extend_from_slice(&0_u16.to_le_bytes());
    archive.extend_from_slice(&entry_count.to_le_bytes());
    archive.extend_from_slice(&entry_count.to_le_bytes());
    archive.extend_from_slice(&central_size.to_le_bytes());
    archive.extend_from_slice(&central_offset.to_le_bytes());
    archive.extend_from_slice(&0_u16.to_le_bytes());
    archive
}

/// Builds the manifest JSON header for serializing a [`ScenarioBundle`] pack.
fn build_pack_manifest(bundle: &ScenarioBundle) -> ScenarioManifest {
    ScenarioManifest {
        scenario_id: bundle.meta.scenario_id.clone(),
        display_name: "Tactical Executor Sandbox".to_owned(),
        schema_version: bundle.meta.schema_version.clone(),
        ruleset_version: bundle.meta.ruleset_version.clone(),
        canonical_hash_version: bundle.meta.canonical_hash_version.clone(),
        license: Some("MIT".to_owned()),
        attribution: Some("Open Hex Cut 5 Tests".to_owned()),
        calendar: bundle.meta.calendar,
        files: PackFiles {
            map: "data/map.json".to_owned(),
            weather: "data/weather.json".to_owned(),
            factions: "data/factions.json".to_owned(),
            unit_types: "data/unit_types.json".to_owned(),
            oob: "data/oob.json".to_owned(),
            economy: "data/economy.json".to_owned(),
            tech: "data/tech.json".to_owned(),
            events: "data/events.json".to_owned(),
            roles: "data/roles.json".to_owned(),
            assets: None,
        },
    }
}

/// Converts a canonical [`MapBundle`] into its on-disk [`RawMapSpec`] pack representation.
fn build_raw_map_spec(bundle: &ScenarioBundle) -> RawMapSpec {
    let width = u32::from(bundle.map.width);
    let hex_overrides = bundle
        .map
        .hex_overrides
        .iter()
        .map(|(hex_id, entry)| HexOverride {
            coord: HexCoord::new((hex_id.0 % width) as u16, (hex_id.0 / width) as u16),
            terrain: entry.terrain,
            weather_zone_id: entry.weather_zone_id.clone(),
            sea_zone_id: entry.sea_zone_id.clone(),
            initial_owner: entry.initial_owner.clone(),
            city_name: entry.city_name.clone(),
            victory_points: entry.victory_points,
            port_level: entry.port_level,
            airfield_level: entry.airfield_level,
            depot_level: entry.depot_level,
            fort_level: entry.fort_level,
            civilian_factories: entry.civilian_factories,
            military_factories: entry.military_factories,
            rail: entry.rail,
            road: entry.road,
            river_edges: entry.river_edges.clone(),
            strait_edges: entry.strait_edges.clone(),
        })
        .collect();
    RawMapSpec {
        width: bundle.map.width,
        height: bundle.map.height,
        default_terrain: bundle.map.default_terrain,
        default_weather_zone: bundle.map.default_weather_zone.clone(),
        default_sea_zone_id: bundle.map.default_sea_zone_id.clone(),
        sea_zones: bundle.map.sea_zones.clone(),
        hex_overrides,
    }
}

/// Converts a canonical [`ScenarioBundle`] into pack-relative JSON files loadable via
/// `scenario_schema::load_from_zip_bytes` or `scenario_schema::load_from_dir`.
pub fn bundle_to_pack_files(bundle: &ScenarioBundle) -> BTreeMap<String, Vec<u8>> {
    let manifest = build_pack_manifest(bundle);
    let raw_map = build_raw_map_spec(bundle);
    let raw_economy = RawEconomySpec {
        initial_stockpiles: bundle.economy.initial_stockpiles.clone(),
        factory_rules: bundle.economy.factory_rules.clone(),
        deposits: Vec::new(),
        convoy_routes: bundle.economy.convoy_routes.clone(),
    };

    BTreeMap::from([
        (
            "scenario.json".to_owned(),
            serde_json::to_vec_pretty(&manifest).expect("serialize manifest"),
        ),
        (
            "data/map.json".to_owned(),
            serde_json::to_vec_pretty(&raw_map).expect("serialize map"),
        ),
        (
            "data/weather.json".to_owned(),
            serde_json::to_vec_pretty(&bundle.weather).expect("serialize weather"),
        ),
        (
            "data/factions.json".to_owned(),
            serde_json::to_vec_pretty(&bundle.factions).expect("serialize factions"),
        ),
        (
            "data/unit_types.json".to_owned(),
            serde_json::to_vec_pretty(&bundle.unit_types).expect("serialize unit_types"),
        ),
        (
            "data/oob.json".to_owned(),
            serde_json::to_vec_pretty(&bundle.oob).expect("serialize oob"),
        ),
        (
            "data/economy.json".to_owned(),
            serde_json::to_vec_pretty(&raw_economy).expect("serialize economy"),
        ),
        (
            "data/tech.json".to_owned(),
            serde_json::to_vec_pretty(&bundle.tech).expect("serialize tech"),
        ),
        (
            "data/events.json".to_owned(),
            serde_json::to_vec_pretty(&bundle.events).expect("serialize events"),
        ),
        (
            "data/roles.json".to_owned(),
            serde_json::to_vec_pretty(&bundle.roles).expect("serialize roles"),
        ),
    ])
}

/// Builds a valid `.openhex` archive in memory for [`sandbox_bundle`] and returns its base64 string.
pub fn sandbox_openhex_base64() -> String {
    let pack_files = bundle_to_pack_files(&sandbox_bundle());
    let zip_bytes = build_stored_zip_bytes(&pack_files);
    scenario_schema::load_from_zip_bytes(&zip_bytes)
        .expect("test sandbox .openhex ZIP archive must pass scenario_schema::load_from_zip_bytes");
    encode_base64(&zip_bytes)
}

#[cfg(not(target_arch = "wasm32"))]
pub mod native_fs {
    //! Native-only RAII temporary directory helpers for directory-backed scenario tests.

    use std::collections::BTreeMap;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Monotonic process-local counter ensuring unique temporary test directory paths.
    static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

    /// RAII temporary directory automatically deleted when dropped.
    pub struct TempTestDir {
        path: PathBuf,
    }

    impl TempTestDir {
        /// Creates a unique empty directory under the system temp root.
        pub fn new(label: &str) -> Self {
            let sequence = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
            let process_id = std::process::id();
            let path = std::env::temp_dir()
                .join(format!("open-hex-tactical-{label}-{process_id}-{sequence}"));
            if path.exists() {
                fs::remove_dir_all(&path).expect("clean pre-existing temp dir");
            }
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }

        /// Returns the filesystem path of this temporary directory.
        pub fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempTestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    /// Writes pack-relative `(path -> bytes)` files under `target_directory`.
    pub fn write_pack_files_to_dir(
        target_directory: &Path,
        pack_files: &BTreeMap<String, Vec<u8>>,
    ) {
        for (relative_path, content_bytes) in pack_files {
            let mut full_path = target_directory.to_path_buf();
            for segment in relative_path.split('/') {
                full_path.push(segment);
            }
            if let Some(parent_directory) = full_path.parent() {
                fs::create_dir_all(parent_directory).expect("create parent pack subdir");
            }
            fs::write(&full_path, content_bytes).expect("write pack file");
        }
    }
}
