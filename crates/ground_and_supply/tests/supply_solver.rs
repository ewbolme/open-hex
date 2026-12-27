//! Full-map two-pass non-chaining multi-source Dijkstra supply solver verification covering
//! primary source capacities, clamping penalties, edge costs, all eight land terrain penalties,
//! disjoint `SupplyGroup` partitions, capitulated transit blocking, hostile ZOC cutoffs,
//! non-belligerent and strait-edge ZOC immunity, besieged source/HQ cutoffs, and non-chaining
//! Pass 2 Field HQ re-projection (`G-2`, `INV-4`, `INV-5`).

mod common;

use std::collections::BTreeSet;

use common::{
    add_prewar_italy, major_nation, minor_nation, sandbox_bundle, sandbox_hex_id, sandbox_world,
    slug, spawn_land_unit,
};
use ground_and_supply::recompute_supply;
use scenario_schema::CanonicalHexOverride;
use sim_core::{
    CommandNodeKind, HexCoord, HexDir, ScenarioBundle, TerrainType, WeatherState, WorldState,
};

/// Returns the computed `supply_level` of `(column, row)` on `world`.
fn supply_at(world: &WorldState, column: u16, row: u16) -> u16 {
    world
        .hex_dynamic(sandbox_hex_id(column, row))
        .expect("valid land hex")
        .supply_level
}

/// Builds a stripped sandbox [`ScenarioBundle`] containing only the seven mandatory capital,
/// port, and channel baseline hexes with ground units cleared and `germany_hq_front` parked at
/// `(11, 0)`.
fn isolated_baseline_bundle() -> ScenarioBundle {
    let mut bundle = sandbox_bundle();
    bundle.map.hex_overrides.clear();
    let baseline_hexes = [
        (
            HexCoord::new(0, 0),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                airfield_level: 2,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            HexCoord::new(0, 2),
            CanonicalHexOverride {
                initial_owner: Some(minor_nation("canada")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            HexCoord::new(0, 4),
            CanonicalHexOverride {
                initial_owner: Some(minor_nation("norway")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            HexCoord::new(0, 5),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("usa")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            HexCoord::new(3, 5),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                port_level: 1,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            HexCoord::new(4, 5),
            CanonicalHexOverride {
                terrain: Some(TerrainType::Coastal),
                sea_zone_id: Some(slug("sz_channel")),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            HexCoord::new(11, 0),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("germany")),
                airfield_level: 2,
                ..CanonicalHexOverride::default()
            },
        ),
    ];
    for (coordinate, hex_override) in baseline_hexes {
        bundle
            .map
            .hex_overrides
            .insert(sandbox_hex_id(coordinate.x, coordinate.y), hex_override);
    }
    bundle.oob.ground_units.clear();
    bundle
        .oob
        .command_nodes
        .get_mut("germany_hq_front")
        .expect("germany_hq_front")
        .kind = CommandNodeKind::FieldHq {
        hex: HexCoord::new(11, 0),
    };
    bundle
}

/// Builds an isolated UK row-1 corridor (`(0,0)` UK capital -> `(0,1)..=(max_column,1)`) with
/// `canada` capitulated so `(0,0)` is the sole Allied primary source (`pass1[(4,1)] == 25`,
/// `pass1[(5,1)] == 10`, `pass1[(6,1)] == 0`), placing `uk_hq_west` at `(4, 1)` and optional rail
/// starting at `rail_start_column`.
fn uk_row_one_corridor_world(
    match_seed: u64,
    max_column: u16,
    rail_start_column: Option<u16>,
    extra_overrides: &[(HexCoord, CanonicalHexOverride)],
    include_italy: bool,
) -> WorldState {
    let mut bundle = isolated_baseline_bundle();
    for column in 0..=max_column {
        bundle.map.hex_overrides.insert(
            sandbox_hex_id(column, 1),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                rail: rail_start_column.is_some_and(|start| column >= start),
                ..CanonicalHexOverride::default()
            },
        );
    }
    for (coordinate, hex_override) in extra_overrides {
        bundle.map.hex_overrides.insert(
            sandbox_hex_id(coordinate.x, coordinate.y),
            hex_override.clone(),
        );
    }
    bundle
        .oob
        .command_nodes
        .get_mut("uk_hq_west")
        .expect("uk_hq_west")
        .kind = CommandNodeKind::FieldHq {
        hex: HexCoord::new(4, 1),
    };
    if include_italy {
        add_prewar_italy(&mut bundle);
    }

    let mut world = WorldState::from_scenario(bundle, match_seed).expect("corridor world");
    // Capitulate Canada so (0, 2) (odd-q adjacent to (1, 1)) does not feed row 1.
    world
        .capitulate_nation(&minor_nation("canada"))
        .expect("capitulate canada to isolate UK row-1 corridor");
    world
}

/// Verifies primary source base capacities (capital 100, city/VP 80, port `min(100, 40+15*level)`,
/// depot `min(100, 50+15*level)`), foreign-capital downgrade to city/VP 80, and saturated
/// `infra_damage` / `air_interdiction` penalties (`G-2`).
#[test]
fn recompute_supply_computes_primary_source_capacities_and_penalties() {
    let mut bundle = sandbox_bundle();
    for row in 0..5 {
        for column in 0..12 {
            if let Some(hex_override) = bundle
                .map
                .hex_overrides
                .get_mut(&sandbox_hex_id(column, row))
                && ((column != 0 && column != 11) || (column == 0 && (row == 1 || row == 3)))
            {
                hex_override.initial_owner = None;
            }
        }
    }
    bundle
        .map
        .hex_overrides
        .retain(|_, hex_override| *hex_override != CanonicalHexOverride::default());
    bundle.oob.ground_units.clear();
    bundle.oob.command_nodes.remove("uk_hq_west");
    bundle.oob.command_nodes.remove("germany_hq_front");

    let source_specs = [
        (
            2,
            0,
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                city_name: Some("Bristol".to_owned()),
                ..CanonicalHexOverride::default()
            },
        ),
        (
            4,
            0,
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                victory_points: 1,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            6,
            0,
            CanonicalHexOverride {
                weather_zone_id: Some(slug("continental")),
                initial_owner: Some(major_nation("uk")),
                depot_level: 1,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            8,
            0,
            CanonicalHexOverride {
                weather_zone_id: Some(slug("continental")),
                initial_owner: Some(major_nation("uk")),
                depot_level: 4,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            4,
            4,
            CanonicalHexOverride {
                initial_owner: Some(major_nation("uk")),
                port_level: 1,
                ..CanonicalHexOverride::default()
            },
        ),
        (
            6,
            4,
            CanonicalHexOverride {
                weather_zone_id: Some(slug("continental")),
                initial_owner: Some(major_nation("uk")),
                port_level: 5,
                ..CanonicalHexOverride::default()
            },
        ),
    ];
    for (column, row, hex_override) in source_specs {
        bundle
            .map
            .hex_overrides
            .insert(sandbox_hex_id(column, row), hex_override);
    }

    let mut world = WorldState::from_scenario(bundle, 10).expect("world");
    world
        .set_hex_infra_damage(sandbox_hex_id(0, 0), 150)
        .expect("set infra damage 150");
    world
        .set_hex_air_interdiction(sandbox_hex_id(0, 0), 180)
        .expect("set air interdiction 180");
    world
        .set_hex_owner(sandbox_hex_id(11, 0), Some(major_nation("uk")))
        .expect("transfer berlin to uk");

    recompute_supply(&mut world).expect("recompute_supply");

    let expected_sources = [
        ("clamped_capital_penalties", 0, 0, 17_u16),
        ("city_only_80", 2, 0, 80_u16),
        ("vp_only_80", 4, 0, 80_u16),
        ("depot_level_1_is_65", 6, 0, 65_u16),
        ("depot_level_4_caps_at_100", 8, 0, 100_u16),
        ("port_level_1_is_55", 4, 4, 55_u16),
        ("port_level_5_caps_at_100", 6, 4, 100_u16),
        ("captured_foreign_capital_is_city_80", 11, 0, 80_u16),
        ("sea_hex_always_zero", 4, 5, 0_u16),
    ];
    for (label, column, row, expected_supply) in expected_sources {
        assert_eq!(supply_at(&world, column, row), expected_supply, "{label}");
    }
}

/// Verifies every supply edge cost term: rail (`3`), road/rail (`8`), off-road terrain penalties,
/// river and strait crossings (`+2` on road/rail vs `+5` off-road), weather penalties, and clamped
/// destination `infra_damage` / `air_interdiction` (`G-2`).
#[test]
fn recompute_supply_applies_all_edge_cost_components_accurately() {
    let mut bundle = sandbox_bundle();
    bundle.oob.ground_units.clear();
    bundle.oob.command_nodes.remove("uk_hq_west");
    bundle
        .map
        .hex_overrides
        .get_mut(&sandbox_hex_id(0, 0))
        .expect("(0,0)")
        .rail = true;
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(1, 0),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("uk")),
            rail: true,
            river_edges: BTreeSet::from([HexDir::NE]),
            ..CanonicalHexOverride::default()
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(2, 0),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("uk")),
            road: true,
            river_edges: BTreeSet::from([HexDir::SW]),
            strait_edges: BTreeSet::from([HexDir::SE]),
            ..CanonicalHexOverride::default()
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(3, 0),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Forest),
            initial_owner: Some(major_nation("uk")),
            strait_edges: BTreeSet::from([HexDir::NW]),
            ..CanonicalHexOverride::default()
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(4, 0),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Mountain),
            initial_owner: Some(major_nation("uk")),
            ..CanonicalHexOverride::default()
        },
    );
    for column in 0..=5 {
        bundle.map.hex_overrides.remove(&sandbox_hex_id(column, 1));
    }

    let mut world = WorldState::from_scenario(bundle, 11).expect("world");
    world
        .set_weather_zone_state(&slug("temperate"), WeatherState::MudRain)
        .expect("set MudRain");
    world
        .set_hex_air_interdiction(sandbox_hex_id(3, 0), 49)
        .expect("set interdiction on (3,0)");
    world
        .set_hex_infra_damage(sandbox_hex_id(4, 0), 140)
        .expect("set infra damage on (4,0)");

    recompute_supply(&mut world).expect("recompute_supply");
    assert_eq!(supply_at(&world, 1, 0), 91, "rail (3) + MudRain (6)");
    assert_eq!(
        supply_at(&world, 2, 0),
        75,
        "rail-road (8) + river (2) + MudRain (6)"
    );
    assert_eq!(
        supply_at(&world, 3, 0),
        40,
        "off-road Forest (20) + strait (5) + MudRain (6) + interdiction (4)"
    );
    assert_eq!(supply_at(&world, 4, 0), 0, "cumulative cost > 100 yields 0");

    world
        .set_weather_zone_state(&slug("temperate"), WeatherState::SnowBlizzard)
        .expect("set SnowBlizzard");
    recompute_supply(&mut world).expect("recompute SnowBlizzard");
    assert_eq!(supply_at(&world, 1, 0), 89, "rail (3) + SnowBlizzard (8)");

    world
        .set_weather_zone_state(&slug("temperate"), WeatherState::RoughSeasStorm)
        .expect("set RoughSeasStorm");
    recompute_supply(&mut world).expect("recompute RoughSeasStorm");
    assert_eq!(supply_at(&world, 1, 0), 95, "rail (3) + RoughSeasStorm (2)");
    assert_eq!(
        supply_at(&world, 4, 0),
        15,
        "clamped infra_damage=140 -> +10 yields 52 - (25 + 2 + 10) = 15"
    );

    world
        .set_hex_air_interdiction(sandbox_hex_id(3, 0), 160)
        .expect("set saturated interdiction 160 on (3, 0)");
    recompute_supply(&mut world).expect("recompute clamped interdiction");
    assert_eq!(
        supply_at(&world, 3, 0),
        46,
        "clamped air_interdiction=160 -> +10 yields 83 - (20 + 5 + 2 + 10) = 46"
    );
}

/// Verifies off-road terrain supply penalties across all eight land terrain types (`G-2`).
#[test]
fn recompute_supply_applies_off_road_terrain_penalties_for_all_land_terrains() {
    let terrain_cases = [
        (TerrainType::Plains, 85_u16),
        (TerrainType::Urban, 85),
        (TerrainType::Forest, 80),
        (TerrainType::Hills, 80),
        (TerrainType::Tundra, 80),
        (TerrainType::Desert, 80),
        (TerrainType::Marsh, 75),
        (TerrainType::Mountain, 75),
    ];

    for (terrain, expected_supply) in terrain_cases {
        let mut world = uk_row_one_corridor_world(
            12,
            4,
            None,
            &[(
                HexCoord::new(0, 1),
                CanonicalHexOverride {
                    terrain: (terrain != TerrainType::Plains).then_some(terrain),
                    initial_owner: Some(major_nation("uk")),
                    ..CanonicalHexOverride::default()
                },
            )],
            false,
        );
        world
            .remove_field_hq(&slug("uk_hq_west"))
            .expect("remove uk_hq_west");
        recompute_supply(&mut world).expect("recompute terrain penalty");
        assert_eq!(
            supply_at(&world, 0, 1),
            expected_supply,
            "off-road {terrain:?} step from 100-cap capital"
        );
    }
}

/// Verifies disjoint `SupplyGroup` partitioning: belligerent allies share supply (`uk` + `canada`),
/// pre-war `usa` shares with its aligned minor (`poland`) while isolated from belligerent `uk`
/// until war entry, and unaligned `norway` stays isolated (`G-2`, `INV-5`).
#[test]
fn recompute_supply_enforces_disjoint_supply_groups_and_prewar_minor_sharing() {
    let mut world = sandbox_world(13);
    for (column, row) in [(1, 3), (2, 3), (3, 3), (2, 4), (3, 4)] {
        world
            .set_hex_owner(sandbox_hex_id(column, row), None)
            .expect("clear bridge hex");
    }
    world
        .remove_port_ship(&slug("uk_destroyer_1"))
        .expect("remove uk_destroyer_1");
    world
        .remove_port_ship(&slug("uk_transport_1"))
        .expect("remove uk_transport_1");
    world
        .set_hex_owner(sandbox_hex_id(3, 5), None)
        .expect("unown (3, 5)");

    // Spawn Poland aligned under pre-war USA at (2, 5) adjacent to USA (1, 5), and give UK
    // isolated (2, 4) adjacent only to Poland (2, 5) and unaligned Norway (1, 4).
    world
        .align_or_spawn_minor_nation(
            &slug("poland"),
            &slug("usa"),
            Some(slug("usa_theater_atlantic")),
        )
        .expect("spawn Poland under pre-war USA");
    world
        .set_hex_owner(sandbox_hex_id(2, 5), Some(minor_nation("poland")))
        .expect("poland owns (2, 5)");
    world
        .set_hex_owner(sandbox_hex_id(2, 4), Some(major_nation("uk")))
        .expect("uk owns (2, 4) adjacent only to Poland (2, 5)");

    recompute_supply(&mut world).expect("recompute pre-war");

    assert_eq!(
        supply_at(&world, 0, 3),
        85,
        "UK draws from belligerent Canada"
    );
    assert_eq!(
        supply_at(&world, 1, 4),
        85,
        "unaligned Norway supplies own hex"
    );
    assert_eq!(
        supply_at(&world, 2, 5),
        70,
        "pre-war aligned Poland shares PreWarPower(usa) supply (0,5)->(1,5)->(2,5)"
    );
    assert_eq!(
        supply_at(&world, 2, 4),
        0,
        "belligerent UK cannot draw supply through PreWarPower(usa)/Poland"
    );
    assert_eq!(supply_at(&world, 5, 2), 0, "unowned hex receives 0 supply");

    world
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("usa enters war");
    recompute_supply(&mut world).expect("recompute post-war-entry");
    assert_eq!(
        supply_at(&world, 2, 4),
        55,
        "UK (2, 4) draws supply across newly belligerent USA/Poland (70 - 15 = 55)"
    );
}

/// Verifies a single-hex capitulated bridge drops both itself and all downstream territory to `0`
/// supply (`G-2`, `INV-5`).
#[test]
fn recompute_supply_blocks_transit_through_single_hex_capitulated_bridge() {
    let mut bundle = isolated_baseline_bundle();
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(0, 1),
        CanonicalHexOverride {
            initial_owner: Some(minor_nation("canada")),
            ..CanonicalHexOverride::default()
        },
    );
    bundle.map.hex_overrides.insert(
        sandbox_hex_id(1, 1),
        CanonicalHexOverride {
            initial_owner: Some(major_nation("uk")),
            ..CanonicalHexOverride::default()
        },
    );
    bundle.oob.command_nodes.remove("uk_hq_west");

    let mut world = WorldState::from_scenario(bundle, 14).expect("bridge world");
    recompute_supply(&mut world).expect("recompute active bridge");
    assert_eq!(
        supply_at(&world, 1, 1),
        85,
        "active Canada bridge supplies (1, 1)"
    );

    world
        .capitulate_nation(&minor_nation("canada"))
        .expect("capitulate canada bridge");
    recompute_supply(&mut world).expect("recompute severed bridge");
    assert_eq!(supply_at(&world, 0, 1), 0, "capitulated bridge hex is 0");
    assert_eq!(
        supply_at(&world, 1, 1),
        0,
        "downstream UK hex (1, 1) is severed when sole bridge hex capitulates"
    );
}

/// Verifies Pass 2 Field HQ re-projection reads strictly immutable Pass 1 supply and cannot chain
/// across two Field HQs (`G-2`, `INV-5`).
#[test]
fn recompute_supply_pass_two_field_hq_does_not_chain() {
    let mut world = uk_row_one_corridor_world(15, 8, None, &[], false);
    world
        .add_field_hq(
            slug("uk_hq_chain_probe"),
            slug("uk"),
            slug("uk_theater_west"),
            sandbox_hex_id(6, 1),
        )
        .expect("add second UK FieldHq at (6, 1)");

    recompute_supply(&mut world).expect("recompute two-HQ non-chaining");
    assert_eq!(supply_at(&world, 4, 1), 45, "HQ 1 boosts pass1(25) to 45");
    assert_eq!(supply_at(&world, 5, 1), 30, "HQ 1 projects 45 - 15 = 30");
    assert_eq!(
        supply_at(&world, 6, 1),
        15,
        "HQ 2 at (6, 1) had pass1 == 0 and must not chain off HQ 1"
    );
    assert_eq!(supply_at(&world, 7, 1), 0);

    // Move HQ 2 onto (5, 1) where pass1 == 10 and HQ 1 boosted final to 30: non-chaining cap is 30.
    world
        .move_field_hq(&slug("uk_hq_chain_probe"), sandbox_hex_id(5, 1))
        .expect("move HQ 2 to (5, 1)");
    recompute_supply(&mut world).expect("recompute boosted pass1 non-chaining");
    assert_eq!(
        supply_at(&world, 5, 1),
        30,
        "HQ 2 cap is pass1(10) + 20 = 30"
    );
    assert_eq!(
        supply_at(&world, 6, 1),
        15,
        "HQ 2 cannot boost (6, 1) above 15"
    );
    assert_eq!(supply_at(&world, 7, 1), 0);
}

/// Verifies Pass 2 Field HQ re-projection strictly obeys `FIELD_HQ_SUPPLY_RANGE_HEXES = 5` along
/// a low-cost rail corridor (`G-2`).
#[test]
fn recompute_supply_bounds_field_hq_reprojection_to_radius_five() {
    let mut world = uk_row_one_corridor_world(16, 10, Some(4), &[], false);
    recompute_supply(&mut world).expect("recompute radius-5 rail corridor");

    assert_eq!(supply_at(&world, 4, 1), 45, "HQ hex pass1(25) + 20");
    assert_eq!(supply_at(&world, 9, 1), 30, "distance 5 receives HQ boost");
    assert_eq!(
        supply_at(&world, 10, 1),
        7,
        "distance 6 exceeds FIELD_HQ_SUPPLY_RANGE_HEXES and retains Pass 1 only"
    );
}

/// Verifies wrong-`SupplyGroup` and capitulated-power `FieldHq`s are excluded from Pass 2
/// re-projection (`G-2`, `INV-5`).
#[test]
fn recompute_supply_excludes_capitulated_and_wrong_group_field_hqs() {
    // Subcase A: UK FieldHq standing on pre-war USA hex (1, 5) (wrong SupplyGroup).
    let mut wrong_group_world = sandbox_world(17);
    wrong_group_world
        .move_field_hq(&slug("uk_hq_west"), sandbox_hex_id(1, 5))
        .expect("place UK HQ on pre-war USA hex (1, 5)");
    recompute_supply(&mut wrong_group_world).expect("recompute wrong-group HQ");
    assert_eq!(
        supply_at(&wrong_group_world, 1, 5),
        85,
        "wrong-group UK FieldHq must not boost pre-war USA hex (1, 5) above Pass 1 85"
    );

    // Subcase B: Capitulated UK FieldHq standing on active belligerent Canada hex (0, 1).
    let mut capitulated_hq_world = sandbox_world(18);
    capitulated_hq_world
        .set_hex_owner(sandbox_hex_id(0, 1), Some(minor_nation("canada")))
        .expect("canada owns (0, 1)");
    capitulated_hq_world
        .move_field_hq(&slug("uk_hq_west"), sandbox_hex_id(0, 1))
        .expect("place UK HQ on Canada hex (0, 1)");
    capitulated_hq_world
        .capitulate_nation(&major_nation("uk"))
        .expect("capitulate UK");
    recompute_supply(&mut capitulated_hq_world).expect("recompute capitulated HQ");
    assert_eq!(
        supply_at(&capitulated_hq_world, 0, 1),
        85,
        "capitulated major power FieldHq must not boost Canada hex (0, 1) above Pass 1 85"
    );
}

/// Verifies unoccupied hexes in hostile ZOC block supply while friendly-occupied hexes hold the
/// corridor open (`G-2`, `INV-5`).
#[test]
fn recompute_supply_enforces_hostile_zoc_cutoffs_and_corridor_retention() {
    let mut world = uk_row_one_corridor_world(19, 8, None, &[], false);
    spawn_land_unit(
        &mut world,
        "germany_zoc_blocker",
        "infantry_div",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(2, 0),
        10_000,
        0,
    );
    recompute_supply(&mut world).expect("recompute unoccupied hostile ZOC");
    assert_eq!(
        supply_at(&world, 1, 1),
        70,
        "(1, 1) is outside ZOC of (2, 0)"
    );
    assert_eq!(supply_at(&world, 2, 1), 0, "unoccupied ZOC hex is cut off");
    assert_eq!(supply_at(&world, 3, 1), 0, "downstream hex is cut off");
    assert_eq!(
        supply_at(&world, 4, 1),
        0,
        "cut-off FieldHq cannot generate supply"
    );

    spawn_land_unit(
        &mut world,
        "uk_corridor_guard",
        "infantry_div",
        major_nation("uk"),
        "uk_theater_west",
        HexCoord::new(2, 1),
        10_000,
        0,
    );
    recompute_supply(&mut world).expect("recompute occupied ZOC corridor");
    assert_eq!(
        supply_at(&world, 2, 1),
        55,
        "occupied ZOC hex stays supplied"
    );
    assert_eq!(
        supply_at(&world, 4, 1),
        45,
        "downstream FieldHq regains Pass 2"
    );
}

/// Verifies besieged unoccupied primary sources and besieged unoccupied `FieldHq`s retain only
/// their own local Pass 1 / Pass 2 supply and cannot propagate outward to non-ZOC neighbors
/// (`G-2`, `INV-5`).
#[test]
fn recompute_supply_blocks_outgoing_edges_from_besieged_source_and_field_hq() {
    let mut world = uk_row_one_corridor_world(
        20,
        4,
        None,
        &[
            (
                HexCoord::new(8, 3),
                CanonicalHexOverride {
                    initial_owner: Some(major_nation("uk")),
                    city_name: Some("Tobruk".to_owned()),
                    ..CanonicalHexOverride::default()
                },
            ),
            (
                HexCoord::new(8, 4),
                CanonicalHexOverride {
                    initial_owner: Some(major_nation("uk")),
                    ..CanonicalHexOverride::default()
                },
            ),
        ],
        false,
    );
    // (8, 2) is distance 1 from (8, 3) and distance 2 from (8, 4), so (8, 4) is NOT in ZOC.
    spawn_land_unit(
        &mut world,
        "germany_siege_unit",
        "infantry_div",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(8, 2),
        10_000,
        0,
    );
    recompute_supply(&mut world).expect("recompute besieged primary source");
    assert_eq!(
        supply_at(&world, 8, 3),
        80,
        "besieged city retains local 80"
    );
    assert_eq!(
        supply_at(&world, 8, 4),
        0,
        "besieged city blocks outgoing supply"
    );

    // Place unoccupied uk_hq_west onto besieged (8, 3): retains local Pass 2 100, still blocks (8, 4)!
    world
        .move_field_hq(&slug("uk_hq_west"), sandbox_hex_id(8, 3))
        .expect("place uk_hq_west on besieged city (8, 3)");
    recompute_supply(&mut world).expect("recompute besieged FieldHq");
    assert_eq!(
        supply_at(&world, 8, 3),
        100,
        "besieged unoccupied FieldHq retains local Pass 2 boost min(100, 80 + 20)"
    );
    assert_eq!(
        supply_at(&world, 8, 4),
        0,
        "besieged unoccupied FieldHq cannot propagate Pass 2 supply outward"
    );
}

/// Verifies non-belligerent units project no hostile ZOC in either direction and strait edges
/// block hostile ZOC projection (`G-2`).
#[test]
fn recompute_supply_ignores_non_belligerent_and_strait_edge_zoc() {
    let mut world = uk_row_one_corridor_world(
        21,
        4,
        None,
        &[(
            HexCoord::new(1, 5),
            CanonicalHexOverride {
                initial_owner: Some(major_nation("usa")),
                ..CanonicalHexOverride::default()
            },
        )],
        true,
    );
    // 1. Pre-war non-belligerent Italy at (2, 0) adjacent to UK (2, 1) does not cut UK supply.
    world
        .move_ground_unit(&slug("italy_infantry_1"), sandbox_hex_id(2, 0), 4, false)
        .expect("move pre-war Italy to (2, 0)");
    // 2. Belligerent Germany at (1, 4) adjacent (S) to pre-war USA (1, 5) does not cut USA supply.
    spawn_land_unit(
        &mut world,
        "germany_prewar_neighbor",
        "infantry_div",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(1, 4),
        10_000,
        0,
    );
    recompute_supply(&mut world).expect("recompute non-belligerent ZOC immunity");
    assert_eq!(
        supply_at(&world, 2, 1),
        55,
        "non-belligerent Italy projects no hostile ZOC onto UK corridor"
    );
    assert_eq!(
        supply_at(&world, 1, 5),
        85,
        "pre-war USA corridor is immune to hostile ZOC from Germany"
    );

    // 3. Belligerent Germany across strait edge (2, 0) [S] <-> (2, 1) [N] does not cut UK corridor.
    let mut strait_world = uk_row_one_corridor_world(
        22,
        4,
        None,
        &[
            (
                HexCoord::new(2, 0),
                CanonicalHexOverride {
                    strait_edges: BTreeSet::from([HexDir::S]),
                    ..CanonicalHexOverride::default()
                },
            ),
            (
                HexCoord::new(2, 1),
                CanonicalHexOverride {
                    initial_owner: Some(major_nation("uk")),
                    strait_edges: BTreeSet::from([HexDir::N]),
                    ..CanonicalHexOverride::default()
                },
            ),
        ],
        false,
    );
    spawn_land_unit(
        &mut strait_world,
        "germany_across_strait",
        "infantry_div",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(2, 0),
        10_000,
        0,
    );
    recompute_supply(&mut strait_world).expect("recompute strait ZOC immunity");
    assert_eq!(
        supply_at(&strait_world, 2, 1),
        55,
        "strait edge prevents hostile ZOC cutoff onto (2, 1)"
    );
}
