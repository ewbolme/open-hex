//! Crate-internal unit tests verifying `CINV-1` parity between
//! [`crate::hex_search::find_nearest_ring_hex`],
//! [`crate::hex_search::find_nearest_prioritized_ring_hex`], and independent linear brute-force
//! oracles across skewed map aspect ratios (`G-4`, `G-5`, `INV-1`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use scenario_schema::{
    CanonicalHexOverride, CommandNodeDef, EconomySpec, FactionsSpec, MapBundle, NationEconomyInit,
    OobSpec, RolesSpec,
};
use sim_core::{
    CANONICAL_HASH_VERSION, CalendarSpec, CommandNodeId, CommandNodeKind, EventsSpec, FactoryRules,
    GroundUnitTypeDef, HexCoord, HexId, MajorPowerDef, NationId, PlayableSide, RULESET_VERSION,
    RoleArchetype, RoleBindingDef, RoleId, SCHEMA_VERSION, ScenarioBundle, ScenarioMeta, Season,
    SideDef, StaffStageDef, StaffStagePhase, StaticScenario, TechSpec, TerrainType, UnitTypesSpec,
    WeatherSpec, WeatherState, WeatherZoneDef, hex_distance,
};

use crate::hex_search::{find_nearest_prioritized_ring_hex, find_nearest_ring_hex};

use super::parse_slug;

/// Skewed grid dimensions (`width * height == 512`) covering narrow-width and narrow-height maps.
const SKEWED_DIMENSIONS: [(u16, u16); 4] = [(1, 512), (512, 1), (4, 128), (128, 4)];

/// Converts a row-major linear `index` on a `width`-column map into a [`HexCoord`].
fn coordinate_for_index(width: u16, index: u32) -> HexCoord {
    let width_u32 = u32::from(width);
    let column = u16::try_from(index % width_u32).expect("column fits u16");
    let row = u16::try_from(index / width_u32).expect("row fits u16");
    HexCoord::new(column, row)
}

/// Builds minimal high-command and single-theater role bindings for one major power.
fn skewed_power_roles(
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

/// Builds minimal factions (`uk` and `germany`) with capitals placed in bounds on `width x height`.
fn skewed_factions_spec(width: u16) -> FactionsSpec {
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
                    capital_hex: coordinate_for_index(width, 0),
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
                    capital_hex: coordinate_for_index(width, 1),
                },
            ),
        ]),
        minor_nations: BTreeMap::new(),
    }
}

/// Builds minimal ground catalog, command nodes, economy, and staff roles for skewed grids.
fn skewed_oob_and_roles() -> (UnitTypesSpec, OobSpec, EconomySpec, RolesSpec) {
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
                skewed_power_roles("uk", "uk_high_command", "uk_theater_home"),
            ),
            (
                parse_slug("germany"),
                skewed_power_roles("germany", "germany_high_command", "germany_theater_home"),
            ),
        ]),
    };
    (unit_types, oob, economy, roles)
}

/// Builds a valid skewed `width x height` [`StaticScenario`] for hex-search parity tests.
fn skewed_static_scenario(width: u16, height: u16) -> Arc<StaticScenario> {
    let weather_transitions = BTreeMap::from([
        (Season::Spring, [10_000, 0, 0, 0]),
        (Season::Summer, [10_000, 0, 0, 0]),
        (Season::Autumn, [10_000, 0, 0, 0]),
        (Season::Winter, [10_000, 0, 0, 0]),
    ]);
    let (unit_types, oob, economy, roles) = skewed_oob_and_roles();
    let bundle = ScenarioBundle {
        meta: ScenarioMeta {
            scenario_id: format!("skewed_hex_search_{width}x{height}"),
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
        map: MapBundle {
            width,
            height,
            default_terrain: TerrainType::Plains,
            default_weather_zone: parse_slug("temperate"),
            default_sea_zone_id: None,
            sea_zones: BTreeMap::new(),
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
                        initial_owner: Some(NationId::Major {
                            id: parse_slug("germany"),
                        }),
                        ..CanonicalHexOverride::default()
                    },
                ),
            ]),
        },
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
        factions: skewed_factions_spec(width),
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
    StaticScenario::from_bundle(bundle).expect("skewed bundle must build valid StaticScenario")
}

/// Independent full-grid linear brute-force oracle minimizing `(hex_distance(origin, hex), hex_id)`
/// across all in-bounds hexes at `radius >= 1`.
fn oracle_nearest_ring_hex(
    scenario: &StaticScenario,
    origin: HexCoord,
    predicate: impl Fn(HexId) -> bool,
) -> Option<HexId> {
    let total_hexes = u32::from(scenario.map_width()) * u32::from(scenario.map_height());
    (0..total_hexes)
        .filter_map(|index| {
            let candidate_hex = HexId(index);
            let coordinate = scenario
                .hex_coord(candidate_hex)
                .expect("in-bounds hex coordinate");
            if coordinate == origin || !predicate(candidate_hex) {
                return None;
            }
            Some((hex_distance(origin, coordinate), candidate_hex))
        })
        .min()
        .map(|(_, candidate_hex)| candidate_hex)
}

/// Independent full-grid linear brute-force oracle minimizing
/// `(has_field_hq, hex_distance(origin, hex), hex_id)` across all in-bounds hexes at `radius >= 1`.
fn oracle_nearest_prioritized_ring_hex(
    scenario: &StaticScenario,
    origin: HexCoord,
    classify: impl Fn(HexId) -> Option<bool>,
) -> Option<HexId> {
    let total_hexes = u32::from(scenario.map_width()) * u32::from(scenario.map_height());
    (0..total_hexes)
        .filter_map(|index| {
            let candidate_hex = HexId(index);
            let coordinate = scenario
                .hex_coord(candidate_hex)
                .expect("in-bounds hex coordinate");
            if coordinate == origin {
                return None;
            }
            let has_field_hq = classify(candidate_hex)?;
            Some((
                has_field_hq,
                hex_distance(origin, coordinate),
                candidate_hex,
            ))
        })
        .min()
        .map(|(_, _, candidate_hex)| candidate_hex)
}

/// Collects every in-bounds [`HexId`] at exact `hex_distance(origin, candidate) == target_distance`.
fn hexes_at_exact_distance(
    scenario: &StaticScenario,
    origin: HexCoord,
    target_distance: u32,
) -> BTreeSet<HexId> {
    let total_hexes = u32::from(scenario.map_width()) * u32::from(scenario.map_height());
    (0..total_hexes)
        .filter_map(|index| {
            let candidate_hex = HexId(index);
            let coordinate = scenario
                .hex_coord(candidate_hex)
                .expect("in-bounds hex coordinate");
            (hex_distance(origin, coordinate) == target_distance).then_some(candidate_hex)
        })
        .collect()
}

/// Verifies [`crate::hex_search::find_nearest_ring_hex`] matches the full-grid linear brute-force
/// oracle across skewed grids for distant far-end matches, equidistant `HexId` tie-breaks, origin
/// exclusion, and empty candidate sets (`G-4`, `G-5`, `INV-1`).
#[test]
fn find_nearest_ring_hex_matches_linear_oracle_across_skewed_grids() {
    for (width, height) in SKEWED_DIMENSIONS {
        let scenario = skewed_static_scenario(width, height);
        let total_hexes = u32::from(width) * u32::from(height);
        let origin_corner = HexCoord::new(0, 0);
        let origin_corner_hex = HexId(0);
        let far_end_hex = HexId(total_hexes - 1);

        // (a) Distant single match at far end (predicate also true on origin to guard radius >= 1).
        let far_predicate = |hex_id: HexId| hex_id == origin_corner_hex || hex_id == far_end_hex;
        let actual_far =
            find_nearest_ring_hex(&scenario, origin_corner, |hex_id| Ok(far_predicate(hex_id)))
                .expect("far-end ring search succeeds");
        let expected_far = oracle_nearest_ring_hex(&scenario, origin_corner, far_predicate);
        assert_eq!(
            actual_far, expected_far,
            "{width}x{height} far-end parity failed"
        );
        assert_eq!(actual_far, Some(far_end_hex));

        // (b) Equidistant tie-break from interior center plus a farther decoy candidate.
        let origin_center = HexCoord::new(width / 2, height / 2);
        let equidistant_candidates = hexes_at_exact_distance(&scenario, origin_center, 50);
        assert!(
            equidistant_candidates.len() >= 2,
            "{width}x{height} must have at least two equidistant candidates at distance 50"
        );
        let tie_predicate =
            |hex_id: HexId| equidistant_candidates.contains(&hex_id) || hex_id == origin_corner_hex;
        let actual_tie =
            find_nearest_ring_hex(&scenario, origin_center, |hex_id| Ok(tie_predicate(hex_id)))
                .expect("equidistant ring search succeeds");
        let expected_tie = oracle_nearest_ring_hex(&scenario, origin_center, tie_predicate);
        assert_eq!(
            actual_tie, expected_tie,
            "{width}x{height} equidistant tie-break parity failed"
        );
        assert_eq!(actual_tie, equidistant_candidates.first().copied());

        // (c) Zero eligible candidates returns None.
        let actual_empty = find_nearest_ring_hex(&scenario, origin_corner, |_| Ok(false))
            .expect("empty ring search succeeds");
        let expected_empty = oracle_nearest_ring_hex(&scenario, origin_corner, |_| false);
        assert_eq!(actual_empty, expected_empty);
        assert_eq!(actual_empty, None);
    }
}

/// Verifies [`crate::hex_search::find_nearest_prioritized_ring_hex`] matches the full-grid linear
/// brute-force oracle across skewed grids when preferring far-end unoccupied (`Some(false)`) over
/// radius-1 occupied (`Some(true)`), falling back to occupied candidates, tie-breaking, and
/// returning `None` on empty sets (`G-4`, `G-5`, `INV-1`).
#[test]
fn find_nearest_prioritized_ring_hex_matches_linear_oracle_across_skewed_grids() {
    for (width, height) in SKEWED_DIMENSIONS {
        let scenario = skewed_static_scenario(width, height);
        let total_hexes = u32::from(width) * u32::from(height);
        let origin_corner = HexCoord::new(0, 0);
        let origin_corner_hex = HexId(0);
        let radius_one_hex = HexId(1);
        let far_end_hex = HexId(total_hexes - 1);
        assert_eq!(
            hex_distance(
                origin_corner,
                scenario
                    .hex_coord(radius_one_hex)
                    .expect("radius-1 coordinate")
            ),
            1,
            "{width}x{height} HexId(1) must lie at exact radius == 1 from (0, 0)"
        );

        // (d1) Occupied FieldHq at radius == 1 vs unoccupied at far end -> far end must win.
        let far_primary_classifier = |hex_id: HexId| {
            if hex_id == origin_corner_hex || hex_id == far_end_hex {
                Some(false)
            } else if hex_id == radius_one_hex {
                Some(true)
            } else {
                None
            }
        };
        let actual_primary =
            find_nearest_prioritized_ring_hex(&scenario, origin_corner, |hex_id| {
                Ok(far_primary_classifier(hex_id))
            })
            .expect("prioritized search with far unoccupied hex succeeds");
        let expected_primary =
            oracle_nearest_prioritized_ring_hex(&scenario, origin_corner, far_primary_classifier);
        assert_eq!(
            actual_primary, expected_primary,
            "{width}x{height} unoccupied far-end vs occupied radius-1 parity failed"
        );
        assert_eq!(actual_primary, Some(far_end_hex));

        // (d2) Only occupied candidates (radius == 1 and far end) -> closest radius-1 wins.
        let occupied_only_classifier = |hex_id: HexId| {
            if hex_id == radius_one_hex || hex_id == far_end_hex {
                Some(true)
            } else {
                None
            }
        };
        let actual_fallback =
            find_nearest_prioritized_ring_hex(&scenario, origin_corner, |hex_id| {
                Ok(occupied_only_classifier(hex_id))
            })
            .expect("prioritized fallback search succeeds");
        let expected_fallback =
            oracle_nearest_prioritized_ring_hex(&scenario, origin_corner, occupied_only_classifier);
        assert_eq!(
            actual_fallback, expected_fallback,
            "{width}x{height} occupied-only fallback parity failed"
        );
        assert_eq!(actual_fallback, Some(radius_one_hex));

        // (d3) Equidistant tie-break among occupied-only candidates from center.
        let origin_center = HexCoord::new(width / 2, height / 2);
        let equidistant_candidates = hexes_at_exact_distance(&scenario, origin_center, 50);
        let occupied_tie_classifier = |hex_id: HexId| {
            if equidistant_candidates.contains(&hex_id) || hex_id == origin_corner_hex {
                Some(true)
            } else {
                None
            }
        };
        let actual_occupied_tie =
            find_nearest_prioritized_ring_hex(&scenario, origin_center, |hex_id| {
                Ok(occupied_tie_classifier(hex_id))
            })
            .expect("occupied equidistant tie-break succeeds");
        let expected_occupied_tie =
            oracle_nearest_prioritized_ring_hex(&scenario, origin_center, occupied_tie_classifier);
        assert_eq!(actual_occupied_tie, expected_occupied_tie);
        assert_eq!(actual_occupied_tie, equidistant_candidates.first().copied());

        // (d4) Zero eligible candidates returns None.
        let actual_empty =
            find_nearest_prioritized_ring_hex(&scenario, origin_corner, |_| Ok(None))
                .expect("empty prioritized search succeeds");
        let expected_empty =
            oracle_nearest_prioritized_ring_hex(&scenario, origin_corner, |_| None);
        assert_eq!(actual_empty, expected_empty);
        assert_eq!(actual_empty, None);
    }
}
