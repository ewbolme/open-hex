//! Canonical `ScenarioBundle` builders and identifier/viewport helpers shared across
//! `match_protocol` integration and `wasm32` parity tests.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::str::FromStr;

use match_protocol::ProtocolReplayStep;
use scenario_schema::{
    AirWingPlacement, CanonicalHexOverride, CommandNodeDef, DecisionOptionDef, DecisionSpec,
    DeclarativeEventDef, EconomySpec, EventEffect, FactionsSpec, GroundUnitPlacement, MapBundle,
    NationEconomyInit, OobSpec, PortShipPlacement, RolesSpec,
};
use sim_core::{
    AirWingTypeDef, BPS_SCALE, CANONICAL_HASH_VERSION, CalendarSpec, CampaignAction, CommandNodeId,
    CommandNodeKind, CommandableEntityRef, ConditionExpr, ConvoyRouteDef, EconomyAction,
    EventsSpec, FactoryRules, GroundAction, GroundUnitTypeDef, HexCoord, HexId, HexRect,
    InitialAlignment, MajorPowerDef, MaterialMap, MinorNationDef, NationId, NavalAirAction,
    NavalShipClass, NavalShipTypeDef, PlayableSide, RULESET_VERSION, RoleArchetype, RoleBindingDef,
    RoleId, SCHEMA_VERSION, SafeI64, ScenarioBundle, ScenarioMeta, SeaZoneDef, Season, SideDef,
    SideId, StaffStageDef, StaffStagePhase, TechSpec, TechTierModifiers, TechTrackDef, TerrainType,
    TurnAction, UnitTypesSpec, WeatherSpec, WeatherState, WeatherZoneDef,
};

/// Width of the canonical `12x6` multi-domain integration sandbox map.
pub const SANDBOX_WIDTH: u16 = 12;
/// Height of the canonical `12x6` multi-domain integration sandbox map.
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

/// Constructs a canonical `MaterialMap` from `(material_slug, quantity)` pairs.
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

/// Computes row-major [`HexId`] on the `12x6` sandbox map.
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

/// Returns the `SideId` for `"allies"`.
pub fn allies_side() -> SideId {
    slug("allies")
}

/// Returns the `SideId` for `"axis"`.
pub fn axis_side() -> SideId {
    slug("axis")
}

/// Builds canonical national and theater role bindings for one major power.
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

/// Builds three weather zones (`temperate`, `atlantic`, `continental`) matching `turn_engine`.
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

/// Inserts base land ownership and continental weather overrides onto the `12x6` sandbox map.
fn seed_sandbox_land_ownership(hex_overrides: &mut BTreeMap<HexId, CanonicalHexOverride>) {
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
}

/// Inserts capitals, minor cities, and forward airfields onto the `12x6` sandbox map.
fn insert_sandbox_cities_and_airfields(hex_overrides: &mut BTreeMap<HexId, CanonicalHexOverride>) {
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
    for (column, row, owner, city_name, victory_points, airfield_level, port_level) in [
        (0, 2, minor_nation("canada"), Some("Ottawa"), 2, 1, 0),
        (1, 2, minor_nation("belgium"), Some("Brussels"), 3, 0, 0),
        (0, 4, minor_nation("norway"), Some("Oslo"), 2, 0, 0),
        (1, 4, minor_nation("norway"), None, 0, 0, 1),
        (5, 4, major_nation("uk"), None, 0, 1, 0),
    ] {
        hex_overrides.insert(
            sandbox_hex_id(column, row),
            CanonicalHexOverride {
                initial_owner: Some(owner),
                city_name: city_name.map(str::to_owned),
                victory_points,
                airfield_level,
                port_level,
                ..CanonicalHexOverride::default()
            },
        );
    }
    hex_overrides.insert(
        sandbox_hex_id(8, 4),
        CanonicalHexOverride {
            weather_zone_id: Some(slug("continental")),
            initial_owner: Some(major_nation("germany")),
            airfield_level: 1,
            ..CanonicalHexOverride::default()
        },
    );
}

/// Inserts bottom-row ports, sea lanes, German coast, and Warsaw onto the `12x6` sandbox map.
fn insert_sandbox_ports_and_sea_lanes(hex_overrides: &mut BTreeMap<HexId, CanonicalHexOverride>) {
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
}

/// Builds the `12x6` sandbox [`MapBundle`] matching `turn_engine`'s canonical parity map.
fn sandbox_map() -> MapBundle {
    let mut hex_overrides = BTreeMap::new();
    seed_sandbox_land_ownership(&mut hex_overrides);
    insert_sandbox_cities_and_airfields(&mut hex_overrides);
    insert_sandbox_ports_and_sea_lanes(&mut hex_overrides);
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

/// Builds the major power definitions (`uk`, `usa`, `germany`) for the sandbox scenario.
fn sandbox_major_powers() -> BTreeMap<sim_core::MajorPowerId, MajorPowerDef> {
    BTreeMap::from([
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
    ])
}

/// Builds the minor nation definitions (`canada`, `belgium`, `norway`, `poland`) for the sandbox.
fn sandbox_minor_nations() -> BTreeMap<sim_core::MinorNationId, MinorNationDef> {
    BTreeMap::from([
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
    ])
}

/// Builds canonical sandbox factions (`uk`, `usa`, `germany`, plus minors).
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
        major_powers: sandbox_major_powers(),
        minor_nations: sandbox_minor_nations(),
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

/// Builds ground unit templates (`infantry_div`, `armor_div`) for the sandbox scenario.
fn sandbox_ground_types() -> BTreeMap<sim_core::UnitTypeId, GroundUnitTypeDef> {
    BTreeMap::from([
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
    ])
}

/// Builds naval ship templates (`destroyer`, `transport`) for the sandbox scenario.
fn sandbox_naval_types() -> BTreeMap<sim_core::UnitTypeId, NavalShipTypeDef> {
    BTreeMap::from([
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
    ])
}

/// Builds ground, naval, and air unit catalogs matching `turn_engine`.
fn sandbox_unit_types() -> UnitTypesSpec {
    UnitTypesSpec {
        ground: sandbox_ground_types(),
        naval: sandbox_naval_types(),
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

/// Builds the 3-tier sandbox command node table across `uk`, `usa`, and `germany`.
fn sandbox_command_nodes() -> BTreeMap<CommandNodeId, CommandNodeDef> {
    [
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
    .collect()
}

/// Builds the starting ground unit placements for the sandbox scenario.
fn sandbox_ground_placements() -> BTreeMap<sim_core::UnitId, GroundUnitPlacement> {
    [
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
    .collect()
}

/// Builds the starting port ship and air wing placements for the sandbox scenario.
fn sandbox_naval_and_air_placements() -> (
    BTreeMap<sim_core::ShipId, PortShipPlacement>,
    BTreeMap<sim_core::AirWingId, AirWingPlacement>,
) {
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

    (port_ships, air_wings)
}

/// Builds the 3-tier command tree and Turn-0 force placements matching `turn_engine`.
fn sandbox_oob() -> OobSpec {
    let (port_ships, air_wings) = sandbox_naval_and_air_placements();
    OobSpec {
        command_nodes: sandbox_command_nodes(),
        ground_units: sandbox_ground_placements(),
        port_ships,
        task_forces: BTreeMap::new(),
        air_wings,
        fixed_attachments: Vec::new(),
        minor_mobilization_forces: BTreeMap::new(),
    }
}

/// Builds baseline national stockpiles and factory rules matching `turn_engine`.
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

/// Builds baseline staff cycle and role bindings matching `sandbox_oob`.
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

/// Constructs the canonical full-domain `12x6` [`ScenarioBundle`] shared across integration tests.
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

/// Constructs an alternate [`ScenarioBundle`] with a distinct `ScenarioBundleHash`.
pub fn alternate_sandbox_bundle() -> ScenarioBundle {
    let mut bundle = sandbox_bundle();
    bundle.meta.scenario_id = "match_protocol_alternate_sandbox".to_owned();
    bundle
}

/// Constructs the 2-round multi-domain [`ScenarioBundle`] with belligerent USA and active
/// Atlantic convoy route matching `turn_engine`'s `wasm_parity` bundle bit-for-bit.
pub fn multi_domain_bundle() -> ScenarioBundle {
    let mut bundle = sandbox_bundle();
    bundle
        .factions
        .major_powers
        .get_mut("usa")
        .expect("usa")
        .initial_belligerent = true;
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
    bundle
}

/// Returns the 3 power-turn action lists matching `turn_engine`'s `multi_domain_replay_steps`.
pub fn multi_domain_three_turns() -> [Vec<ProtocolReplayStep>; 3] {
    [
        vec![
            ProtocolReplayStep::BeginStage2 {},
            ProtocolReplayStep::ApplyAction {
                action: TurnAction::Economy {
                    action: EconomyAction::InvestResearch {
                        tech_track_id: slug("armor"),
                        ic_spend: safe_i64(10),
                    },
                },
            },
            ProtocolReplayStep::ApplyAction {
                action: TurnAction::Campaign {
                    action: CampaignAction::InfluenceMinor {
                        minor_nation_id: slug("norway"),
                        ic_spend: safe_i64(10),
                    },
                },
            },
            ProtocolReplayStep::ApplyAction {
                action: TurnAction::Ground {
                    action: GroundAction::ReassignCommand {
                        target: CommandableEntityRef::GroundUnit {
                            id: slug("uk_infantry_1"),
                        },
                        new_command_node_id: slug("uk_theater_reserve"),
                    },
                },
            },
            ProtocolReplayStep::FinishStage2 {},
            ProtocolReplayStep::ApplyAction {
                action: TurnAction::Ground {
                    action: GroundAction::MoveUnit {
                        unit_id: slug("uk_infantry_1"),
                        path: vec![HexCoord::new(3, 1)],
                    },
                },
            },
            ProtocolReplayStep::ApplyAction {
                action: TurnAction::NavalAir {
                    action: NavalAirAction::AssembleTaskForce {
                        port_hex: HexCoord::new(5, 5),
                        ship_ids: vec![slug("uk_destroyer_1")],
                        sea_hex: HexCoord::new(6, 5),
                        command_node_id: slug("uk_theater_west"),
                        owner_nation: major_nation("uk"),
                    },
                },
            },
            ProtocolReplayStep::EndTurn {},
        ],
        vec![
            ProtocolReplayStep::ApplyAction {
                action: TurnAction::Ground {
                    action: GroundAction::EntrenchUnit {
                        unit_id: slug("usa_infantry_1"),
                    },
                },
            },
            ProtocolReplayStep::EndTurn {},
        ],
        vec![
            ProtocolReplayStep::ApplyAction {
                action: TurnAction::Ground {
                    action: GroundAction::MoveUnit {
                        unit_id: slug("germany_infantry_1"),
                        path: vec![HexCoord::new(8, 1)],
                    },
                },
            },
            ProtocolReplayStep::EndTurn {},
        ],
    ]
}

/// Builds the minimal two-power (`uk` vs `germany`) factions for `tiny_two_power_bundle`.
fn tiny_two_power_factions() -> FactionsSpec {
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
                slug("germany"),
                MajorPowerDef {
                    side_id: slug("axis"),
                    initial_belligerent: true,
                    initial_morale_bps: 8_000,
                    initial_mobilization_bps: 6_000,
                    capitulation_threshold_bps: 2_000,
                    capital_hex: HexCoord::new(3, 0),
                },
            ),
        ]),
        minor_nations: BTreeMap::new(),
    }
}

/// Builds the minimal two-power OOB and economy for `tiny_two_power_bundle`.
fn tiny_two_power_oob_and_economy() -> (OobSpec, EconomySpec) {
    let command_nodes = [
        (
            "uk_high_command",
            "uk",
            None,
            CommandNodeKind::NationalHighCommand,
        ),
        (
            "uk_theater_west",
            "uk",
            Some("uk_high_command"),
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

    let oob = OobSpec {
        command_nodes,
        ground_units: BTreeMap::new(),
        port_ships: BTreeMap::new(),
        task_forces: BTreeMap::new(),
        air_wings: BTreeMap::new(),
        fixed_attachments: Vec::new(),
        minor_mobilization_forces: BTreeMap::new(),
    };
    let economy = EconomySpec {
        initial_stockpiles: BTreeMap::from([
            (
                slug("uk"),
                NationEconomyInit {
                    materials: material_map(&[("raw_materials", 100)]),
                    fuel: 100,
                    manpower: 5_000,
                },
            ),
            (
                slug("germany"),
                NationEconomyInit {
                    materials: material_map(&[("raw_materials", 100)]),
                    fuel: 100,
                    manpower: 5_000,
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
    };
    (oob, economy)
}

/// Builds a compact `4x2` two-power canonical [`ScenarioBundle`] (`uk` vs `germany`) supporting
/// fast 750-turn checkpoint-retention and peer-import pruning tests.
pub fn tiny_two_power_bundle(max_rounds: u32) -> ScenarioBundle {
    let transitions = BTreeMap::from([
        (Season::Spring, [10_000, 0, 0, 0]),
        (Season::Summer, [10_000, 0, 0, 0]),
        (Season::Autumn, [10_000, 0, 0, 0]),
        (Season::Winter, [10_000, 0, 0, 0]),
    ]);
    let (oob, economy) = tiny_two_power_oob_and_economy();
    let mut unit_types = UnitTypesSpec {
        ground: sandbox_ground_types(),
        naval: BTreeMap::new(),
        air: BTreeMap::new(),
    };
    unit_types.ground.remove("armor_div");

    ScenarioBundle {
        meta: ScenarioMeta {
            scenario_id: "match_protocol_tiny_two_power".to_owned(),
            schema_version: SCHEMA_VERSION.to_owned(),
            ruleset_version: RULESET_VERSION.to_owned(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
            calendar: CalendarSpec {
                start_year: 1939,
                start_month: 9,
                start_day: 1,
                days_per_round: 14,
                max_rounds,
            },
        },
        map: MapBundle {
            width: 4,
            height: 2,
            default_terrain: TerrainType::Plains,
            default_weather_zone: slug("temperate"),
            default_sea_zone_id: None,
            sea_zones: BTreeMap::new(),
            hex_overrides: BTreeMap::from([
                (
                    HexId(0),
                    urban_capital_override(major_nation("uk"), "London", 10, 2, 2, None),
                ),
                (
                    HexId(3),
                    urban_capital_override(major_nation("germany"), "Berlin", 10, 2, 2, None),
                ),
            ]),
        },
        weather: WeatherSpec {
            zones: BTreeMap::from([(
                slug("temperate"),
                WeatherZoneDef {
                    name: "Temperate".to_owned(),
                    initial_weather: WeatherState::Clear,
                    transitions,
                },
            )]),
        },
        factions: tiny_two_power_factions(),
        unit_types,
        oob,
        economy,
        tech: TechSpec {
            tracks: BTreeMap::new(),
            national_affinities: BTreeMap::new(),
            initial_tech_tiers: BTreeMap::new(),
        },
        events: EventsSpec {
            events: BTreeMap::new(),
        },
        roles: RolesSpec {
            staff_cycle: sandbox_staff_cycle(),
            power_roles: BTreeMap::from([
                (
                    slug("uk"),
                    build_power_roles(
                        "uk",
                        "uk_high_command",
                        &[("uk_theater_west_role", "uk_theater_west")],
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
        },
    }
}

/// Builds a sandbox [`ScenarioBundle`] where Turn-1 UK holds a pending decision that triggers
/// immediate mid-turn `Allies` victory (`ev_mid_turn_win` / `opt_victory`).
pub fn mid_turn_victory_bundle() -> ScenarioBundle {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_mid_turn_win"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: Some(DecisionSpec {
                target_major_power: slug("uk"),
                prompt_key: "prompt_mid_turn_win".to_owned(),
                default_option_id: slug("opt_victory"),
                options: BTreeMap::from([(
                    slug("opt_victory"),
                    DecisionOptionDef {
                        label_key: "label_victory".to_owned(),
                        effects: vec![EventEffect::TriggerVictory {
                            winner: PlayableSide::Allies,
                        }],
                    },
                )]),
            }),
            effects: Vec::new(),
        },
    );
    bundle
}

/// Builds a sandbox [`ScenarioBundle`] that declares Turn-0 instant `Allies` victory during
/// `TurnEngine::from_static_scenario`.
pub fn turn_zero_victory_bundle() -> ScenarioBundle {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_turn_zero_win"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::TriggerVictory {
                winner: PlayableSide::Allies,
            }],
        },
    );
    bundle
}

/// Returns the `RespondDecision` [`TurnAction`] triggering mid-turn `Allies` victory in
/// [`mid_turn_victory_bundle`].
pub fn mid_turn_victory_action() -> TurnAction {
    TurnAction::Campaign {
        action: CampaignAction::RespondDecision {
            event_id: slug("ev_mid_turn_win"),
            option_id: slug("opt_victory"),
        },
    }
}
