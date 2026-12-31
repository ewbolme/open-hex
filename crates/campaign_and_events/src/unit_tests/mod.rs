//! Crate-internal white-box unit tests covering pure calendar mapping, unreachable malformed
//! static `EventEffect` validation, and execution-time `SpawnUnit` command-node fallback
//! resolution (`G-2`, `G-4`, `INV-1`, `INV-3`, `INV-4`).

mod calendar;
mod command_node_resolution;
mod hex_search;
mod static_effects;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::str::FromStr;
use std::sync::Arc;

use scenario_schema::{
    CanonicalHexOverride, CommandNodeDef, EconomySpec, FactionsSpec, MapBundle, NationEconomyInit,
    OobSpec, RolesSpec,
};
use sim_core::{
    CANONICAL_HASH_VERSION, CalendarSpec, CommandNodeId, CommandNodeKind, EventsSpec, FactoryRules,
    GroundUnitTypeDef, HexCoord, HexId, MajorPowerDef, MinorNationDef, NationId, PlayableSide,
    RULESET_VERSION, RoleArchetype, RoleBindingDef, RoleId, SCHEMA_VERSION, ScenarioBundle,
    ScenarioMeta, SeaZoneDef, Season, SideDef, StaffStageDef, StaffStagePhase, StaticScenario,
    TechSpec, TerrainType, UnitTypesSpec, WeatherSpec, WeatherState, WeatherZoneDef,
};

/// Parses a validated identifier newtype from a static unit-test slug.
pub(super) fn parse_slug<Identifier>(raw_slug: &str) -> Identifier
where
    Identifier: FromStr,
    Identifier::Err: Debug,
{
    raw_slug.parse().expect("valid unit test identifier slug")
}

/// Builds canonical high-command and single-theater role bindings for one major power.
fn minimal_power_roles(
    prefix: &str,
    high_command_slug: &str,
    theater_slug: &str,
) -> BTreeMap<RoleId, RoleBindingDef> {
    let high_command_id: CommandNodeId = parse_slug(high_command_slug);
    BTreeMap::from([
        (
            parse_slug(&format!("{prefix}_civilian")),
            RoleBindingDef {
                archetype: RoleArchetype::CivilianLeadership,
                command_node_id: high_command_id.clone(),
            },
        ),
        (
            parse_slug(&format!("{prefix}_intel")),
            RoleBindingDef {
                archetype: RoleArchetype::IntelligenceOffice,
                command_node_id: high_command_id.clone(),
            },
        ),
        (
            parse_slug(&format!("{prefix}_high_command")),
            RoleBindingDef {
                archetype: RoleArchetype::HighCommand,
                command_node_id: high_command_id,
            },
        ),
        (
            parse_slug(&format!("{prefix}_theater_role")),
            RoleBindingDef {
                archetype: RoleArchetype::TheaterBranchCommander,
                command_node_id: parse_slug(theater_slug),
            },
        ),
    ])
}

/// Builds the minimal `4x2` map with owned land hexes and one sea hex at `(3, 1)`.
fn minimal_map_bundle() -> MapBundle {
    MapBundle {
        width: 4,
        height: 2,
        default_terrain: TerrainType::Plains,
        default_weather_zone: parse_slug("temperate"),
        default_sea_zone_id: None,
        sea_zones: BTreeMap::from([(
            parse_slug("sz_channel"),
            SeaZoneDef {
                name: "Channel".to_owned(),
                adjacent_sea_zones: BTreeSet::new(),
            },
        )]),
        hex_overrides: BTreeMap::from([
            (
                HexId(0),
                CanonicalHexOverride {
                    initial_owner: Some(NationId::Major {
                        id: parse_slug("uk"),
                    }),
                    ..CanonicalHexOverride::default()
                },
            ),
            (
                HexId(1),
                CanonicalHexOverride {
                    initial_owner: Some(NationId::Minor {
                        id: parse_slug("norway"),
                    }),
                    ..CanonicalHexOverride::default()
                },
            ),
            (
                HexId(3),
                CanonicalHexOverride {
                    initial_owner: Some(NationId::Major {
                        id: parse_slug("germany"),
                    }),
                    ..CanonicalHexOverride::default()
                },
            ),
            (
                HexId(7),
                CanonicalHexOverride {
                    terrain: Some(TerrainType::Coastal),
                    sea_zone_id: Some(parse_slug("sz_channel")),
                    ..CanonicalHexOverride::default()
                },
            ),
        ]),
    }
}

/// Builds minimal factions (`uk`, `germany`, neutral `norway`, and spawnable `poland`).
fn minimal_factions_spec() -> FactionsSpec {
    FactionsSpec {
        sides: BTreeMap::from([
            (
                parse_slug("allies"),
                SideDef::Playable {
                    side: PlayableSide::Allies,
                },
            ),
            (
                parse_slug("axis"),
                SideDef::Playable {
                    side: PlayableSide::Axis,
                },
            ),
            (parse_slug("neutral_norway"), SideDef::Neutral),
            (parse_slug("neutral_poland"), SideDef::Neutral),
        ]),
        major_powers: BTreeMap::from([
            (
                parse_slug("uk"),
                MajorPowerDef {
                    side_id: parse_slug("allies"),
                    initial_belligerent: true,
                    initial_morale_bps: 8_000,
                    initial_mobilization_bps: 6_000,
                    capitulation_threshold_bps: 2_000,
                    capital_hex: HexCoord::new(0, 0),
                },
            ),
            (
                parse_slug("germany"),
                MajorPowerDef {
                    side_id: parse_slug("axis"),
                    initial_belligerent: true,
                    initial_morale_bps: 8_000,
                    initial_mobilization_bps: 7_000,
                    capitulation_threshold_bps: 2_000,
                    capital_hex: HexCoord::new(3, 0),
                },
            ),
        ]),
        minor_nations: BTreeMap::from([
            (
                parse_slug("norway"),
                MinorNationDef {
                    side_id: parse_slug("neutral_norway"),
                    controlling_major_power: None,
                    default_command_node_id: None,
                    initial_belligerent: false,
                    initial_alignment: None,
                    initial_morale_bps: 6_000,
                    initial_mobilization_bps: 2_000,
                    capitulation_threshold_bps: 3_000,
                    capital_hex: HexCoord::new(1, 0),
                    spawnable_midgame: false,
                },
            ),
            (
                parse_slug("poland"),
                MinorNationDef {
                    side_id: parse_slug("neutral_poland"),
                    controlling_major_power: None,
                    default_command_node_id: None,
                    initial_belligerent: false,
                    initial_alignment: None,
                    initial_morale_bps: 7_000,
                    initial_mobilization_bps: 4_000,
                    capitulation_threshold_bps: 2_500,
                    capital_hex: HexCoord::new(2, 0),
                    spawnable_midgame: true,
                },
            ),
        ]),
    }
}

/// Builds minimal ground unit catalog, command trees, economy, and staff roles.
fn minimal_oob_and_roles() -> (UnitTypesSpec, OobSpec, EconomySpec, RolesSpec) {
    let unit_types = UnitTypesSpec {
        ground: BTreeMap::from([(
            parse_slug("infantry_div"),
            GroundUnitTypeDef {
                max_strength: 100,
                soft_attack: 10,
                hard_attack: 4,
                hardness_bps: 1_000,
                defense: 12,
                movement_points: 4,
                sensor_range: 1,
                supply_use: 2,
                fuel_use: 0,
                ic_cost: 40,
                manpower_cost: 1_000,
                material_costs: BTreeMap::new(),
                refit_material_costs: BTreeMap::new(),
                tech_track: None,
            },
        )]),
        naval: BTreeMap::new(),
        air: BTreeMap::new(),
    };
    let oob = OobSpec {
        command_nodes: BTreeMap::from([
            (
                parse_slug("uk_high_command"),
                CommandNodeDef {
                    major_power_id: parse_slug("uk"),
                    parent: None,
                    kind: CommandNodeKind::NationalHighCommand,
                },
            ),
            (
                parse_slug("uk_theater_home"),
                CommandNodeDef {
                    major_power_id: parse_slug("uk"),
                    parent: Some(parse_slug("uk_high_command")),
                    kind: CommandNodeKind::TheaterBranchCommand,
                },
            ),
            (
                parse_slug("germany_high_command"),
                CommandNodeDef {
                    major_power_id: parse_slug("germany"),
                    parent: None,
                    kind: CommandNodeKind::NationalHighCommand,
                },
            ),
            (
                parse_slug("germany_theater_home"),
                CommandNodeDef {
                    major_power_id: parse_slug("germany"),
                    parent: Some(parse_slug("germany_high_command")),
                    kind: CommandNodeKind::TheaterBranchCommand,
                },
            ),
        ]),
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
                parse_slug("uk"),
                NationEconomyInit {
                    materials: BTreeMap::new(),
                    fuel: 100,
                    manpower: 2_000,
                },
            ),
            (
                parse_slug("germany"),
                NationEconomyInit {
                    materials: BTreeMap::new(),
                    fuel: 100,
                    manpower: 2_000,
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
    };
    let roles = RolesSpec {
        staff_cycle: vec![
            StaffStageDef {
                stage_id: parse_slug("stage_report"),
                phase: StaffStagePhase::Report,
                roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
            },
            StaffStageDef {
                stage_id: parse_slug("stage_strategic"),
                phase: StaffStagePhase::Strategic,
                roles: BTreeSet::from([
                    RoleArchetype::CivilianLeadership,
                    RoleArchetype::IntelligenceOffice,
                    RoleArchetype::HighCommand,
                ]),
            },
            StaffStageDef {
                stage_id: parse_slug("stage_operational"),
                phase: StaffStagePhase::Operational,
                roles: BTreeSet::from([RoleArchetype::TheaterBranchCommander]),
            },
        ],
        power_roles: BTreeMap::from([
            (
                parse_slug("uk"),
                minimal_power_roles("uk", "uk_high_command", "uk_theater_home"),
            ),
            (
                parse_slug("germany"),
                minimal_power_roles("germany", "germany_high_command", "germany_theater_home"),
            ),
        ]),
    };
    (unit_types, oob, economy, roles)
}

/// Builds a minimal valid `4x2` [`StaticScenario`] for crate-internal pure-helper unit tests.
pub(super) fn minimal_static_scenario() -> Arc<StaticScenario> {
    let weather_transitions = BTreeMap::from([
        (Season::Spring, [10_000, 0, 0, 0]),
        (Season::Summer, [10_000, 0, 0, 0]),
        (Season::Autumn, [10_000, 0, 0, 0]),
        (Season::Winter, [10_000, 0, 0, 0]),
    ]);
    let (unit_types, oob, economy, roles) = minimal_oob_and_roles();
    let bundle = ScenarioBundle {
        meta: ScenarioMeta {
            scenario_id: "campaign_unit_sandbox".to_owned(),
            schema_version: SCHEMA_VERSION.to_owned(),
            ruleset_version: RULESET_VERSION.to_owned(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
            calendar: CalendarSpec {
                start_year: 1939,
                start_month: 9,
                start_day: 1,
                days_per_round: 14,
                max_rounds: 24,
            },
        },
        map: minimal_map_bundle(),
        weather: WeatherSpec {
            zones: BTreeMap::from([(
                parse_slug("temperate"),
                WeatherZoneDef {
                    name: "Temperate".to_owned(),
                    initial_weather: WeatherState::Clear,
                    transitions: weather_transitions,
                },
            )]),
        },
        factions: minimal_factions_spec(),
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
        roles,
    };
    StaticScenario::from_bundle(bundle).expect("minimal unit-test bundle must build StaticScenario")
}
