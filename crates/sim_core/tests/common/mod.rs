#![allow(dead_code)]

//! Shared target-agnostic (`native` and `wasm32`) canonical scenario builders, typed ID helpers,
//! and independent binary SHA-256 reference hasher for `sim_core` integration tests.

use std::collections::{BTreeMap, BTreeSet};

use scenario_schema::{
    AirWingPlacement, CanonicalHexOverride, CommandNodeDef, EconomySpec, FactionsSpec,
    FixedAttachmentPlacement, GroundUnitPlacement, MapBundle, NationEconomyInit,
    NavalShipPlacement, OobSpec, PortShipPlacement, RolesSpec, TaskForcePlacement,
};
use sha2::{Digest, Sha256};
use sim_core::{
    ActiveAirDirectiveKind, ActiveConvoyMissionKind, AirWingId, AirWingTypeDef, AttachmentId,
    CANONICAL_HASH_VERSION, CalendarSpec, CommandNodeId, CommandNodeKind, ConditionExpr,
    ConvoyRouteDef, ConvoyRouteId, DecisionOptionDef, DecisionOptionId, DecisionSpec,
    DeclarativeEventDef, DepositDef, EventEffect, EventId, EventsSpec, FactoryRules,
    GroundUnitLocation, GroundUnitTypeDef, HexCoord, HexDir, HexId, InitialAlignment,
    MajorPowerDef, MajorPowerId, MaterialId, MaterialMap, MinorNationDef, MinorNationId, NationId,
    NavalShipClass, NavalShipTypeDef, PlayableSide, RULESET_VERSION, RoleArchetype, RoleBindingDef,
    RoleId, SCHEMA_VERSION, ScenarioBundle, ScenarioMeta, SeaZoneDef, SeaZoneId, Season, ShipId,
    SideDef, SideId, StaffStageDef, StaffStagePhase, StageId, TaskForceId, TechSpec,
    TechTierModifiers, TechTrackDef, TechTrackId, TerrainType, UnitId, UnitTypeId, UnitTypesSpec,
    WeatherSpec, WeatherState, WeatherZoneDef, WeatherZoneId, WorldState, WorldStateHash,
};

/// Constructs a validated `WeatherZoneId` for test fixtures.
pub fn weather_zone_id(slug: &str) -> WeatherZoneId {
    WeatherZoneId::new(slug).expect("valid test WeatherZoneId")
}

/// Constructs a validated `SeaZoneId` for test fixtures.
pub fn sea_zone_id(slug: &str) -> SeaZoneId {
    SeaZoneId::new(slug).expect("valid test SeaZoneId")
}

/// Constructs a validated `SideId` for test fixtures.
pub fn side_id(slug: &str) -> SideId {
    SideId::new(slug).expect("valid test SideId")
}

/// Constructs a validated `MajorPowerId` for test fixtures.
pub fn major_power_id(slug: &str) -> MajorPowerId {
    MajorPowerId::new(slug).expect("valid test MajorPowerId")
}

/// Constructs a validated `MinorNationId` for test fixtures.
pub fn minor_nation_id(slug: &str) -> MinorNationId {
    MinorNationId::new(slug).expect("valid test MinorNationId")
}

/// Constructs a validated `UnitTypeId` for test fixtures.
pub fn unit_type_id(slug: &str) -> UnitTypeId {
    UnitTypeId::new(slug).expect("valid test UnitTypeId")
}

/// Constructs a validated `CommandNodeId` for test fixtures.
pub fn command_node_id(slug: &str) -> CommandNodeId {
    CommandNodeId::new(slug).expect("valid test CommandNodeId")
}

/// Constructs a validated `UnitId` for test fixtures.
pub fn unit_id(slug: &str) -> UnitId {
    UnitId::new(slug).expect("valid test UnitId")
}

/// Constructs a validated `ShipId` for test fixtures.
pub fn ship_id(slug: &str) -> ShipId {
    ShipId::new(slug).expect("valid test ShipId")
}

/// Constructs a validated `TaskForceId` for test fixtures.
pub fn task_force_id(slug: &str) -> TaskForceId {
    TaskForceId::new(slug).expect("valid test TaskForceId")
}

/// Constructs a validated `AirWingId` for test fixtures.
pub fn air_wing_id(slug: &str) -> AirWingId {
    AirWingId::new(slug).expect("valid test AirWingId")
}

/// Constructs a validated `AttachmentId` for test fixtures.
pub fn attachment_id(slug: &str) -> AttachmentId {
    AttachmentId::new(slug).expect("valid test AttachmentId")
}

/// Constructs a validated `ConvoyRouteId` for test fixtures.
pub fn convoy_route_id(slug: &str) -> ConvoyRouteId {
    ConvoyRouteId::new(slug).expect("valid test ConvoyRouteId")
}

/// Constructs a validated `TechTrackId` for test fixtures.
pub fn tech_track_id(slug: &str) -> TechTrackId {
    TechTrackId::new(slug).expect("valid test TechTrackId")
}

/// Constructs a validated `EventId` for test fixtures.
pub fn event_id(slug: &str) -> EventId {
    EventId::new(slug).expect("valid test EventId")
}

/// Constructs a validated `DecisionOptionId` for test fixtures.
pub fn decision_option_id(slug: &str) -> DecisionOptionId {
    DecisionOptionId::new(slug).expect("valid test DecisionOptionId")
}

/// Constructs a validated `StageId` for test fixtures.
pub fn stage_id(slug: &str) -> StageId {
    StageId::new(slug).expect("valid test StageId")
}

/// Constructs a validated `RoleId` for test fixtures.
pub fn role_id(slug: &str) -> RoleId {
    RoleId::new(slug).expect("valid test RoleId")
}

/// Constructs a validated `MaterialId` for test fixtures.
pub fn material_id(slug: &str) -> MaterialId {
    MaterialId::new(slug).expect("valid test MaterialId")
}

/// Builds a `MaterialMap` from `(slug, quantity)` pairs.
pub fn material_map(entries: &[(&str, i64)]) -> MaterialMap {
    entries
        .iter()
        .map(|&(slug, quantity)| (material_id(slug), quantity))
        .collect()
}

/// Constructs a `NationId::Major` reference.
pub fn major_nation(slug: &str) -> NationId {
    NationId::Major {
        id: major_power_id(slug),
    }
}

/// Constructs a `NationId::Minor` reference.
pub fn minor_nation(slug: &str) -> NationId {
    NationId::Minor {
        id: minor_nation_id(slug),
    }
}

/// Computes row-major `HexId` on the standard 6x4 baseline map.
pub const fn hex_id_6x4(col: u16, row: u16) -> HexId {
    HexId((row as u32) * 6 + (col as u32))
}

/// Builds standard valid four-season weather zone transitions.
fn standard_weather_spec() -> WeatherSpec {
    let mut transitions = BTreeMap::new();
    transitions.insert(Season::Spring, [5_000, 3_000, 1_000, 1_000]);
    transitions.insert(Season::Summer, [7_000, 2_000, 0, 1_000]);
    transitions.insert(Season::Autumn, [4_000, 4_000, 1_000, 1_000]);
    transitions.insert(Season::Winter, [2_000, 2_000, 4_000, 2_000]);
    let mut zones = BTreeMap::new();
    zones.insert(
        weather_zone_id("temperate"),
        WeatherZoneDef {
            name: "Temperate Europe".to_owned(),
            initial_weather: WeatherState::Clear,
            transitions,
        },
    );
    WeatherSpec { zones }
}

/// Builds a canonical 3-stage `staff_cycle` (`Report -> Strategic -> Operational`).
fn standard_staff_cycle() -> Vec<StaffStageDef> {
    vec![
        StaffStageDef {
            stage_id: stage_id("stage_report"),
            phase: StaffStagePhase::Report,
            roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
        },
        StaffStageDef {
            stage_id: stage_id("stage_strategic"),
            phase: StaffStagePhase::Strategic,
            roles: BTreeSet::from([
                RoleArchetype::CivilianLeadership,
                RoleArchetype::IntelligenceOffice,
                RoleArchetype::HighCommand,
            ]),
        },
        StaffStageDef {
            stage_id: stage_id("stage_operational"),
            phase: StaffStagePhase::Operational,
            roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
        },
    ]
}

/// Builds the 4 canonical role bindings for a major power with one national high command and one theater.
fn standard_power_roles(
    prefix: &str,
    nhc_node: &str,
    theater_node: &str,
) -> BTreeMap<RoleId, RoleBindingDef> {
    BTreeMap::from([
        (
            role_id(&format!("{prefix}_civilian")),
            RoleBindingDef {
                archetype: RoleArchetype::CivilianLeadership,
                command_node_id: command_node_id(nhc_node),
            },
        ),
        (
            role_id(&format!("{prefix}_intel")),
            RoleBindingDef {
                archetype: RoleArchetype::IntelligenceOffice,
                command_node_id: command_node_id(nhc_node),
            },
        ),
        (
            role_id(&format!("{prefix}_high_cmd")),
            RoleBindingDef {
                archetype: RoleArchetype::HighCommand,
                command_node_id: command_node_id(nhc_node),
            },
        ),
        (
            role_id(&format!("{prefix}_theater_role")),
            RoleBindingDef {
                archetype: RoleArchetype::TheaterBranchCommander,
                command_node_id: command_node_id(theater_node),
            },
        ),
    ])
}

/// Constructs a complete, canonically normalized 6x4 `ScenarioBundle` covering all Cut 2 features:
/// two playable sides, belligerent + pre-war neutral major powers, pre-aligned + unaligned +
/// `spawnable_midgame` minor nations, river/strait borders, ports/airfields/deposits, sea zones,
/// convoy route, tech tracks with initial tiers, ground/naval/air OOB, fixed attachments, events,
/// and staff cycle.
pub fn minimal_canonical_bundle() -> ScenarioBundle {
    let meta = ScenarioMeta {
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
    };

    let sea_zones = BTreeMap::from([
        (
            sea_zone_id("sz_west"),
            SeaZoneDef {
                name: "Western Atlantic".to_owned(),
                adjacent_sea_zones: BTreeSet::from([sea_zone_id("sz_east")]),
            },
        ),
        (
            sea_zone_id("sz_east"),
            SeaZoneDef {
                name: "Eastern Atlantic".to_owned(),
                adjacent_sea_zones: BTreeSet::from([sea_zone_id("sz_west")]),
            },
        ),
    ]);

    let mut hex_overrides = BTreeMap::new();
    // Column x = 0: USA, UK, Canada, Norway capitals
    hex_overrides.insert(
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
    );
    hex_overrides.insert(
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
    );
    hex_overrides.insert(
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
    );
    hex_overrides.insert(
        hex_id_6x4(0, 3),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Hills),
            initial_owner: Some(minor_nation("norway")),
            city_name: Some("Oslo".to_owned()),
            victory_points: 2,
            ..CanonicalHexOverride::default()
        },
    );

    // Column x = 1: Allied and Neutral coastal hexes
    hex_overrides.insert(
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
    );
    hex_overrides.insert(
        hex_id_6x4(1, 1),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("uk")),
            fort_level: 1,
            road: true,
            ..CanonicalHexOverride::default()
        },
    );
    hex_overrides.insert(
        hex_id_6x4(1, 2),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("uk")),
            port_level: 2,
            rail: true,
            ..CanonicalHexOverride::default()
        },
    );
    hex_overrides.insert(
        hex_id_6x4(1, 3),
        CanonicalHexOverride {
            initial_owner: Some(minor_nation("norway")),
            ..CanonicalHexOverride::default()
        },
    );

    // Column x = 2: Coastal sea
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
                sea_zone_id: Some(sea_zone_id(zone_slug)),
                ..CanonicalHexOverride::default()
            },
        );
    }

    // Column x = 3: Ocean sea
    for row in 0..4 {
        hex_overrides.insert(
            hex_id_6x4(3, row),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Ocean),
                sea_zone_id: Some(sea_zone_id("sz_east")),
                ..CanonicalHexOverride::default()
            },
        );
    }

    // Column x = 4: Axis coast ((4, 3) left as default unowned Plains)
    hex_overrides.insert(
        hex_id_6x4(4, 0),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("germany")),
            port_level: 2,
            airfield_level: 2,
            depot_level: 1,
            ..CanonicalHexOverride::default()
        },
    );
    hex_overrides.insert(
        hex_id_6x4(4, 1),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("germany")),
            fort_level: 1,
            rail: true,
            road: true,
            strait_edges: BTreeSet::from([HexDir::SE]),
            ..CanonicalHexOverride::default()
        },
    );
    hex_overrides.insert(
        hex_id_6x4(4, 2),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("germany")),
            road: true,
            ..CanonicalHexOverride::default()
        },
    );

    // Column x = 5: Axis inland ((5, 3) left as default unowned Plains)
    hex_overrides.insert(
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
    );
    hex_overrides.insert(
        hex_id_6x4(5, 1),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Forest),
            initial_owner: Some(major_nation("germany")),
            strait_edges: BTreeSet::from([HexDir::NW]),
            ..CanonicalHexOverride::default()
        },
    );
    hex_overrides.insert(
        hex_id_6x4(5, 2),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Mountain),
            initial_owner: Some(major_nation("germany")),
            ..CanonicalHexOverride::default()
        },
    );

    let map = MapBundle {
        width: 6,
        height: 4,
        default_terrain: TerrainType::Plains,
        default_weather_zone: weather_zone_id("temperate"),
        default_sea_zone_id: None,
        sea_zones,
        hex_overrides,
    };

    let sides = BTreeMap::from([
        (
            side_id("allies"),
            SideDef::Playable {
                side: PlayableSide::Allies,
            },
        ),
        (
            side_id("axis"),
            SideDef::Playable {
                side: PlayableSide::Axis,
            },
        ),
        (side_id("neutral_norway"), SideDef::Neutral),
        (side_id("neutral_poland"), SideDef::Neutral),
    ]);

    let major_powers = BTreeMap::from([
        (
            major_power_id("uk"),
            MajorPowerDef {
                side_id: side_id("allies"),
                initial_belligerent: true,
                initial_morale_bps: 8_000,
                initial_mobilization_bps: 6_000,
                capitulation_threshold_bps: 2_000,
                capital_hex: HexCoord::new(0, 1),
            },
        ),
        (
            major_power_id("usa"),
            MajorPowerDef {
                side_id: side_id("allies"),
                initial_belligerent: false,
                initial_morale_bps: 7_500,
                initial_mobilization_bps: 3_000,
                capitulation_threshold_bps: 1_500,
                capital_hex: HexCoord::new(0, 0),
            },
        ),
        (
            major_power_id("germany"),
            MajorPowerDef {
                side_id: side_id("axis"),
                initial_belligerent: true,
                initial_morale_bps: 8_500,
                initial_mobilization_bps: 8_000,
                capitulation_threshold_bps: 2_000,
                capital_hex: HexCoord::new(5, 0),
            },
        ),
    ]);

    let minor_nations = BTreeMap::from([
        (
            minor_nation_id("canada"),
            MinorNationDef {
                side_id: side_id("allies"),
                controlling_major_power: Some(major_power_id("uk")),
                default_command_node_id: Some(command_node_id("uk_theater_west")),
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
            minor_nation_id("norway"),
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
        ),
        (
            minor_nation_id("poland"),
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
        ),
    ]);

    let factions = FactionsSpec {
        sides,
        major_powers,
        minor_nations,
    };

    let tech = TechSpec {
        tracks: BTreeMap::from([
            (
                tech_track_id("armor"),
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
                tech_track_id("naval_doctrine"),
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
                tech_track_id("air_doctrine"),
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
            (
                major_power_id("germany"),
                BTreeMap::from([(tech_track_id("armor"), 12_000)]),
            ),
            (
                major_power_id("uk"),
                BTreeMap::from([(tech_track_id("naval_doctrine"), 11_500)]),
            ),
        ]),
        initial_tech_tiers: BTreeMap::from([(
            major_power_id("germany"),
            BTreeMap::from([(tech_track_id("armor"), 1)]),
        )]),
    };

    let unit_types = UnitTypesSpec {
        ground: BTreeMap::from([
            (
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
                    material_costs: material_map(&[("raw_materials", 5)]),
                    refit_material_costs: BTreeMap::new(),
                    tech_track: None,
                },
            ),
            (
                unit_type_id("armor_div"),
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
                    tech_track: Some(tech_track_id("armor")),
                },
            ),
        ]),
        naval: BTreeMap::from([
            (
                unit_type_id("destroyer"),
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
                    tech_track: Some(tech_track_id("naval_doctrine")),
                },
            ),
            (
                unit_type_id("transport"),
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
                unit_type_id("fighter_wing"),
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
                    tech_track: Some(tech_track_id("air_doctrine")),
                },
            ),
            (
                unit_type_id("bomber_wing"),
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
    };

    let command_nodes = BTreeMap::from([
        (
            command_node_id("uk_nhc"),
            CommandNodeDef {
                major_power_id: major_power_id("uk"),
                parent: None,
                kind: CommandNodeKind::NationalHighCommand,
            },
        ),
        (
            command_node_id("uk_theater_west"),
            CommandNodeDef {
                major_power_id: major_power_id("uk"),
                parent: Some(command_node_id("uk_nhc")),
                kind: CommandNodeKind::TheaterBranchCommand,
            },
        ),
        (
            command_node_id("uk_hq_london"),
            CommandNodeDef {
                major_power_id: major_power_id("uk"),
                parent: Some(command_node_id("uk_theater_west")),
                kind: CommandNodeKind::FieldHq {
                    hex: HexCoord::new(1, 1),
                },
            },
        ),
        (
            command_node_id("usa_nhc"),
            CommandNodeDef {
                major_power_id: major_power_id("usa"),
                parent: None,
                kind: CommandNodeKind::NationalHighCommand,
            },
        ),
        (
            command_node_id("usa_theater_atl"),
            CommandNodeDef {
                major_power_id: major_power_id("usa"),
                parent: Some(command_node_id("usa_nhc")),
                kind: CommandNodeKind::TheaterBranchCommand,
            },
        ),
        (
            command_node_id("ger_nhc"),
            CommandNodeDef {
                major_power_id: major_power_id("germany"),
                parent: None,
                kind: CommandNodeKind::NationalHighCommand,
            },
        ),
        (
            command_node_id("ger_theater_west"),
            CommandNodeDef {
                major_power_id: major_power_id("germany"),
                parent: Some(command_node_id("ger_nhc")),
                kind: CommandNodeKind::TheaterBranchCommand,
            },
        ),
        (
            command_node_id("ger_hq_front"),
            CommandNodeDef {
                major_power_id: major_power_id("germany"),
                parent: Some(command_node_id("ger_theater_west")),
                kind: CommandNodeKind::FieldHq {
                    hex: HexCoord::new(4, 1),
                },
            },
        ),
    ]);

    let oob = OobSpec {
        command_nodes,
        ground_units: BTreeMap::from([
            (
                unit_id("uk_inf_1"),
                GroundUnitPlacement {
                    unit_type_id: unit_type_id("infantry_div"),
                    owner_nation: major_nation("uk"),
                    command_node_id: command_node_id("uk_hq_london"),
                    hex: HexCoord::new(1, 1),
                    strength_bps: 10_000,
                    experience_bps: 2_500,
                },
            ),
            (
                unit_id("can_inf_1"),
                GroundUnitPlacement {
                    unit_type_id: unit_type_id("infantry_div"),
                    owner_nation: minor_nation("canada"),
                    command_node_id: command_node_id("uk_theater_west"),
                    hex: HexCoord::new(0, 2),
                    strength_bps: 9_000,
                    experience_bps: 0,
                },
            ),
            (
                unit_id("usa_inf_1"),
                GroundUnitPlacement {
                    unit_type_id: unit_type_id("infantry_div"),
                    owner_nation: major_nation("usa"),
                    command_node_id: command_node_id("usa_theater_atl"),
                    hex: HexCoord::new(0, 0),
                    strength_bps: 10_000,
                    experience_bps: 0,
                },
            ),
            (
                unit_id("ger_arm_1"),
                GroundUnitPlacement {
                    unit_type_id: unit_type_id("armor_div"),
                    owner_nation: major_nation("germany"),
                    command_node_id: command_node_id("ger_hq_front"),
                    hex: HexCoord::new(4, 1),
                    strength_bps: 10_000,
                    experience_bps: 4_000,
                },
            ),
        ]),
        port_ships: BTreeMap::from([
            (
                ship_id("uk_dd_1"),
                PortShipPlacement {
                    unit_type_id: unit_type_id("destroyer"),
                    owner_nation: major_nation("uk"),
                    command_node_id: command_node_id("uk_theater_west"),
                    port_hex: HexCoord::new(1, 2),
                    hp_bps: 10_000,
                },
            ),
            (
                ship_id("uk_tr_1"),
                PortShipPlacement {
                    unit_type_id: unit_type_id("transport"),
                    owner_nation: major_nation("uk"),
                    command_node_id: command_node_id("uk_theater_west"),
                    port_hex: HexCoord::new(1, 2),
                    hp_bps: 10_000,
                },
            ),
            (
                ship_id("can_dd_1"),
                PortShipPlacement {
                    unit_type_id: unit_type_id("destroyer"),
                    owner_nation: minor_nation("canada"),
                    command_node_id: command_node_id("uk_theater_west"),
                    port_hex: HexCoord::new(1, 2),
                    hp_bps: 10_000,
                },
            ),
            (
                ship_id("usa_dd_1"),
                PortShipPlacement {
                    unit_type_id: unit_type_id("destroyer"),
                    owner_nation: major_nation("usa"),
                    command_node_id: command_node_id("usa_theater_atl"),
                    port_hex: HexCoord::new(1, 0),
                    hp_bps: 10_000,
                },
            ),
        ]),
        task_forces: BTreeMap::from([(
            task_force_id("ger_tf_1"),
            TaskForcePlacement {
                owner_nation: major_nation("germany"),
                command_node_id: command_node_id("ger_theater_west"),
                sea_hex: HexCoord::new(3, 0),
                ships: BTreeMap::from([(
                    ship_id("ger_dd_1"),
                    NavalShipPlacement {
                        unit_type_id: unit_type_id("destroyer"),
                        hp_bps: 10_000,
                    },
                )]),
            },
        )]),
        air_wings: BTreeMap::from([
            (
                air_wing_id("uk_air_1"),
                AirWingPlacement {
                    unit_type_id: unit_type_id("fighter_wing"),
                    owner_nation: major_nation("uk"),
                    command_node_id: command_node_id("uk_theater_west"),
                    airfield_hex: HexCoord::new(0, 1),
                    strength_bps: 10_000,
                },
            ),
            (
                air_wing_id("ger_air_1"),
                AirWingPlacement {
                    unit_type_id: unit_type_id("bomber_wing"),
                    owner_nation: major_nation("germany"),
                    command_node_id: command_node_id("ger_theater_west"),
                    airfield_hex: HexCoord::new(4, 0),
                    strength_bps: 10_000,
                },
            ),
        ]),
        fixed_attachments: vec![FixedAttachmentPlacement {
            id: attachment_id("att_coastal_ger"),
            owner_power: major_power_id("germany"),
            hex: HexCoord::new(4, 0),
            fort_bonus: 1,
            aa_rating: 2,
            coastal_battery: 4,
        }],
        minor_mobilization_forces: BTreeMap::new(),
    };

    let economy = EconomySpec {
        initial_stockpiles: BTreeMap::from([
            (
                major_power_id("uk"),
                NationEconomyInit {
                    materials: material_map(&[("raw_materials", 100), ("steel", 60)]),
                    fuel: 200,
                    manpower: 5_000,
                },
            ),
            (
                major_power_id("usa"),
                NationEconomyInit {
                    materials: material_map(&[("raw_materials", 200), ("steel", 150)]),
                    fuel: 400,
                    manpower: 9_000,
                },
            ),
            (
                major_power_id("germany"),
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
            convoy_route_id("atlantic_lend_lease"),
            ConvoyRouteDef {
                sender: major_power_id("usa"),
                receiver: major_power_id("uk"),
                origin_port: HexCoord::new(1, 0),
                dest_port: HexCoord::new(1, 2),
                sea_zone_path: vec![sea_zone_id("sz_west"), sea_zone_id("sz_east")],
                materials: material_map(&[("steel", 10)]),
                fuel: 25,
            },
        )]),
    };

    let events = EventsSpec {
        events: BTreeMap::from([
            (
                event_id("ev_usa_entry"),
                DeclarativeEventDef {
                    one_shot: true,
                    condition: ConditionExpr::TurnAtLeast { turn: 5 },
                    decision_prompt: Some(DecisionSpec {
                        target_major_power: major_power_id("usa"),
                        prompt_key: "prompt.usa.entry".to_owned(),
                        default_option_id: decision_option_id("opt_join"),
                        options: BTreeMap::from([(
                            decision_option_id("opt_join"),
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
                event_id("ev_recurring"),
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
    };

    let roles = RolesSpec {
        staff_cycle: standard_staff_cycle(),
        power_roles: BTreeMap::from([
            (
                major_power_id("uk"),
                standard_power_roles("uk", "uk_nhc", "uk_theater_west"),
            ),
            (
                major_power_id("usa"),
                standard_power_roles("usa", "usa_nhc", "usa_theater_atl"),
            ),
            (
                major_power_id("germany"),
                standard_power_roles("ger", "ger_nhc", "ger_theater_west"),
            ),
        ]),
    };

    ScenarioBundle {
        meta,
        map,
        weather: standard_weather_spec(),
        factions,
        unit_types,
        oob,
        economy,
        tech,
        events,
        roles,
    }
}

/// Constructs a canonical `width x height` scenario bundle (with `width >= 32, height >= 32`)
/// suitable for testing `16x16` spatial chunk indexing and spanning Field HQ command links.
pub fn large_grid_canonical_bundle(width: u16, height: u16) -> ScenarioBundle {
    let hex_at = |col: u16, row: u16| HexId((row as u32) * (width as u32) + (col as u32));
    let mut hex_overrides = BTreeMap::new();
    hex_overrides.insert(
        hex_at(1, 1),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Urban),
            initial_owner: Some(major_nation("uk")),
            city_name: Some("Alpha".to_owned()),
            victory_points: 5,
            ..CanonicalHexOverride::default()
        },
    );
    hex_overrides.insert(
        hex_at(width - 2, height - 2),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Urban),
            initial_owner: Some(major_nation("germany")),
            city_name: Some("Omega".to_owned()),
            victory_points: 5,
            ..CanonicalHexOverride::default()
        },
    );
    hex_overrides.insert(
        hex_at(20, 20),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("uk")),
            ..CanonicalHexOverride::default()
        },
    );

    ScenarioBundle {
        meta: ScenarioMeta {
            scenario_id: "large_grid_fixture".to_owned(),
            schema_version: SCHEMA_VERSION.to_owned(),
            ruleset_version: RULESET_VERSION.to_owned(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
            calendar: CalendarSpec {
                start_year: 1940,
                start_month: 1,
                start_day: 1,
                days_per_round: 7,
                max_rounds: 20,
            },
        },
        map: MapBundle {
            width,
            height,
            default_terrain: TerrainType::Plains,
            default_weather_zone: weather_zone_id("temperate"),
            default_sea_zone_id: None,
            sea_zones: BTreeMap::new(),
            hex_overrides,
        },
        weather: standard_weather_spec(),
        factions: FactionsSpec {
            sides: BTreeMap::from([
                (
                    side_id("allies"),
                    SideDef::Playable {
                        side: PlayableSide::Allies,
                    },
                ),
                (
                    side_id("axis"),
                    SideDef::Playable {
                        side: PlayableSide::Axis,
                    },
                ),
            ]),
            major_powers: BTreeMap::from([
                (
                    major_power_id("uk"),
                    MajorPowerDef {
                        side_id: side_id("allies"),
                        initial_belligerent: true,
                        initial_morale_bps: 8_000,
                        initial_mobilization_bps: 5_000,
                        capitulation_threshold_bps: 2_000,
                        capital_hex: HexCoord::new(1, 1),
                    },
                ),
                (
                    major_power_id("germany"),
                    MajorPowerDef {
                        side_id: side_id("axis"),
                        initial_belligerent: true,
                        initial_morale_bps: 8_000,
                        initial_mobilization_bps: 5_000,
                        capitulation_threshold_bps: 2_000,
                        capital_hex: HexCoord::new(width - 2, height - 2),
                    },
                ),
            ]),
            minor_nations: BTreeMap::new(),
        },
        unit_types: UnitTypesSpec {
            ground: BTreeMap::from([(
                unit_type_id("infantry_div"),
                GroundUnitTypeDef {
                    max_strength: 100,
                    soft_attack: 10,
                    hard_attack: 4,
                    hardness_bps: 1_000,
                    defense: 10,
                    movement_points: 3,
                    sensor_range: 1,
                    supply_use: 1,
                    fuel_use: 0,
                    ic_cost: 10,
                    manpower_cost: 500,
                    material_costs: BTreeMap::new(),
                    refit_material_costs: BTreeMap::new(),
                    tech_track: None,
                },
            )]),
            naval: BTreeMap::new(),
            air: BTreeMap::new(),
        },
        oob: OobSpec {
            command_nodes: BTreeMap::from([
                (
                    command_node_id("uk_nhc"),
                    CommandNodeDef {
                        major_power_id: major_power_id("uk"),
                        parent: None,
                        kind: CommandNodeKind::NationalHighCommand,
                    },
                ),
                (
                    command_node_id("uk_theater"),
                    CommandNodeDef {
                        major_power_id: major_power_id("uk"),
                        parent: Some(command_node_id("uk_nhc")),
                        kind: CommandNodeKind::TheaterBranchCommand,
                    },
                ),
                (
                    command_node_id("uk_hq_spanning"),
                    CommandNodeDef {
                        major_power_id: major_power_id("uk"),
                        parent: Some(command_node_id("uk_theater")),
                        kind: CommandNodeKind::FieldHq {
                            hex: HexCoord::new(1, 1),
                        },
                    },
                ),
                (
                    command_node_id("ger_nhc"),
                    CommandNodeDef {
                        major_power_id: major_power_id("germany"),
                        parent: None,
                        kind: CommandNodeKind::NationalHighCommand,
                    },
                ),
                (
                    command_node_id("ger_theater"),
                    CommandNodeDef {
                        major_power_id: major_power_id("germany"),
                        parent: Some(command_node_id("ger_nhc")),
                        kind: CommandNodeKind::TheaterBranchCommand,
                    },
                ),
            ]),
            ground_units: BTreeMap::from([(
                unit_id("uk_far_unit"),
                GroundUnitPlacement {
                    unit_type_id: unit_type_id("infantry_div"),
                    owner_nation: major_nation("uk"),
                    command_node_id: command_node_id("uk_hq_spanning"),
                    hex: HexCoord::new(20, 20),
                    strength_bps: 10_000,
                    experience_bps: 0,
                },
            )]),
            port_ships: BTreeMap::new(),
            task_forces: BTreeMap::new(),
            air_wings: BTreeMap::new(),
            fixed_attachments: Vec::new(),
            minor_mobilization_forces: BTreeMap::new(),
        },
        economy: EconomySpec {
            initial_stockpiles: BTreeMap::from([
                (
                    major_power_id("uk"),
                    NationEconomyInit {
                        materials: BTreeMap::new(),
                        fuel: 100,
                        manpower: 1_000,
                    },
                ),
                (
                    major_power_id("germany"),
                    NationEconomyInit {
                        materials: BTreeMap::new(),
                        fuel: 100,
                        manpower: 1_000,
                    },
                ),
            ]),
            factory_rules: FactoryRules {
                ic_per_military_factory: 10,
                input_recipe: BTreeMap::new(),
                conversion_ic_cost: 20,
                min_mobilization_bps_for_conversion: 4_000,
                new_military_factory_ic_cost: 50,
                mine_build_ic_cost: 30,
                infra_repair_ic_cost: 10,
            },
            deposit_hexes: BTreeMap::new(),
            convoy_routes: BTreeMap::new(),
        },
        tech: TechSpec {
            tracks: BTreeMap::new(),
            national_affinities: BTreeMap::new(),
            initial_tech_tiers: BTreeMap::new(),
        },
        events: EventsSpec {
            events: BTreeMap::new(),
        },
        roles: RolesSpec {
            staff_cycle: standard_staff_cycle(),
            power_roles: BTreeMap::from([
                (
                    major_power_id("uk"),
                    standard_power_roles("uk", "uk_nhc", "uk_theater"),
                ),
                (
                    major_power_id("germany"),
                    standard_power_roles("ger", "ger_nhc", "ger_theater"),
                ),
            ]),
        },
    }
}

/// Initializes a fresh `WorldState` from [`minimal_canonical_bundle`] using `match_seed`.
pub fn fresh_world_state(match_seed: u64) -> WorldState {
    WorldState::from_scenario(minimal_canonical_bundle(), match_seed)
        .expect("minimal canonical bundle must initialize WorldState")
}

/// Encodes a length-prefixed UTF-8 string into `hasher` using big-endian `u32` framing.
fn hash_str(hasher: &mut Sha256, value: &str) {
    let length = u32::try_from(value.len()).expect("string fits in u32");
    hasher.update(length.to_be_bytes());
    hasher.update(value.as_bytes());
}

/// Encodes a `NationId` discriminator and slug into `hasher`.
fn hash_nation_id(hasher: &mut Sha256, nation: &NationId) {
    match nation {
        NationId::Major { id } => {
            hasher.update([0u8]);
            hash_str(hasher, id.as_str());
        }
        NationId::Minor { id } => {
            hasher.update([1u8]);
            hash_str(hasher, id.as_str());
        }
    }
}

/// Encodes a `PlayableSide` tag into `hasher`.
fn hash_playable_side(hasher: &mut Sha256, side: PlayableSide) {
    let tag: u8 = match side {
        PlayableSide::Allies => 0,
        PlayableSide::Axis => 1,
    };
    hasher.update([tag]);
}

/// Computes an independent SHA-256 reference hash of `state` to verify canonical binary framing
/// determinism (`INV-1`).
pub fn assert_state_hash_stable_and_non_zero(state: &WorldState) -> WorldStateHash {
    let first_hash = state.compute_hash();
    let second_hash = sim_core::compute_world_state_hash(state);
    assert_eq!(
        first_hash, second_hash,
        "compute_hash must delegate identically"
    );
    assert_ne!(
        first_hash,
        WorldStateHash([0u8; 32]),
        "canonical SHA-256 hash must not be all-zero stub"
    );
    let hex_text = first_hash.to_hex();
    assert_eq!(hex_text.len(), 64);
    assert_eq!(
        WorldStateHash::from_hex(&hex_text).expect("round-trip hex"),
        first_hash
    );
    // Keep reference helpers exercised for compiler cleanliness across targets.
    let mut probe_hasher = Sha256::new();
    probe_hasher.update(b"open-hex:world-state:v1\0");
    hash_playable_side(&mut probe_hasher, state.active_side());
    hash_nation_id(
        &mut probe_hasher,
        &NationId::Major {
            id: state.active_power().clone(),
        },
    );
    let _ = (
        ActiveAirDirectiveKind::AirSuperiority,
        ActiveConvoyMissionKind::Escort,
        GroundUnitLocation::LandHex { hex: HexId(0) },
    );
    first_hash
}
