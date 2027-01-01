//! Minimal canonical scenario and record fixtures reused by crate-internal white-box unit tests.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::str::FromStr;
use std::sync::Arc;

use scenario_schema::{
    CanonicalHexOverride, CommandNodeDef, DecisionOptionDef, DecisionSpec, DeclarativeEventDef,
    EconomySpec, EventEffect, FactionsSpec, MapBundle, NationEconomyInit, OobSpec, RolesSpec,
};
use sim_core::{
    CANONICAL_HASH_VERSION, CalendarSpec, CommandNodeId, CommandNodeKind, ConditionExpr, DigestHex,
    EventsSpec, FactoryRules, GroundUnitTypeDef, HexCoord, HexId, MajorPowerDef, MaterialMap,
    NationId, PlayableSide, RULESET_VERSION, RoleArchetype, RoleBindingDef, RoleId, SCHEMA_VERSION,
    ScenarioBundle, ScenarioMeta, Season, SideDef, StaffStageDef, StaffStagePhase, StaticScenario,
    TechSpec, TerrainType, UnitTypesSpec, WeatherSpec, WeatherState, WeatherZoneDef,
};

use crate::{DispatchProvenance, StaffDispatchRecord};

/// Parses a validated identifier newtype from a static test slug.
pub(crate) fn slug<Identifier>(raw_slug: &str) -> Identifier
where
    Identifier: FromStr,
    Identifier::Err: Debug,
{
    raw_slug.parse().expect("valid test identifier slug")
}

/// Builds a canonical `MaterialMap` from `(material_slug, amount)` pairs.
fn material_map(entries: &[(&str, i64)]) -> MaterialMap {
    entries
        .iter()
        .map(|&(material_slug, amount)| (slug(material_slug), amount))
        .collect()
}

/// Builds canonical national and single-theater role bindings for one major power.
fn power_roles(
    prefix: &str,
    high_command_slug: &str,
    theater_slug: &str,
) -> BTreeMap<RoleId, RoleBindingDef> {
    let high_command_id: CommandNodeId = slug(high_command_slug);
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
                command_node_id: slug(theater_slug),
            },
        ),
    ])
}

/// Builds a compact `4x2` two-power canonical [`ScenarioBundle`] (`uk` vs `germany`).
pub(crate) fn minimal_two_power_bundle() -> ScenarioBundle {
    let transitions = BTreeMap::from([
        (Season::Spring, [10_000, 0, 0, 0]),
        (Season::Summer, [10_000, 0, 0, 0]),
        (Season::Autumn, [10_000, 0, 0, 0]),
        (Season::Winter, [10_000, 0, 0, 0]),
    ]);
    let weather = WeatherSpec {
        zones: BTreeMap::from([(
            slug("temperate"),
            WeatherZoneDef {
                name: "Temperate".to_owned(),
                initial_weather: WeatherState::Clear,
                transitions,
            },
        )]),
    };

    let hex_overrides = BTreeMap::from([
        (
            HexId(0),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Urban),
                initial_owner: Some(NationId::Major { id: slug("uk") }),
                city_name: Some("London".to_owned()),
                victory_points: 10,
                civilian_factories: 2,
                military_factories: 2,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            HexId(3),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Urban),
                initial_owner: Some(NationId::Major {
                    id: slug("germany"),
                }),
                city_name: Some("Berlin".to_owned()),
                victory_points: 10,
                civilian_factories: 2,
                military_factories: 2,
                ..CanonicalHexOverride::default()
            },
        ),
    ]);

    let factions = FactionsSpec {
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
    };

    let unit_types = UnitTypesSpec {
        ground: BTreeMap::from([(
            slug("infantry_div"),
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
                material_costs: material_map(&[("raw_materials", 10)]),
                refit_material_costs: material_map(&[("raw_materials", 4)]),
                tech_track: None,
            },
        )]),
        naval: BTreeMap::new(),
        air: BTreeMap::new(),
    };

    let oob = OobSpec {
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

    let roles = RolesSpec {
        staff_cycle: vec![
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
        ],
        power_roles: BTreeMap::from([
            (
                slug("uk"),
                power_roles("uk", "uk_high_command", "uk_theater_west"),
            ),
            (
                slug("germany"),
                power_roles("germany", "germany_high_command", "germany_theater_west"),
            ),
        ]),
    };

    ScenarioBundle {
        meta: ScenarioMeta {
            scenario_id: "match_protocol_unit_minimal".to_owned(),
            schema_version: SCHEMA_VERSION.to_owned(),
            ruleset_version: RULESET_VERSION.to_owned(),
            canonical_hash_version: CANONICAL_HASH_VERSION.to_owned(),
            calendar: CalendarSpec {
                start_year: 1939,
                start_month: 9,
                start_day: 1,
                days_per_round: 14,
                max_rounds: 10,
            },
        },
        map: MapBundle {
            width: 4,
            height: 2,
            default_terrain: TerrainType::Plains,
            default_weather_zone: slug("temperate"),
            default_sea_zone_id: None,
            sea_zones: BTreeMap::new(),
            hex_overrides,
        },
        weather,
        factions,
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
    }
}

/// Builds a `StaticScenario` whose Turn-1 UK decision triggers immediate mid-turn victory.
pub(crate) fn mid_turn_victory_scenario() -> Arc<StaticScenario> {
    let mut bundle = minimal_two_power_bundle();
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
    StaticScenario::from_bundle(bundle).expect("mid-turn victory scenario must validate")
}

/// Builds a `StaticScenario` that triggers Turn-0 instant Allies victory during initialization.
pub(crate) fn turn_zero_victory_scenario() -> Arc<StaticScenario> {
    let mut bundle = minimal_two_power_bundle();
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
    StaticScenario::from_bundle(bundle).expect("turn-zero victory scenario must validate")
}

/// Constructs a valid benign UK [`StaffDispatchRecord`] for `sequence` and `turn_seq`.
pub(crate) fn sample_uk_dispatch(sequence: u32, turn_seq: u32) -> StaffDispatchRecord {
    StaffDispatchRecord {
        sequence,
        turn_seq,
        campaign_turn: 1,
        side_id: slug("allies"),
        major_power_id: slug("uk"),
        role_id: slug("uk_high_command"),
        stage_id: slug("stage_strategic"),
        summary_text: "Hold channel defenses".to_owned(),
        provenance: DispatchProvenance {
            provider_id: "local-provider".to_owned(),
            model_id: "staff-model-v1".to_owned(),
            prompt_static_hash: DigestHex([0x11; 32]),
            schema_hash: DigestHex([0x22; 32]),
            input_tokens: 120,
            output_tokens: 45,
            cached_input_tokens: 80,
            attempts: 1,
            fallback_used: false,
            fallback_cause: None,
        },
    }
}
