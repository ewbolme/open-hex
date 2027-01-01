//! Shared target-agnostic (`native` and `wasm32`) sandbox scenario builders, checkpoint helpers,
//! and entity-spawning utilities reused across `turn_engine` integration tests.

#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::str::FromStr;

use fog_of_war::testkit::{ConformanceFixture, EngineCapabilities};
use scenario_schema::{
    AirWingPlacement, CanonicalHexOverride, CommandNodeDef, DecisionOptionDef, DecisionSpec,
    DeclarativeEventDef, EconomySpec, EventEffect, FactionsSpec, GroundUnitPlacement, MapBundle,
    NationEconomyInit, OobSpec, PortShipPlacement, RolesSpec,
};
use sim_core::{
    ActiveAirDirective, ActiveAirDirectiveKind, ActiveConvoyMissionKind, AirWingState,
    AirWingTypeDef, BPS_SCALE, CANONICAL_HASH_VERSION, CalendarSpec, CampaignAction, CommandNodeId,
    CommandNodeKind, CommandableEntityRef, ConditionExpr, ConvoyMissionAssignment, ConvoyRouteDef,
    EconomyAction, EventsSpec, FactoryRules, FixedAttachmentState, GroundAction,
    GroundUnitLocation, GroundUnitState, GroundUnitTypeDef, HexCoord, HexId, HexRect,
    InitialAlignment, MajorPowerDef, MaterialMap, MinorNationDef, NationId, NavalAirAction,
    NavalShipClass, NavalShipTypeDef, PlayableSide, PortShipState, RULESET_VERSION, RoleArchetype,
    RoleBindingDef, RoleId, SCHEMA_VERSION, SafeI64, ScenarioBundle, ScenarioMeta, SeaZoneDef,
    Season, ShipRecord, SideDef, StaffStageDef, StaffStagePhase, TaskForceState, TechSpec,
    TechTierModifiers, TechTrackDef, TerrainType, TurnAction, UnitTypesSpec, VeterancyXp,
    WeatherSpec, WeatherState, WeatherZoneDef, WorldDynamicState, WorldState,
};

/// Map width of the canonical `12x6` `turn_engine` integration sandbox.
pub const SANDBOX_WIDTH: u16 = 12;
/// Map height of the canonical `12x6` `turn_engine` integration sandbox.
pub const SANDBOX_HEIGHT: u16 = 6;

/// Parses a validated identifier newtype from a static test slug.
pub fn slug<Identifier>(raw_slug: &str) -> Identifier
where
    Identifier: FromStr,
    Identifier::Err: Debug,
{
    raw_slug.parse().expect("valid test identifier slug")
}

/// Constructs a `NationId::Major` reference from a major power slug.
pub fn major_nation(power_slug: &str) -> NationId {
    NationId::Major {
        id: slug(power_slug),
    }
}

/// Constructs a `NationId::Minor` reference from a minor nation slug.
pub fn minor_nation(minor_slug: &str) -> NationId {
    NationId::Minor {
        id: slug(minor_slug),
    }
}

/// Constructs a canonical non-zero `MaterialMap` from `(material_slug, quantity)` pairs.
pub fn material_map(entries: &[(&str, i64)]) -> MaterialMap {
    entries
        .iter()
        .map(|&(material_slug, quantity)| (slug(material_slug), quantity))
        .collect()
}

/// Constructs a validated wire [`SafeI64`] for action payloads in tests.
pub fn safe_i64(amount: i64) -> SafeI64 {
    SafeI64::new(amount).expect("valid safe JavaScript integer")
}

/// Computes row-major [`HexId`] on the standard `12x6` sandbox map.
pub const fn sandbox_hex_id(column: u16, row: u16) -> HexId {
    HexId((row as u32) * (SANDBOX_WIDTH as u32) + (column as u32))
}

/// Returns the full-map viewport covering the `12x6` sandbox.
pub const fn sandbox_viewport() -> HexRect {
    HexRect {
        min_x: 0,
        min_y: 0,
        max_x: SANDBOX_WIDTH - 1,
        max_y: SANDBOX_HEIGHT - 1,
    }
}

/// Builds three weather zones (`temperate`, `atlantic`, `continental`) with valid seasonal tables.
fn sandbox_weather() -> WeatherSpec {
    let transitions = BTreeMap::from([
        (Season::Spring, [5_000, 3_000, 1_000, 1_000]),
        (Season::Summer, [7_000, 2_000, 0, 1_000]),
        (Season::Autumn, [4_000, 4_000, 1_000, 1_000]),
        (Season::Winter, [2_000, 2_000, 4_000, 2_000]),
    ]);
    let zones = [
        ("temperate", "Temperate West"),
        ("atlantic", "North Atlantic"),
        ("continental", "Continental East"),
    ]
    .into_iter()
    .map(|(zone_slug, display_name)| {
        (
            slug(zone_slug),
            WeatherZoneDef {
                name: display_name.to_owned(),
                initial_weather: WeatherState::Clear,
                transitions: transitions.clone(),
            },
        )
    })
    .collect();
    WeatherSpec { zones }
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
fn build_power_roles(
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

/// Builds the three contiguous sandbox sea zones (`sz_west`, `sz_mid`, `sz_east`).
fn sandbox_sea_zones() -> BTreeMap<sim_core::SeaZoneId, SeaZoneDef> {
    [
        ("sz_west", "West Approaches", &["sz_mid"][..]),
        ("sz_mid", "Mid Atlantic", &["sz_west", "sz_east"][..]),
        ("sz_east", "East Channel", &["sz_mid"][..]),
    ]
    .into_iter()
    .map(|(zone_slug, display_name, neighbors)| {
        (
            slug(zone_slug),
            SeaZoneDef {
                name: display_name.to_owned(),
                adjacent_sea_zones: neighbors.iter().map(|neighbor| slug(neighbor)).collect(),
            },
        )
    })
    .collect()
}

/// Constructs an urban capital hex override with factories, victory points, and an airfield.
fn urban_capital_override(
    owner: NationId,
    city_name: &str,
    victory_points: u16,
    civilian_factories: u16,
    military_factories: u16,
    weather_zone_slug: Option<&str>,
) -> CanonicalHexOverride {
    CanonicalHexOverride {
        terrain: Some(TerrainType::Urban),
        weather_zone_id: weather_zone_slug.map(slug),
        initial_owner: Some(owner),
        city_name: Some(city_name.to_owned()),
        victory_points,
        airfield_level: 2,
        civilian_factories,
        military_factories,
        ..CanonicalHexOverride::default()
    }
}

/// Builds the `12x6` land-and-sea sandbox [`MapBundle`] with ports, airfields, and sea lanes.
fn sandbox_map() -> MapBundle {
    let mut hex_overrides = BTreeMap::new();
    for row in 0..SANDBOX_HEIGHT {
        for column in 0..SANDBOX_WIDTH {
            let weather_zone_id = (column >= 7).then(|| slug("continental"));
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

    hex_overrides.insert(
        sandbox_hex_id(0, 0),
        urban_capital_override(major_nation("uk"), "London", 10, 3, 3, None),
    );
    hex_overrides.insert(
        sandbox_hex_id(0, 5),
        urban_capital_override(major_nation("usa"), "Washington", 10, 3, 3, None),
    );
    hex_overrides.insert(
        sandbox_hex_id(11, 0),
        urban_capital_override(
            major_nation("germany"),
            "Berlin",
            12,
            3,
            3,
            Some("continental"),
        ),
    );
    hex_overrides.insert(
        sandbox_hex_id(0, 2),
        CanonicalHexOverride {
            initial_owner: Some(minor_nation("canada")),
            city_name: Some("Ottawa".to_owned()),
            victory_points: 2,
            airfield_level: 1,
            ..CanonicalHexOverride::default()
        },
    );
    hex_overrides.insert(
        sandbox_hex_id(1, 2),
        CanonicalHexOverride {
            initial_owner: Some(minor_nation("belgium")),
            city_name: Some("Brussels".to_owned()),
            victory_points: 3,
            ..CanonicalHexOverride::default()
        },
    );
    hex_overrides.insert(
        sandbox_hex_id(0, 4),
        CanonicalHexOverride {
            initial_owner: Some(minor_nation("norway")),
            city_name: Some("Oslo".to_owned()),
            victory_points: 2,
            ..CanonicalHexOverride::default()
        },
    );
    hex_overrides.insert(
        sandbox_hex_id(1, 4),
        CanonicalHexOverride {
            initial_owner: Some(minor_nation("norway")),
            port_level: 1,
            ..CanonicalHexOverride::default()
        },
    );
    // Forward UK and German airfields near the Channel corridor for CAS/interception tests.
    hex_overrides.insert(
        sandbox_hex_id(5, 4),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("uk")),
            airfield_level: 1,
            ..CanonicalHexOverride::default()
        },
    );
    hex_overrides.insert(
        sandbox_hex_id(8, 4),
        CanonicalHexOverride {
            weather_zone_id: Some(slug("continental")),
            initial_owner: Some(major_nation("germany")),
            airfield_level: 1,
            ..CanonicalHexOverride::default()
        },
    );

    for (column, owner, weather_slug) in [
        (1, major_nation("usa"), None),
        (5, major_nation("uk"), None),
        (7, major_nation("germany"), Some("continental")),
    ] {
        hex_overrides.insert(
            sandbox_hex_id(column, 5),
            CanonicalHexOverride {
                weather_zone_id: weather_slug.map(slug),
                initial_owner: Some(owner),
                port_level: 2,
                ..CanonicalHexOverride::default()
            },
        );
    }
    for (column, terrain, weather_slug, sea_slug) in [
        (2, TerrainType::Coastal, "atlantic", "sz_west"),
        (3, TerrainType::Ocean, "atlantic", "sz_mid"),
        (4, TerrainType::Coastal, "continental", "sz_east"),
        (6, TerrainType::Coastal, "continental", "sz_east"),
    ] {
        hex_overrides.insert(
            sandbox_hex_id(column, 5),
            CanonicalHexOverride {
                terrain: Some(terrain),
                weather_zone_id: Some(slug(weather_slug)),
                sea_zone_id: Some(slug(sea_slug)),
                ..CanonicalHexOverride::default()
            },
        );
    }
    for column in 8..=10 {
        hex_overrides.insert(
            sandbox_hex_id(column, 5),
            CanonicalHexOverride {
                weather_zone_id: Some(slug("continental")),
                initial_owner: Some(major_nation("germany")),
                ..CanonicalHexOverride::default()
            },
        );
    }
    hex_overrides.insert(
        sandbox_hex_id(11, 5),
        CanonicalHexOverride {
            weather_zone_id: Some(slug("continental")),
            city_name: Some("Warsaw".to_owned()),
            victory_points: 4,
            ..CanonicalHexOverride::default()
        },
    );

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

/// Builds sandbox factions (`uk`, pre-war `usa`, `germany`, aligned `canada`/`belgium`, neutral
/// `norway`, and spawnable `poland`).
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
                slug("belgium"),
                MinorNationDef {
                    side_id: slug("allies"),
                    controlling_major_power: Some(slug("uk")),
                    default_command_node_id: Some(slug("uk_theater_reserve")),
                    initial_belligerent: true,
                    initial_alignment: None,
                    initial_morale_bps: 7_000,
                    initial_mobilization_bps: 4_000,
                    capitulation_threshold_bps: 2_000,
                    capital_hex: HexCoord::new(1, 2),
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

/// Builds the hardware R&D tech catalog (`armor`).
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
                        sensor_bonus: 1,
                        ic_efficiency_bps: 0,
                    },
                    TechTierModifiers {
                        attack_bonus_bps: 4_000,
                        defense_bonus_bps: 2_000,
                        movement_bonus: 2,
                        range_bonus: 0,
                        sensor_bonus: 2,
                        ic_efficiency_bps: 0,
                    },
                ],
            },
        )]),
        national_affinities: BTreeMap::new(),
        initial_tech_tiers: BTreeMap::new(),
    }
}

/// Builds ground, naval, and air unit template catalogs.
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
                    ic_cost: 40,
                    manpower_cost: 1_000,
                    material_costs: material_map(&[("raw_materials", 10)]),
                    refit_material_costs: material_map(&[("raw_materials", 4)]),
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
                    sensor_range: 1,
                    supply_use: 4,
                    fuel_use: 4,
                    ic_cost: 80,
                    manpower_cost: 800,
                    material_costs: material_map(&[("raw_materials", 12), ("steel", 8)]),
                    refit_material_costs: material_map(&[("raw_materials", 5), ("steel", 3)]),
                    tech_track: Some(slug("armor")),
                },
            ),
        ]),
        naval: BTreeMap::from([
            (
                slug("destroyer"),
                NavalShipTypeDef {
                    max_hp: 100,
                    surface_attack: 14,
                    anti_air: 8,
                    asw: 12,
                    armor: 6,
                    speed_knots: 6,
                    range_hexes: 8,
                    sensor_range: 1,
                    fuel_use: 2,
                    ship_class: NavalShipClass::Surface,
                    amphibious_capacity: 0,
                    ic_cost: 60,
                    manpower_cost: 300,
                    material_costs: material_map(&[("raw_materials", 8), ("steel", 6)]),
                    refit_material_costs: material_map(&[("steel", 4)]),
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
                    ic_cost: 20,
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
                ground_attack: 8,
                naval_attack: 6,
                strategic_bombing: 4,
                defense: 14,
                range_hexes: 5,
                sensor_range: 1,
                fuel_use: 2,
                ic_cost: 50,
                manpower_cost: 200,
                material_costs: material_map(&[("raw_materials", 6), ("aluminum", 4)]),
                refit_material_costs: material_map(&[("aluminum", 3)]),
                tech_track: None,
            },
        )]),
    }
}

/// Builds the 3-tier command tree and Turn-0 force placements across all sandbox powers.
fn sandbox_oob() -> OobSpec {
    let command_nodes = [
        (
            "uk_high_command",
            "uk",
            None,
            CommandNodeKind::NationalHighCommand,
        ),
        (
            "uk_theater_reserve",
            "uk",
            Some("uk_high_command"),
            CommandNodeKind::TheaterBranchCommand,
        ),
        (
            "uk_theater_west",
            "uk",
            Some("uk_high_command"),
            CommandNodeKind::TheaterBranchCommand,
        ),
        (
            "uk_hq_west",
            "uk",
            Some("uk_theater_west"),
            CommandNodeKind::FieldHq {
                hex: HexCoord::new(1, 1),
            },
        ),
        (
            "usa_high_command",
            "usa",
            None,
            CommandNodeKind::NationalHighCommand,
        ),
        (
            "usa_theater_atlantic",
            "usa",
            Some("usa_high_command"),
            CommandNodeKind::TheaterBranchCommand,
        ),
        (
            "germany_high_command",
            "germany",
            None,
            CommandNodeKind::NationalHighCommand,
        ),
        (
            "germany_theater_west",
            "germany",
            Some("germany_high_command"),
            CommandNodeKind::TheaterBranchCommand,
        ),
        (
            "germany_hq_front",
            "germany",
            Some("germany_theater_west"),
            CommandNodeKind::FieldHq {
                hex: HexCoord::new(10, 1),
            },
        ),
    ]
    .into_iter()
    .map(|(node_slug, power_slug, parent_slug, kind)| {
        (
            slug(node_slug),
            CommandNodeDef {
                major_power_id: slug(power_slug),
                parent: parent_slug.map(slug),
                kind,
            },
        )
    })
    .collect();

    let ground_units = [
        (
            "uk_infantry_1",
            "infantry_div",
            major_nation("uk"),
            "uk_hq_west",
            (2, 1),
        ),
        (
            "uk_armor_1",
            "armor_div",
            major_nation("uk"),
            "uk_theater_west",
            (2, 2),
        ),
        (
            "canada_infantry_1",
            "infantry_div",
            minor_nation("canada"),
            "uk_theater_west",
            (0, 2),
        ),
        (
            "usa_infantry_1",
            "infantry_div",
            major_nation("usa"),
            "usa_theater_atlantic",
            (1, 5),
        ),
        (
            "germany_infantry_1",
            "infantry_div",
            major_nation("germany"),
            "germany_hq_front",
            (9, 1),
        ),
    ]
    .into_iter()
    .map(
        |(unit_slug, type_slug, owner_nation, node_slug, (column, row))| {
            (
                slug(unit_slug),
                GroundUnitPlacement {
                    unit_type_id: slug(type_slug),
                    owner_nation,
                    command_node_id: slug(node_slug),
                    hex: HexCoord::new(column, row),
                    strength_bps: BPS_SCALE,
                    experience_bps: 0,
                },
            )
        },
    )
    .collect();

    let port_ships = [
        (
            "uk_destroyer_1",
            "destroyer",
            major_nation("uk"),
            "uk_theater_west",
            (5, 5),
        ),
        (
            "uk_transport_1",
            "transport",
            major_nation("uk"),
            "uk_theater_west",
            (5, 5),
        ),
        (
            "germany_transport_1",
            "transport",
            major_nation("germany"),
            "germany_theater_west",
            (7, 5),
        ),
    ]
    .into_iter()
    .map(
        |(ship_slug, type_slug, owner_nation, node_slug, (column, row))| {
            (
                slug(ship_slug),
                PortShipPlacement {
                    unit_type_id: slug(type_slug),
                    owner_nation,
                    command_node_id: slug(node_slug),
                    port_hex: HexCoord::new(column, row),
                    hp_bps: BPS_SCALE,
                },
            )
        },
    )
    .collect();

    let air_wings = [
        (
            "uk_air_wing_1",
            major_nation("uk"),
            "uk_theater_west",
            (0, 0),
        ),
        (
            "germany_air_wing_1",
            major_nation("germany"),
            "germany_theater_west",
            (11, 0),
        ),
    ]
    .into_iter()
    .map(|(wing_slug, owner_nation, node_slug, (column, row))| {
        (
            slug(wing_slug),
            AirWingPlacement {
                unit_type_id: slug("fighter_wing"),
                owner_nation,
                command_node_id: slug(node_slug),
                airfield_hex: HexCoord::new(column, row),
                strength_bps: BPS_SCALE,
            },
        )
    })
    .collect();

    OobSpec {
        command_nodes,
        ground_units,
        port_ships,
        task_forces: BTreeMap::new(),
        air_wings,
        fixed_attachments: Vec::new(),
        minor_mobilization_forces: BTreeMap::new(),
    }
}

/// Builds baseline national stockpiles and factory rules.
fn sandbox_economy() -> EconomySpec {
    EconomySpec {
        initial_stockpiles: BTreeMap::from([
            (
                slug("uk"),
                NationEconomyInit {
                    materials: material_map(&[
                        ("raw_materials", 160),
                        ("steel", 100),
                        ("aluminum", 60),
                    ]),
                    fuel: 240,
                    manpower: 5_000,
                },
            ),
            (
                slug("usa"),
                NationEconomyInit {
                    materials: material_map(&[
                        ("raw_materials", 240),
                        ("steel", 160),
                        ("aluminum", 80),
                    ]),
                    fuel: 400,
                    manpower: 9_000,
                },
            ),
            (
                slug("germany"),
                NationEconomyInit {
                    materials: material_map(&[
                        ("raw_materials", 150),
                        ("steel", 120),
                        ("aluminum", 60),
                    ]),
                    fuel: 180,
                    manpower: 6_000,
                },
            ),
        ]),
        factory_rules: FactoryRules {
            ic_per_military_factory: 10,
            input_recipe: material_map(&[("raw_materials", 4), ("steel", 2)]),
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

/// Builds baseline staff cycle and role bindings matching [`sandbox_oob`].
fn sandbox_roles() -> RolesSpec {
    RolesSpec {
        staff_cycle: sandbox_staff_cycle(),
        power_roles: BTreeMap::from([
            (
                slug("uk"),
                build_power_roles(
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
                build_power_roles(
                    "usa",
                    "usa_high_command",
                    &[("usa_theater_role", "usa_theater_atlantic")],
                ),
            ),
            (
                slug("germany"),
                build_power_roles(
                    "germany",
                    "germany_high_command",
                    &[("germany_theater_role", "germany_theater_west")],
                ),
            ),
        ]),
    }
}

/// Constructs a canonical full-domain `12x6` [`ScenarioBundle`] for `turn_engine` tests.
pub fn sandbox_bundle() -> ScenarioBundle {
    ScenarioBundle {
        meta: ScenarioMeta {
            scenario_id: "turn_engine_sandbox".to_owned(),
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

/// Constructs a fresh `WorldState` from [`sandbox_bundle`] with `match_seed`.
pub fn sandbox_world(match_seed: u64) -> WorldState {
    WorldState::from_scenario(sandbox_bundle(), match_seed)
        .expect("canonical sandbox bundle must initialize WorldState")
}

/// Constructs a land-only [`ScenarioBundle`] with all non-land domains inert (`INV-1` parity
/// with `GroundSliceEngine`).
pub fn land_only_parity_bundle() -> ScenarioBundle {
    let mut bundle = sandbox_bundle();
    bundle.meta.scenario_id = "turn_engine_land_parity".to_owned();
    bundle.meta.calendar.max_rounds = 4;
    bundle.oob.port_ships.clear();
    bundle.oob.air_wings.clear();
    bundle.oob.task_forces.clear();
    bundle.oob.fixed_attachments.clear();
    bundle.oob.minor_mobilization_forces.clear();
    bundle.unit_types.naval.clear();
    bundle.unit_types.air.clear();
    bundle.tech.tracks.clear();
    bundle.tech.national_affinities.clear();
    bundle.tech.initial_tech_tiers.clear();
    bundle.economy.deposit_hexes.clear();
    bundle.economy.convoy_routes.clear();
    bundle.events.events.clear();
    bundle.map.sea_zones.clear();

    // Remove armor_div so no unit references a stripped tech track.
    bundle.unit_types.ground.remove("armor_div");
    bundle.oob.ground_units.remove("uk_armor_1");

    // Strip neutral/spawnable minors and sea hex overrides while zeroing non-land economy fields.
    bundle
        .factions
        .sides
        .retain(|side_id, _| matches!(side_id.as_str(), "allies" | "axis"));
    bundle
        .factions
        .minor_nations
        .retain(|minor_id, _| matches!(minor_id.as_str(), "canada" | "belgium"));
    for power in bundle.factions.major_powers.values_mut() {
        power.initial_mobilization_bps = 0;
    }
    for minor in bundle.factions.minor_nations.values_mut() {
        minor.initial_mobilization_bps = 0;
    }
    for hex_override in bundle.map.hex_overrides.values_mut() {
        if hex_override.terrain.is_some_and(|terrain| terrain.is_sea()) {
            hex_override.terrain = None;
            hex_override.sea_zone_id = None;
            hex_override.weather_zone_id = None;
        }
        if hex_override.initial_owner == Some(minor_nation("norway")) {
            hex_override.initial_owner = None;
            hex_override.city_name = None;
        }
        hex_override.victory_points = 0;
        hex_override.civilian_factories = 0;
        hex_override.military_factories = 0;
        hex_override.port_level = 0;
        hex_override.airfield_level = 0;
    }
    bundle
        .map
        .hex_overrides
        .retain(|_, hex_override| *hex_override != CanonicalHexOverride::default());
    bundle
}

/// Inserts a standard Axis major power `italy` owning capital `(9, 4)` and land hex `(9, 3)`.
pub fn add_axis_italy(bundle: &mut ScenarioBundle, initial_belligerent: bool) {
    bundle.factions.major_powers.insert(
        slug("italy"),
        MajorPowerDef {
            side_id: slug("axis"),
            initial_belligerent,
            initial_morale_bps: 7_500,
            initial_mobilization_bps: 5_000,
            capitulation_threshold_bps: 2_000,
            capital_hex: HexCoord::new(9, 4),
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(9, 4),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Urban),
            weather_zone_id: Some(slug("continental")),
            initial_owner: Some(major_nation("italy")),
            city_name: Some("Rome".to_owned()),
            victory_points: 6,
            airfield_level: 1,
            ..CanonicalHexOverride::default()
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(9, 3),
        CanonicalHexOverride {
            weather_zone_id: Some(slug("continental")),
            initial_owner: Some(major_nation("italy")),
            ..CanonicalHexOverride::default()
        },
    );
    bundle.oob.command_nodes.insert(
        slug("italy_high_command"),
        CommandNodeDef {
            major_power_id: slug("italy"),
            parent: None,
            kind: CommandNodeKind::NationalHighCommand,
        },
    );
    bundle.oob.command_nodes.insert(
        slug("italy_theater_med"),
        CommandNodeDef {
            major_power_id: slug("italy"),
            parent: Some(slug("italy_high_command")),
            kind: CommandNodeKind::TheaterBranchCommand,
        },
    );
    bundle.economy.initial_stockpiles.insert(
        slug("italy"),
        NationEconomyInit {
            materials: material_map(&[("raw_materials", 80), ("steel", 40)]),
            fuel: 120,
            manpower: 4_000,
        },
    );
    bundle.roles.power_roles.insert(
        slug("italy"),
        build_power_roles(
            "italy",
            "italy_high_command",
            &[("italy_theater_role", "italy_theater_med")],
        ),
    );
}

/// Inserts an Axis aligned minor `hungary` under `germany` owning capital `(10, 4)`.
pub fn add_axis_minor_hungary(bundle: &mut ScenarioBundle) {
    bundle.factions.minor_nations.insert(
        slug("hungary"),
        MinorNationDef {
            side_id: slug("axis"),
            controlling_major_power: Some(slug("germany")),
            default_command_node_id: Some(slug("germany_theater_west")),
            initial_belligerent: true,
            initial_alignment: None,
            initial_morale_bps: 7_000,
            initial_mobilization_bps: 4_000,
            capitulation_threshold_bps: 2_000,
            capital_hex: HexCoord::new(10, 4),
            spawnable_midgame: false,
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(10, 4),
        CanonicalHexOverride {
            weather_zone_id: Some(slug("continental")),
            initial_owner: Some(minor_nation("hungary")),
            city_name: Some("Budapest".to_owned()),
            victory_points: 2,
            airfield_level: 1,
            ..CanonicalHexOverride::default()
        },
    );
}

/// Inserts an Allied aligned minor `philippines` under `usa` owning capital `(1, 3)`.
pub fn add_usa_minor_philippines(bundle: &mut ScenarioBundle, initial_belligerent: bool) {
    bundle.factions.minor_nations.insert(
        slug("philippines"),
        MinorNationDef {
            side_id: slug("allies"),
            controlling_major_power: Some(slug("usa")),
            default_command_node_id: Some(slug("usa_theater_atlantic")),
            initial_belligerent,
            initial_alignment: None,
            initial_morale_bps: 7_000,
            initial_mobilization_bps: 4_000,
            capitulation_threshold_bps: 2_000,
            capital_hex: HexCoord::new(1, 3),
            spawnable_midgame: false,
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(1, 3),
        CanonicalHexOverride {
            initial_owner: Some(minor_nation("philippines")),
            city_name: Some("Manila".to_owned()),
            victory_points: 2,
            airfield_level: 1,
            ..CanonicalHexOverride::default()
        },
    );
}

/// Inserts an active USA -> UK sea convoy route (`atlantic_convoy`) across `sz_west -> sz_mid -> sz_east`.
pub fn add_atlantic_convoy_route(bundle: &mut ScenarioBundle) {
    bundle.economy.convoy_routes.insert(
        slug("atlantic_convoy"),
        ConvoyRouteDef {
            sender: slug("usa"),
            receiver: slug("uk"),
            origin_port: HexCoord::new(1, 5),
            dest_port: HexCoord::new(5, 5),
            sea_zone_path: vec![slug("sz_west"), slug("sz_mid"), slug("sz_east")],
            materials: material_map(&[("raw_materials", 40)]),
            fuel: 30,
        },
    );
}

/// Builds a declarative decision event targeting `target_power_slug` with explicit options.
pub fn make_decision_event(
    target_power_slug: &str,
    default_option_slug: &str,
    options: Vec<(&str, Vec<EventEffect>)>,
    condition_turn: u32,
) -> DeclarativeEventDef {
    let option_map = options
        .into_iter()
        .map(|(option_slug, effects)| {
            (
                slug(option_slug),
                DecisionOptionDef {
                    label_key: format!("label_{option_slug}"),
                    effects,
                },
            )
        })
        .collect();
    DeclarativeEventDef {
        one_shot: true,
        condition: ConditionExpr::TurnAtLeast {
            turn: condition_turn,
        },
        decision_prompt: Some(DecisionSpec {
            target_major_power: slug(target_power_slug),
            prompt_key: format!("prompt_{target_power_slug}"),
            default_option_id: slug(default_option_slug),
            options: option_map,
        }),
        effects: Vec::new(),
    }
}

/// Reconstructs `world` via `WorldState::from_checkpoint` after applying `mutate_dynamic`.
pub fn with_checkpoint_override(
    world: &WorldState,
    mutate_dynamic: impl FnOnce(&mut WorldDynamicState),
) -> WorldState {
    let mut dynamic_state = world.to_dynamic_state();
    mutate_dynamic(&mut dynamic_state);
    WorldState::from_checkpoint(world.static_scenario().clone(), dynamic_state)
        .expect("modified checkpoint must restore cleanly")
}

/// Spawns a full-strength land-deployed ground unit on `world`.
pub fn spawn_land_unit(
    world: &mut WorldState,
    unit_slug: &str,
    unit_type_slug: &str,
    owner_nation: NationId,
    command_node_slug: &str,
    coordinate: HexCoord,
) {
    let hex_id = world.hex_id(coordinate).expect("valid land coordinate");
    let ground_stats = world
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
                location: GroundUnitLocation::LandHex { hex: hex_id },
                strength_bps: BPS_SCALE,
                veterancy: VeterancyXp::ZERO,
                entrenchment: 0,
                movement_points_remaining: ground_stats.movement_points,
                has_acted: false,
                refit_tier: 0,
            },
        )
        .expect("spawn_land_unit must succeed");
}

/// Spawns a full-strength air wing on `world` with an optional active directive.
pub fn spawn_air_wing(
    world: &mut WorldState,
    wing_slug: &str,
    owner_nation: NationId,
    command_node_slug: &str,
    airfield_coordinate: HexCoord,
    directive: Option<(ActiveAirDirectiveKind, HexCoord, u8)>,
) {
    let airfield_hex = world
        .hex_id(airfield_coordinate)
        .expect("valid airfield coordinate");
    let active_directive = directive.map(|(kind, target_coord, radius_hexes)| ActiveAirDirective {
        directive: kind,
        target_hex: world.hex_id(target_coord).expect("valid directive target"),
        radius_hexes,
    });
    world
        .add_air_wing(
            slug(wing_slug),
            AirWingState {
                unit_type_id: slug("fighter_wing"),
                owner_nation,
                command_node_id: slug(command_node_slug),
                airfield_hex,
                strength_bps: BPS_SCALE,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
                directive: active_directive,
                has_acted: false,
            },
        )
        .expect("add_air_wing must succeed");
}

/// Spawns a full-HP docked port ship on `world`.
pub fn spawn_port_ship(
    world: &mut WorldState,
    ship_slug: &str,
    ship_type_slug: &str,
    owner_nation: NationId,
    command_node_slug: &str,
    port_coordinate: HexCoord,
) {
    let port_hex = world
        .hex_id(port_coordinate)
        .expect("valid port coordinate");
    world
        .add_port_ship(
            slug(ship_slug),
            PortShipState {
                unit_type_id: slug(ship_type_slug),
                owner_nation,
                command_node_id: slug(command_node_slug),
                port_hex,
                hp_bps: BPS_SCALE,
                veterancy: VeterancyXp::ZERO,
                refit_tier: 0,
            },
        )
        .expect("add_port_ship must succeed");
}

/// Inserts a sea Task Force into `world` via checkpoint reconstruction with optional convoy mission.
pub fn insert_task_force_via_checkpoint(
    world: &WorldState,
    task_force_slug: &str,
    owner_nation: NationId,
    command_node_slug: &str,
    sea_coordinate: HexCoord,
    ships: &[(&str, &str, NationId)],
    convoy_mission: Option<(&str, ActiveConvoyMissionKind)>,
) -> WorldState {
    let sea_hex = world.hex_id(sea_coordinate).expect("valid sea coordinate");
    let ship_records: BTreeMap<_, _> = ships
        .iter()
        .map(|(ship_slug, ship_type_slug, ship_owner)| {
            (
                slug(ship_slug),
                ShipRecord {
                    unit_type_id: slug(ship_type_slug),
                    owner_nation: ship_owner.clone(),
                    hp_bps: BPS_SCALE,
                    veterancy: VeterancyXp::ZERO,
                    refit_tier: 0,
                },
            )
        })
        .collect();
    let mission_assignment =
        convoy_mission.map(|(route_slug, mission_kind)| ConvoyMissionAssignment {
            route_id: slug(route_slug),
            mission: mission_kind,
        });
    with_checkpoint_override(world, |dynamic| {
        dynamic.entities.task_forces.insert(
            slug(task_force_slug),
            TaskForceState {
                owner_nation,
                command_node_id: slug(command_node_slug),
                sea_hex,
                ships: ship_records,
                embarked_ground_units: BTreeSet::new(),
                movement_points_remaining: 6,
                has_acted: false,
                convoy_mission: mission_assignment,
            },
        );
    })
}

/// Adds a fixed attachment (fort/AA/coastal battery) on an owned land hex in `world`.
pub fn add_fixed_attachment(
    world: &mut WorldState,
    attachment_slug: &str,
    owner_power_slug: &str,
    coordinate: HexCoord,
    fort_bonus: u8,
    aa_rating: u16,
    coastal_battery: u16,
) {
    let hex_id = world.hex_id(coordinate).expect("valid land coordinate");
    world
        .add_fixed_attachment(FixedAttachmentState {
            id: slug(attachment_slug),
            owner_power: slug(owner_power_slug),
            hex: hex_id,
            fort_bonus,
            aa_rating,
            coastal_battery,
        })
        .expect("add_fixed_attachment must succeed");
}

/// Builds a full 4-domain [`ConformanceFixture`] (`supports_economy/campaign/naval_air = true`).
pub fn build_conformance_fixture(match_seed: u64) -> ConformanceFixture {
    ConformanceFixture {
        initial_world: sandbox_world(match_seed),
        capabilities: EngineCapabilities {
            supports_economy: true,
            supports_campaign: true,
            supports_naval_air: true,
        },
        stage2_reassign_action: TurnAction::Ground {
            action: GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: slug("uk_infantry_1"),
                },
                new_command_node_id: slug("uk_theater_reserve"),
            },
        },
        stage2_economy_action: Some(TurnAction::Economy {
            action: EconomyAction::InvestResearch {
                tech_track_id: slug("armor"),
                ic_spend: safe_i64(10),
            },
        }),
        stage2_campaign_action: Some(TurnAction::Campaign {
            action: CampaignAction::InfluenceMinor {
                minor_nation_id: slug("norway"),
                ic_spend: safe_i64(10),
            },
        }),
        live_move_action: TurnAction::Ground {
            action: GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(3, 1)],
            },
        },
        live_naval_air_action: Some(TurnAction::NavalAir {
            action: NavalAirAction::AssembleTaskForce {
                port_hex: HexCoord::new(5, 5),
                ship_ids: vec![slug("uk_destroyer_1")],
                sea_hex: HexCoord::new(6, 5),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
            },
        }),
        viewport: sandbox_viewport(),
    }
}
