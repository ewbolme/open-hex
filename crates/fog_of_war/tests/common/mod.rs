//! Shared target-agnostic (`native` and `wasm32`) scenario builders, test validators, and
//! deterministic digest/canary helpers for `fog_of_war` integration tests.

#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::str::FromStr;

use fog_of_war::{DomainActionValidator, ValidationError, ValidationView};
use scenario_schema::{
    AirWingPlacement, CanonicalHexOverride, CommandNodeDef, EconomySpec, FactionsSpec,
    FixedAttachmentPlacement, GroundUnitPlacement, MapBundle, NationEconomyInit,
    NavalShipPlacement, OobSpec, PortShipPlacement, RolesSpec, TaskForcePlacement,
};
use sha2::{Digest, Sha256};
use sim_core::{
    AirWingTypeDef, CANONICAL_HASH_VERSION, CalendarSpec, CommandNodeId, CommandNodeKind,
    ConditionExpr, ConvoyRouteDef, DecisionOptionDef, DecisionSpec, DeclarativeEventDef,
    DepositDef, EventEffect, EventsSpec, FactoryRules, GroundUnitTypeDef, HexCoord, HexDir, HexId,
    InitialAlignment, MajorPowerDef, MaterialMap, MinorNationDef, NationId, NavalShipClass,
    NavalShipTypeDef, PlayableSide, RULESET_VERSION, RoleArchetype, RoleBindingDef, RoleId,
    SCHEMA_VERSION, ScenarioBundle, ScenarioMeta, SeaZoneDef, Season, SideDef, StaffStageDef,
    StaffStagePhase, StaticScenario, TechSpec, TechTierModifiers, TechTrackDef, TerrainType,
    TurnAction, UnitTypesSpec, WeatherSpec, WeatherState, WeatherZoneDef, WorldState,
};

/// Map width of the canonical Cut 3 test scenario.
pub const BASELINE_WIDTH: u16 = 8;
/// Map height of the canonical Cut 3 test scenario.
pub const BASELINE_HEIGHT: u16 = 5;

/// Parses a validated identifier newtype from a static test slug.
pub fn slug<T>(raw_slug: &str) -> T
where
    T: FromStr,
    T::Err: Debug,
{
    raw_slug.parse().expect("valid test identifier slug")
}

/// Constructs a `MaterialMap` from `(slug, quantity)` pairs.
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

/// Computes row-major [`HexId`] on a map of `width` columns.
pub const fn hex_id_for(width: u16, column: u16, row: u16) -> HexId {
    HexId((row as u32) * (width as u32) + (column as u32))
}

/// Computes row-major [`HexId`] on the standard `8x5` Cut 3 test map.
pub const fn hex_id(column: u16, row: u16) -> HexId {
    hex_id_for(BASELINE_WIDTH, column, row)
}

/// Computes lowercase 64-char hex SHA-256 over arbitrary bytes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(64);
    for byte in digest {
        output.push(HEX_DIGITS[(byte >> 4) as usize] as char);
        output.push(HEX_DIGITS[(byte & 0x0f) as usize] as char);
    }
    output
}

/// Asserts that serialized `json_payload` contains none of `forbidden_tokens`.
pub fn assert_no_canary_in_json(json_payload: &str, forbidden_tokens: &[&str]) {
    for token in forbidden_tokens {
        assert!(
            !json_payload.contains(token),
            "forbidden token `{token}` leaked into serialized projection:\n{json_payload}"
        );
    }
}

/// Minimal test validator approving every action that passes centralized guards.
pub struct AllowAllValidator;

impl DomainActionValidator for AllowAllValidator {
    fn validate(
        &self,
        _view: &ValidationView<'_>,
        _scenario: &StaticScenario,
        _action: &TurnAction,
    ) -> Result<(), ValidationError> {
        Ok(())
    }
}

/// Minimal test validator always returning a configured static [`ValidationError`].
pub struct RejectWithValidator {
    /// Static error returned on every invocation.
    pub error: ValidationError,
}

impl DomainActionValidator for RejectWithValidator {
    fn validate(
        &self,
        _view: &ValidationView<'_>,
        _scenario: &StaticScenario,
        _action: &TurnAction,
    ) -> Result<(), ValidationError> {
        Err(self.error.clone())
    }
}

/// Builds valid four-season weather transition tables across `temperate` and `continental` zones.
fn baseline_weather() -> WeatherSpec {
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
fn baseline_staff_cycle() -> Vec<StaffStageDef> {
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
fn power_roles(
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

/// Builds the canonical `8x5` map separating Allied west (`x=0..=1`), sea (`x=2..=3`), and Axis
/// coast/interior (`x=4..=7`) so deep Axis and Allied hexes start strictly unseen to opponents.
fn baseline_map() -> MapBundle {
    let sea_zones = BTreeMap::from([
        (
            slug("sz_west"),
            SeaZoneDef {
                name: "Western Channel".to_owned(),
                adjacent_sea_zones: BTreeSet::from([slug("sz_east")]),
            },
        ),
        (
            slug("sz_east"),
            SeaZoneDef {
                name: "Eastern Channel".to_owned(),
                adjacent_sea_zones: BTreeSet::from([slug("sz_west")]),
            },
        ),
    ]);

    let mut hex_overrides = BTreeMap::new();
    // Seed continental weather across columns 4..=7 before applying specific overrides.
    for row in 0..BASELINE_HEIGHT {
        for column in 4..BASELINE_WIDTH {
            hex_overrides.insert(
                hex_id(column, row),
                CanonicalHexOverride {
                    weather_zone_id: Some(slug("continental")),
                    ..CanonicalHexOverride::default()
                },
            );
        }
    }

    let east = || CanonicalHexOverride {
        weather_zone_id: Some(slug("continental")),
        ..CanonicalHexOverride::default()
    };

    let specific_overrides: Vec<(HexId, CanonicalHexOverride)> = vec![
        // Column 0: Allied and neutral capitals
        (
            hex_id(0, 0),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Urban),
                initial_owner: Some(major_nation("usa")),
                city_name: Some("Washington".to_owned()),
                victory_points: 10,
                civilian_factories: 2,
                military_factories: 2,
                airfield_level: 1,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id(0, 1),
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
            hex_id(0, 2),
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
            hex_id(0, 3),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id(0, 4),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Hills),
                initial_owner: Some(minor_nation("norway")),
                city_name: Some("Oslo".to_owned()),
                victory_points: 2,
                ..CanonicalHexOverride::default()
            },
        ),
        // Column 1: Allied coast and neutral coast
        (
            hex_id(1, 0),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("usa")),
                port_level: 2,
                depot_level: 1,
                rail: true,
                road: true,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id(1, 1),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                airfield_level: 1,
                fort_level: 1,
                road: true,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id(1, 2),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                port_level: 2,
                rail: true,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id(1, 3),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id(1, 4),
            CanonicalHexOverride {
                initial_owner: Some(minor_nation("norway")),
                ..CanonicalHexOverride::default()
            },
        ),
        // Column 4: Axis coast
        (
            hex_id(4, 0),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                port_level: 2,
                airfield_level: 2,
                depot_level: 1,
                ..east()
            },
        ),
        (
            hex_id(4, 1),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                fort_level: 1,
                rail: true,
                road: true,
                river_edges: BTreeSet::from([HexDir::SE]),
                ..east()
            },
        ),
        (
            hex_id(4, 2),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                road: true,
                strait_edges: BTreeSet::from([HexDir::SE]),
                ..east()
            },
        ),
        // Column 5: Axis mid-interior
        (
            hex_id(5, 0),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                rail: true,
                road: true,
                ..east()
            },
        ),
        (
            hex_id(5, 1),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Forest),
                initial_owner: Some(major_nation("germany")),
                river_edges: BTreeSet::from([HexDir::NW]),
                ..east()
            },
        ),
        (
            hex_id(5, 2),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                strait_edges: BTreeSet::from([HexDir::NW]),
                ..east()
            },
        ),
        (
            hex_id(5, 3),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                ..east()
            },
        ),
        // Column 6: Deep Axis interior
        (
            hex_id(6, 0),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                airfield_level: 1,
                rail: true,
                ..east()
            },
        ),
        (
            hex_id(6, 1),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                fort_level: 1,
                ..east()
            },
        ),
        (
            hex_id(6, 2),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                civilian_factories: 1,
                military_factories: 1,
                ..east()
            },
        ),
        (
            hex_id(6, 3),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                ..east()
            },
        ),
        // Column 7: Deepest Axis interior
        (
            hex_id(7, 0),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Urban),
                initial_owner: Some(major_nation("germany")),
                city_name: Some("Berlin".to_owned()),
                victory_points: 12,
                civilian_factories: 3,
                military_factories: 3,
                airfield_level: 2,
                rail: true,
                road: true,
                ..east()
            },
        ),
        (
            hex_id(7, 1),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                depot_level: 1,
                ..east()
            },
        ),
        (
            hex_id(7, 2),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Mountain),
                initial_owner: Some(major_nation("germany")),
                ..east()
            },
        ),
        (
            hex_id(7, 3),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                ..east()
            },
        ),
    ];

    for (override_hex_id, hex_override) in specific_overrides {
        hex_overrides.insert(override_hex_id, hex_override);
    }

    for row in 0..BASELINE_HEIGHT {
        let coastal_zone = if row <= 1 { "sz_west" } else { "sz_east" };
        hex_overrides.insert(
            hex_id(2, row),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Coastal),
                sea_zone_id: Some(slug(coastal_zone)),
                ..CanonicalHexOverride::default()
            },
        );
        hex_overrides.insert(
            hex_id(3, row),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Ocean),
                sea_zone_id: Some(slug("sz_east")),
                ..CanonicalHexOverride::default()
            },
        );
    }

    MapBundle {
        width: BASELINE_WIDTH,
        height: BASELINE_HEIGHT,
        default_terrain: TerrainType::Plains,
        default_weather_zone: slug("temperate"),
        default_sea_zone_id: None,
        sea_zones,
        hex_overrides,
    }
}

/// Builds canonical 3-tier factions (`Allies`, `Axis`, `neutral_norway`, `neutral_poland`).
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
                    capital_hex: HexCoord::new(7, 0),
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
                    capital_hex: HexCoord::new(7, 4),
                    spawnable_midgame: true,
                },
            ),
        ]),
    }
}

/// Builds tech tracks with sensor bonuses on higher tiers to test paid-refit gating.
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

/// Builds baseline ground, naval, and air unit templates with distinct sensor ranges.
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
                    range_hexes: 4,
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
                    range_hexes: 5,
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

/// Builds command trees and Turn-0 entities with both front-line and deep-unseen units.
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
                slug("uk_theater_reserve"),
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
            (
                slug("germany_hq_berlin"),
                CommandNodeDef {
                    major_power_id: slug("germany"),
                    parent: Some(slug("germany_theater_west")),
                    kind: CommandNodeKind::FieldHq {
                        hex: HexCoord::new(7, 1),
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
            (
                slug("germany_reserve_1"),
                GroundUnitPlacement {
                    unit_type_id: slug("infantry_div"),
                    owner_nation: major_nation("germany"),
                    command_node_id: slug("germany_hq_berlin"),
                    hex: HexCoord::new(7, 2),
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
                slug("usa_destroyer_1"),
                PortShipPlacement {
                    unit_type_id: slug("destroyer"),
                    owner_nation: major_nation("usa"),
                    command_node_id: slug("usa_theater_atlantic"),
                    port_hex: HexCoord::new(1, 0),
                    hp_bps: 10_000,
                },
            ),
            (
                slug("germany_port_ship_1"),
                PortShipPlacement {
                    unit_type_id: slug("destroyer"),
                    owner_nation: major_nation("germany"),
                    command_node_id: slug("germany_theater_west"),
                    port_hex: HexCoord::new(4, 0),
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
                ships: BTreeMap::from([
                    (
                        slug("germany_destroyer_1"),
                        NavalShipPlacement {
                            unit_type_id: slug("destroyer"),
                            hp_bps: 10_000,
                        },
                    ),
                    (
                        slug("germany_transport_1"),
                        NavalShipPlacement {
                            unit_type_id: slug("transport"),
                            hp_bps: 10_000,
                        },
                    ),
                ]),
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
                    airfield_hex: HexCoord::new(7, 0),
                    strength_bps: 10_000,
                },
            ),
        ]),
        fixed_attachments: vec![
            FixedAttachmentPlacement {
                id: slug("berlin_flak_germany"),
                owner_power: slug("germany"),
                hex: HexCoord::new(7, 0),
                fort_bonus: 0,
                aa_rating: 4,
                coastal_battery: 0,
            },
            FixedAttachmentPlacement {
                id: slug("coastal_battery_germany"),
                owner_power: slug("germany"),
                hex: HexCoord::new(4, 0),
                fort_bonus: 1,
                aa_rating: 2,
                coastal_battery: 4,
            },
        ],
        minor_mobilization_forces: BTreeMap::new(),
    }
}

/// Builds baseline stockpiles, factory rules, resource deposits, and Allied lend-lease route.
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
                hex_id(0, 2),
                DepositDef {
                    yield_per_turn: material_map(&[("steel", 10)]),
                    fuel_yield: 2,
                    starts_developed: true,
                },
            ),
            (
                hex_id(7, 2),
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

/// Builds baseline declarative events with separate Allied and Axis decision prompts.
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
                slug("event_germany_decision"),
                DeclarativeEventDef {
                    one_shot: true,
                    condition: ConditionExpr::TurnAtLeast { turn: 3 },
                    decision_prompt: Some(DecisionSpec {
                        target_major_power: slug("germany"),
                        prompt_key: "prompt.germany.secret".to_owned(),
                        default_option_id: slug("option_axis_plan"),
                        options: BTreeMap::from([(
                            slug("option_axis_plan"),
                            DecisionOptionDef {
                                label_key: "label.germany.plan".to_owned(),
                                effects: vec![EventEffect::SetDecisionFlag {
                                    flag: "secret_axis_plan_canary".to_owned(),
                                    value: true,
                                }],
                            },
                        )]),
                    }),
                    effects: Vec::new(),
                },
            ),
        ]),
    }
}

/// Builds baseline staff cycle and role bindings matching `baseline_oob`.
fn baseline_roles() -> RolesSpec {
    RolesSpec {
        staff_cycle: baseline_staff_cycle(),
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

/// Constructs a complete, canonically normalized `8x5` [`ScenarioBundle`] for Cut 3 tests.
pub fn baseline_bundle() -> ScenarioBundle {
    ScenarioBundle {
        meta: ScenarioMeta {
            scenario_id: "fog_of_war_fixture".to_owned(),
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
        map: baseline_map(),
        weather: baseline_weather(),
        factions: baseline_factions(),
        unit_types: baseline_unit_types(),
        oob: baseline_oob(),
        economy: baseline_economy(),
        tech: baseline_tech(),
        events: baseline_events(),
        roles: baseline_roles(),
    }
}

/// Initializes a fresh `8x5` [`WorldState`] from [`baseline_bundle`] with `match_seed`.
pub fn baseline_world(match_seed: u64) -> WorldState {
    WorldState::from_scenario(baseline_bundle(), match_seed)
        .expect("baseline Cut 3 bundle must initialize WorldState")
}

/// Initializes a `34x20` (`3x2` chunks) [`WorldState`] with isolated weather zones and entities
/// across chunks `0`, `2`, and `5` for chunk-revision and viewport tests.
pub fn multi_chunk_world(match_seed: u64) -> WorldState {
    const MULTI_WIDTH: u16 = 34;
    const MULTI_HEIGHT: u16 = 20;

    let mut bundle = baseline_bundle();
    bundle.meta.scenario_id = "fog_of_war_multichunk".to_owned();
    bundle.map.width = MULTI_WIDTH;
    bundle.map.height = MULTI_HEIGHT;

    let mut remapped_overrides = BTreeMap::new();
    for (old_hex_id, hex_override) in bundle.map.hex_overrides {
        let column = (old_hex_id.0 % u32::from(BASELINE_WIDTH)) as u16;
        let row = (old_hex_id.0 / u32::from(BASELINE_WIDTH)) as u16;
        remapped_overrides.insert(hex_id_for(MULTI_WIDTH, column, row), hex_override);
    }

    // Add a third weather zone exclusively in chunk 5 (columns 32..=33, rows 16..=19).
    let base_transitions = bundle.weather.zones["temperate"].transitions.clone();
    bundle.weather.zones.insert(
        slug("arctic"),
        WeatherZoneDef {
            name: "Arctic Sector".to_owned(),
            initial_weather: WeatherState::Clear,
            transitions: base_transitions,
        },
    );

    // Place German far-east territory in chunk 2 (col 32..=33, row 2..=3) under `continental`.
    for row in 2..=3 {
        for column in 32..=33 {
            remapped_overrides.insert(
                hex_id_for(MULTI_WIDTH, column, row),
                CanonicalHexOverride {
                    weather_zone_id: Some(slug("continental")),
                    initial_owner: Some(major_nation("germany")),
                    ..CanonicalHexOverride::default()
                },
            );
        }
    }
    // Place German south-east territory in chunk 5 (col 32..=33, row 18..=19) under `arctic`.
    for row in 18..=19 {
        for column in 32..=33 {
            remapped_overrides.insert(
                hex_id_for(MULTI_WIDTH, column, row),
                CanonicalHexOverride {
                    weather_zone_id: Some(slug("arctic")),
                    initial_owner: Some(major_nation("germany")),
                    ..CanonicalHexOverride::default()
                },
            );
        }
    }
    bundle.map.hex_overrides = remapped_overrides;

    let mut remapped_deposits = BTreeMap::new();
    for (old_hex_id, deposit) in bundle.economy.deposit_hexes {
        let column = (old_hex_id.0 % u32::from(BASELINE_WIDTH)) as u16;
        let row = (old_hex_id.0 / u32::from(BASELINE_WIDTH)) as u16;
        remapped_deposits.insert(hex_id_for(MULTI_WIDTH, column, row), deposit);
    }
    bundle.economy.deposit_hexes = remapped_deposits;

    // Move deep German reserve unit into chunk 2 at (32, 2) so unspotted moves stay inside chunk 2.
    bundle
        .oob
        .ground_units
        .get_mut("germany_reserve_1")
        .expect("germany_reserve_1 exists")
        .hex = HexCoord::new(32, 2);

    WorldState::from_scenario(bundle, match_seed)
        .expect("multi-chunk Cut 3 bundle must initialize WorldState")
}
