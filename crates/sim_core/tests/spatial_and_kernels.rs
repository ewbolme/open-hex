#![cfg(not(target_arch = "wasm32"))]

//! `StaticHex` compact layout and 6-direction edge bitmasks, `16x16` spatial chunk viewport
//! queries and supercover `FieldHq` command links, `hex_distance`, lookup/maritime queries, and
//! pure `FowView`-safe ZOC, airfield-range, and tech-stat kernels (`INV-5`, `G-4`).

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::mem::size_of;

use common::{
    fresh_world_state, hex_id_6x4, major_nation, minimal_canonical_bundle, minor_nation, slug,
    standard_power_roles, standard_staff_cycle, standard_weather_spec,
};
use scenario_schema::{
    CanonicalHexOverride, CommandNodeDef, EconomySpec, FactionsSpec, GroundUnitPlacement,
    MapBundle, NationEconomyInit, OobSpec, RolesSpec,
};
use sim_core::{
    BPS_SCALE, CANONICAL_HASH_VERSION, CHUNK_SIZE, CalendarSpec, ChunkId, CommandLinkRef,
    CommandNodeKind, CommandableEntityRef, EffectiveAirStats, EffectiveGroundStats,
    EffectiveNavalStats, EventsSpec, FactoryRules, GroundUnitLocation, GroundUnitState,
    GroundUnitTypeDef, HexCoord, HexDir, HexId, HexRect, MajorPowerDef, NavalShipClass,
    PlayableSide, RULESET_VERSION, SCHEMA_VERSION, ScenarioBundle, ScenarioMeta, SideDef,
    SimErrorCode, StaticHex, StaticScenario, TechSpec, TechTierModifiers, TechTrackDef,
    TerrainType, UnitTypesSpec, VeterancyXp, WorldState, hex_distance,
};

/// Constructs a canonical `width x height` bundle (`width >= 17, height >= 17`) with UK HQ at
/// `(1, 1)` and UK far unit at `(20, 20)` (or clamped inside bounds) for chunk-scaling tests.
fn large_grid_canonical_bundle(width: u16, height: u16) -> ScenarioBundle {
    let hex_at = |column: u16, row: u16| HexId((row as u32) * (width as u32) + (column as u32));
    let far_x = 20.min(width - 3);
    let far_y = 20.min(height - 3);
    let mut hex_overrides = BTreeMap::from([
        (
            hex_at(1, 1),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Urban),
                initial_owner: Some(major_nation("uk")),
                city_name: Some("Alpha".to_owned()),
                victory_points: 5,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_at(width - 2, height - 2),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Urban),
                initial_owner: Some(major_nation("germany")),
                city_name: Some("Omega".to_owned()),
                victory_points: 5,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_at(far_x, far_y),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                ..CanonicalHexOverride::default()
            },
        ),
    ]);
    if width >= 40 {
        hex_overrides.insert(
            hex_at(35, 1),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                ..CanonicalHexOverride::default()
            },
        );
    }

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
            default_weather_zone: slug("temperate"),
            default_sea_zone_id: None,
            sea_zones: BTreeMap::new(),
            hex_overrides,
        },
        weather: standard_weather_spec(),
        factions: FactionsSpec {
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
                        initial_mobilization_bps: 5_000,
                        capitulation_threshold_bps: 2_000,
                        capital_hex: HexCoord::new(1, 1),
                    },
                ),
                (
                    slug("germany"),
                    MajorPowerDef {
                        side_id: slug("axis"),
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
                slug("infantry_div"),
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
                    slug("uk_high_command"),
                    CommandNodeDef {
                        major_power_id: slug("uk"),
                        parent: None,
                        kind: CommandNodeKind::NationalHighCommand,
                    },
                ),
                (
                    slug("uk_theater"),
                    CommandNodeDef {
                        major_power_id: slug("uk"),
                        parent: Some(slug("uk_high_command")),
                        kind: CommandNodeKind::TheaterBranchCommand,
                    },
                ),
                (
                    slug("uk_hq_spanning"),
                    CommandNodeDef {
                        major_power_id: slug("uk"),
                        parent: Some(slug("uk_theater")),
                        kind: CommandNodeKind::FieldHq {
                            hex: HexCoord::new(1, 1),
                        },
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
                    slug("germany_theater"),
                    CommandNodeDef {
                        major_power_id: slug("germany"),
                        parent: Some(slug("germany_high_command")),
                        kind: CommandNodeKind::TheaterBranchCommand,
                    },
                ),
            ]),
            ground_units: BTreeMap::from([(
                slug("uk_far_unit"),
                GroundUnitPlacement {
                    unit_type_id: slug("infantry_div"),
                    owner_nation: major_nation("uk"),
                    command_node_id: slug("uk_hq_spanning"),
                    hex: HexCoord::new(far_x, far_y),
                    strength_bps: BPS_SCALE,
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
                    slug("uk"),
                    NationEconomyInit {
                        materials: BTreeMap::new(),
                        fuel: 100,
                        manpower: 1_000,
                    },
                ),
                (
                    slug("germany"),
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
                    slug("uk"),
                    standard_power_roles("uk", "uk_high_command", "uk_theater"),
                ),
                (
                    slug("germany"),
                    standard_power_roles("germany", "germany_high_command", "germany_theater"),
                ),
            ]),
        },
    }
}

/// Verifies `StaticHex` is compact `Copy` and `has_river`/`has_strait` match all 6 `HexDir::ALL`
/// bit positions `0..6` (`INV-5`, `G-4`).
#[test]
fn static_hex_layout_is_compact_copy_and_covers_all_six_edge_directions() {
    assert!(
        size_of::<StaticHex>() <= 24,
        "StaticHex must remain compact without heap allocations, got {} bytes",
        size_of::<StaticHex>()
    );

    // Build a 17x17 land grid where center hex (5, 5) has all 6 symmetric river edges, and a second
    // where (5, 5) has all 6 symmetric strait edges, exercising every bit 0..6 of HexDir::ALL.
    let center = HexCoord::new(5, 5);
    let mut river_bundle = large_grid_canonical_bundle(17, 17);
    let mut strait_bundle = large_grid_canonical_bundle(17, 17);
    let center_id = center.checked_to_hex_id(17, 17).expect("in bounds");
    river_bundle.map.hex_overrides.insert(
        center_id,
        CanonicalHexOverride {
            river_edges: BTreeSet::from(HexDir::ALL),
            ..CanonicalHexOverride::default()
        },
    );
    strait_bundle.map.hex_overrides.insert(
        center_id,
        CanonicalHexOverride {
            strait_edges: BTreeSet::from(HexDir::ALL),
            ..CanonicalHexOverride::default()
        },
    );
    for direction in HexDir::ALL {
        let neighbor = direction
            .neighbor(center, 17, 17)
            .expect("neighbor in bounds");
        let neighbor_id = neighbor.checked_to_hex_id(17, 17).expect("in bounds");
        river_bundle.map.hex_overrides.insert(
            neighbor_id,
            CanonicalHexOverride {
                river_edges: BTreeSet::from([direction.opposite()]),
                ..CanonicalHexOverride::default()
            },
        );
        strait_bundle.map.hex_overrides.insert(
            neighbor_id,
            CanonicalHexOverride {
                strait_edges: BTreeSet::from([direction.opposite()]),
                ..CanonicalHexOverride::default()
            },
        );
    }

    let river_scenario = StaticScenario::from_bundle(river_bundle).expect("load river bundle");
    let strait_scenario = StaticScenario::from_bundle(strait_bundle).expect("load strait bundle");
    let river_hex = *river_scenario.static_hex(center_id).expect("river hex");
    let strait_hex = *strait_scenario.static_hex(center_id).expect("strait hex");
    assert_eq!(river_hex.river_mask, 0b0011_1111);
    assert_eq!(river_hex.strait_mask, 0);
    assert_eq!(strait_hex.strait_mask, 0b0011_1111);
    assert_eq!(strait_hex.river_mask, 0);

    // Loaded reciprocal neighbor hexes each hold the exact single opposite-direction edge bit.
    for direction in HexDir::ALL {
        let neighbor = direction
            .neighbor(center, 17, 17)
            .expect("neighbor in bounds");
        let neighbor_id = neighbor.checked_to_hex_id(17, 17).expect("in bounds");
        let neighbor_river_hex = *river_scenario
            .static_hex(neighbor_id)
            .expect("river neighbor");
        let neighbor_strait_hex = *strait_scenario
            .static_hex(neighbor_id)
            .expect("strait neighbor");
        let expected_direction = direction.opposite();
        for probe in HexDir::ALL {
            assert_eq!(
                neighbor_river_hex.has_river(probe),
                probe == expected_direction
            );
            assert!(!neighbor_river_hex.has_strait(probe));
            assert_eq!(
                neighbor_strait_hex.has_strait(probe),
                probe == expected_direction
            );
            assert!(!neighbor_strait_hex.has_river(probe));
        }
    }

    for (bit_index, direction) in HexDir::ALL.into_iter().enumerate() {
        let single_bit = 1_u8 << bit_index;
        let only_river = StaticHex {
            river_mask: single_bit,
            strait_mask: 0,
            ..river_hex
        };
        let only_strait = StaticHex {
            river_mask: 0,
            strait_mask: single_bit,
            ..strait_hex
        };
        for probe in HexDir::ALL {
            assert_eq!(only_river.has_river(probe), probe == direction);
            assert!(!only_river.has_strait(probe));
            assert_eq!(only_strait.has_strait(probe), probe == direction);
            assert!(!only_strait.has_river(probe));
        }
    }
}

/// Verifies `query_viewport_chunks` short-circuits inverted/off-map rectangles, clamps partial
/// out-of-bounds rectangles, computes `div_ceil(16)` chunk counts, scales constantly, and
/// excludes out-of-viewport entities (`INV-5`, `G-4`).
#[test]
fn viewport_chunk_queries_scale_constantly_and_exclude_out_of_view_entities() {
    let state_32 =
        WorldState::from_scenario(large_grid_canonical_bundle(32, 32), 1).expect("init 32x32");
    let state_64 =
        WorldState::from_scenario(large_grid_canonical_bundle(64, 64), 1).expect("init 64x64");
    let state_17x33 =
        WorldState::from_scenario(large_grid_canonical_bundle(17, 33), 1).expect("init 17x33");
    assert_eq!(CHUNK_SIZE, 16);
    assert_eq!(state_32.static_scenario().chunk_cols(), 2);
    assert_eq!(state_32.static_scenario().chunk_rows(), 2);
    assert_eq!(state_64.static_scenario().chunk_cols(), 4);
    assert_eq!(state_64.static_scenario().chunk_rows(), 4);
    assert_eq!(state_17x33.static_scenario().chunk_cols(), 2);
    assert_eq!(state_17x33.static_scenario().chunk_rows(), 3);

    for invalid_rect in [
        HexRect {
            min_x: 10,
            min_y: 0,
            max_x: 5,
            max_y: 5,
        },
        HexRect {
            min_x: 0,
            min_y: 10,
            max_x: 5,
            max_y: 5,
        },
        HexRect {
            min_x: 32,
            min_y: 0,
            max_x: 40,
            max_y: 10,
        },
        HexRect {
            min_x: 0,
            min_y: 32,
            max_x: 10,
            max_y: 40,
        },
    ] {
        let empty_query = state_32.query_viewport_chunks(invalid_rect);
        assert!(empty_query.chunk_ids.is_empty());
        assert!(empty_query.ground_units.is_empty());
        assert!(empty_query.command_links.is_empty());
    }

    // Fixed single-chunk viewport inspects 1 chunk on both 32x32 and 64x64 and excludes far units.
    let top_left = HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 15,
        max_y: 15,
    };
    let query_32 = state_32.query_viewport_chunks(top_left);
    let query_64 = state_64.query_viewport_chunks(top_left);
    assert_eq!(query_32.chunk_ids, vec![ChunkId(0)]);
    assert_eq!(query_64.chunk_ids, vec![ChunkId(0)]);
    assert!(query_32.field_hqs.contains("uk_hq_spanning"));
    assert!(!query_32.ground_units.contains("uk_far_unit"));

    // Partial out-of-bounds viewport clamps cleanly to map bounds and excludes chunk-0 HQ.
    let clamped_far_query = state_32.query_viewport_chunks(HexRect {
        min_x: 16,
        min_y: 16,
        max_x: 500,
        max_y: 500,
    });
    assert_eq!(clamped_far_query.chunk_ids, vec![ChunkId(3)]);
    assert!(clamped_far_query.ground_units.contains("uk_far_unit"));
    assert!(!clamped_far_query.field_hqs.contains("uk_hq_spanning"));

    // Full query on baseline 6x4 map populates every entity, link, zone, and convoy set.
    let baseline = fresh_world_state(10);
    let full_query = baseline.query_viewport_chunks(HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 5,
        max_y: 3,
    });
    assert_eq!(full_query.chunk_ids, vec![ChunkId(0)]);
    assert!(full_query.ground_units.contains("uk_infantry_1"));
    assert!(full_query.task_forces.contains("germany_task_force_1"));
    assert!(full_query.air_wings.contains("uk_air_wing_1"));
    assert!(full_query.port_ships.contains("uk_destroyer_1"));
    assert!(full_query.field_hqs.contains("uk_hq_london"));
    assert!(
        full_query
            .fixed_attachments
            .contains("coastal_battery_germany")
    );
    assert!(full_query.command_links.contains(&CommandLinkRef {
        hq_id: slug("uk_hq_london"),
        subordinate: CommandableEntityRef::GroundUnit {
            id: slug("uk_infantry_1"),
        },
    }));
    assert!(full_query.convoy_routes.contains("atlantic_lend_lease"));
    assert!(full_query.sea_zones.contains("sz_west"));
    assert!(full_query.sea_zones.contains("sz_east"));
    assert!(full_query.weather_zones.contains("temperate"));
}

/// Verifies integer supercover `command_links` populate intermediate chunks without leaking
/// endpoint entities, drop on `embark_ground_unit`, return on `disembark_ground_unit`, and
/// relocate on `move_field_hq` (`INV-5`, `G-4`).
#[test]
fn viewport_chunk_supercover_command_links_span_middle_chunks_and_track_lifecycle() {
    let mut state_64 =
        WorldState::from_scenario(large_grid_canonical_bundle(64, 64), 2).expect("init 64x64");
    let east_hex = state_64
        .hex_id(HexCoord::new(35, 1))
        .expect("(35, 1) in bounds");
    state_64
        .spawn_ground_unit(
            slug("uk_far_east_unit"),
            GroundUnitState {
                unit_type_id: slug("infantry_div"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_hq_spanning"),
                location: GroundUnitLocation::LandHex { hex: east_hex },
                strength_bps: BPS_SCALE,
                veterancy: VeterancyXp::ZERO,
                entrenchment: 0,
                movement_points_remaining: 3,
                has_acted: false,
                refit_tier: 0,
            },
        )
        .expect("spawn unit at chunk (2, 0)");

    let span_link = CommandLinkRef {
        hq_id: slug("uk_hq_spanning"),
        subordinate: CommandableEntityRef::GroundUnit {
            id: slug("uk_far_east_unit"),
        },
    };
    let middle_chunk_query = state_64.query_viewport_chunks(HexRect {
        min_x: 16,
        min_y: 0,
        max_x: 31,
        max_y: 15,
    });
    assert_eq!(middle_chunk_query.chunk_ids, vec![ChunkId(1)]);
    assert!(middle_chunk_query.command_links.contains(&span_link));
    assert!(!middle_chunk_query.field_hqs.contains("uk_hq_spanning"));
    assert!(!middle_chunk_query.ground_units.contains("uk_far_east_unit"));

    // Moving uk_hq_spanning from chunk (0, 0) to UK-owned (35, 1) in chunk (2, 0) removes
    // span_link from chunks (0, 0) and (1, 0) while retaining it in chunk (2, 0).
    state_64
        .move_field_hq(&slug("uk_hq_spanning"), east_hex)
        .expect("move uk_hq_spanning across chunk boundaries");
    let west_chunk_after = state_64.query_viewport_chunks(HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 15,
        max_y: 15,
    });
    let middle_chunk_after = state_64.query_viewport_chunks(HexRect {
        min_x: 16,
        min_y: 0,
        max_x: 31,
        max_y: 15,
    });
    let east_chunk_after = state_64.query_viewport_chunks(HexRect {
        min_x: 32,
        min_y: 0,
        max_x: 47,
        max_y: 15,
    });
    assert!(!west_chunk_after.command_links.contains(&span_link));
    assert!(!middle_chunk_after.command_links.contains(&span_link));
    assert!(east_chunk_after.command_links.contains(&span_link));
    state_64
        .verify_cinv6()
        .expect("CINV-6 holds after cross-chunk FieldHq move");

    // Embark drops command_links, disembark restores them, and move_field_hq relocates them.
    let mut baseline = fresh_world_state(11);
    let full_rect = HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 5,
        max_y: 3,
    };
    let uk_link = CommandLinkRef {
        hq_id: slug("uk_hq_london"),
        subordinate: CommandableEntityRef::GroundUnit {
            id: slug("uk_infantry_1"),
        },
    };
    baseline
        .assemble_task_force(
            slug("uk_link_tf"),
            major_nation("uk"),
            slug("uk_theater_west"),
            hex_id_6x4(2, 2),
            &[slug("uk_transport_1")],
        )
        .expect("assemble transport TF");
    baseline
        .embark_ground_unit(&slug("uk_infantry_1"), &slug("uk_link_tf"))
        .expect("embark drops command link");
    assert!(
        !baseline
            .query_viewport_chunks(full_rect)
            .command_links
            .contains(&uk_link)
    );

    baseline
        .disembark_ground_unit(&slug("uk_infantry_1"), hex_id_6x4(0, 1))
        .expect("disembark restores command link");
    assert!(
        baseline
            .query_viewport_chunks(full_rect)
            .command_links
            .contains(&uk_link)
    );

    baseline
        .move_field_hq(&slug("uk_hq_london"), hex_id_6x4(1, 2))
        .expect("move FieldHq re-rasterizes command links");
    assert!(
        baseline
            .query_viewport_chunks(full_rect)
            .command_links
            .contains(&uk_link)
    );
    baseline
        .verify_cinv6()
        .expect("CINV-6 holds after link lifecycle");
}

/// Verifies `hex_distance` matches exact golden flat-top `odd-q` distances and symmetry (`INV-5`).
#[test]
fn hex_distance_matches_golden_odd_q_vectors() {
    let distance_cases = [
        (HexCoord::new(0, 0), HexCoord::new(0, 0), 0_u32),
        (HexCoord::new(0, 0), HexCoord::new(1, 0), 1),
        (HexCoord::new(1, 0), HexCoord::new(2, 1), 1),
        (HexCoord::new(0, 0), HexCoord::new(2, 0), 2),
        (HexCoord::new(1, 0), HexCoord::new(4, 2), 3),
        (HexCoord::new(0, 1), HexCoord::new(4, 1), 4),
    ];
    for (origin, target, expected_distance) in distance_cases {
        assert_eq!(
            hex_distance(origin, target),
            expected_distance,
            "hex_distance({origin:?}, {target:?}) mismatch"
        );
        assert_eq!(hex_distance(target, origin), expected_distance);
    }
}

/// Verifies `StaticScenario` and `WorldState` lookup accessors, slot resolvers, occupancy, and
/// maritime queries match identically and reject invalid indices/IDs (`INV-5`, `G-4`).
#[test]
fn static_scenario_and_world_state_lookup_and_maritime_queries_match() {
    let state = fresh_world_state(301);
    let scenario = state.static_scenario();

    assert_eq!(
        scenario.bundle_hash(),
        scenario_schema::compute_bundle_hash(&minimal_canonical_bundle()).expect("hash")
    );
    assert_eq!(
        scenario.hex_id(HexCoord::new(4, 1)).expect("hex_id"),
        hex_id_6x4(4, 1)
    );
    assert_eq!(
        state.hex_id(HexCoord::new(4, 1)).expect("world hex_id"),
        hex_id_6x4(4, 1)
    );
    assert_eq!(
        scenario.hex_coord(hex_id_6x4(4, 1)).expect("hex_coord"),
        HexCoord::new(4, 1)
    );
    assert_eq!(
        state.hex_coord(hex_id_6x4(4, 1)).expect("world hex_coord"),
        HexCoord::new(4, 1)
    );
    assert_eq!(
        scenario.hex_id(HexCoord::new(6, 0)).expect_err("OOB").code,
        SimErrorCode::OutOfBounds
    );
    assert_eq!(
        state.hex_coord(HexId(99)).expect_err("OOB").code,
        SimErrorCode::OutOfBounds
    );

    assert_eq!(scenario.city_name(hex_id_6x4(0, 1)), Some("London"));
    assert_eq!(scenario.city_name(hex_id_6x4(1, 1)), None);
    assert_eq!(
        state.ground_unit_at_coord(HexCoord::new(1, 1)),
        Some(&slug("uk_infantry_1"))
    );
    assert_eq!(state.ground_unit_at_coord(HexCoord::new(9, 9)), None);

    // Slot resolvers and controlling_major_power.
    let first_nation = scenario
        .nation_for_slot(sim_core::NationSlot(0))
        .expect("slot 0");
    assert_eq!(
        state
            .nation_for_slot(sim_core::NationSlot(0))
            .expect("world slot 0"),
        first_nation
    );
    assert_eq!(
        scenario
            .nation_for_slot(sim_core::NationSlot(999))
            .expect_err("OOB")
            .code,
        SimErrorCode::OutOfBounds
    );
    assert_eq!(
        scenario
            .weather_zone_for_slot(sim_core::WeatherZoneSlot(0))
            .expect("weather slot 0"),
        &slug("temperate")
    );
    assert_eq!(
        scenario
            .sea_zone_for_slot(sim_core::SeaZoneSlot(0))
            .expect("sea zone slot 0"),
        &slug("sz_east")
    );
    assert_eq!(
        state
            .controlling_major_power(&minor_nation("canada"))
            .expect("canada controller"),
        Some(slug("uk"))
    );
    assert_eq!(
        state
            .controlling_major_power(&minor_nation("norway"))
            .expect("norway controller"),
        None
    );

    // Sea-zone adjacency, port adjacency, and convoy sea-zone paths across StaticScenario & WorldState.
    assert!(scenario.are_sea_zones_adjacent(&slug("sz_west"), &slug("sz_east")));
    assert!(state.are_sea_zones_adjacent(&slug("sz_west"), &slug("sz_east")));
    assert!(!state.are_sea_zones_adjacent(&slug("sz_west"), &slug("sz_west")));
    let expected_port_zones = BTreeSet::from([slug("sz_west")]);
    assert_eq!(
        scenario
            .port_adjacent_sea_zones(hex_id_6x4(1, 0))
            .expect("static port"),
        expected_port_zones
    );
    assert_eq!(
        state
            .port_adjacent_sea_zones(hex_id_6x4(1, 0))
            .expect("world port"),
        expected_port_zones
    );
    assert!(
        state
            .port_adjacent_sea_zones(hex_id_6x4(0, 1))
            .expect("inland non-port")
            .is_empty()
    );
    let expected_convoy_zones = [slug("sz_west"), slug("sz_east")];
    assert_eq!(
        scenario
            .convoy_route_sea_zones(&slug("atlantic_lend_lease"))
            .expect("static convoy route"),
        expected_convoy_zones.as_slice()
    );
    assert_eq!(
        state
            .convoy_route_sea_zones(&slug("atlantic_lend_lease"))
            .expect("world convoy route"),
        expected_convoy_zones.as_slice()
    );
    assert_eq!(
        state
            .convoy_route_sea_zones(&slug("missing_convoy_route"))
            .expect_err("unknown convoy route rejected")
            .code,
        SimErrorCode::UnknownEntity
    );
}

/// Verifies `StaticScenario::is_in_enemy_zoc` and `WorldState::is_in_enemy_zoc` across river,
/// strait, sea, belligerent enemy, friendly, non-belligerent, capitulated, `FieldHq`, and fixed
/// attachment controls (`INV-2`, `INV-5`, `G-4`).
#[test]
fn zoc_kernels_enforce_river_strait_and_hostile_ground_filtering() {
    let mut state = fresh_world_state(302);
    let scenario = state.static_scenario().clone();

    // Pure StaticScenario::is_in_enemy_zoc: river projects, strait blocks, sea returns false.
    assert!(
        scenario
            .is_in_enemy_zoc(hex_id_6x4(0, 0), |candidate| candidate == hex_id_6x4(1, 0))
            .expect("river edge projects ZOC")
    );
    assert!(
        !scenario
            .is_in_enemy_zoc(hex_id_6x4(5, 1), |candidate| candidate == hex_id_6x4(4, 1))
            .expect("strait edge blocks ZOC")
    );
    assert!(
        !scenario
            .is_in_enemy_zoc(hex_id_6x4(2, 1), |_| true)
            .expect("sea hex has no enemy ZOC")
    );
    assert_eq!(
        scenario
            .is_in_enemy_zoc(HexId(999), |_| true)
            .expect_err("OOB hex rejected")
            .code,
        SimErrorCode::OutOfBounds
    );

    // Authoritative WorldState::is_in_enemy_zoc controls around germany_armor_1 at (4, 1).
    assert!(
        state
            .is_in_enemy_zoc(hex_id_6x4(4, 2), &slug("uk"))
            .expect("belligerent UK adjacent to germany_armor_1 is in enemy ZOC")
    );
    assert!(
        !state
            .is_in_enemy_zoc(hex_id_6x4(5, 1), &slug("uk"))
            .expect("strait edge blocks germany_armor_1 ZOC")
    );
    assert!(
        !state
            .is_in_enemy_zoc(hex_id_6x4(4, 2), &slug("germany"))
            .expect("friendly unit does not project ZOC")
    );
    assert!(
        !state
            .is_in_enemy_zoc(hex_id_6x4(4, 2), &slug("usa"))
            .expect("pre-war non-belligerent USA is not in enemy ZOC")
    );
    assert_eq!(
        state
            .is_in_enemy_zoc(hex_id_6x4(4, 2), &slug("unknown_power"))
            .expect_err("unknown moving_power fails")
            .code,
        SimErrorCode::UnknownEntity
    );

    // Capitulated enemy projects zero ZOC.
    let mut capitulated_state = fresh_world_state(302);
    capitulated_state
        .capitulate_nation(&major_nation("germany"))
        .expect("capitulate germany");
    assert!(
        !capitulated_state
            .is_in_enemy_zoc(hex_id_6x4(4, 2), &slug("uk"))
            .expect("capitulated enemy projects no ZOC")
    );

    // Destroying germany_armor_1 leaves germany_hq_front at (4, 1) and coastal_battery_germany at (4, 0) -> no ZOC!
    state
        .destroy_ground_unit(&slug("germany_armor_1"))
        .expect("destroy germany_armor_1");
    assert!(
        !state
            .is_in_enemy_zoc(hex_id_6x4(4, 2), &slug("uk"))
            .expect("FieldHq alone does not project ZOC")
    );
    assert!(
        !state
            .is_in_enemy_zoc(hex_id_6x4(4, 1), &slug("uk"))
            .expect("FixedAttachment alone does not project ZOC")
    );
}

/// Verifies `StaticScenario::is_hex_in_airfield_range` and `WorldState::is_hex_in_airfield_range`
/// before and after unlocking `air_doctrine` tier 1, plus error guards (`INV-5`, `G-4`).
#[test]
fn airfield_range_kernels_enforce_tier_boundaries_and_unknown_power_guards() {
    let mut state = fresh_world_state(303);
    let scenario = state.static_scenario().clone();

    // fighter_wing base range = 3 at tier 0, 5 at tier 1. Airfield (0, 1) -> (3, 1) = 3, (4, 1) = 4.
    assert!(
        scenario
            .is_hex_in_airfield_range(hex_id_6x4(0, 1), hex_id_6x4(3, 1), &slug("fighter_wing"), 0)
            .expect("exact range boundary at tier 0")
    );
    assert!(
        !scenario
            .is_hex_in_airfield_range(hex_id_6x4(0, 1), hex_id_6x4(4, 1), &slug("fighter_wing"), 0)
            .expect("distance 4 out of range at tier 0")
    );
    assert!(
        !state
            .is_hex_in_airfield_range(
                hex_id_6x4(0, 1),
                hex_id_6x4(4, 1),
                &slug("uk"),
                &slug("fighter_wing"),
            )
            .expect("world state tier 0 out of range")
    );

    // Unlocking UK air_doctrine tier 1 expands WorldState::is_hex_in_airfield_range to reach (4, 1).
    state
        .advance_unlocked_tech_tier(&slug("uk"), &slug("air_doctrine"), 1)
        .expect("unlock UK air_doctrine tier 1");
    assert!(
        state
            .is_hex_in_airfield_range(
                hex_id_6x4(0, 1),
                hex_id_6x4(4, 1),
                &slug("uk"),
                &slug("fighter_wing"),
            )
            .expect("world state tier 1 reaches distance 4")
    );

    // Non-airfield hex (1, 2) returns false; non-air unit type & bad tier & unknown power fail closed.
    assert!(
        !scenario
            .is_hex_in_airfield_range(hex_id_6x4(1, 2), hex_id_6x4(1, 2), &slug("fighter_wing"), 0)
            .expect("hex without airfield returns false")
    );
    let non_air_error = scenario
        .is_hex_in_airfield_range(hex_id_6x4(0, 1), hex_id_6x4(1, 1), &slug("infantry_div"), 0)
        .expect_err("non-air unit type rejected");
    assert!(matches!(
        non_air_error.code,
        SimErrorCode::InvalidStateTransition | SimErrorCode::UnknownEntity
    ));
    assert_eq!(
        scenario
            .is_hex_in_airfield_range(hex_id_6x4(0, 1), hex_id_6x4(1, 1), &slug("fighter_wing"), 2)
            .expect_err("tier above max_tier rejected")
            .code,
        SimErrorCode::OutOfBounds
    );
    assert_eq!(
        state
            .is_hex_in_airfield_range(
                hex_id_6x4(0, 1),
                hex_id_6x4(1, 1),
                &slug("unknown_power"),
                &slug("bomber_wing"),
            )
            .expect_err("unknown owner_power rejected even when tech_track is None")
            .code,
        SimErrorCode::UnknownEntity
    );
}

/// Verifies `effective_tech_modifiers`, `effective_{ground,naval,air}_stats` (every field and
/// clamping bounds), and `effective_ic_efficiency_bps` across `StaticScenario` and `WorldState`
/// (`INV-5`, `G-4`).
#[test]
fn tech_stat_kernels_resolve_all_domains_clamping_and_ic_efficiency() {
    let mut state = fresh_world_state(304);
    state
        .advance_unlocked_tech_tier(&slug("uk"), &slug("naval_doctrine"), 1)
        .expect("unlock UK naval_doctrine tier 1");
    state
        .advance_unlocked_tech_tier(&slug("uk"), &slug("air_doctrine"), 1)
        .expect("unlock UK air_doctrine tier 1");
    let scenario = state.static_scenario().clone();

    // Ground stats at Germany's unlocked armor tier 1 (every output field checked).
    let expected_ground = EffectiveGroundStats {
        max_strength: 100,
        soft_attack: 21,
        hard_attack: 16,
        hardness_bps: 7_000,
        defense: 12,
        movement_points: 5,
        sensor_range: 2,
        supply_use: 4,
        fuel_use: 3,
    };
    assert_eq!(
        scenario
            .effective_ground_stats(&slug("armor_div"), 1)
            .expect("static ground"),
        expected_ground
    );
    assert_eq!(
        state
            .effective_ground_stats(&slug("germany"), &slug("armor_div"))
            .expect("world ground"),
        expected_ground
    );

    // Naval stats at UK's unlocked naval_doctrine tier 1 (every output field checked).
    let expected_naval = EffectiveNavalStats {
        max_hp: 100,
        surface_attack: 10,
        anti_air: 8,
        asw: 12,
        armor: 5,
        speed_knots: 7,
        range_hexes: 10,
        sensor_range: 3,
        fuel_use: 2,
        ship_class: NavalShipClass::Surface,
        amphibious_capacity: 0,
    };
    assert_eq!(
        scenario
            .effective_naval_stats(&slug("destroyer"), 1)
            .expect("static naval"),
        expected_naval
    );
    assert_eq!(
        state
            .effective_naval_stats(&slug("uk"), &slug("destroyer"))
            .expect("world naval"),
        expected_naval
    );

    // Air stats at UK's unlocked air_doctrine tier 1 (every output field checked).
    let expected_air = EffectiveAirStats {
        max_strength: 100,
        air_attack: 18,
        ground_attack: 6,
        naval_attack: 4,
        strategic_bombing: 2,
        defense: 14,
        range_hexes: 5,
        sensor_range: 3,
        fuel_use: 2,
    };
    assert_eq!(
        scenario
            .effective_air_stats(&slug("fighter_wing"), 1)
            .expect("static air"),
        expected_air
    );
    assert_eq!(
        state
            .effective_air_stats(&slug("uk"), &slug("fighter_wing"))
            .expect("world air"),
        expected_air
    );

    // Tech modifiers delegation & error guards (wrong-domain unit type, None track tier > 0).
    assert_eq!(
        state
            .effective_tech_modifiers(&slug("germany"), &slug("armor"))
            .expect("world tech modifiers"),
        scenario
            .effective_tech_modifiers(&slug("armor"), 1)
            .expect("static tech modifiers")
    );
    assert_eq!(
        scenario
            .effective_tech_modifiers(&slug("armor"), 0)
            .expect("tier 0"),
        TechTierModifiers {
            attack_bonus_bps: 0,
            defense_bonus_bps: 0,
            movement_bonus: 0,
            range_bonus: 0,
            sensor_bonus: 0,
            ic_efficiency_bps: 0,
        }
    );
    let wrong_ground_error = scenario
        .effective_ground_stats(&slug("destroyer"), 0)
        .expect_err("wrong domain naval unit in ground stats");
    assert!(matches!(
        wrong_ground_error.code,
        SimErrorCode::InvalidStateTransition | SimErrorCode::UnknownEntity
    ));
    let wrong_naval_error = scenario
        .effective_naval_stats(&slug("fighter_wing"), 0)
        .expect_err("wrong domain air unit in naval stats");
    assert!(matches!(
        wrong_naval_error.code,
        SimErrorCode::InvalidStateTransition | SimErrorCode::UnknownEntity
    ));
    let wrong_air_error = scenario
        .effective_air_stats(&slug("infantry_div"), 0)
        .expect_err("wrong domain ground unit in air stats");
    assert!(matches!(
        wrong_air_error.code,
        SimErrorCode::InvalidStateTransition | SimErrorCode::UnknownEntity
    ));
    assert_eq!(
        scenario
            .effective_ground_stats(&slug("infantry_div"), 1)
            .expect_err("tech_track == None rejects tier 1")
            .code,
        SimErrorCode::OutOfBounds
    );

    // Asymmetric attack (+25%) vs defense (+50%) modifiers verify every bps-scaled rating across
    // ground, naval, and air strictly changes and distinguishes attack from defense scaling.
    let mut asymmetric_bundle = minimal_canonical_bundle();
    asymmetric_bundle.tech.tracks.insert(
        slug("asymmetric_doctrine"),
        TechTrackDef {
            max_tier: 1,
            tier_costs_ic: vec![10],
            tier_modifiers: vec![TechTierModifiers {
                attack_bonus_bps: 2_500,
                defense_bonus_bps: 5_000,
                movement_bonus: 1,
                range_bonus: 2,
                sensor_bonus: 1,
                ic_efficiency_bps: 0,
            }],
        },
    );
    asymmetric_bundle
        .unit_types
        .ground
        .get_mut("armor_div")
        .expect("armor exists")
        .tech_track = Some(slug("asymmetric_doctrine"));
    asymmetric_bundle
        .unit_types
        .naval
        .get_mut("destroyer")
        .expect("destroyer exists")
        .tech_track = Some(slug("asymmetric_doctrine"));
    let asymmetric_fighter = asymmetric_bundle
        .unit_types
        .air
        .get_mut("fighter_wing")
        .expect("fighter_wing exists");
    asymmetric_fighter.ground_attack = 8;
    asymmetric_fighter.naval_attack = 8;
    asymmetric_fighter.strategic_bombing = 8;
    asymmetric_fighter.tech_track = Some(slug("asymmetric_doctrine"));

    let asymmetric_scenario =
        StaticScenario::from_bundle(asymmetric_bundle).expect("load asymmetric bundle");
    let asymmetric_ground = asymmetric_scenario
        .effective_ground_stats(&slug("armor_div"), 1)
        .expect("asymmetric ground stats");
    assert_eq!(asymmetric_ground.soft_attack, 25);
    assert_eq!(asymmetric_ground.hard_attack, 20);
    assert_eq!(asymmetric_ground.defense, 18);
    assert_eq!(asymmetric_ground.movement_points, 5);
    assert_eq!(asymmetric_ground.sensor_range, 3);

    let asymmetric_naval = asymmetric_scenario
        .effective_naval_stats(&slug("destroyer"), 1)
        .expect("asymmetric naval stats");
    assert_eq!(asymmetric_naval.surface_attack, 12);
    assert_eq!(asymmetric_naval.asw, 15);
    assert_eq!(asymmetric_naval.anti_air, 12);
    assert_eq!(asymmetric_naval.armor, 7);
    assert_eq!(asymmetric_naval.speed_knots, 7);
    assert_eq!(asymmetric_naval.range_hexes, 10);
    assert_eq!(asymmetric_naval.sensor_range, 3);

    let asymmetric_air = asymmetric_scenario
        .effective_air_stats(&slug("fighter_wing"), 1)
        .expect("asymmetric air stats");
    assert_eq!(asymmetric_air.air_attack, 22);
    assert_eq!(asymmetric_air.ground_attack, 10);
    assert_eq!(asymmetric_air.naval_attack, 10);
    assert_eq!(asymmetric_air.strategic_bombing, 10);
    assert_eq!(asymmetric_air.defense, 21);
    assert_eq!(asymmetric_air.range_hexes, 5);
    assert_eq!(asymmetric_air.sensor_range, 3);

    // Extreme clamping test: negative modifiers floor movement/speed/range at 1 and combat/sensor at 0
    // across ground, naval, and air unit types.
    let mut clamp_bundle = minimal_canonical_bundle();
    clamp_bundle.tech.tracks.insert(
        slug("extreme_clamp"),
        TechTrackDef {
            max_tier: 1,
            tier_costs_ic: vec![10],
            tier_modifiers: vec![TechTierModifiers {
                attack_bonus_bps: -20_000,
                defense_bonus_bps: -20_000,
                movement_bonus: -50,
                range_bonus: -50,
                sensor_bonus: -50,
                ic_efficiency_bps: 0,
            }],
        },
    );
    clamp_bundle
        .unit_types
        .ground
        .get_mut("armor_div")
        .expect("armor exists")
        .tech_track = Some(slug("extreme_clamp"));
    clamp_bundle
        .unit_types
        .naval
        .get_mut("destroyer")
        .expect("destroyer exists")
        .tech_track = Some(slug("extreme_clamp"));
    clamp_bundle
        .unit_types
        .air
        .get_mut("fighter_wing")
        .expect("fighter_wing exists")
        .tech_track = Some(slug("extreme_clamp"));
    let clamp_scenario = StaticScenario::from_bundle(clamp_bundle).expect("load clamp bundle");
    let clamped_ground = clamp_scenario
        .effective_ground_stats(&slug("armor_div"), 1)
        .expect("clamped ground stats");
    assert_eq!(clamped_ground.soft_attack, 0);
    assert_eq!(clamped_ground.hard_attack, 0);
    assert_eq!(clamped_ground.defense, 0);
    assert_eq!(clamped_ground.movement_points, 1);
    assert_eq!(clamped_ground.sensor_range, 0);

    let clamped_naval = clamp_scenario
        .effective_naval_stats(&slug("destroyer"), 1)
        .expect("clamped naval stats");
    assert_eq!(clamped_naval.surface_attack, 0);
    assert_eq!(clamped_naval.anti_air, 0);
    assert_eq!(clamped_naval.asw, 0);
    assert_eq!(clamped_naval.armor, 0);
    assert_eq!(clamped_naval.speed_knots, 1);
    assert_eq!(clamped_naval.range_hexes, 1);
    assert_eq!(clamped_naval.sensor_range, 0);

    let clamped_air = clamp_scenario
        .effective_air_stats(&slug("fighter_wing"), 1)
        .expect("clamped air stats");
    assert_eq!(clamped_air.air_attack, 0);
    assert_eq!(clamped_air.ground_attack, 0);
    assert_eq!(clamped_air.naval_attack, 0);
    assert_eq!(clamped_air.strategic_bombing, 0);
    assert_eq!(clamped_air.defense, 0);
    assert_eq!(clamped_air.range_hexes, 1);
    assert_eq!(clamped_air.sensor_range, 0);

    // IC efficiency sums cumulative modifiers and rejects unknown track or OOB tier.
    assert_eq!(
        state
            .effective_ic_efficiency_bps(&slug("germany"))
            .expect("ger ic"),
        250
    );
    assert_eq!(
        scenario
            .effective_ic_efficiency_bps(&BTreeMap::from([
                (slug("armor"), 2_u8),
                (slug("naval_doctrine"), 1_u8),
            ]))
            .expect("combined ic efficiency"),
        -100
    );
    assert_eq!(
        scenario
            .effective_ic_efficiency_bps(&BTreeMap::from([(slug("missing_track"), 1_u8)]))
            .expect_err("unknown track fails")
            .code,
        SimErrorCode::UnknownEntity
    );
    assert_eq!(
        scenario
            .effective_ic_efficiency_bps(&BTreeMap::from([(slug("armor"), 9_u8)]))
            .expect_err("OOB tier fails")
            .code,
        SimErrorCode::OutOfBounds
    );
}

/// Verifies pure-integer supercover rasterization indexes diagonal corner-crossing chunks and
/// exact non-45-degree sloped multi-chunk corridors while excluding out-of-corridor chunks (`CODE-009`, `INV-5`).
#[test]
fn viewport_chunk_supercover_indexes_diagonal_corner_and_sloped_command_links() {
    // Part 1: exact 45-degree diagonal (1, 1) -> (20, 20) crosses the chunk corner (15, 15)/(16, 16)
    // and therefore populates both orthogonal corner chunks (1, 0) and (0, 1) plus both endpoints.
    let state_32 =
        WorldState::from_scenario(large_grid_canonical_bundle(32, 32), 514).expect("init 32x32");
    let diagonal_link = CommandLinkRef {
        hq_id: slug("uk_hq_spanning"),
        subordinate: CommandableEntityRef::GroundUnit {
            id: slug("uk_far_unit"),
        },
    };
    let diagonal_chunks = [
        (
            ChunkId(0),
            HexRect {
                min_x: 0,
                min_y: 0,
                max_x: 15,
                max_y: 15,
            },
        ),
        (
            ChunkId(1),
            HexRect {
                min_x: 16,
                min_y: 0,
                max_x: 31,
                max_y: 15,
            },
        ),
        (
            ChunkId(2),
            HexRect {
                min_x: 0,
                min_y: 16,
                max_x: 15,
                max_y: 31,
            },
        ),
        (
            ChunkId(3),
            HexRect {
                min_x: 16,
                min_y: 16,
                max_x: 31,
                max_y: 31,
            },
        ),
    ];
    for (expected_chunk_id, chunk_rect) in diagonal_chunks {
        let query = state_32.query_viewport_chunks(chunk_rect);
        assert_eq!(query.chunk_ids, vec![expected_chunk_id]);
        assert!(
            query.command_links.contains(&diagonal_link),
            "diagonal link (1, 1) -> (20, 20) must appear in {expected_chunk_id:?}"
        );
    }

    // Part 2: non-45-degree sloped link (1, 1) -> (35, 20) on 64x64 visits exactly chunks
    // (0, 0)=0, (1, 0)=1, (1, 1)=5, (2, 1)=6 and stays absent from out-of-corridor chunks.
    let mut state_64 =
        WorldState::from_scenario(large_grid_canonical_bundle(64, 64), 515).expect("init 64x64");
    let sloped_hex = state_64
        .hex_id(HexCoord::new(35, 20))
        .expect("(35, 20) in bounds");
    state_64
        .spawn_ground_unit(
            slug("uk_sloped_unit"),
            GroundUnitState {
                unit_type_id: slug("infantry_div"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_hq_spanning"),
                location: GroundUnitLocation::LandHex { hex: sloped_hex },
                strength_bps: BPS_SCALE,
                veterancy: VeterancyXp::ZERO,
                entrenchment: 0,
                movement_points_remaining: 3,
                has_acted: false,
                refit_tier: 0,
            },
        )
        .expect("spawn unit at (35, 20)");
    let sloped_link = CommandLinkRef {
        hq_id: slug("uk_hq_spanning"),
        subordinate: CommandableEntityRef::GroundUnit {
            id: slug("uk_sloped_unit"),
        },
    };

    let expected_sloped_chunks = [
        (0_u16, 0_u16, ChunkId(0)),
        (1, 0, ChunkId(1)),
        (1, 1, ChunkId(5)),
        (2, 1, ChunkId(6)),
    ];
    for (chunk_column, chunk_row, expected_chunk_id) in expected_sloped_chunks {
        let chunk_rect = HexRect {
            min_x: chunk_column * 16,
            min_y: chunk_row * 16,
            max_x: chunk_column * 16 + 15,
            max_y: chunk_row * 16 + 15,
        };
        let query = state_64.query_viewport_chunks(chunk_rect);
        assert_eq!(query.chunk_ids, vec![expected_chunk_id]);
        assert!(
            query.command_links.contains(&sloped_link),
            "sloped link (1, 1) -> (35, 20) must appear in chunk ({chunk_column}, {chunk_row})"
        );
    }

    let excluded_sloped_chunks = [
        (0_u16, 1_u16, ChunkId(4)),
        (2, 0, ChunkId(2)),
        (3, 0, ChunkId(3)),
        (0, 3, ChunkId(12)),
    ];
    for (chunk_column, chunk_row, expected_chunk_id) in excluded_sloped_chunks {
        let chunk_rect = HexRect {
            min_x: chunk_column * 16,
            min_y: chunk_row * 16,
            max_x: chunk_column * 16 + 15,
            max_y: chunk_row * 16 + 15,
        };
        let query = state_64.query_viewport_chunks(chunk_rect);
        assert_eq!(query.chunk_ids, vec![expected_chunk_id]);
        assert!(
            !query.command_links.contains(&sloped_link),
            "sloped link (1, 1) -> (35, 20) must not appear in out-of-corridor chunk ({chunk_column}, {chunk_row})"
        );
    }
    state_64
        .verify_cinv6()
        .expect("CINV-6 holds for sloped supercover link");
}
