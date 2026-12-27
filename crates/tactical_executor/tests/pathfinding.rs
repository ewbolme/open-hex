//! Movement-range-bounded clockwise 6-neighbor land and sea A* pathfinding, `start_hex` ZOC
//! exemption, friendly transit vs terminal occupancy, mechanized fuel budgets, diplomatic &
//! terrain-weighted backward Dijkstra, strategic radius/node caps, `MAX_FORWARD_ASTAR_NODES`, and
//! spotted enemy Task Force exclusion (`G-3`, `G-4`, `INV-1`, `INV-2`).

mod common;

use std::collections::BTreeMap;

use common::{
    hex_id_for, major_nation, minor_nation, sandbox_bundle, sandbox_hex_id, sandbox_world, slug,
};
use fog_of_war::testkit::ReferenceEngine;
use fog_of_war::{SimulationEngine, ValidationView};
use ground_and_supply::{GroundSliceEngine, move_fuel_cost, step_movement_cost_visible};
use scenario_schema::{
    CanonicalHexOverride, CommandNodeDef, GroundUnitPlacement, MapBundle, NavalShipPlacement,
    OobSpec, TaskForcePlacement,
};
use sim_core::{
    CommandNodeKind, GroundUnitTypeDef, HexCoord, ScenarioBundle, TerrainType, WorldState,
    hex_distance,
};
use tactical_executor::{SeaGoalMode, find_bounded_land_path, find_bounded_sea_path};

/// Adapts [`sandbox_bundle`] onto a wide Plains map with one UK runner unit (`runner_mp`) and
/// optional neutral Norway barrier coordinates for node-cap and strategic-radius tests.
fn wide_plains_bundle(
    width: u16,
    height: u16,
    runner_start: HexCoord,
    runner_mp: u8,
    neutral_wall: &[HexCoord],
) -> ScenarioBundle {
    let mut bundle = sandbox_bundle();
    let germany_capital = HexCoord::new(width - 1, 0);
    let norway_capital = HexCoord::new(width - 1, height - 1);
    let usa_capital = HexCoord::new(0, height - 1);
    let canada_capital = HexCoord::new(1, height - 1);

    let mut hex_overrides = BTreeMap::from([
        (
            hex_id_for(width, 0, 0),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                city_name: Some("London".to_owned()),
                victory_points: 10,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id_for(width, usa_capital.x, usa_capital.y),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("usa")),
                city_name: Some("Washington".to_owned()),
                victory_points: 10,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id_for(width, canada_capital.x, canada_capital.y),
            CanonicalHexOverride {
                initial_owner: Some(minor_nation("canada")),
                city_name: Some("Ottawa".to_owned()),
                victory_points: 2,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id_for(width, germany_capital.x, germany_capital.y),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                city_name: Some("Berlin".to_owned()),
                victory_points: 10,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            hex_id_for(width, norway_capital.x, norway_capital.y),
            CanonicalHexOverride {
                initial_owner: Some(minor_nation("norway")),
                city_name: Some("Oslo".to_owned()),
                victory_points: 2,
                ..CanonicalHexOverride::default()
            },
        ),
    ]);
    if runner_start != HexCoord::new(0, 0) {
        hex_overrides.insert(
            hex_id_for(width, runner_start.x, runner_start.y),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                ..CanonicalHexOverride::default()
            },
        );
    }
    for &wall_hex in neutral_wall {
        hex_overrides.insert(
            hex_id_for(width, wall_hex.x, wall_hex.y),
            CanonicalHexOverride {
                initial_owner: Some(minor_nation("norway")),
                ..CanonicalHexOverride::default()
            },
        );
    }

    bundle.map = MapBundle {
        width,
        height,
        default_terrain: TerrainType::Plains,
        default_weather_zone: slug("temperate"),
        default_sea_zone_id: None,
        sea_zones: BTreeMap::new(),
        hex_overrides,
    };
    bundle.economy.convoy_routes.clear();
    bundle
        .factions
        .major_powers
        .get_mut("uk")
        .expect("uk")
        .capital_hex = HexCoord::new(0, 0);
    bundle
        .factions
        .major_powers
        .get_mut("usa")
        .expect("usa")
        .capital_hex = usa_capital;
    bundle
        .factions
        .major_powers
        .get_mut("germany")
        .expect("germany")
        .capital_hex = germany_capital;
    bundle
        .factions
        .minor_nations
        .get_mut("canada")
        .expect("canada")
        .capital_hex = canada_capital;
    bundle
        .factions
        .minor_nations
        .get_mut("norway")
        .expect("norway")
        .capital_hex = norway_capital;
    bundle.unit_types.ground.insert(
        slug("runner_div"),
        GroundUnitTypeDef {
            movement_points: runner_mp,
            ..bundle.unit_types.ground["infantry_div"].clone()
        },
    );
    let mut command_nodes = bundle.oob.command_nodes;
    command_nodes.retain(|node_id, _| {
        node_id.as_str() != "uk_hq_west" && node_id.as_str() != "germany_hq_front"
    });
    command_nodes.insert(
        slug("uk_hq_west"),
        CommandNodeDef {
            major_power_id: slug("uk"),
            parent: Some(slug("uk_theater_west")),
            kind: CommandNodeKind::FieldHq {
                hex: HexCoord::new(0, 0),
            },
        },
    );
    bundle.oob = OobSpec {
        command_nodes,
        ground_units: BTreeMap::from([(
            slug("uk_runner"),
            GroundUnitPlacement {
                unit_type_id: slug("runner_div"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_west"),
                hex: runner_start,
                strength_bps: 10_000,
                experience_bps: 0,
            },
        )]),
        port_ships: BTreeMap::new(),
        task_forces: BTreeMap::new(),
        air_wings: BTreeMap::new(),
        fixed_attachments: Vec::new(),
        minor_mobilization_forces: BTreeMap::new(),
    };
    bundle
}

/// Inserts a destroyer-only task force placement into `bundle` at `sea_hex`.
fn insert_single_destroyer_task_force(
    bundle: &mut ScenarioBundle,
    task_force_name: &str,
    ship_name: &str,
    owner_nation: sim_core::NationId,
    command_node_name: &str,
    sea_hex: HexCoord,
) {
    bundle.oob.task_forces.insert(
        slug(task_force_name),
        TaskForcePlacement {
            owner_nation,
            command_node_id: slug(command_node_name),
            sea_hex,
            ships: BTreeMap::from([(
                slug(ship_name),
                NavalShipPlacement {
                    unit_type_id: slug("destroyer"),
                    hp_bps: 10_000,
                },
            )]),
        },
    );
}

/// Verifies land A* exact visible step cost, `(f_score, h_score, hex_id)` tie-breaking,
/// start-excluded step lists, and `None` when already at `goal` (`G-3`, `INV-1`).
#[test]
fn find_bounded_land_path_breaks_ties_by_hex_id_respects_terrain_cost_and_returns_none_at_goal() {
    let engine = GroundSliceEngine::from_scenario(sandbox_bundle(), 701).expect("init engine");
    let view = engine.active_fow_view().expect("view");
    let scenario = engine.static_scenario();

    assert_eq!(
        find_bounded_land_path(view, scenario, &slug("uk_infantry_1"), HexCoord::new(2, 1)),
        None
    );

    let open_path =
        find_bounded_land_path(view, scenario, &slug("uk_infantry_1"), HexCoord::new(4, 1))
            .expect("path to (4, 1) must exist");
    assert_eq!(open_path, vec![HexCoord::new(3, 0), HexCoord::new(4, 1)]);

    let mut forest_bundle = sandbox_bundle();
    forest_bundle.map.hex_overrides.insert(
        sandbox_hex_id(3, 0),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Forest),
            initial_owner: Some(major_nation("uk")),
            ..CanonicalHexOverride::default()
        },
    );
    let forest_engine =
        GroundSliceEngine::from_scenario(forest_bundle, 701).expect("forest engine");
    let forest_view = forest_engine.active_fow_view().expect("forest view");
    let forest_scenario = forest_engine.static_scenario();
    let forest_path = find_bounded_land_path(
        forest_view,
        forest_scenario,
        &slug("uk_infantry_1"),
        HexCoord::new(4, 1),
    )
    .expect("path around Forest must exist");
    assert_eq!(forest_path, vec![HexCoord::new(3, 1), HexCoord::new(4, 1)]);

    let validation_view = ValidationView::from_fow_view(forest_view);
    assert_eq!(
        step_movement_cost_visible(
            &validation_view,
            forest_scenario,
            sandbox_hex_id(2, 1),
            sandbox_hex_id(3, 0),
        )
        .expect("forest step cost"),
        2
    );
}

/// Verifies `start_hex` is exempt from spotted-enemy-ZOC expansion stops while entering a
/// non-start spotted ZOC hex halts further forward expansion (`G-3`, `INV-2`).
#[test]
fn find_bounded_land_path_exempts_start_hex_from_zoc_stop_but_halts_on_entered_zoc() {
    let mut world = sandbox_world(702);
    // Clear `uk_reserve_1` off `(0, 1)` so `(0, 1)` is a legal unoccupied retreat destination.
    world
        .move_ground_unit(&slug("uk_reserve_1"), sandbox_hex_id(0, 3), 4, false)
        .expect("relocate uk_reserve_1 off (0, 1)");
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 0), 4, false)
        .expect("place enemy at (3, 0)");
    let engine = GroundSliceEngine::new(world).expect("engine");
    let view = engine.active_fow_view().expect("view");
    let scenario = engine.static_scenario();

    let escape_path =
        find_bounded_land_path(view, scenario, &slug("uk_infantry_1"), HexCoord::new(0, 1))
            .expect("unit starting in ZOC must escape 2 steps to unoccupied (0, 1)");
    assert_eq!(escape_path, vec![HexCoord::new(1, 0), HexCoord::new(0, 1)]);

    // Leave `(3, 1)` unoccupied with spotted enemies at `(3, 0)` and `(3, 2)` so the 3-MP corridor
    // `(1, 1) -> (2, 1) -> (3, 1) -> (4, 1)` is open and strictly entered-ZOC halts at `(2, 1)`.
    let mut screen_world = sandbox_world(702);
    screen_world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(1, 1), 4, false)
        .expect("move uk_infantry_1 to (1, 1)");
    screen_world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(3, 0), 4, false)
        .expect("enemy at (3, 0)");
    screen_world
        .move_ground_unit(&slug("germany_armor_1"), sandbox_hex_id(3, 2), 4, false)
        .expect("enemy at (3, 2)");
    let mut screen_engine = ReferenceEngine::new(screen_world);
    screen_engine
        .apply_recon_sweep(
            &slug("allies"),
            &[sandbox_hex_id(3, 0), sandbox_hex_id(3, 2)],
        )
        .expect("spot ZOC screen");
    let screen_view = screen_engine.active_fow_view().expect("screen view");
    let screen_path = find_bounded_land_path(
        screen_view,
        screen_engine.static_scenario(),
        &slug("uk_infantry_1"),
        HexCoord::new(4, 1),
    )
    .expect("must advance 1 step into spotted ZOC at (2, 1)");
    assert_eq!(screen_path, vec![HexCoord::new(2, 1)]);
}

/// Verifies friendly-access transit vs terminal rejection and non-belligerent unit blocking (`G-3`).
#[test]
fn find_bounded_land_path_allows_friendly_transit_rejects_friendly_terminal_and_blocks_non_belligerent()
 {
    let mut bundle = sandbox_bundle();
    for row in [0_u16, 2, 3] {
        bundle.map.hex_overrides.insert(
            sandbox_hex_id(3, row),
            CanonicalHexOverride {
                initial_owner: Some(minor_nation("norway")),
                ..CanonicalHexOverride::default()
            },
        );
    }

    let mut friendly_world =
        WorldState::from_scenario(bundle.clone(), 703).expect("friendly world");
    friendly_world
        .move_ground_unit(&slug("canada_infantry_1"), sandbox_hex_id(3, 1), 4, false)
        .expect("place canada unit at (3, 1)");
    let friendly_engine = GroundSliceEngine::new(friendly_world).expect("friendly engine");
    let friendly_view = friendly_engine.active_fow_view().expect("friendly view");
    let friendly_scenario = friendly_engine.static_scenario();

    assert_eq!(
        find_bounded_land_path(
            friendly_view,
            friendly_scenario,
            &slug("uk_infantry_1"),
            HexCoord::new(4, 1),
        ),
        Some(vec![HexCoord::new(3, 1), HexCoord::new(4, 1)])
    );
    assert_eq!(
        find_bounded_land_path(
            friendly_view,
            friendly_scenario,
            &slug("uk_infantry_1"),
            HexCoord::new(3, 1),
        ),
        None
    );

    let mut prewar_world = WorldState::from_scenario(bundle, 703).expect("prewar world");
    prewar_world
        .move_ground_unit(&slug("usa_infantry_1"), sandbox_hex_id(3, 1), 4, false)
        .expect("place pre-war USA unit at (3, 1)");
    let prewar_engine = GroundSliceEngine::new(prewar_world).expect("prewar engine");
    assert_eq!(
        find_bounded_land_path(
            prewar_engine.active_fow_view().expect("prewar view"),
            prewar_engine.static_scenario(),
            &slug("uk_infantry_1"),
            HexCoord::new(4, 1),
        ),
        None
    );
}

/// Verifies mechanized land pathfinding bounds paths strictly by `move_fuel_cost <= available_fuel` (`G-3`).
#[test]
fn find_bounded_land_path_enforces_mechanized_fuel_budget() {
    assert_eq!(move_fuel_cost(4, 1, 5), 1);
    assert_eq!(move_fuel_cost(4, 2, 5), 2);

    let mut one_fuel_world = sandbox_world(704);
    let mut uk_economy = one_fuel_world.economy().stockpiles["uk"].clone();
    uk_economy.fuel = 1;
    one_fuel_world
        .set_power_economy(&slug("uk"), uk_economy.clone())
        .expect("set UK fuel to 1");
    let one_fuel_engine = GroundSliceEngine::new(one_fuel_world).expect("engine");
    let path = find_bounded_land_path(
        one_fuel_engine.active_fow_view().expect("view"),
        one_fuel_engine.static_scenario(),
        &slug("uk_armor_1"),
        HexCoord::new(5, 2),
    )
    .expect("1 fuel must allow a 1-MP mechanized step");
    assert_eq!(path.len(), 1);

    let mut zero_fuel_world = sandbox_world(704);
    uk_economy.fuel = 0;
    zero_fuel_world
        .set_power_economy(&slug("uk"), uk_economy)
        .expect("set UK fuel to 0");
    let zero_fuel_engine = GroundSliceEngine::new(zero_fuel_world).expect("zero-fuel engine");
    assert_eq!(
        find_bounded_land_path(
            zero_fuel_engine.active_fow_view().expect("view"),
            zero_fuel_engine.static_scenario(),
            &slug("uk_armor_1"),
            HexCoord::new(5, 2),
        ),
        None
    );
}

/// Verifies diplomatic-filtered forward-cost land backward Dijkstra guides around neutral barriers
/// and enforces strict-progress anti-oscillation (`G-3`, `INV-1`).
#[test]
fn find_bounded_land_path_uses_diplomatic_backward_dijkstra_and_anti_oscillation() {
    let mut bundle = sandbox_bundle();
    for row in [0_u16, 1, 2] {
        bundle.map.hex_overrides.insert(
            sandbox_hex_id(4, row),
            CanonicalHexOverride {
                initial_owner: Some(minor_nation("norway")),
                ..CanonicalHexOverride::default()
            },
        );
    }
    let mut world = WorldState::from_scenario(bundle.clone(), 705).expect("world");
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(2, 1), 2, false)
        .expect("set 2 MP");
    let engine = GroundSliceEngine::new(world).expect("engine");
    let guided_path = find_bounded_land_path(
        engine.active_fow_view().expect("view"),
        engine.static_scenario(),
        &slug("uk_infantry_1"),
        HexCoord::new(7, 1),
    )
    .expect("backward Dijkstra must guide around neutral barrier");
    assert_eq!(guided_path.last(), Some(&HexCoord::new(3, 2)));

    bundle.map.hex_overrides.insert(
        sandbox_hex_id(4, 3),
        CanonicalHexOverride {
            initial_owner: Some(minor_nation("norway")),
            ..CanonicalHexOverride::default()
        },
    );
    let mut sealed_world = WorldState::from_scenario(bundle, 705).expect("sealed world");
    sealed_world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(3, 2), 1, false)
        .expect("place unit at (3, 2)");
    let sealed_engine = GroundSliceEngine::new(sealed_world).expect("sealed engine");
    assert_eq!(
        find_bounded_land_path(
            sealed_engine.active_fow_view().expect("view"),
            sealed_engine.static_scenario(),
            &slug("uk_infantry_1"),
            HexCoord::new(5, 2),
        ),
        None
    );
}

/// Verifies land backward Dijkstra evaluates visible terrain movement costs (`step_movement_cost_visible`)
/// rather than unweighted hex counts when selecting strategic progress (`G-3`, `INV-1`).
#[test]
fn find_bounded_land_path_weights_land_backward_dijkstra_by_visible_terrain_cost() {
    let mut bundle = sandbox_bundle();
    // Place Forest (cost 2) at `(4, 0)` and `(4, 1)` so `(3, 0) -> (6, 1)` costs 4 while
    // `(3, 1) -> (4, 2) -> (5, 1) -> (6, 1)` costs 3, overriding `(3, 0)`'s lower HexId.
    for row in [0_u16, 1] {
        bundle.map.hex_overrides.insert(
            sandbox_hex_id(4, row),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Forest),
                ..CanonicalHexOverride::default()
            },
        );
    }
    let mut world = WorldState::from_scenario(bundle, 706).expect("terrain world");
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(2, 1), 1, false)
        .expect("give uk_infantry_1 1 MP so (6, 1) requires backward Dijkstra");
    let engine = GroundSliceEngine::new(world).expect("engine");
    let terrain_guided = find_bounded_land_path(
        engine.active_fow_view().expect("view"),
        engine.static_scenario(),
        &slug("uk_infantry_1"),
        HexCoord::new(6, 1),
    )
    .expect("terrain-weighted backward Dijkstra must step onto cheaper southern lane");
    assert_eq!(terrain_guided, vec![HexCoord::new(3, 1)]);
}

/// Verifies `MAX_STRATEGIC_RADIUS_HEXES` (`16` vs `17`) and `MAX_STRATEGIC_SEARCH_NODES` (`512`)
/// bound goal-centered land backward Dijkstra (`G-3`, `INV-1`).
#[test]
fn find_bounded_land_path_enforces_max_strategic_radius_and_search_node_caps() {
    // 1. Radius boundary 16 (accepted) vs 17 (beyond MAX_STRATEGIC_RADIUS_HEXES -> None).
    let radius_wall = [
        HexCoord::new(4, 0),
        HexCoord::new(4, 1),
        HexCoord::new(4, 2),
    ];
    let radius_bundle = wide_plains_bundle(24, 6, HexCoord::new(3, 1), 1, &radius_wall);
    let radius_engine = GroundSliceEngine::from_scenario(radius_bundle, 707).expect("radius");
    let radius_view = radius_engine.active_fow_view().expect("view");
    let radius_scenario = radius_engine.static_scenario();
    assert_eq!(hex_distance(HexCoord::new(3, 1), HexCoord::new(19, 1)), 16);
    assert_eq!(hex_distance(HexCoord::new(3, 1), HexCoord::new(20, 1)), 17);
    assert_eq!(
        find_bounded_land_path(
            radius_view,
            radius_scenario,
            &slug("uk_runner"),
            HexCoord::new(19, 1)
        ),
        Some(vec![HexCoord::new(3, 2)]),
        "distance 16 lies inside MAX_STRATEGIC_RADIUS_HEXES and must route south around wall"
    );
    assert_eq!(
        find_bounded_land_path(
            radius_view,
            radius_scenario,
            &slug("uk_runner"),
            HexCoord::new(20, 1)
        ),
        None,
        "distance 17 exceeds MAX_STRATEGIC_RADIUS_HEXES so no strict progress is found"
    );

    // 2. 512-node cap: open ball around (14, 14) at distance 11 (< 512 nodes) guides around
    //    (4, 14)/(4, 15), whereas open ball around (18, 14) at distance 15 (> 512 nodes) halts early.
    let node_wall = [HexCoord::new(4, 14), HexCoord::new(4, 15)];
    let node_bundle = wide_plains_bundle(36, 29, HexCoord::new(3, 14), 1, &node_wall);
    let node_engine = GroundSliceEngine::from_scenario(node_bundle, 708).expect("node cap");
    let node_view = node_engine.active_fow_view().expect("view");
    let node_scenario = node_engine.static_scenario();
    assert_eq!(
        hex_distance(HexCoord::new(3, 14), HexCoord::new(14, 14)),
        11
    );
    assert_eq!(
        hex_distance(HexCoord::new(3, 14), HexCoord::new(18, 14)),
        15
    );
    assert_eq!(
        find_bounded_land_path(
            node_view,
            node_scenario,
            &slug("uk_runner"),
            HexCoord::new(14, 14)
        ),
        Some(vec![HexCoord::new(3, 13)]),
        "distance 11 fits within MAX_STRATEGIC_SEARCH_NODES (512)"
    );
    assert_eq!(
        find_bounded_land_path(
            node_view,
            node_scenario,
            &slug("uk_runner"),
            HexCoord::new(18, 14)
        ),
        None,
        "distance 15 on an open grid exhausts MAX_STRATEGIC_SEARCH_NODES (512) before reaching x=3"
    );
}

/// Verifies `MAX_FORWARD_ASTAR_NODES` (`2_048`) halts forward A* expansion cleanly on high-MP
/// units while still advancing to the `x == 54` barrier frontier (`G-3`, `INV-1`).
#[test]
fn find_bounded_land_path_enforces_max_forward_astar_nodes_cap() {
    let wall: Vec<HexCoord> = (0..49_u16).map(|row| HexCoord::new(55, row)).collect();
    // 140 MP (>= 127 detour around y=49) lets an uncapped A* reach `(57, 0)`, while MAX_FORWARD_ASTAR_NODES halts at x=54.
    let large_bundle = wide_plains_bundle(64, 50, HexCoord::new(0, 0), 140, &wall);
    let engine = GroundSliceEngine::from_scenario(large_bundle, 709).expect("large engine");
    let path = find_bounded_land_path(
        engine.active_fow_view().expect("view"),
        engine.static_scenario(),
        &slug("uk_runner"),
        HexCoord::new(57, 0),
    )
    .expect("capped A* must still return strict-progress frontier path");
    assert_ne!(path.last(), Some(&HexCoord::new(57, 0)));
    assert_eq!(
        path.last().expect("non-empty").x,
        54,
        "capped frontier terminal must reach the x=54 wall face rather than halting early: {path:?}"
    );
}

/// Verifies `find_bounded_sea_path` `ExactHex` vs `AdjacentSeaHex` termination and canonical
/// lower-`HexId` tie-breaking (`G-4`, `INV-1`).
#[test]
fn find_bounded_sea_path_enforces_exact_and_adjacent_modes_with_hex_id_tie_breaking() {
    let mut bundle = sandbox_bundle();
    insert_single_destroyer_task_force(
        &mut bundle,
        "uk_tf_1",
        "uk_tf_dd_1",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(4, 5),
    );
    let engine = ReferenceEngine::new(WorldState::from_scenario(bundle, 710).expect("world"));
    let view = engine.active_fow_view().expect("view");
    let scenario = engine.static_scenario();

    assert_eq!(
        find_bounded_sea_path(
            view,
            scenario,
            &slug("uk_tf_1"),
            HexCoord::new(4, 5),
            SeaGoalMode::ExactHex,
        ),
        None
    );
    assert_eq!(
        find_bounded_sea_path(
            view,
            scenario,
            &slug("uk_tf_1"),
            HexCoord::new(3, 5),
            SeaGoalMode::AdjacentSeaHex,
        ),
        None
    );

    // From `(4, 5)` targeting AdjacentSeaHex `(5, 3)`, both `(4, 4)` (HexId 52) and `(5, 4)` (HexId 53)
    // have distance 1 to `(5, 3)` and g=1; canonical tie-breaking selects `(4, 4)`.
    let adjacent_path = find_bounded_sea_path(
        view,
        scenario,
        &slug("uk_tf_1"),
        HexCoord::new(5, 3),
        SeaGoalMode::AdjacentSeaHex,
    )
    .expect("must reach canonical sea hex adjacent to port (5, 3)");
    assert_eq!(adjacent_path, vec![HexCoord::new(4, 4)]);
}

/// Verifies sea A* excludes spotted non-friendly Task Forces on intermediate and terminal steps
/// while still making deterministic strict progress up to the blockade (`G-4`, `INV-2`).
#[test]
fn find_bounded_sea_path_excludes_spotted_enemy_task_forces_on_all_steps() {
    let mut bundle = sandbox_bundle();
    insert_single_destroyer_task_force(
        &mut bundle,
        "uk_tf_1",
        "uk_tf_dd_1",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(4, 5),
    );
    insert_single_destroyer_task_force(
        &mut bundle,
        "de_tf_top",
        "de_tf_dd_top",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(6, 4),
    );
    insert_single_destroyer_task_force(
        &mut bundle,
        "de_tf_bot",
        "de_tf_dd_bot",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(6, 5),
    );
    let mut engine = ReferenceEngine::new(WorldState::from_scenario(bundle, 711).expect("world"));
    engine
        .apply_recon_sweep(
            &slug("allies"),
            &[sandbox_hex_id(6, 4), sandbox_hex_id(6, 5)],
        )
        .expect("spot German blockade");
    let view = engine.active_fow_view().expect("view");
    let scenario = engine.static_scenario();

    let blocked_path = find_bounded_sea_path(
        view,
        scenario,
        &slug("uk_tf_1"),
        HexCoord::new(8, 5),
        SeaGoalMode::ExactHex,
    )
    .expect("must advance up to x=5 frontier without crossing x=6 blockade");
    assert!(!blocked_path.contains(&HexCoord::new(6, 4)));
    assert!(!blocked_path.contains(&HexCoord::new(6, 5)));
    assert_eq!(blocked_path.last().expect("last").x, 5);

    // Direct ExactHex target on spotted enemy Task Force `(6, 5)` must step to `(5, 4)` without entering `(6, 5)`.
    let approach_enemy = find_bounded_sea_path(
        view,
        scenario,
        &slug("uk_tf_1"),
        HexCoord::new(6, 5),
        SeaGoalMode::ExactHex,
    )
    .expect("must approach spotted enemy hex (6, 5) without entering it");
    assert_eq!(approach_enemy, vec![HexCoord::new(5, 4)]);
}

/// Verifies low-MP (`2 MP`) sea backward Dijkstra routes around spotted enemy Task Forces in both
/// `ExactHex` and `AdjacentSeaHex` modes (`G-4`, `INV-1`).
#[test]
fn find_bounded_sea_path_uses_sea_backward_dijkstra_around_spotted_enemies_in_both_modes() {
    let mut bundle = sandbox_bundle();
    bundle.economy.convoy_routes.clear();
    for column in [6_u16, 7] {
        let hex_override = bundle
            .map
            .hex_overrides
            .get_mut(&sandbox_hex_id(column, 3))
            .expect("sandbox bundle must define eastern UK coastal port override");
        hex_override.port_level = 0;
        hex_override.initial_owner = None;
    }
    insert_single_destroyer_task_force(
        &mut bundle,
        "uk_tf_1",
        "uk_tf_dd_1",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(4, 4),
    );
    insert_single_destroyer_task_force(
        &mut bundle,
        "de_tf_north",
        "de_tf_dd_north",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(7, 4),
    );
    insert_single_destroyer_task_force(
        &mut bundle,
        "de_tf_port_north",
        "de_tf_dd_port_north",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(8, 4),
    );

    let mut world = WorldState::from_scenario(bundle, 712).expect("world");
    world
        .move_task_force(&slug("uk_tf_1"), sandbox_hex_id(4, 4), 2, false)
        .expect("limit uk_tf_1 to 2 MP");
    let mut engine = ReferenceEngine::new(world);

    // Before spotting `(7, 4)`/`(8, 4)`, `(6, 4)` wins lower-HexId tie against `(6, 5)` in both modes.
    let unspotted_view = engine.active_fow_view().expect("unspotted view");
    assert!(unspotted_view.spotted_task_forces.is_empty());
    assert_eq!(
        find_bounded_sea_path(
            unspotted_view,
            engine.static_scenario(),
            &slug("uk_tf_1"),
            HexCoord::new(8, 5),
            SeaGoalMode::ExactHex,
        ),
        Some(vec![HexCoord::new(5, 4), HexCoord::new(6, 4)])
    );
    assert_eq!(
        find_bounded_sea_path(
            unspotted_view,
            engine.static_scenario(),
            &slug("uk_tf_1"),
            HexCoord::new(9, 5),
            SeaGoalMode::AdjacentSeaHex,
        ),
        Some(vec![HexCoord::new(5, 4), HexCoord::new(6, 4)])
    );

    // After spotting `(7, 4)` and `(8, 4)`, sea backward Dijkstra must steer south to `(6, 5)` in both modes.
    engine
        .apply_recon_sweep(
            &slug("allies"),
            &[sandbox_hex_id(7, 4), sandbox_hex_id(8, 4)],
        )
        .expect("spot northern German Task Forces");
    let spotted_view = engine.active_fow_view().expect("spotted view");
    assert_eq!(spotted_view.spotted_task_forces.len(), 2);
    assert_eq!(
        find_bounded_sea_path(
            spotted_view,
            engine.static_scenario(),
            &slug("uk_tf_1"),
            HexCoord::new(8, 5),
            SeaGoalMode::ExactHex,
        ),
        Some(vec![HexCoord::new(5, 4), HexCoord::new(6, 5)])
    );
    assert_eq!(
        find_bounded_sea_path(
            spotted_view,
            engine.static_scenario(),
            &slug("uk_tf_1"),
            HexCoord::new(9, 5),
            SeaGoalMode::AdjacentSeaHex,
        ),
        Some(vec![HexCoord::new(5, 4), HexCoord::new(6, 5)])
    );
}
