//! Read-only borrowed chunk-view tests for `WorldState::dynamic_chunk` and
//! `StaticScenario::static_chunk_ref` (`INV-6`).

#[allow(dead_code)]
mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{fresh_world_state, hex_id_6x4, minimal_canonical_bundle, slug};
use scenario_schema::CanonicalHexOverride;
use sim_core::{
    ChunkId, DynamicChunkRef, GroundUnitLocation, GroundUnitState, HexCoord, HexId, HexRect,
    NationId, StaticChunkRef, TerrainType, VeterancyXp, WorldState,
};

/// Verifies `WorldState::dynamic_chunk` borrows exact chunk entity and command-link sets, reflects
/// subsequent mutations, and returns `None` for out-of-bounds `ChunkId`s (`INV-6`).
#[test]
fn world_state_dynamic_chunk_matches_viewport_query_and_rejects_out_of_bounds() {
    let mut world = fresh_world_state(42);
    let baseline_hash = world.compute_hash();
    let full_viewport = HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 5,
        max_y: 3,
    };
    let expected_query = world.query_viewport_chunks(full_viewport);

    let chunk_ref: DynamicChunkRef<'_> = world
        .dynamic_chunk(ChunkId(0))
        .expect("in-bounds chunk 0 must exist");
    assert_eq!(chunk_ref.ground_units, &expected_query.ground_units);
    assert_eq!(chunk_ref.task_forces, &expected_query.task_forces);
    assert_eq!(chunk_ref.air_wings, &expected_query.air_wings);
    assert_eq!(chunk_ref.port_ships, &expected_query.port_ships);
    assert_eq!(chunk_ref.field_hqs, &expected_query.field_hqs);
    assert_eq!(
        chunk_ref.fixed_attachments,
        &expected_query.fixed_attachments
    );
    assert_eq!(chunk_ref.command_links, &expected_query.command_links);
    assert!(world.dynamic_chunk(ChunkId(1)).is_none());
    assert!(world.dynamic_chunk(ChunkId(u32::MAX)).is_none());
    assert_eq!(
        world.compute_hash(),
        baseline_hash,
        "read-only dynamic_chunk must not affect WorldStateHash"
    );

    let spawned_unit_id = world.allocate_unit_id().expect("allocate dynamic unit id");
    world
        .spawn_ground_unit(
            spawned_unit_id.clone(),
            GroundUnitState {
                unit_type_id: slug("infantry_div"),
                owner_nation: NationId::Major { id: slug("uk") },
                command_node_id: slug("uk_hq_london"),
                location: GroundUnitLocation::LandHex {
                    hex: hex_id_6x4(0, 1),
                },
                strength_bps: 10_000,
                veterancy: VeterancyXp::ZERO,
                entrenchment: 0,
                movement_points_remaining: 3,
                has_acted: false,
                refit_tier: 0,
            },
        )
        .expect("spawn ground unit");
    let updated_chunk = world
        .dynamic_chunk(ChunkId(0))
        .expect("chunk 0 exists after mutation");
    assert!(updated_chunk.ground_units.contains(&spawned_unit_id));
}

/// Verifies `StaticScenario::static_chunk_ref` borrows exact weather zones, sea zones, and convoy
/// routes across single-chunk and multi-chunk maps and returns `None` out of bounds (`INV-6`).
#[test]
fn static_scenario_static_chunk_ref_matches_chunk_metadata_across_multi_chunk_map() {
    let single_chunk_world = fresh_world_state(7);
    let single_query = single_chunk_world.query_viewport_chunks(HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 5,
        max_y: 3,
    });
    let static_ref: StaticChunkRef<'_> = single_chunk_world
        .static_scenario()
        .static_chunk_ref(ChunkId(0))
        .expect("chunk 0 static ref must exist");
    assert_eq!(static_ref.weather_zones, &single_query.weather_zones);
    assert_eq!(static_ref.sea_zones, &single_query.sea_zones);
    assert_eq!(static_ref.convoy_routes, &single_query.convoy_routes);
    assert!(
        single_chunk_world
            .static_scenario()
            .static_chunk_ref(ChunkId(1))
            .is_none()
    );
    assert!(
        single_chunk_world
            .static_scenario()
            .static_chunk_ref(ChunkId(u32::MAX))
            .is_none()
    );

    let mut multi_chunk_bundle = minimal_canonical_bundle();
    multi_chunk_bundle.map.width = 20;
    multi_chunk_bundle.map.height = 20;
    let mut remapped_overrides = BTreeMap::new();
    for (old_hex_id, hex_override) in multi_chunk_bundle.map.hex_overrides {
        let column = (old_hex_id.0 % 6) as u16;
        let row = (old_hex_id.0 / 6) as u16;
        let new_hex_id = HexId(u32::from(row) * 20 + u32::from(column));
        remapped_overrides.insert(new_hex_id, hex_override);
    }
    remapped_overrides.insert(
        HexId(18 * 20 + 18),
        CanonicalHexOverride {
            terrain: Some(TerrainType::Ocean),
            sea_zone_id: Some(slug("sz_east")),
            ..CanonicalHexOverride::default()
        },
    );
    multi_chunk_bundle.map.hex_overrides = remapped_overrides;
    let mut remapped_deposits = BTreeMap::new();
    for (old_hex_id, deposit) in multi_chunk_bundle.economy.deposit_hexes {
        let column = (old_hex_id.0 % 6) as u16;
        let row = (old_hex_id.0 / 6) as u16;
        remapped_deposits.insert(HexId(u32::from(row) * 20 + u32::from(column)), deposit);
    }
    multi_chunk_bundle.economy.deposit_hexes = remapped_deposits;

    let mut multi_world =
        WorldState::from_scenario(multi_chunk_bundle, 99).expect("init 20x20 multi-chunk world");
    assert_eq!(multi_world.static_scenario().chunk_cols(), 2);
    assert_eq!(multi_world.static_scenario().chunk_rows(), 2);

    let south_east_static = multi_world
        .static_scenario()
        .static_chunk_ref(ChunkId(3))
        .expect("south-east chunk (1, 1) has ChunkId(3)");
    assert_eq!(
        south_east_static.sea_zones,
        &BTreeSet::from([slug("sz_east")])
    );
    assert!(
        south_east_static
            .convoy_routes
            .contains("atlantic_lend_lease")
    );

    let south_east_dynamic = multi_world
        .dynamic_chunk(ChunkId(3))
        .expect("south-east dynamic chunk 3 must exist");
    assert!(south_east_dynamic.ground_units.is_empty());

    let far_hex = multi_world
        .hex_id(HexCoord::new(18, 17))
        .expect("in-bounds land hex in chunk 3");
    let far_unit = multi_world.allocate_unit_id().expect("allocate unit id");
    multi_world
        .spawn_ground_unit(
            far_unit.clone(),
            GroundUnitState {
                unit_type_id: slug("infantry_div"),
                owner_nation: NationId::Major { id: slug("uk") },
                command_node_id: slug("uk_theater_west"),
                location: GroundUnitLocation::LandHex { hex: far_hex },
                strength_bps: 10_000,
                veterancy: VeterancyXp::ZERO,
                entrenchment: 0,
                movement_points_remaining: 3,
                has_acted: false,
                refit_tier: 0,
            },
        )
        .expect("spawn unit in chunk 3");
    assert!(
        multi_world
            .dynamic_chunk(ChunkId(3))
            .expect("chunk 3 exists")
            .ground_units
            .contains(&far_unit)
    );
    assert!(
        multi_world
            .static_scenario()
            .static_chunk_ref(ChunkId(4))
            .is_none()
    );
    assert!(multi_world.dynamic_chunk(ChunkId(4)).is_none());
}
