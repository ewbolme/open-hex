//! Shared target-agnostic (`native` and `wasm32`) canonical scenario builders and typed slug
//! helpers for `sim_core` integration tests.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::str::FromStr;

use scenario_schema::{
    AirWingPlacement, CanonicalHexOverride, CommandNodeDef, EconomySpec, FactionsSpec,
    FixedAttachmentPlacement, GroundUnitPlacement, MapBundle, NationEconomyInit,
    NavalShipPlacement, OobSpec, PortShipPlacement, RolesSpec, TaskForcePlacement,
};
use sim_core::{
    AirWingTypeDef, CANONICAL_HASH_VERSION, CalendarSpec, CommandNodeId, CommandNodeKind,
    ConditionExpr, ConvoyRouteDef, DecisionOptionDef, DecisionSpec, DeclarativeEventDef,
    DepositDef, EventEffect, EventsSpec, FactoryRules, GroundUnitTypeDef, HexCoord, HexDir, HexId,
    InitialAlignment, MajorPowerDef, MaterialMap, MinorNationDef, NationId, NavalShipClass,
    NavalShipTypeDef, PlayableSide, RULESET_VERSION, RoleArchetype, RoleBindingDef, RoleId,
    SCHEMA_VERSION, ScenarioBundle, ScenarioMeta, SeaZoneDef, Season, SideDef, StaffStageDef,
    StaffStagePhase, TechSpec, TechTierModifiers, TechTrackDef, TerrainType, UnitTypesSpec,
    WeatherSpec, WeatherState, WeatherZoneDef, WorldState,
};

/// Parses a validated scenario identifier newtype from a static test slug.
pub fn slug<T>(raw_slug: &str) -> T
where
    T: FromStr,
    T::Err: Debug,
{
    raw_slug.parse().expect("valid test identifier slug")
}

/// Builds a `MaterialMap` from `(slug, quantity)` pairs.
pub fn material_map(entries: &[(&str, i64)]) -> MaterialMap {
    entries
        .iter()
        .map(|&(material_slug, quantity)| (slug(material_slug), quantity))
        .collect()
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

/// Computes row-major `HexId` on the standard 6x4 baseline map.
pub const fn hex_id_6x4(column: u16, row: u16) -> HexId {
    HexId((row as u32) * 6 + (column as u32))
}

/// Builds standard valid four-season weather zone transitions.
pub fn standard_weather_spec() -> WeatherSpec {
    let transitions = BTreeMap::from([
        (Season::Spring, [5_000, 3_000, 1_000, 1_000]),
        (Season::Summer, [7_000, 2_000, 0, 1_000]),
        (Season::Autumn, [4_000, 4_000, 1_000, 1_000]),
        (Season::Winter, [2_000, 2_000, 4_000, 2_000]),
    ]);
    WeatherSpec {
        zones: BTreeMap::from([(
            slug("temperate"),
            WeatherZoneDef {
                name: "Temperate Europe".to_owned(),
                initial_weather: WeatherState::Clear,
                transitions,
            },
        )]),
    }
}

/// Builds a canonical 3-stage `staff_cycle` (`Report -> Strategic -> Operational`).
pub fn standard_staff_cycle() -> Vec<StaffStageDef> {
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

/// Builds the 4 canonical role bindings for a major power with one high command and one theater.
pub fn standard_power_roles(
    prefix: &str,
    high_command_node: &str,
    theater_node: &str,
) -> BTreeMap<RoleId, RoleBindingDef> {
    let high_command_id: CommandNodeId = slug(high_command_node);
    BTreeMap::from([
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
        (
            slug(&format!("{prefix}_theater_role")),
            RoleBindingDef {
                archetype: RoleArchetype::TheaterBranchCommander,
                command_node_id: slug(theater_node),
            },
        ),
    ])
}

/// Builds the canonical 6x4 baseline map with ports, airfields, rivers, straits, and sea zones.
fn baseline_map_bundle() -> MapBundle {
    let sea_zones = BTreeMap::from([
        (
            slug("sz_west"),
            SeaZoneDef {
                name: "Western Atlantic".to_owned(),
                adjacent_sea_zones: BTreeSet::from([slug("sz_east")]),
            },
        ),
        (
            slug("sz_east"),
            SeaZoneDef {
                name: "Eastern Atlantic".to_owned(),
                adjacent_sea_zones: BTreeSet::from([slug("sz_west")]),
            },
        ),
    ]);

    let mut hex_overrides = BTreeMap::from([
        // Column 0: USA, UK, Canada, Norway capitals
        (
            hex_id_6x4(0, 0),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Urban),
                initial_owner: Some(major_nation("usa")),
                city_name: Some("Washington".to_owned()),
                victory_points: 10,
                civilian_factories: 2,
                military_factories: 2,
                airfield_level: 1,
                river_edges: BTreeSet::from([HexDir::SE]),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id_6x4(0, 1),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Urban),
                initial_owner: Some(major_nation("uk")),
                city_name: Some("London".to_owned()),
                victory_points: 10,
                civilian_factories: 2,
                military_factories: 2,
                airfield_level: 2,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id_6x4(0, 2),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Forest),
                initial_owner: Some(minor_nation("canada")),
                city_name: Some("Ottawa".to_owned()),
                victory_points: 3,
                civilian_factories: 1,
                military_factories: 1,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id_6x4(0, 3),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Hills),
                initial_owner: Some(minor_nation("norway")),
                city_name: Some("Oslo".to_owned()),
                victory_points: 2,
                ..CanonicalHexOverride::default()
            },
        ),
        // Column 1: Allied and Neutral coastal hexes
        (
            hex_id_6x4(1, 0),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("usa")),
                port_level: 2,
                depot_level: 1,
                rail: true,
                road: true,
                river_edges: BTreeSet::from([HexDir::NW]),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id_6x4(1, 1),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                airfield_level: 1,
                fort_level: 1,
                road: true,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id_6x4(1, 2),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                port_level: 2,
                rail: true,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id_6x4(1, 3),
            CanonicalHexOverride {
                initial_owner: Some(minor_nation("norway")),
                ..CanonicalHexOverride::default()
            },
        ),
        // Column 4: Axis coast ((4, 3) left as default unowned Plains)
        (
            hex_id_6x4(4, 0),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                port_level: 2,
                airfield_level: 2,
                depot_level: 1,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id_6x4(4, 1),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                fort_level: 1,
                rail: true,
                road: true,
                strait_edges: BTreeSet::from([HexDir::SE]),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id_6x4(4, 2),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                road: true,
                ..CanonicalHexOverride::default()
            },
        ),
        // Column 5: Axis inland ((5, 3) left as default unowned Plains)
        (
            hex_id_6x4(5, 0),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Urban),
                initial_owner: Some(major_nation("germany")),
                city_name: Some("Berlin".to_owned()),
                victory_points: 12,
                civilian_factories: 3,
                military_factories: 3,
                rail: true,
                road: true,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id_6x4(5, 1),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Forest),
                initial_owner: Some(major_nation("germany")),
                strait_edges: BTreeSet::from([HexDir::NW]),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id_6x4(5, 2),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Mountain),
                initial_owner: Some(major_nation("germany")),
                ..CanonicalHexOverride::default()
            },
        ),
    ]);

    for (row, zone_slug) in [
        (0, "sz_west"),
        (1, "sz_west"),
        (2, "sz_east"),
        (3, "sz_east"),
    ] {
        hex_overrides.insert(
            hex_id_6x4(2, row),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Coastal),
                sea_zone_id: Some(slug(zone_slug)),
                ..CanonicalHexOverride::default()
            },
        );
        hex_overrides.insert(
            hex_id_6x4(3, row),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Ocean),
                sea_zone_id: Some(slug("sz_east")),
                ..CanonicalHexOverride::default()
            },
        );
    }

    MapBundle {
        width: 6,
        height: 4,
        default_terrain: TerrainType::Plains,
        default_weather_zone: slug("temperate"),
        default_sea_zone_id: None,
        sea_zones,
        hex_overrides,
    }
}

/// Builds the 3-tier baseline factions (Allies/Axis, UK/USA/Germany, Canada/Norway/Poland).
fn baseline_factions() -> FactionsSpec {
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
                    capital_hex: HexCoord::new(0, 1),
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
                    capital_hex: HexCoord::new(0, 0),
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
                    capital_hex: HexCoord::new(5, 0),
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
                    capital_hex: HexCoord::new(0, 3),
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
                    capital_hex: HexCoord::new(5, 2),
                    spawnable_midgame: true,
                },
            ),
        ]),
    }
}

/// Builds baseline hardware technology tracks, affinities, and Germany's Turn-0 armor tier 1.
fn baseline_tech() -> TechSpec {
    TechSpec {
        tracks: BTreeMap::from([
            (
                slug("armor"),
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
                            ic_efficiency_bps: 250,
                        },
                        TechTierModifiers {
                            attack_bonus_bps: 1_000,
                            defense_bonus_bps: 600,
                            movement_bonus: 2,
                            range_bonus: 0,
                            sensor_bonus: 1,
                            ic_efficiency_bps: -200,
                        },
                    ],
                },
            ),
            (
                slug("naval_doctrine"),
                TechTrackDef {
                    max_tier: 1,
                    tier_costs_ic: vec![120],
                    tier_modifiers: vec![TechTierModifiers {
                        attack_bonus_bps: 400,
                        defense_bonus_bps: 400,
                        movement_bonus: 1,
                        range_bonus: 2,
                        sensor_bonus: 1,
                        ic_efficiency_bps: 100,
                    }],
                },
            ),
            (
                slug("air_doctrine"),
                TechTrackDef {
                    max_tier: 1,
                    tier_costs_ic: vec![150],
                    tier_modifiers: vec![TechTierModifiers {
                        attack_bonus_bps: 500,
                        defense_bonus_bps: 250,
                        movement_bonus: 0,
                        range_bonus: 2,
                        sensor_bonus: 1,
                        ic_efficiency_bps: 0,
                    }],
                },
            ),
        ]),
        national_affinities: BTreeMap::from([
            (slug("germany"), BTreeMap::from([(slug("armor"), 12_000)])),
            (
                slug("uk"),
                BTreeMap::from([(slug("naval_doctrine"), 11_500)]),
            ),
        ]),
        initial_tech_tiers: BTreeMap::from([(
            slug("germany"),
            BTreeMap::from([(slug("armor"), 1)]),
        )]),
    }
}

/// Builds baseline ground, naval, and air unit type catalogs.
fn baseline_unit_types() -> UnitTypesSpec {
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
                    movement_points: 3,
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
                    movement_points: 4,
                    sensor_range: 2,
                    supply_use: 4,
                    fuel_use: 3,
                    ic_cost: 25,
                    manpower_cost: 800,
                    material_costs: material_map(&[("raw_materials", 10), ("steel", 8)]),
                    refit_material_costs: material_map(&[("steel", 3)]),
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
                    material_costs: material_map(&[("steel", 10)]),
                    refit_material_costs: material_map(&[("steel", 2)]),
                    tech_track: Some(slug("naval_doctrine")),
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
                    material_costs: material_map(&[("steel", 4)]),
                    refit_material_costs: BTreeMap::new(),
                    tech_track: None,
                },
            ),
        ]),
        air: BTreeMap::from([
            (
                slug("fighter_wing"),
                AirWingTypeDef {
                    max_strength: 100,
                    air_attack: 18,
                    ground_attack: 6,
                    naval_attack: 4,
                    strategic_bombing: 2,
                    defense: 14,
                    range_hexes: 3,
                    sensor_range: 2,
                    fuel_use: 2,
                    ic_cost: 18,
                    manpower_cost: 200,
                    material_costs: material_map(&[("raw_materials", 6)]),
                    refit_material_costs: material_map(&[("raw_materials", 2)]),
                    tech_track: Some(slug("air_doctrine")),
                },
            ),
            (
                slug("bomber_wing"),
                AirWingTypeDef {
                    max_strength: 100,
                    air_attack: 6,
                    ground_attack: 14,
                    naval_attack: 12,
                    strategic_bombing: 16,
                    defense: 10,
                    range_hexes: 4,
                    sensor_range: 2,
                    fuel_use: 3,
                    ic_cost: 24,
                    manpower_cost: 250,
                    material_costs: material_map(&[("raw_materials", 8)]),
                    refit_material_costs: BTreeMap::new(),
                    tech_track: None,
                },
            ),
        ]),
    }
}

/// Builds baseline 3-tier command trees and Turn-0 ground, naval, air, and attachment OOB.
fn baseline_oob() -> OobSpec {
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
                slug("uk_hq_london"),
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
                        hex: HexCoord::new(4, 1),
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
                    command_node_id: slug("uk_hq_london"),
                    hex: HexCoord::new(1, 1),
                    strength_bps: 10_000,
                    experience_bps: 2_500,
                },
            ),
            (
                slug("canada_infantry_1"),
                GroundUnitPlacement {
                    unit_type_id: slug("infantry_div"),
                    owner_nation: minor_nation("canada"),
                    command_node_id: slug("uk_theater_west"),
                    hex: HexCoord::new(0, 2),
                    strength_bps: 9_000,
                    experience_bps: 0,
                },
            ),
            (
                slug("usa_infantry_1"),
                GroundUnitPlacement {
                    unit_type_id: slug("infantry_div"),
                    owner_nation: major_nation("usa"),
                    command_node_id: slug("usa_theater_atlantic"),
                    hex: HexCoord::new(0, 0),
                    strength_bps: 10_000,
                    experience_bps: 0,
                },
            ),
            (
                slug("germany_armor_1"),
                GroundUnitPlacement {
                    unit_type_id: slug("armor_div"),
                    owner_nation: major_nation("germany"),
                    command_node_id: slug("germany_hq_front"),
                    hex: HexCoord::new(4, 1),
                    strength_bps: 10_000,
                    experience_bps: 4_000,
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
                    port_hex: HexCoord::new(1, 2),
                    hp_bps: 10_000,
                },
            ),
            (
                slug("uk_transport_1"),
                PortShipPlacement {
                    unit_type_id: slug("transport"),
                    owner_nation: major_nation("uk"),
                    command_node_id: slug("uk_theater_west"),
                    port_hex: HexCoord::new(1, 2),
                    hp_bps: 10_000,
                },
            ),
            (
                slug("canada_destroyer_1"),
                PortShipPlacement {
                    unit_type_id: slug("destroyer"),
                    owner_nation: minor_nation("canada"),
                    command_node_id: slug("uk_theater_west"),
                    port_hex: HexCoord::new(1, 2),
                    hp_bps: 10_000,
                },
            ),
            (
                slug("usa_destroyer_1"),
                PortShipPlacement {
                    unit_type_id: slug("destroyer"),
                    owner_nation: major_nation("usa"),
                    command_node_id: slug("usa_theater_atlantic"),
                    port_hex: HexCoord::new(1, 0),
                    hp_bps: 10_000,
                },
            ),
        ]),
        task_forces: BTreeMap::from([(
            slug("germany_task_force_1"),
            TaskForcePlacement {
                owner_nation: major_nation("germany"),
                command_node_id: slug("germany_theater_west"),
                sea_hex: HexCoord::new(3, 0),
                ships: BTreeMap::from([(
                    slug("germany_destroyer_1"),
                    NavalShipPlacement {
                        unit_type_id: slug("destroyer"),
                        hp_bps: 10_000,
                    },
                )]),
            },
        )]),
        air_wings: BTreeMap::from([
            (
                slug("uk_air_wing_1"),
                AirWingPlacement {
                    unit_type_id: slug("fighter_wing"),
                    owner_nation: major_nation("uk"),
                    command_node_id: slug("uk_theater_west"),
                    airfield_hex: HexCoord::new(0, 1),
                    strength_bps: 10_000,
                },
            ),
            (
                slug("germany_air_wing_1"),
                AirWingPlacement {
                    unit_type_id: slug("bomber_wing"),
                    owner_nation: major_nation("germany"),
                    command_node_id: slug("germany_theater_west"),
                    airfield_hex: HexCoord::new(4, 0),
                    strength_bps: 10_000,
                },
            ),
        ]),
        fixed_attachments: vec![FixedAttachmentPlacement {
            id: slug("coastal_battery_germany"),
            owner_power: slug("germany"),
            hex: HexCoord::new(4, 0),
            fort_bonus: 1,
            aa_rating: 2,
            coastal_battery: 4,
        }],
        minor_mobilization_forces: BTreeMap::new(),
    }
}

/// Builds baseline stockpiles, factory rules, resource deposits, and Atlantic convoy route.
fn baseline_economy() -> EconomySpec {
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
        deposit_hexes: BTreeMap::from([
            (
                hex_id_6x4(0, 2),
                DepositDef {
                    yield_per_turn: material_map(&[("steel", 10)]),
                    fuel_yield: 2,
                    starts_developed: true,
                },
            ),
            (
                hex_id_6x4(5, 2),
                DepositDef {
                    yield_per_turn: material_map(&[("raw_materials", 15)]),
                    fuel_yield: 0,
                    starts_developed: false,
                },
            ),
        ]),
        convoy_routes: BTreeMap::from([(
            slug("atlantic_lend_lease"),
            ConvoyRouteDef {
                sender: slug("usa"),
                receiver: slug("uk"),
                origin_port: HexCoord::new(1, 0),
                dest_port: HexCoord::new(1, 2),
                sea_zone_path: vec![slug("sz_west"), slug("sz_east")],
                materials: material_map(&[("steel", 10)]),
                fuel: 25,
            },
        )]),
    }
}

/// Builds baseline declarative events (one-shot decision prompt and recurring flag event).
fn baseline_events() -> EventsSpec {
    EventsSpec {
        events: BTreeMap::from([
            (
                slug("event_usa_entry"),
                DeclarativeEventDef {
                    one_shot: true,
                    condition: ConditionExpr::TurnAtLeast { turn: 5 },
                    decision_prompt: Some(DecisionSpec {
                        target_major_power: slug("usa"),
                        prompt_key: "prompt.usa.entry".to_owned(),
                        default_option_id: slug("option_join"),
                        options: BTreeMap::from([(
                            slug("option_join"),
                            DecisionOptionDef {
                                label_key: "label.usa.join".to_owned(),
                                effects: vec![EventEffect::SetBelligerent {
                                    nation: major_nation("usa"),
                                    belligerent: true,
                                }],
                            },
                        )]),
                    }),
                    effects: Vec::new(),
                },
            ),
            (
                slug("event_recurring"),
                DeclarativeEventDef {
                    one_shot: false,
                    condition: ConditionExpr::TurnAtLeast { turn: 1 },
                    decision_prompt: None,
                    effects: vec![EventEffect::SetDecisionFlag {
                        flag: "recurring_flag".to_owned(),
                        value: true,
                    }],
                },
            ),
        ]),
    }
}

/// Builds baseline staff cycle and per-power role bindings matching `baseline_oob`.
fn baseline_roles() -> RolesSpec {
    RolesSpec {
        staff_cycle: standard_staff_cycle(),
        power_roles: BTreeMap::from([
            (
                slug("uk"),
                standard_power_roles("uk", "uk_high_command", "uk_theater_west"),
            ),
            (
                slug("usa"),
                standard_power_roles("usa", "usa_high_command", "usa_theater_atlantic"),
            ),
            (
                slug("germany"),
                standard_power_roles("germany", "germany_high_command", "germany_theater_west"),
            ),
        ]),
    }
}

/// Constructs a complete, canonically normalized 6x4 `ScenarioBundle` covering all Cut 2 features.
pub fn minimal_canonical_bundle() -> ScenarioBundle {
    ScenarioBundle {
        meta: ScenarioMeta {
            scenario_id: "sim_core_fixture".to_owned(),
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
        map: baseline_map_bundle(),
        weather: standard_weather_spec(),
        factions: baseline_factions(),
        unit_types: baseline_unit_types(),
        oob: baseline_oob(),
        economy: baseline_economy(),
        tech: baseline_tech(),
        events: baseline_events(),
        roles: baseline_roles(),
    }
}

/// Initializes a fresh `WorldState` from [`minimal_canonical_bundle`] using `match_seed`.
pub fn fresh_world_state(match_seed: u64) -> WorldState {
    WorldState::from_scenario(minimal_canonical_bundle(), match_seed)
        .expect("minimal canonical bundle must initialize WorldState")
}
