//! Shared target-agnostic (`native` and `wasm32`) scenario builders, deterministic formula
//! helpers, and state-setup utilities for `ground_and_supply` integration tests.

#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::str::FromStr;

use ground_and_supply::{
    BASE_EXCHANGE_LOSS_BPS, MAX_COMBAT_LOSS_BPS, MIN_COMBAT_LOSS_BPS, PHASE_WEATHER_ROLL,
};
use scenario_schema::{
    AirWingPlacement, CanonicalHexOverride, CommandNodeDef, EconomySpec, FactionsSpec,
    GroundUnitPlacement, MapBundle, NationEconomyInit, OobSpec, PortShipPlacement, RolesSpec,
};
use sim_core::{
    AirWingTypeDef, CANONICAL_HASH_VERSION, CalendarSpec, CommandNodeId, CommandNodeKind,
    EffectiveGroundStats, EntityRngKey, EventsSpec, FactoryRules, GroundUnitLocation,
    GroundUnitState, GroundUnitTypeDef, HexCoord, HexId, InitialAlignment, MajorPowerDef,
    MaterialMap, MinorNationDef, NationId, NavalShipClass, NavalShipTypeDef, PlayableSide,
    RULESET_VERSION, RoleArchetype, RoleBindingDef, RoleId, SCHEMA_VERSION, ScenarioBundle,
    ScenarioMeta, SeaZoneDef, Season, SideDef, SimDomainId, SimPhaseId, SimRngKey, StaffStageDef,
    StaffStagePhase, TechSpec, TechTierModifiers, TechTrackDef, TerrainType, UnitTypesSpec,
    VeterancyXp, WeatherSpec, WeatherState, WeatherZoneDef, WorldState,
};

/// Map width of the canonical `12x6` Cut 4 land-and-coast sandbox scenario.
pub const SANDBOX_WIDTH: u16 = 12;
/// Map height of the canonical `12x6` Cut 4 land-and-coast sandbox scenario.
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

/// Computes row-major [`HexId`] on the standard `12x6` Cut 4 sandbox map.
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

/// Builds the `12x6` land-and-coast sandbox map separating Allies west (`x=0..=3`), unowned center
/// (`x=4..=7`), Axis east (`x=8..=11`), and a south coastal channel at `(4..=6, 5)`.
fn sandbox_map() -> MapBundle {
    let sea_zones = BTreeMap::from([(
        slug("sz_channel"),
        SeaZoneDef {
            name: "South Channel".to_owned(),
            adjacent_sea_zones: BTreeSet::new(),
        },
    )]);

    let mut hex_overrides = BTreeMap::new();
    for row in 0..SANDBOX_HEIGHT {
        for column in 0..SANDBOX_WIDTH {
            let weather_zone_id = if column >= 6 {
                Some(slug("continental"))
            } else {
                None
            };
            let initial_owner = if row < 5 && column <= 3 {
                Some(major_nation("uk"))
            } else if row < 5 && column >= 8 {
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

    let east_zone = || Some(slug("continental"));
    let overrides: Vec<(HexId, CanonicalHexOverride)> = vec![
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
            sandbox_hex_id(0, 2),
            CanonicalHexOverride {
                initial_owner: Some(minor_nation("canada")),
                city_name: Some("Ottawa".to_owned()),
                victory_points: 2,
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
        (
            sandbox_hex_id(4, 5),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Coastal),
                sea_zone_id: Some(slug("sz_channel")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            sandbox_hex_id(5, 5),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Coastal),
                sea_zone_id: Some(slug("sz_channel")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            sandbox_hex_id(6, 5),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Coastal),
                weather_zone_id: east_zone(),
                sea_zone_id: Some(slug("sz_channel")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            sandbox_hex_id(7, 5),
            CanonicalHexOverride {
                weather_zone_id: east_zone(),
                initial_owner: Some(major_nation("germany")),
                port_level: 2,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            sandbox_hex_id(8, 5),
            CanonicalHexOverride {
                weather_zone_id: east_zone(),
                initial_owner: Some(major_nation("germany")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            sandbox_hex_id(9, 5),
            CanonicalHexOverride {
                weather_zone_id: east_zone(),
                initial_owner: Some(major_nation("germany")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            sandbox_hex_id(10, 5),
            CanonicalHexOverride {
                weather_zone_id: east_zone(),
                initial_owner: Some(major_nation("germany")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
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
        ),
    ];
    for (target_hex_id, hex_override) in overrides {
        hex_overrides.insert(target_hex_id, hex_override);
    }

    MapBundle {
        width: SANDBOX_WIDTH,
        height: SANDBOX_HEIGHT,
        default_terrain: TerrainType::Plains,
        default_weather_zone: slug("temperate"),
        default_sea_zone_id: None,
        sea_zones,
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

/// Builds baseline hardware tech tracks (`armor` with 2 tiers for refit-tier combat tests).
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

/// Builds ground, naval, and air unit templates used across Cut 4 integration tests.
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

/// Builds command trees and baseline forces positioned with clear FoW separation.
fn sandbox_oob() -> OobSpec {
    OobSpec {
        command_nodes: BTreeMap::from([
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
        ]),
        ground_units: BTreeMap::from([
            (
                slug("uk_infantry_1"),
                GroundUnitPlacement {
                    unit_type_id: slug("infantry_div"),
                    owner_nation: major_nation("uk"),
                    command_node_id: slug("uk_hq_west"),
                    hex: HexCoord::new(2, 1),
                    strength_bps: 10_000,
                    experience_bps: 0,
                },
            ),
            (
                slug("uk_armor_1"),
                GroundUnitPlacement {
                    unit_type_id: slug("armor_div"),
                    owner_nation: major_nation("uk"),
                    command_node_id: slug("uk_theater_west"),
                    hex: HexCoord::new(2, 2),
                    strength_bps: 10_000,
                    experience_bps: 0,
                },
            ),
            (
                slug("canada_infantry_1"),
                GroundUnitPlacement {
                    unit_type_id: slug("infantry_div"),
                    owner_nation: minor_nation("canada"),
                    command_node_id: slug("uk_theater_west"),
                    hex: HexCoord::new(0, 2),
                    strength_bps: 10_000,
                    experience_bps: 0,
                },
            ),
            (
                slug("usa_infantry_1"),
                GroundUnitPlacement {
                    unit_type_id: slug("infantry_div"),
                    owner_nation: major_nation("usa"),
                    command_node_id: slug("usa_theater_atlantic"),
                    hex: HexCoord::new(1, 5),
                    strength_bps: 10_000,
                    experience_bps: 0,
                },
            ),
            (
                slug("germany_infantry_1"),
                GroundUnitPlacement {
                    unit_type_id: slug("infantry_div"),
                    owner_nation: major_nation("germany"),
                    command_node_id: slug("germany_hq_front"),
                    hex: HexCoord::new(9, 1),
                    strength_bps: 10_000,
                    experience_bps: 0,
                },
            ),
            (
                slug("germany_armor_1"),
                GroundUnitPlacement {
                    unit_type_id: slug("armor_div"),
                    owner_nation: major_nation("germany"),
                    command_node_id: slug("germany_theater_west"),
                    hex: HexCoord::new(9, 2),
                    strength_bps: 10_000,
                    experience_bps: 0,
                },
            ),
        ]),
        port_ships: BTreeMap::from([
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
        ]),
        task_forces: BTreeMap::new(),
        air_wings: BTreeMap::from([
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
                slug("germany_air_wing_1"),
                AirWingPlacement {
                    unit_type_id: slug("fighter_wing"),
                    owner_nation: major_nation("germany"),
                    command_node_id: slug("germany_theater_west"),
                    airfield_hex: HexCoord::new(11, 0),
                    strength_bps: 10_000,
                },
            ),
        ]),
        fixed_attachments: Vec::new(),
        minor_mobilization_forces: BTreeMap::new(),
    }
}

/// Builds baseline national stockpiles and factory rules for the sandbox scenario.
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
        convoy_routes: BTreeMap::new(),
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

/// Constructs a complete, canonically normalized `12x6` [`ScenarioBundle`] for Cut 4 tests.
pub fn sandbox_bundle() -> ScenarioBundle {
    ScenarioBundle {
        meta: ScenarioMeta {
            scenario_id: "ground_and_supply_sandbox".to_owned(),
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
        .expect("sandbox Cut 4 bundle must initialize WorldState")
}

/// Adds a pre-war non-belligerent Axis major power (`italy`) owning `(11, 4)` and `(10, 4)` with
/// `italy_infantry_1` stationed at `(10, 4)` for cross-side non-belligerent tests.
pub fn add_prewar_italy(bundle: &mut ScenarioBundle) {
    bundle.factions.major_powers.insert(
        slug("italy"),
        MajorPowerDef {
            side_id: slug("axis"),
            initial_belligerent: false,
            initial_morale_bps: 7_000,
            initial_mobilization_bps: 4_000,
            capitulation_threshold_bps: 2_000,
            capital_hex: HexCoord::new(11, 4),
        },
    );
    for column in 10..=11 {
        bundle.map.hex_overrides.insert(
            sandbox_hex_id(column, 4),
            CanonicalHexOverride {
                weather_zone_id: Some(slug("continental")),
                initial_owner: Some(major_nation("italy")),
                city_name: (column == 11).then(|| "Rome".to_owned()),
                victory_points: if column == 11 { 5 } else { 0 },
                ..CanonicalHexOverride::default()
            },
        );
    }
    bundle.oob.command_nodes.insert(
        slug("italy_high_command"),
        CommandNodeDef {
            major_power_id: slug("italy"),
            parent: None,
            kind: CommandNodeKind::NationalHighCommand,
        },
    );
    bundle.oob.command_nodes.insert(
        slug("italy_theater_south"),
        CommandNodeDef {
            major_power_id: slug("italy"),
            parent: Some(slug("italy_high_command")),
            kind: CommandNodeKind::TheaterBranchCommand,
        },
    );
    bundle.oob.ground_units.insert(
        slug("italy_infantry_1"),
        GroundUnitPlacement {
            unit_type_id: slug("infantry_div"),
            owner_nation: major_nation("italy"),
            command_node_id: slug("italy_theater_south"),
            hex: HexCoord::new(10, 4),
            strength_bps: 10_000,
            experience_bps: 0,
        },
    );
    bundle.economy.initial_stockpiles.insert(
        slug("italy"),
        NationEconomyInit {
            materials: material_map(&[("raw_materials", 60)]),
            fuel: 80,
            manpower: 3_000,
        },
    );
    bundle.roles.power_roles.insert(
        slug("italy"),
        power_roles(
            "italy",
            "italy_high_command",
            &[("italy_theater_role", "italy_theater_south")],
        ),
    );
}

/// Reconstructs `world` through `WorldState::from_checkpoint` with `action_seq` overridden.
pub fn with_action_seq(world: &WorldState, action_seq: u64) -> WorldState {
    let mut dynamic_state = world.to_dynamic_state();
    dynamic_state.turn_meta.action_seq = action_seq;
    WorldState::from_checkpoint(world.static_scenario().clone(), dynamic_state)
        .expect("checkpoint with updated action_seq must restore cleanly")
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
    veterancy_xp: u32,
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
                veterancy: VeterancyXp::new(veterancy_xp).expect("valid veterancy"),
                entrenchment: 0,
                movement_points_remaining: stats.movement_points,
                has_acted: false,
                refit_tier: 0,
            },
        )
        .expect("spawn_land_unit must succeed");
}

/// Computes the exact expected [`WeatherState`] selected by [`PHASE_WEATHER_ROLL`] from
/// `sim_core::SimRngKey` (`design.md` §2.3.1 #3).
pub fn predict_weather_state(
    match_seed: u64,
    turn: u32,
    zone_slug: &str,
    weights: [u16; 4],
) -> WeatherState {
    let key = SimRngKey {
        match_seed,
        turn,
        phase_id: PHASE_WEATHER_ROLL,
        domain_id: SimDomainId::Ground,
        entity_key: EntityRngKey::WeatherZone(slug(zone_slug)),
        action_seq: 0,
    };
    let mut draw_index = 0_u32;
    let sample = key.draw_bps(&mut draw_index).expect("weather PRNG draw");
    let states = [
        WeatherState::Clear,
        WeatherState::MudRain,
        WeatherState::SnowBlizzard,
        WeatherState::RoughSeasStorm,
    ];
    let mut cumulative: u32 = 0;
    for (index, &weight) in weights.iter().enumerate() {
        cumulative += u32::from(weight);
        if u32::from(sample) < cumulative {
            return states[index];
        }
    }
    WeatherState::RoughSeasStorm
}

/// Independently computes exact `(attacker_loss_bps, defender_loss_bps)` from `design.md` §2.3.5
/// #1–#2 prior to encirclement attrition.
#[allow(clippy::too_many_arguments)]
pub fn predict_base_combat_losses(
    match_seed: u64,
    turn: u32,
    phase_id: SimPhaseId,
    action_seq: u64,
    attacker_slug: &str,
    defender_slug: &str,
    attacker_stats: EffectiveGroundStats,
    defender_stats: EffectiveGroundStats,
    attacker_strength_bps: u16,
    defender_strength_bps: u16,
    attacker_modifier_bps: i64,
    defender_modifier_bps: i64,
) -> (u16, u16) {
    let key = SimRngKey {
        match_seed,
        turn,
        phase_id,
        domain_id: SimDomainId::Ground,
        entity_key: EntityRngKey::GroundCombat {
            attacker: slug(attacker_slug),
            defender: slug(defender_slug),
        },
        action_seq,
    };
    let mut draw_index = 0_u32;
    let attacker_roll = key.draw_bps(&mut draw_index).expect("attacker PRNG draw");
    let defender_roll = key.draw_bps(&mut draw_index).expect("defender PRNG draw");

    let attacker_variance_bps = 8_500_u128 + (u128::from(attacker_roll) * 3_000_u128) / 10_000_u128;
    let defender_variance_bps = 8_500_u128 + (u128::from(defender_roll) * 3_000_u128) / 10_000_u128;

    let hardness = u128::from(defender_stats.hardness_bps.min(10_000));
    let base_attack_scaled = (u128::from(attacker_stats.soft_attack) * (10_000 - hardness)
        + u128::from(attacker_stats.hard_attack) * hardness)
        .max(10_000);
    let base_defense_scaled = u128::from(defender_stats.defense).max(1) * 10_000;

    let attacker_multiplier = (10_000_i64 + attacker_modifier_bps).clamp(1_000, 100_000) as u128;
    let defender_multiplier = (10_000_i64 + defender_modifier_bps).clamp(1_000, 100_000) as u128;

    let effective_attack = (base_attack_scaled
        * u128::from(attacker_strength_bps)
        * attacker_multiplier
        * attacker_variance_bps)
        .max(1);
    let effective_defense = (base_defense_scaled
        * u128::from(defender_strength_bps)
        * defender_multiplier
        * defender_variance_bps)
        .max(1);

    let min_loss = u128::from(MIN_COMBAT_LOSS_BPS);
    let max_loss = u128::from(MAX_COMBAT_LOSS_BPS);
    let base_exchange = u128::from(BASE_EXCHANGE_LOSS_BPS);

    let raw_defender_loss =
        ((base_exchange * effective_attack) / effective_defense).clamp(min_loss, max_loss) as u16;
    let raw_attacker_loss =
        ((base_exchange * effective_defense) / effective_attack).clamp(min_loss, max_loss) as u16;

    (
        raw_attacker_loss.min(attacker_strength_bps),
        raw_defender_loss.min(defender_strength_bps),
    )
}
