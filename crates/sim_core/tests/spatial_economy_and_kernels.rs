#![cfg(not(target_arch = "wasm32"))]

//! `16x16` spatial chunk viewport indexing, `StaticHex` compact layout and edge bitmasks, pure
//! `FowView`-safe spatial/ZOC/airfield/sea/tech kernels on `StaticScenario` (with `WorldState`
//! delegating parity), and fail-closed hex/economy/weather/event/reveal mutators (`INV-3`,
//! `INV-5`, `G-4`).

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::mem::size_of;

use common::{
    command_node_id, convoy_route_id, event_id, fresh_world_state, hex_id_6x4,
    large_grid_canonical_bundle, major_nation, major_power_id, material_id, material_map,
    minimal_canonical_bundle, minor_nation, sea_zone_id, side_id, tech_track_id, unit_id,
    unit_type_id, weather_zone_id,
};
use sim_core::{
    BPS_SCALE, CHUNK_SIZE, ChunkId, CommandLinkRef, CommandableEntityRef, HexCoord, HexDir, HexId,
    HexRect, PowerEconomyState, SimErrorCode, StaticHex, StaticScenario, TechTierModifiers,
    WeatherState, WorldState, hex_distance,
};

/// Verifies `StaticHex` is flat `Copy` with compact size and `has_river`/`has_strait` match
/// `HexDir::ALL` bit indices `0..6` (`INV-5`, `G-4`).
#[test]
fn static_hex_layout_is_compact_copy_with_pinned_edge_masks() {
    assert!(
        size_of::<StaticHex>() <= 24,
        "StaticHex must remain compact without heap allocations, got {} bytes",
        size_of::<StaticHex>()
    );

    let scenario = StaticScenario::from_bundle(minimal_canonical_bundle()).expect("load scenario");
    let washington_hex = *scenario
        .static_hex(hex_id_6x4(0, 0))
        .expect("washington static hex");
    assert_eq!(washington_hex.river_mask, 1 << 2);
    assert!(washington_hex.has_river(HexDir::SE));
    assert!(!washington_hex.has_river(HexDir::NW));
    assert!(!washington_hex.has_strait(HexDir::SE));

    let german_front_hex = *scenario
        .static_hex(hex_id_6x4(4, 1))
        .expect("german front static hex");
    assert_eq!(german_front_hex.strait_mask, 1 << 2);
    assert!(german_front_hex.has_strait(HexDir::SE));
    assert!(!german_front_hex.has_river(HexDir::SE));
}

/// Verifies `query_viewport_chunks` short-circuits inverted/off-map inclusive `HexRect`s, inspects
/// constant chunks as map area scales (`32x32` vs `64x64`), rasterizes spanning `FieldHq`
/// `command_links` across intermediate chunks, and unions `convoy_routes` (`INV-5`, `G-4`).
#[test]
fn viewport_chunk_queries_scale_constantly_and_index_spanning_links_and_convoys() {
    let state_32 =
        WorldState::from_scenario(large_grid_canonical_bundle(32, 32), 1).expect("init 32x32");
    let state_64 =
        WorldState::from_scenario(large_grid_canonical_bundle(64, 64), 1).expect("init 64x64");
    assert_eq!(CHUNK_SIZE, 16);
    assert_eq!(state_32.static_scenario().chunk_cols(), 2);
    assert_eq!(state_32.static_scenario().chunk_rows(), 2);
    assert_eq!(state_64.static_scenario().chunk_cols(), 4);
    assert_eq!(state_64.static_scenario().chunk_rows(), 4);

    // Inverted and wholly off-map rectangles short-circuit to empty results.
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

    // Fixed single-chunk viewport inspects exactly 1 chunk on both 32x32 and 64x64 maps.
    let top_left_viewport = HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 15,
        max_y: 15,
    };
    let query_32 = state_32.query_viewport_chunks(top_left_viewport);
    let query_64 = state_64.query_viewport_chunks(top_left_viewport);
    assert_eq!(query_32.chunk_ids, vec![ChunkId(0)]);
    assert_eq!(query_64.chunk_ids, vec![ChunkId(0)]);
    assert!(
        query_32
            .field_hqs
            .contains(&command_node_id("uk_hq_spanning"))
    );

    // Spanning command link from HQ at (1, 1) to unit at (20, 20) crosses chunk (1, 1) and must
    // appear in both endpoints' chunks.
    let expected_link = CommandLinkRef {
        hq_id: command_node_id("uk_hq_spanning"),
        subordinate: CommandableEntityRef::GroundUnit {
            id: unit_id("uk_far_unit"),
        },
    };
    assert!(query_32.command_links.contains(&expected_link));
    let far_chunk_query = state_32.query_viewport_chunks(HexRect {
        min_x: 16,
        min_y: 16,
        max_x: 31,
        max_y: 31,
    });
    assert!(
        far_chunk_query
            .ground_units
            .contains(&unit_id("uk_far_unit"))
    );
    assert!(far_chunk_query.command_links.contains(&expected_link));

    // Baseline 6x4 map viewport includes convoy route, sea zones, weather zones, and entities.
    let baseline = fresh_world_state(10);
    let full_query = baseline.query_viewport_chunks(HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 5,
        max_y: 3,
    });
    assert_eq!(full_query.chunk_ids, vec![ChunkId(0)]);
    assert!(
        full_query
            .convoy_routes
            .contains(&convoy_route_id("atlantic_lend_lease"))
    );
    assert!(full_query.sea_zones.contains(&sea_zone_id("sz_west")));
    assert!(full_query.sea_zones.contains(&sea_zone_id("sz_east")));
    assert!(
        full_query
            .weather_zones
            .contains(&weather_zone_id("temperate"))
    );
}

/// Verifies `hex_distance`, ZOC river-vs-strait rules, airfield range boundaries, sea-zone/port/
/// convoy queries, and tech stat resolution run standalone on `StaticScenario` and match
/// `WorldState` delegating wrappers (`INV-5`, `G-4`).
#[test]
fn pure_static_scenario_spatial_and_tech_kernels_match_golden_outputs_and_world_state() {
    // Golden odd-q hex distances (y = 0 North, odd x shifted south).
    let distance_cases = [
        (HexCoord::new(0, 0), HexCoord::new(0, 0), 0_u32),
        (HexCoord::new(0, 0), HexCoord::new(1, 0), 1),
        (HexCoord::new(1, 0), HexCoord::new(2, 1), 1),
        (HexCoord::new(0, 0), HexCoord::new(2, 0), 2),
        (HexCoord::new(0, 1), HexCoord::new(4, 1), 4),
        (HexCoord::new(1, 0), HexCoord::new(4, 2), 4),
    ];
    for (origin, target, expected_distance) in distance_cases {
        assert_eq!(hex_distance(origin, target), expected_distance);
        assert_eq!(hex_distance(target, origin), expected_distance);
    }

    let state = fresh_world_state(301);
    let scenario = state.static_scenario();

    // Sea zones, ports, and convoy routes.
    assert!(scenario.are_sea_zones_adjacent(&sea_zone_id("sz_west"), &sea_zone_id("sz_east")));
    assert!(!scenario.are_sea_zones_adjacent(&sea_zone_id("sz_west"), &sea_zone_id("sz_west")));
    assert_eq!(
        scenario
            .port_adjacent_sea_zones(hex_id_6x4(1, 0))
            .expect("usa port sea zones"),
        BTreeSet::from([sea_zone_id("sz_west")])
    );
    assert!(
        scenario
            .port_adjacent_sea_zones(hex_id_6x4(0, 1))
            .expect("inland non-port returns empty")
            .is_empty()
    );
    assert_eq!(
        scenario
            .convoy_route_sea_zones(&convoy_route_id("atlantic_lend_lease"))
            .expect("convoy path"),
        &[sea_zone_id("sz_west"), sea_zone_id("sz_east")]
    );

    // Pure ZOC: projects across river edge (0, 0) <-> (1, 0), blocked across strait (4, 1) <-> (5, 1),
    // and always false on sea hexes.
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
        state
            .is_in_enemy_zoc(hex_id_6x4(0, 1), &major_power_id("unknown_power"))
            .expect_err("unknown power rejected upfront")
            .code,
        SimErrorCode::UnknownEntity
    );

    // Airfield range: fighter_wing base range = 3 at tier 0, 3 + 2 = 5 at tier 1.
    // Distance from airfield (0, 1) to (3, 1) is 3 (in range at tier 0); to (4, 1) is 4 (only tier 1).
    assert!(
        scenario
            .is_hex_in_airfield_range(
                hex_id_6x4(0, 1),
                hex_id_6x4(3, 1),
                &unit_type_id("fighter_wing"),
                0,
            )
            .expect("exact range boundary at tier 0")
    );
    assert!(
        !scenario
            .is_hex_in_airfield_range(
                hex_id_6x4(0, 1),
                hex_id_6x4(4, 1),
                &unit_type_id("fighter_wing"),
                0,
            )
            .expect("distance 4 out of range at tier 0")
    );
    assert!(
        scenario
            .is_hex_in_airfield_range(
                hex_id_6x4(0, 1),
                hex_id_6x4(4, 1),
                &unit_type_id("fighter_wing"),
                1,
            )
            .expect("distance 4 in range at tier 1")
    );
    assert!(
        !scenario
            .is_hex_in_airfield_range(
                hex_id_6x4(1, 1),
                hex_id_6x4(1, 1),
                &unit_type_id("fighter_wing"),
                0,
            )
            .expect("hex without airfield returns false")
    );
    assert_eq!(
        state
            .is_hex_in_airfield_range(
                hex_id_6x4(0, 1),
                hex_id_6x4(1, 1),
                &major_power_id("unknown_power"),
                &unit_type_id("bomber_wing"),
            )
            .expect_err("unknown power rejected even when unit tech_track is None")
            .code,
        SimErrorCode::UnknownEntity
    );

    // Tech modifiers & effective stats for Germany (armor tier 1 unlocked) vs tier 0 & tier 2.
    assert_eq!(
        scenario
            .effective_tech_modifiers(&tech_track_id("armor"), 0)
            .expect("tier 0 returns zero modifiers"),
        TechTierModifiers {
            attack_bonus_bps: 0,
            defense_bonus_bps: 0,
            movement_bonus: 0,
            range_bonus: 0,
            sensor_bonus: 0,
            ic_efficiency_bps: 0,
        }
    );
    let ger_armor_stats = state
        .effective_ground_stats(&major_power_id("germany"), &unit_type_id("armor_div"))
        .expect("germany effective armor stats");
    assert_eq!(
        ger_armor_stats,
        scenario
            .effective_ground_stats(&unit_type_id("armor_div"), 1)
            .expect("static armor tier 1 stats")
    );
    // soft_attack 20 * 10500 / 10000 = 21; movement 4 + 1 = 5.
    assert_eq!(ger_armor_stats.soft_attack, 21);
    assert_eq!(ger_armor_stats.movement_points, 5);

    // Unit with tech_track == None rejects tier > 0 with OutOfBounds.
    assert_eq!(
        scenario
            .effective_ground_stats(&unit_type_id("infantry_div"), 1)
            .expect_err("no tech track rejects tier 1")
            .code,
        SimErrorCode::OutOfBounds
    );

    // IC efficiency sums cumulative tier_modifiers.ic_efficiency_bps across unlocked tracks.
    assert_eq!(
        state
            .effective_ic_efficiency_bps(&major_power_id("germany"))
            .expect("germany ic efficiency"),
        250
    );
    let combined_tiers = BTreeMap::from([
        (tech_track_id("armor"), 2_u8),
        (tech_track_id("naval_doctrine"), 1_u8),
    ]);
    assert_eq!(
        scenario
            .effective_ic_efficiency_bps(&combined_tiers)
            .expect("combined ic efficiency"),
        -100
    );
}

/// Verifies shared-field hex, economy, tech, weather, event, combat support, and transient reveal
/// mutators enforce all `from_checkpoint` preconditions and fail closed (`INV-3`, `INV-5`).
#[test]
fn hex_economy_weather_event_and_reveal_mutators_fail_closed() {
    let mut state = fresh_world_state(302);
    let initial_hash = state.compute_hash();

    // Sea hexes reject all land-only hex mutators with InvalidTerrain.
    let sea_hex = hex_id_6x4(2, 0);
    assert_eq!(
        state
            .set_hex_owner(sea_hex, Some(major_nation("uk")))
            .expect_err("sea owner rejected")
            .code,
        SimErrorCode::InvalidTerrain
    );
    assert_eq!(
        state
            .set_hex_factories(sea_hex, 1, 1)
            .expect_err("sea factories rejected")
            .code,
        SimErrorCode::InvalidTerrain
    );
    assert_eq!(
        state
            .set_hex_fort_level(sea_hex, 2)
            .expect_err("sea fort rejected")
            .code,
        SimErrorCode::InvalidTerrain
    );
    assert_eq!(
        state
            .set_hex_mine_developed(hex_id_6x4(1, 1), true)
            .expect_err("non-deposit hex cannot develop mine")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    // Clearing owner to None is rejected when factories, FieldHQs, or attachments occupy the hex.
    assert_eq!(
        state
            .set_hex_owner(hex_id_6x4(0, 1), None)
            .expect_err("hex with factories cannot become unowned")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        state
            .set_hex_owner(hex_id_6x4(1, 1), None)
            .expect_err("hex with FieldHq cannot become unowned")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        state
            .set_hex_owner(hex_id_6x4(4, 3), Some(minor_nation("poland")))
            .expect_err("unspawned minor cannot own hex")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(state.compute_hash(), initial_hash);

    // Valid hex mutations succeed.
    state
        .set_hex_owner(hex_id_6x4(4, 3), Some(major_nation("germany")))
        .expect("claim unowned land hex");
    state
        .set_hex_factories(hex_id_6x4(4, 3), 1, 2)
        .expect("build factories on owned land");
    state
        .set_hex_mine_developed(hex_id_6x4(5, 2), true)
        .expect("develop deposit mine");
    state
        .set_hex_supply_level(hex_id_6x4(1, 1), 8_000)
        .expect("set supply");
    state
        .set_hex_air_interdiction(hex_id_6x4(4, 1), 1_200)
        .expect("set air interdiction");

    // Economy, tech monotonicity, events, flags, and reveals.
    state
        .set_power_economy(
            &major_power_id("uk"),
            PowerEconomyState {
                materials: material_map(&[("steel", 40), ("raw_materials", 0)]),
                fuel: 150,
                manpower: 4_000,
                available_ic: 25,
                last_ic_headroom_bps: 2_500,
            },
        )
        .expect("valid power economy strips zero materials");
    assert!(
        !state.economy().stockpiles[&major_power_id("uk")]
            .materials
            .contains_key(&material_id("raw_materials"))
    );

    assert_eq!(
        state
            .advance_unlocked_tech_tier(&major_power_id("germany"), &tech_track_id("armor"), 1)
            .expect_err("non-increasing tech tier rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        state
            .advance_unlocked_tech_tier(&major_power_id("germany"), &tech_track_id("armor"), 3)
            .expect_err("tier above max_tier rejected")
            .code,
        SimErrorCode::OutOfBounds
    );
    state
        .advance_unlocked_tech_tier(&major_power_id("germany"), &tech_track_id("armor"), 2)
        .expect("advance armor tier to 2");
    assert_eq!(
        state
            .unlocked_tech_tier(&major_power_id("germany"), &tech_track_id("armor"))
            .expect("query unlocked tier"),
        2
    );

    // Events, pending decisions, decision flag key hygiene, and neutral reveal rejection.
    assert_eq!(
        state
            .set_decision_flag("bad\u{202E}flag", true)
            .expect_err("bidi flag key rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        state
            .mark_one_shot_event_fired(&event_id("ev_recurring"))
            .expect_err("non-one-shot event rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    state
        .mark_one_shot_event_fired(&event_id("ev_usa_entry"))
        .expect("mark one-shot event fired");
    assert_eq!(
        state
            .mark_one_shot_event_fired(&event_id("ev_usa_entry"))
            .expect_err("already-fired one-shot event rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );

    assert_eq!(
        state
            .set_pending_decision(event_id("ev_usa_entry"), major_power_id("uk"))
            .expect_err("wrong target_major_power rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    state
        .set_pending_decision(event_id("ev_usa_entry"), major_power_id("usa"))
        .expect("register pending decision");
    state
        .clear_pending_decision(&event_id("ev_usa_entry"))
        .expect("clear pending decision");

    assert_eq!(
        state
            .apply_transient_reveals(&side_id("neutral_poland"), &[hex_id_6x4(5, 2)])
            .expect_err("unspawned neutral side rejected")
            .code,
        SimErrorCode::InvalidStateTransition
    );
    assert_eq!(
        state
            .apply_transient_reveals(&side_id("allies"), &[HexId(999)])
            .expect_err("OOB hex rejected")
            .code,
        SimErrorCode::OutOfBounds
    );
    assert_eq!(
        state
            .set_convoy_interdiction_bps(&convoy_route_id("atlantic_lend_lease"), BPS_SCALE + 1)
            .expect_err("interdiction above BPS_SCALE rejected")
            .code,
        SimErrorCode::OutOfBounds
    );
    state
        .set_weather_zone_state(&weather_zone_id("temperate"), WeatherState::SnowBlizzard)
        .expect("update weather state");
    state
        .verify_cinv6()
        .expect("CINV-6 holds after shared-field updates");
}
