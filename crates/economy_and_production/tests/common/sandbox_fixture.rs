//! Static `12x6` sandbox scenario fixture builders shared across `economy_and_production`
//! integration tests (`native` and `wasm32`).

use std::collections::{BTreeMap, BTreeSet};

use scenario_schema::{
    AirWingPlacement, CanonicalHexOverride, CommandNodeDef, EconomySpec, FactionsSpec,
    GroundUnitPlacement, MapBundle, NationEconomyInit, OobSpec, PortShipPlacement, RolesSpec,
};
use sim_core::{
    AirWingTypeDef, CANONICAL_HASH_VERSION, CalendarSpec, CommandNodeId, CommandNodeKind,
    ConvoyRouteDef, DepositDef, EventsSpec, FactoryRules, GroundUnitTypeDef, HexCoord, HexId,
    InitialAlignment, MajorPowerDef, MinorNationDef, NavalShipClass, NavalShipTypeDef,
    PlayableSide, RULESET_VERSION, RoleArchetype, RoleBindingDef, RoleId, SCHEMA_VERSION,
    ScenarioBundle, ScenarioMeta, SeaZoneDef, Season, SideDef, StaffStageDef, StaffStagePhase,
    TechSpec, TechTierModifiers, TechTrackDef, TerrainType, UnitTypesSpec, WeatherSpec,
    WeatherState, WeatherZoneDef, WorldState,
};

use super::{major_nation, material_map, minor_nation, sandbox_hex_id, slug};

/// Map width of the canonical `12x6` Cut 8 economy sandbox scenario.
pub const SANDBOX_WIDTH: u16 = 12;
/// Map height of the canonical `12x6` Cut 8 economy sandbox scenario.
pub const SANDBOX_HEIGHT: u16 = 6;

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

/// Builds the four sandbox sea zones including the unmapped intermediate `sz_empty_lane`.
fn sandbox_sea_zones() -> BTreeMap<sim_core::SeaZoneId, SeaZoneDef> {
    let definitions = [
        (
            "sz_west",
            "West Approaches",
            &["sz_mid", "sz_empty_lane"][..],
        ),
        ("sz_mid", "Mid Atlantic", &["sz_west", "sz_east"][..]),
        (
            "sz_empty_lane",
            "Unmapped Deep Lane",
            &["sz_west", "sz_east"][..],
        ),
        ("sz_east", "East Channel", &["sz_mid", "sz_empty_lane"][..]),
    ];
    definitions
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

/// Populates baseline west/east territory and continental weather overrides across the `12x6` grid.
fn base_grid_overrides() -> BTreeMap<HexId, CanonicalHexOverride> {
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
    hex_overrides
}

/// Constructs an urban capital hex override with factories, victory points, and airfield.
fn urban_capital_override(
    owner: sim_core::NationId,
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

/// Inserts named minor capitals, coastal ports, sea-lane cells, and row-5 ownership into `overrides`.
fn apply_named_hex_overrides(overrides: &mut BTreeMap<HexId, CanonicalHexOverride>) {
    overrides.insert(
        sandbox_hex_id(0, 0),
        urban_capital_override(major_nation("uk"), "London", 10, 3, 2, None),
    );
    overrides.insert(
        sandbox_hex_id(0, 5),
        urban_capital_override(major_nation("usa"), "Washington", 10, 3, 2, None),
    );
    overrides.insert(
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
    let minor_capitals = [
        ((0, 2), minor_nation("canada"), "Ottawa", 2),
        ((1, 2), minor_nation("belgium"), "Brussels", 3),
        ((0, 4), minor_nation("norway"), "Oslo", 2),
    ];
    for ((column, row), owner, city_name, victory_points) in minor_capitals {
        overrides.insert(
            sandbox_hex_id(column, row),
            CanonicalHexOverride {
                initial_owner: Some(owner),
                city_name: Some(city_name.to_owned()),
                victory_points,
                ..CanonicalHexOverride::default()
            },
        );
    }
    overrides.insert(
        sandbox_hex_id(1, 4),
        CanonicalHexOverride {
            initial_owner: Some(minor_nation("norway")),
            ..CanonicalHexOverride::default()
        },
    );
    for (column, owner, port_level) in [
        (1, major_nation("usa"), 2),
        (5, major_nation("uk"), 2),
        (6, major_nation("uk"), 0),
    ] {
        overrides.insert(
            sandbox_hex_id(column, 5),
            CanonicalHexOverride {
                initial_owner: Some(owner),
                port_level,
                ..CanonicalHexOverride::default()
            },
        );
    }
    for (column, terrain, weather_slug, sea_slug) in [
        (2, TerrainType::Coastal, "atlantic", "sz_west"),
        (3, TerrainType::Ocean, "atlantic", "sz_mid"),
        (4, TerrainType::Coastal, "continental", "sz_east"),
    ] {
        overrides.insert(
            sandbox_hex_id(column, 5),
            CanonicalHexOverride {
                terrain: Some(terrain),
                weather_zone_id: Some(slug(weather_slug)),
                sea_zone_id: Some(slug(sea_slug)),
                ..CanonicalHexOverride::default()
            },
        );
    }
    for column in 7..=10 {
        overrides.insert(
            sandbox_hex_id(column, 5),
            CanonicalHexOverride {
                weather_zone_id: Some(slug("continental")),
                initial_owner: Some(major_nation("germany")),
                ..CanonicalHexOverride::default()
            },
        );
    }
}

/// Builds the `12x6` land-and-sea sandbox [`MapBundle`].
fn sandbox_map() -> MapBundle {
    let mut hex_overrides = base_grid_overrides();
    apply_named_hex_overrides(&mut hex_overrides);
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

/// Builds sandbox major powers (`uk`, pre-war `usa`, `germany`).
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

/// Builds sandbox minor nations (aligned `canada`/`belgium`, neutral `norway`, spawnable `poland`).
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

/// Builds the 3-tier [`FactionsSpec`] for the sandbox scenario.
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

/// Constructs a [`TechTierModifiers`] record from explicit combat, range, sensor, and IC fields.
const fn tech_modifiers(
    attack_bonus_bps: i32,
    defense_bonus_bps: i32,
    movement_bonus: i8,
    range_bonus: i16,
    sensor_bonus: i8,
    ic_efficiency_bps: i32,
) -> TechTierModifiers {
    TechTierModifiers {
        attack_bonus_bps,
        defense_bonus_bps,
        movement_bonus,
        range_bonus,
        sensor_bonus,
        ic_efficiency_bps,
    }
}

/// Builds hardware R&D tracks (`armor`, `industry`, `naval_tech`, `air_tech`) and affinities.
fn sandbox_tech() -> TechSpec {
    TechSpec {
        tracks: BTreeMap::from([
            (
                slug("armor"),
                TechTrackDef {
                    max_tier: 2,
                    tier_costs_ic: vec![100, 200],
                    tier_modifiers: vec![
                        tech_modifiers(2_000, 1_000, 1, 0, 1, 0),
                        tech_modifiers(4_000, 2_000, 2, 0, 2, 0),
                    ],
                },
            ),
            (
                slug("industry"),
                TechTrackDef {
                    max_tier: 2,
                    tier_costs_ic: vec![100, 200],
                    tier_modifiers: vec![
                        tech_modifiers(0, 0, 0, 0, 0, 2_000),
                        tech_modifiers(0, 0, 0, 0, 0, 5_000),
                    ],
                },
            ),
            (
                slug("naval_tech"),
                TechTrackDef {
                    max_tier: 1,
                    tier_costs_ic: vec![80],
                    tier_modifiers: vec![tech_modifiers(1_500, 500, 1, 1, 1, 0)],
                },
            ),
            (
                slug("air_tech"),
                TechTrackDef {
                    max_tier: 1,
                    tier_costs_ic: vec![90],
                    tier_modifiers: vec![tech_modifiers(1_500, 500, 0, 2, 1, 0)],
                },
            ),
        ]),
        national_affinities: BTreeMap::from([(
            slug("uk"),
            BTreeMap::from([(slug("armor"), 10_000)]),
        )]),
        initial_tech_tiers: BTreeMap::new(),
    }
}

/// Builds ground unit templates (`infantry_div`, `armor_div`).
fn sandbox_ground_unit_types() -> BTreeMap<sim_core::UnitTypeId, GroundUnitTypeDef> {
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

/// Builds naval and air unit templates (`destroyer`, `transport`, `fighter_wing`).
fn sandbox_unit_types() -> UnitTypesSpec {
    UnitTypesSpec {
        ground: sandbox_ground_unit_types(),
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
                    sensor_range: 1,
                    fuel_use: 2,
                    ship_class: NavalShipClass::Surface,
                    amphibious_capacity: 0,
                    ic_cost: 60,
                    manpower_cost: 300,
                    material_costs: material_map(&[("raw_materials", 8), ("steel", 6)]),
                    refit_material_costs: material_map(&[("steel", 4)]),
                    tech_track: Some(slug("naval_tech")),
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
                ground_attack: 6,
                naval_attack: 4,
                strategic_bombing: 2,
                defense: 14,
                range_hexes: 4,
                sensor_range: 1,
                fuel_use: 2,
                ic_cost: 50,
                manpower_cost: 200,
                material_costs: material_map(&[("raw_materials", 6), ("aluminum", 4)]),
                refit_material_costs: material_map(&[("aluminum", 3)]),
                tech_track: Some(slug("air_tech")),
            },
        )]),
    }
}

/// Builds the 3-tier command hierarchy for `uk`, `usa`, and `germany`.
fn sandbox_command_nodes() -> BTreeMap<CommandNodeId, CommandNodeDef> {
    let entries = [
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
    ];
    entries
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

/// Builds Turn-0 ground units, port ships, and air wings across all sandbox powers.
fn sandbox_oob() -> OobSpec {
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
            (3, 1),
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
                    strength_bps: 10_000,
                    experience_bps: 0,
                },
            )
        },
    )
    .collect();

    let port_ships = [
        ("uk_destroyer_1", "destroyer", (5, 5)),
        ("uk_transport_1", "transport", (5, 5)),
    ]
    .into_iter()
    .map(|(ship_slug, type_slug, (column, row))| {
        (
            slug(ship_slug),
            PortShipPlacement {
                unit_type_id: slug(type_slug),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_west"),
                port_hex: HexCoord::new(column, row),
                hp_bps: 10_000,
            },
        )
    })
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
                strength_bps: 10_000,
            },
        )
    })
    .collect();

    OobSpec {
        command_nodes: sandbox_command_nodes(),
        ground_units,
        port_ships,
        task_forces: BTreeMap::new(),
        air_wings,
        fixed_attachments: Vec::new(),
        minor_mobilization_forces: BTreeMap::new(),
    }
}

/// Builds baseline national stockpiles, factory rules, and resource deposits.
fn sandbox_economy() -> EconomySpec {
    EconomySpec {
        initial_stockpiles: BTreeMap::from([
            (
                slug("uk"),
                NationEconomyInit {
                    materials: material_map(&[
                        ("raw_materials", 120),
                        ("steel", 80),
                        ("aluminum", 40),
                    ]),
                    fuel: 200,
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
                        ("raw_materials", 110),
                        ("steel", 100),
                        ("aluminum", 50),
                    ]),
                    fuel: 150,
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
        deposit_hexes: BTreeMap::from([
            (
                sandbox_hex_id(1, 0),
                DepositDef {
                    yield_per_turn: material_map(&[("raw_materials", 40), ("steel", 20)]),
                    fuel_yield: 15,
                    starts_developed: true,
                },
            ),
            (
                sandbox_hex_id(2, 0),
                DepositDef {
                    yield_per_turn: material_map(&[("raw_materials", 30)]),
                    fuel_yield: 10,
                    starts_developed: false,
                },
            ),
            (
                sandbox_hex_id(0, 2),
                DepositDef {
                    yield_per_turn: material_map(&[("raw_materials", 20), ("aluminum", 10)]),
                    fuel_yield: 5,
                    starts_developed: true,
                },
            ),
            (
                sandbox_hex_id(9, 0),
                DepositDef {
                    yield_per_turn: material_map(&[("raw_materials", 50)]),
                    fuel_yield: 20,
                    starts_developed: true,
                },
            ),
        ]),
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

/// Constructs a canonically normalized `12x6` [`ScenarioBundle`] for Cut 8 tests.
pub fn economy_sandbox_bundle() -> ScenarioBundle {
    ScenarioBundle {
        meta: ScenarioMeta {
            scenario_id: "economy_and_production_sandbox".to_owned(),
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

/// Validates `bundle`, initializes a [`WorldState`] with `match_seed`, and activates Turn-1
/// `"uk"` so tests adding lexicographically earlier Allied powers (such as `"france"`) keep
/// `"uk"` as `active_power`.
pub fn world_with_uk_active(bundle: ScenarioBundle, match_seed: u64) -> WorldState {
    scenario_schema::validate_canonical_bundle(&bundle)
        .expect("custom Cut 8 sandbox bundle must pass canonical scenario validation");
    let mut world = WorldState::from_scenario(bundle, match_seed)
        .expect("custom Cut 8 sandbox bundle must initialize WorldState");
    world
        .advance_turn(1, PlayableSide::Allies, slug("uk"))
        .expect("set Turn-1 active_power to uk");
    assert_eq!(world.turn_meta().active_power, slug("uk"));
    world
}

/// Initializes a fresh `12x6` [`WorldState`] from [`economy_sandbox_bundle`] with `match_seed`.
pub fn economy_sandbox_world(match_seed: u64) -> WorldState {
    let bundle = economy_sandbox_bundle();
    scenario_schema::validate_canonical_bundle(&bundle)
        .expect("sandbox Cut 8 bundle must pass canonical scenario validation");
    WorldState::from_scenario(bundle, match_seed)
        .expect("sandbox Cut 8 bundle must initialize WorldState")
}

/// Initializes a fresh `12x6` [`WorldState`] containing belligerent allied `france` while
/// explicitly setting Turn-1 `active_power` to `"uk"` (`from_scenario` otherwise selects
/// lexicographically first `"france"`).
pub fn economy_sandbox_world_with_allied_france(match_seed: u64) -> WorldState {
    let mut bundle = economy_sandbox_bundle();
    add_allied_france(&mut bundle);
    world_with_uk_active(bundle, match_seed)
}

/// Adds belligerent Allied major power `france` owning capital `(4, 3)` and port `(4, 4)`
/// (adjacent to `sz_east` at `(4, 5)`) for cross-power access, convoy chaining, and Tier-3 tests.
///
/// Note: because `"france" < "uk"` lexicographically, `WorldState::from_scenario` initializes
/// Turn-1 Allies `active_power` to `"france"`. Tests verifying UK-active actions must use
/// [`economy_sandbox_world_with_allied_france`] or [`world_with_uk_active`].
pub fn add_allied_france(bundle: &mut ScenarioBundle) {
    bundle.factions.major_powers.insert(
        slug("france"),
        MajorPowerDef {
            side_id: slug("allies"),
            initial_belligerent: true,
            initial_morale_bps: 7_500,
            initial_mobilization_bps: 5_000,
            capitulation_threshold_bps: 2_000,
            capital_hex: HexCoord::new(4, 3),
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(4, 3),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Urban),
            initial_owner: Some(major_nation("france")),
            city_name: Some("Paris".to_owned()),
            victory_points: 8,
            airfield_level: 1,
            civilian_factories: 2,
            military_factories: 1,
            ..CanonicalHexOverride::default()
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(4, 4),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("france")),
            port_level: 2,
            ..CanonicalHexOverride::default()
        },
    );
    bundle.oob.command_nodes.insert(
        slug("france_high_command"),
        CommandNodeDef {
            major_power_id: slug("france"),
            parent: None,
            kind: CommandNodeKind::NationalHighCommand,
        },
    );
    bundle.oob.command_nodes.insert(
        slug("france_theater_home"),
        CommandNodeDef {
            major_power_id: slug("france"),
            parent: Some(slug("france_high_command")),
            kind: CommandNodeKind::TheaterBranchCommand,
        },
    );
    bundle.economy.initial_stockpiles.insert(
        slug("france"),
        NationEconomyInit {
            materials: material_map(&[("raw_materials", 60)]),
            fuel: 100,
            manpower: 4_000,
        },
    );
    bundle.roles.power_roles.insert(
        slug("france"),
        power_roles(
            "france",
            "france_high_command",
            &[("france_theater_role", "france_theater_home")],
        ),
    );
}

/// Inserts a standard `usa -> uk` convoy route (`convoy_usa_uk`) traversing
/// `[sz_west, sz_mid, sz_east]` into `bundle`.
pub fn add_usa_to_uk_convoy(bundle: &mut ScenarioBundle) {
    bundle.economy.convoy_routes.insert(
        slug("convoy_usa_uk"),
        ConvoyRouteDef {
            sender: slug("usa"),
            receiver: slug("uk"),
            origin_port: HexCoord::new(1, 5),
            dest_port: HexCoord::new(5, 5),
            sea_zone_path: vec![slug("sz_west"), slug("sz_mid"), slug("sz_east")],
            materials: material_map(&[("raw_materials", 60), ("steel", 40)]),
            fuel: 50,
        },
    );
}
