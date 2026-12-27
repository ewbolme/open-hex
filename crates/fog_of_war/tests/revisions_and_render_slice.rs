//! Lazy per-side `FowTracker` allocation, `ScenarioBundleHash` binding, revision privacy and
//! per-chunk `chunk_revision` isolation, `RenderSliceChunk` tile and entity population,
//! `FowSession` cache invalidation across mutators, `command_links` own-active gating and sorting,
//! `convoy_routes` filtering, and `Serialize`-only enforcement (`INV-2`, `INV-4`).

mod common;

use std::collections::BTreeSet;

use common::{
    AllowAllValidator, baseline_bundle, baseline_world, hex_id, hex_id_for, major_nation,
    minor_nation, multi_chunk_world, slug,
};
use fog_of_war::{
    DomainActionValidator, FowError, FowErrorCode, FowSession, FowTracker, HexVisibility,
    RenderSlice, ValidationError, ValidationView, apply_recon_sweep,
};
use sim_core::{
    ActiveAirDirective, ActiveAirDirectiveKind, ActiveConvoyMissionKind, CommandableEntityRef,
    ConvoyMissionAssignment, FixedAttachmentState, GroundAction, GroundUnitLocation,
    GroundUnitState, HexCoord, HexId, HexRect, PlayableSide, SideId, StaticScenario, TerrainType,
    TurnAction, VeterancyXp, WeatherState, WorldState,
};

/// Closure-backed validator checking live `ValidationView` state immediately after mutators.
struct ViewCheckValidator<F: Fn(&ValidationView<'_>)>(F);

impl<F: Fn(&ValidationView<'_>)> DomainActionValidator for ViewCheckValidator<F> {
    fn validate(
        &self,
        view: &ValidationView<'_>,
        _scenario: &StaticScenario,
        _action: &TurnAction,
    ) -> Result<(), ValidationError> {
        (self.0)(view);
        Ok(())
    }
}

/// Verifies `FowTracker` rejects mismatched `ScenarioBundleHash` with `ScenarioMismatch` and
/// allocates neutral sides lazily only when explicitly queried (`INV-4`).
#[test]
fn fow_tracker_enforces_bundle_hash_and_lazy_neutral_allocation() {
    let world = baseline_world(301);
    let mut different_bundle = baseline_bundle();
    different_bundle.meta.scenario_id = "other_scenario_slug".to_owned();
    let other_world =
        WorldState::from_scenario(different_bundle, 301).expect("build distinct scenario");

    let mut tracker = FowTracker::new(world.static_scenario().bundle_hash());
    assert_eq!(tracker.allocated_side_count(), 0);
    assert_eq!(tracker.side_state_revision(&slug("allies")), None);

    let mismatch_error = tracker
        .sync_side(&other_world, &slug("allies"))
        .expect_err("mismatched ScenarioBundleHash must fail closed");
    assert_eq!(mismatch_error.code, FowErrorCode::ScenarioMismatch);
    assert_eq!(tracker.allocated_side_count(), 0);

    assert_eq!(
        tracker
            .sync_side(&world, &slug("allies"))
            .expect("sync allies"),
        1
    );
    assert_eq!(tracker.allocated_side_count(), 1);
    assert_eq!(tracker.side_state_revision(&slug("allies")), Some(1));
    assert_eq!(tracker.side_state_revision(&slug("neutral_norway")), None);

    assert_eq!(
        tracker.sync_side(&world, &slug("axis")).expect("sync axis"),
        1
    );
    assert_eq!(tracker.allocated_side_count(), 2);

    assert_eq!(
        tracker
            .sync_side(&world, &slug("neutral_norway"))
            .expect("sync neutral_norway"),
        1
    );
    assert_eq!(tracker.allocated_side_count(), 3);
}

/// Verifies revision privacy and per-chunk `chunk_revision` isolation across a multi-chunk `34x20`
/// map: unspotted non-border enemy moves/economy cause zero bumps, public border capture bumps only
/// the affected chunk, economy-only own action bumps `state_revision` without bumping chunks, and
/// `WeatherState` changes bump strictly intersecting chunks (`INV-2 / G-2`, `INV-4 / G-4`).
#[test]
fn revisions_isolate_unspotted_enemy_activity_economy_headers_borders_and_weather_chunks() {
    let mut world = multi_chunk_world(302);
    let allies: SideId = slug("allies");
    let full_viewport = HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 33,
        max_y: 19,
    };

    let mut tracker = FowTracker::new(world.static_scenario().bundle_hash());
    let initial_slice = tracker
        .project_render_slice(&world, &allies, full_viewport)
        .expect("initial multi-chunk render slice");
    assert_eq!(initial_slice.state_revision(), 1);
    assert_eq!(initial_slice.chunks().len(), 6);
    for chunk in initial_slice.chunks() {
        assert_eq!(chunk.chunk_revision, 1);
    }

    // 1. Unspotted enemy move in chunk 2 + enemy economy change -> zero bumps.
    world
        .move_ground_unit(&slug("germany_reserve_1"), hex_id_for(34, 33, 2), 2, true)
        .expect("unspotted enemy move inside chunk 2");
    let mut axis_economy = world.economy().stockpiles["germany"].clone();
    axis_economy.fuel = 123;
    world
        .set_power_economy(&slug("germany"), axis_economy)
        .expect("unspotted enemy economy mutation");

    let after_hidden_enemy = tracker
        .project_render_slice(&world, &allies, full_viewport)
        .expect("slice after hidden enemy activity");
    assert_eq!(after_hidden_enemy.state_revision(), 1);
    assert!(
        after_hidden_enemy
            .chunks()
            .iter()
            .all(|chunk| chunk.chunk_revision == 1)
    );

    // 2. Public border ownership change on unseen hex (33, 3) in chunk 2 (Germany -> neutral Norway,
    // remaining Unseen to Allies) -> bumps ONLY chunk 2.
    world
        .set_hex_owner(hex_id_for(34, 33, 3), Some(minor_nation("norway")))
        .expect("public border change on unseen hex in chunk 2");
    let after_border = tracker
        .project_render_slice(&world, &allies, full_viewport)
        .expect("slice after public border change");
    assert_eq!(after_border.state_revision(), 2);
    for chunk in after_border.chunks() {
        let expected_revision = if chunk.chunk_id == 2 { 2 } else { 1 };
        assert_eq!(chunk.chunk_revision, expected_revision);
    }
    let unseen_border_tile = after_border.chunks()[2]
        .hexes
        .iter()
        .find(|tile| tile.hex_id == hex_id_for(34, 33, 3))
        .expect("hex (33, 3) present in chunk 2");
    assert_eq!(unseen_border_tile.visibility, HexVisibility::Unseen);
    assert_eq!(unseen_border_tile.owner, Some(minor_nation("norway")));

    // 3. Own-side economy-only change -> advances state_revision to 3 while chunks stay cached.
    let mut uk_economy = world.economy().stockpiles["uk"].clone();
    uk_economy.available_ic = 77;
    world
        .set_power_economy(&slug("uk"), uk_economy)
        .expect("own economy change");
    let after_economy = tracker
        .project_render_slice(&world, &allies, full_viewport)
        .expect("slice after own economy change");
    assert_eq!(after_economy.state_revision(), 3);
    for chunk in after_economy.chunks() {
        let expected_revision = if chunk.chunk_id == 2 { 2 } else { 1 };
        assert_eq!(chunk.chunk_revision, expected_revision);
    }

    // 4. WeatherState change in `arctic` (intersects strictly chunk 5) -> bumps ONLY chunk 5.
    world
        .set_weather_zone_state(&slug("arctic"), WeatherState::SnowBlizzard)
        .expect("change arctic weather in chunk 5");
    let after_weather = tracker
        .project_render_slice(&world, &allies, full_viewport)
        .expect("slice after arctic weather change");
    assert_eq!(after_weather.state_revision(), 4);
    for chunk in after_weather.chunks() {
        let expected_revision = match chunk.chunk_id {
            2 => 2,
            5 => 4,
            _ => 1,
        };
        assert_eq!(chunk.chunk_revision, expected_revision);
    }
}

/// Verifies mutating stripped metadata fields on spotted enemy units and hexes (`supply_level`,
/// `has_acted`, `movement_points_remaining`, `veterancy`, `refit_tier`, `command_node_id`,
/// `embarked_ground_units`, `convoy_mission`, `directive`) never advances viewing-side
/// `state_revision` or `chunk_revision` (`INV-2 / G-2`).
#[test]
fn revisions_stay_invariant_when_mutating_stripped_fields_on_spotted_enemy_entities_and_hexes() {
    let mut world = baseline_world(305);
    let allies: SideId = slug("allies");
    let full_viewport = HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 7,
        max_y: 4,
    };

    apply_recon_sweep(
        &mut world,
        &allies,
        &[hex_id(4, 0), hex_id(4, 1), hex_id(7, 0)],
    )
    .expect("spot Germany ground, port ship, task force, and air wing");
    let mut tracker = FowTracker::new(world.static_scenario().bundle_hash());
    let baseline_slice = tracker
        .project_render_slice(&world, &allies, full_viewport)
        .expect("baseline Allies RenderSlice");
    let baseline_state_revision = baseline_slice.state_revision();
    let baseline_chunk_revision = baseline_slice.chunks()[0].chunk_revision;

    // Mutate stripped fields across spotted enemy hex, ground unit, port ship, task force, and air wing.
    world
        .set_hex_supply_level(hex_id(4, 1), 44)
        .expect("mutate spotted enemy supply_level");
    world
        .advance_unlocked_tech_tier(&slug("germany"), &slug("armor"), 2)
        .expect("unlock enemy armor tier 2");
    world
        .advance_unlocked_tech_tier(&slug("germany"), &slug("naval_doctrine"), 1)
        .expect("unlock enemy naval tier 1");
    world
        .set_ground_unit_mp_and_acted(&slug("germany_armor_1"), 1, true)
        .expect("mutate spotted enemy MP/has_acted");
    world
        .set_ground_unit_strength_and_xp(
            &slug("germany_armor_1"),
            10_000,
            VeterancyXp::new(5_000).expect("valid xp"),
            Some(2),
            Some(true),
        )
        .expect("mutate spotted enemy veterancy/refit_tier");
    world
        .reassign_command(
            CommandableEntityRef::GroundUnit {
                id: slug("germany_armor_1"),
            },
            slug("germany_theater_west"),
        )
        .expect("mutate spotted enemy command_node_id");
    world
        .set_port_ship_hp_and_xp(
            &slug("germany_port_ship_1"),
            10_000,
            VeterancyXp::new(500).expect("valid xp"),
            Some(1),
        )
        .expect("mutate spotted port ship veterancy/refit_tier");
    world
        .embark_ground_unit(&slug("germany_reserve_1"), &slug("germany_task_force_1"))
        .expect("embark unseen German unit onto spotted task force");
    world
        .set_task_force_convoy_mission(
            &slug("germany_task_force_1"),
            Some(ConvoyMissionAssignment {
                route_id: slug("atlantic_lend_lease"),
                mission: ActiveConvoyMissionKind::Raid,
            }),
        )
        .expect("mutate spotted task force convoy_mission");
    world
        .set_task_force_mp_and_acted(&slug("germany_task_force_1"), 1, true)
        .expect("mutate spotted task force MP/has_acted");
    world
        .set_air_wing_directive(
            &slug("germany_air_wing_1"),
            Some(ActiveAirDirective {
                directive: ActiveAirDirectiveKind::AirSuperiority,
                target_hex: hex_id(7, 0),
                radius_hexes: 1,
            }),
            true,
        )
        .expect("mutate spotted air wing directive/has_acted");
    world
        .set_air_wing_strength_and_xp(
            &slug("germany_air_wing_1"),
            10_000,
            VeterancyXp::new(1_000).expect("valid xp"),
            None,
            Some(true),
        )
        .expect("mutate spotted air wing veterancy");

    let after_slice = tracker
        .project_render_slice(&world, &allies, full_viewport)
        .expect("post-mutation Allies RenderSlice");
    assert_eq!(
        after_slice.state_revision(),
        baseline_state_revision,
        "mutating stripped enemy fields must not advance state_revision"
    );
    assert_eq!(
        after_slice.chunks()[0].chunk_revision,
        baseline_chunk_revision,
        "mutating stripped enemy fields must not advance chunk_revision"
    );

    // Positive control: mutating an allowlisted spotted field (`strength_bps`) advances both revisions.
    world
        .set_ground_unit_strength_and_xp(
            &slug("germany_armor_1"),
            8_500,
            VeterancyXp::new(5_000).expect("valid xp"),
            None,
            None,
        )
        .expect("mutate spotted strength_bps on germany_armor_1");
    let after_visible_change = tracker
        .project_render_slice(&world, &allies, full_viewport)
        .expect("RenderSlice after visible spotted mutation");
    assert_eq!(
        after_visible_change.state_revision(),
        baseline_state_revision + 1,
        "mutating a visible spotted field must advance state_revision"
    );
    assert_eq!(
        after_visible_change.chunks()[0].chunk_revision,
        baseline_chunk_revision + 1,
        "mutating a visible spotted field must advance chunk_revision"
    );
}

/// Verifies multi-chunk sub-viewport `FowSession::render_slice` in both live and `Stage2Strategic`
/// modes restricts returned chunks, weather zones, convoy routes, and command links strictly to
/// chunks intersecting the viewport (`INV-4`).
#[test]
fn render_slice_multi_chunk_sub_viewport_filters_chunks_and_overlays_live_and_stage2() {
    let mut session = FowSession::new(multi_chunk_world(307));
    let allies: SideId = slug("allies");
    let chunk5_viewport = HexRect {
        min_x: 32,
        min_y: 18,
        max_x: 33,
        max_y: 19,
    };
    let chunk0_viewport = HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 15,
        max_y: 15,
    };
    // Note: in `multi_chunk_world`, chunk 5 spans rows 16..=19 with rows 18..=19 in `arctic` and
    // rows 16..=17 inheriting default `temperate`, so `ViewportChunkQuery` for chunk 5 contains
    // `arctic` (and excludes `continental`), while chunk 0 excludes `arctic`.
    let expected_chunk5_zones = session
        .world()
        .query_viewport_chunks(chunk5_viewport)
        .weather_zones;
    let expected_chunk0_zones = session
        .world()
        .query_viewport_chunks(chunk0_viewport)
        .weather_zones;

    let assert_sub_viewports = |current_session: &FowSession, phase_label: &str| {
        let chunk5_slice = current_session
            .render_slice(&allies, chunk5_viewport)
            .unwrap_or_else(|error| panic!("{phase_label}: chunk 5 render_slice failed: {error}"));
        assert_eq!(chunk5_slice.chunks().len(), 1, "{phase_label}: chunk 5 len");
        let chunk5 = &chunk5_slice.chunks()[0];
        assert_eq!(chunk5.chunk_id, 5, "{phase_label}: chunk_id");
        assert_eq!(chunk5.chunk_x, 2, "{phase_label}: chunk_x");
        assert_eq!(chunk5.chunk_y, 1, "{phase_label}: chunk_y");
        assert_eq!(chunk5.hexes.len(), 8, "{phase_label}: chunk 5 2x4 hexes");
        let actual_chunk5_zones: BTreeSet<_> =
            chunk5_slice.weather_zones().keys().cloned().collect();
        assert_eq!(
            actual_chunk5_zones, expected_chunk5_zones,
            "{phase_label}: chunk 5 weather_zones must match ViewportChunkQuery"
        );
        assert!(
            chunk5_slice.weather_zones().contains_key("arctic"),
            "{phase_label}: chunk 5 must include arctic"
        );
        assert!(
            !chunk5_slice.weather_zones().contains_key("continental"),
            "{phase_label}: chunk 5 must exclude continental"
        );
        assert!(
            chunk5_slice.convoy_routes().is_empty(),
            "{phase_label}: chunk 5 must have empty convoy_routes"
        );
        assert!(
            chunk5_slice.command_links().is_empty(),
            "{phase_label}: chunk 5 must have empty command_links"
        );

        let chunk0_slice = current_session
            .render_slice(&allies, chunk0_viewport)
            .unwrap_or_else(|error| panic!("{phase_label}: chunk 0 render_slice failed: {error}"));
        assert_eq!(chunk0_slice.chunks().len(), 1, "{phase_label}: chunk 0 len");
        let chunk0 = &chunk0_slice.chunks()[0];
        assert_eq!(chunk0.chunk_id, 0, "{phase_label}: chunk 0 id");
        assert_eq!(chunk0.chunk_x, 0, "{phase_label}: chunk 0 x");
        assert_eq!(chunk0.chunk_y, 0, "{phase_label}: chunk 0 y");
        let actual_chunk0_zones: BTreeSet<_> =
            chunk0_slice.weather_zones().keys().cloned().collect();
        assert_eq!(
            actual_chunk0_zones, expected_chunk0_zones,
            "{phase_label}: chunk 0 weather_zones must match ViewportChunkQuery"
        );
        assert!(
            !chunk0_slice.weather_zones().contains_key("arctic"),
            "{phase_label}: chunk 0 must exclude arctic"
        );
        assert!(
            chunk0_slice
                .convoy_routes()
                .contains_key("atlantic_lend_lease"),
            "{phase_label}: chunk 0 must include intersecting convoy route"
        );
        assert!(
            !chunk0_slice.command_links().is_empty(),
            "{phase_label}: chunk 0 must include intersecting command links"
        );
    };

    assert_sub_viewports(&session, "live_turn_start");
    session.begin_stage2().expect("enter Stage 2 on 34x20 map");
    assert_sub_viewports(&session, "stage2_frozen");
}

/// Verifies `RenderSliceChunk` populates row-major tiles (static fields, visibility, public owner,
/// own-active `supply_level`, spotted vs unseen dynamic fields), all 6 `detailed_*` and 6
/// `spotted_*` sorted vectors, and excludes embarked ground units from `detailed_ground_units` and
/// `command_links` (`INV-2`, `INV-4`).
#[test]
fn render_slice_chunk_populates_tiles_all_entity_vectors_sorting_and_embarked_exclusion() {
    let mut world = baseline_world(306);
    let allies: SideId = slug("allies");
    let full_viewport = HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 7,
        max_y: 4,
    };

    world
        .add_fixed_attachment(FixedAttachmentState {
            id: slug("uk_aa_london"),
            owner_power: slug("uk"),
            hex: hex_id(1, 1),
            fort_bonus: 1,
            aa_rating: 3,
            coastal_battery: 0,
        })
        .expect("add UK fixed attachment");
    let uk_task_force_id = world
        .allocate_task_force_id()
        .expect("allocate uk task force");
    world
        .assemble_task_force(
            uk_task_force_id.clone(),
            major_nation("uk"),
            slug("uk_theater_west"),
            hex_id(2, 2),
            &[slug("uk_transport_1")],
        )
        .expect("assemble UK transport task force");
    let embarked_unit_id = world.allocate_unit_id().expect("allocate embarked unit");
    world
        .spawn_ground_unit(
            embarked_unit_id.clone(),
            GroundUnitState {
                unit_type_id: slug("infantry_div"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_hq_london"),
                location: GroundUnitLocation::LandHex { hex: hex_id(0, 3) },
                strength_bps: 10_000,
                veterancy: VeterancyXp::ZERO,
                entrenchment: 0,
                movement_points_remaining: 3,
                has_acted: false,
                refit_tier: 0,
            },
        )
        .expect("spawn UK unit under uk_hq_london");
    world
        .embark_ground_unit(&embarked_unit_id, &uk_task_force_id)
        .expect("embark UK unit");

    world
        .set_hex_supply_level(hex_id(1, 1), 88)
        .expect("set UK supply");
    world
        .set_hex_infra_damage(hex_id(1, 1), 3)
        .expect("set UK infra");
    world
        .set_hex_supply_level(hex_id(4, 1), 77)
        .expect("set spotted Germany supply");
    world
        .set_hex_infra_damage(hex_id(4, 1), 14)
        .expect("set spotted Germany infra");
    world
        .set_hex_supply_level(hex_id(6, 1), 66)
        .expect("set unseen Germany supply");
    world
        .set_hex_infra_damage(hex_id(6, 1), 22)
        .expect("set unseen Germany infra");
    apply_recon_sweep(
        &mut world,
        &allies,
        &[hex_id(4, 0), hex_id(4, 1), hex_id(7, 0)],
    )
    .expect("reveal Axis front and Berlin");

    let session = FowSession::new(world);
    let slice = session
        .render_slice(&allies, full_viewport)
        .expect("project Allies RenderSlice");
    let chunk = &slice.chunks()[0];

    // Row-major hex tile coverage and allowlist fields.
    assert_eq!(chunk.hexes.len(), 40);
    for (index, tile) in chunk.hexes.iter().enumerate() {
        assert_eq!(tile.hex_id, HexId(index as u32));
    }
    let london_tile = &chunk.hexes[hex_id(0, 1).0 as usize];
    assert_eq!(london_tile.terrain, TerrainType::Urban);
    assert_eq!(london_tile.city_name.as_deref(), Some("London"));
    assert_eq!(london_tile.victory_points, 10);
    assert_eq!(london_tile.airfield_level, 2);
    assert_eq!(london_tile.weather_zone_id, slug("temperate"));
    assert_eq!(london_tile.sea_zone_id, None);
    assert!(!london_tile.has_deposit);
    assert!(chunk.hexes[hex_id(0, 2).0 as usize].has_deposit);
    assert_eq!(
        chunk.hexes[hex_id(2, 0).0 as usize].sea_zone_id,
        Some(slug("sz_west"))
    );

    let uk_tile = &chunk.hexes[hex_id(1, 1).0 as usize];
    assert_eq!(uk_tile.visibility, HexVisibility::Persistent);
    assert_eq!(uk_tile.owner, Some(major_nation("uk")));
    assert_eq!(uk_tile.supply_level, Some(88));
    assert_eq!(uk_tile.infra_damage, Some(3));

    let spotted_enemy_tile = &chunk.hexes[hex_id(4, 1).0 as usize];
    assert_eq!(spotted_enemy_tile.visibility, HexVisibility::Transient);
    assert_eq!(spotted_enemy_tile.owner, Some(major_nation("germany")));
    assert_eq!(spotted_enemy_tile.supply_level, None);
    assert_eq!(spotted_enemy_tile.infra_damage, Some(14));

    let unseen_enemy_tile = &chunk.hexes[hex_id(6, 1).0 as usize];
    assert_eq!(unseen_enemy_tile.visibility, HexVisibility::Unseen);
    assert_eq!(unseen_enemy_tile.owner, Some(major_nation("germany")));
    assert_eq!(unseen_enemy_tile.supply_level, None);
    assert_eq!(unseen_enemy_tile.infra_damage, None);
    assert_eq!(unseen_enemy_tile.fort_level, None);

    // All 6 detailed_* vectors populated, sorted ascending by ID, and excluding embarked ground units.
    assert!(!chunk.detailed_ground_units.is_empty());
    assert!(!chunk.detailed_port_ships.is_empty());
    assert!(!chunk.detailed_task_forces.is_empty());
    assert!(!chunk.detailed_air_wings.is_empty());
    assert!(!chunk.detailed_field_hqs.is_empty());
    assert!(!chunk.detailed_fixed_attachments.is_empty());
    assert!(
        !chunk
            .detailed_ground_units
            .iter()
            .any(|unit| unit.unit_id == embarked_unit_id),
        "embarked ground unit must be excluded from RenderSliceChunk::detailed_ground_units"
    );
    assert!(
        !slice.command_links().iter().any(|link| link.subordinate
            == CommandableEntityRef::GroundUnit {
                id: embarked_unit_id.clone(),
            }),
        "embarked ground unit must be excluded from RenderSlice::command_links"
    );
    assert!(
        chunk
            .detailed_ground_units
            .windows(2)
            .all(|pair| pair[0].unit_id < pair[1].unit_id)
    );
    assert!(
        chunk
            .detailed_port_ships
            .windows(2)
            .all(|pair| pair[0].ship_id < pair[1].ship_id)
    );

    // All 6 spotted_* vectors populated (including spotted_air_wings) and sorted ascending by ID.
    assert!(
        chunk
            .spotted_ground_units
            .iter()
            .any(|unit| unit.unit_id == slug("germany_armor_1"))
    );
    assert!(
        chunk
            .spotted_port_ships
            .iter()
            .any(|ship| ship.ship_id == slug("germany_port_ship_1"))
    );
    assert!(
        chunk
            .spotted_task_forces
            .iter()
            .any(|task_force| task_force.task_force_id == slug("germany_task_force_1"))
    );
    assert!(
        chunk
            .spotted_air_wings
            .iter()
            .any(|air_wing| air_wing.air_wing_id == slug("germany_air_wing_1"))
    );
    assert!(
        chunk
            .spotted_field_hqs
            .iter()
            .any(|field_hq| field_hq.command_node_id == slug("germany_hq_front"))
    );
    assert_eq!(chunk.spotted_fixed_attachments.len(), 2);
    assert!(
        chunk
            .spotted_fixed_attachments
            .windows(2)
            .all(|pair| pair[0].id < pair[1].id)
    );
}

/// Verifies `FowSession` viewport clamping (partial/inverted/off-map), `RenderSlice` accessors,
/// `command_links` own-active gating & sorting, `convoy_routes` filtering, and `Serialize`-only
/// JSON contract (`INV-2`, `INV-4`).
#[test]
fn render_slice_clamps_viewports_gates_links_and_convoys_and_serializes_cleanly() {
    let mut world = baseline_world(303);
    let allies: SideId = slug("allies");
    let axis: SideId = slug("axis");

    world
        .reassign_command(
            CommandableEntityRef::GroundUnit {
                id: slug("canada_infantry_1"),
            },
            slug("uk_hq_london"),
        )
        .expect("attach canada_infantry_1 to uk_hq_london");

    let session = FowSession::new(world);
    let full_viewport = HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 7,
        max_y: 4,
    };

    let allies_slice: RenderSlice = session
        .render_slice(&allies, full_viewport)
        .expect("allies render_slice");
    assert_eq!(allies_slice.viewing_side(), Some(&allies));
    assert!(!allies_slice.is_observer());
    assert_eq!(allies_slice.turn(), 1);
    assert_eq!(allies_slice.active_side(), PlayableSide::Allies);
    assert_eq!(allies_slice.active_power(), &slug("uk"));
    assert_eq!(allies_slice.victor(), None);
    assert_eq!(allies_slice.state_revision(), 1);
    assert_eq!(allies_slice.viewport(), full_viewport);
    assert_eq!(allies_slice.chunks().len(), 1);
    assert!(allies_slice.weather_zones().contains_key("temperate"));

    assert!(
        allies_slice
            .convoy_routes()
            .contains_key("atlantic_lend_lease")
    );
    let axis_slice = session
        .render_slice(&axis, full_viewport)
        .expect("axis render_slice");
    assert!(axis_slice.convoy_routes().is_empty());

    assert_eq!(allies_slice.command_links().len(), 2);
    assert!(
        allies_slice
            .command_links()
            .iter()
            .all(|link| link.hq_id == slug("uk_hq_london"))
    );
    assert!(allies_slice.command_links().windows(2).all(|pair| (
        &pair[0].hq_id,
        &pair[0].subordinate
    ) < (
        &pair[1].hq_id,
        &pair[1].subordinate
    )));

    let viewport_cases: &[(&str, HexRect, usize)] = &[
        (
            "partially_off_map_clamps_to_valid_chunk",
            HexRect {
                min_x: 2,
                min_y: 1,
                max_x: 99,
                max_y: 99,
            },
            1,
        ),
        (
            "completely_off_map_returns_empty_chunks",
            HexRect {
                min_x: 50,
                min_y: 50,
                max_x: 60,
                max_y: 60,
            },
            0,
        ),
        (
            "inverted_x_returns_empty_chunks",
            HexRect {
                min_x: 5,
                min_y: 0,
                max_x: 2,
                max_y: 3,
            },
            0,
        ),
        (
            "inverted_y_returns_empty_chunks",
            HexRect {
                min_x: 0,
                min_y: 4,
                max_x: 3,
                max_y: 1,
            },
            0,
        ),
    ];
    for &(label, rect, expected_chunks) in viewport_cases {
        let sliced = session
            .render_slice(&allies, rect)
            .unwrap_or_else(|error| panic!("viewport `{label}` must clamp without error: {error}"));
        assert_eq!(sliced.chunks().len(), expected_chunks, "{label}");
        assert_eq!(sliced.state_revision(), 1, "{label}");
    }

    let serialized = serde_json::to_value(&allies_slice).expect("serialize RenderSlice");
    assert_eq!(serialized["viewing_side"], serde_json::json!("allies"));
    assert_eq!(serialized["is_observer"], serde_json::json!(false));
    assert_eq!(serialized["state_revision"], serde_json::json!(1));
}

/// Verifies `FowSession::world_epoch()` advances strictly on committed mutations and every mutator
/// invalidates BOTH lazy `active_fow_view()` and cached `validate_action` visibility (`INV-3`, `INV-4`).
#[test]
fn fow_session_mutators_advance_world_epoch_and_invalidate_cached_views() {
    assert_eq!(
        serde_json::to_value(FowErrorCode::IntegerOverflow).expect("ser IntegerOverflow"),
        serde_json::json!("INTEGER_OVERFLOW")
    );

    let world = baseline_world(304);
    let expected_bundle_hash = world.static_scenario().bundle_hash();
    let mut session = FowSession::new(world);
    let allies: SideId = slug("allies");
    let entrench_action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };
    assert_eq!(session.world().turn_meta().turn, 1);
    assert_eq!(
        session.static_scenario().bundle_hash(),
        expected_bundle_hash
    );
    assert!(session.role_topology().major_powers.contains_key("uk"));
    assert_eq!(session.turn(), 1);
    assert_eq!(session.active_side(), PlayableSide::Allies);
    assert_eq!(session.active_side_id(), &allies);
    assert_eq!(session.active_power(), &slug("uk"));
    assert_eq!(session.world_epoch(), 0);

    // Prime BOTH caches before any mutation.
    let initial_fow = session.active_fow_view().expect("initial active_fow_view");
    assert_eq!(initial_fow.state_revision, 1);
    assert!(!initial_fow.is_hex_visible(hex_id(4, 1)));
    session
        .validate_action(
            &ViewCheckValidator(|view| assert!(!view.is_hex_visible(hex_id(4, 1)))),
            &entrench_action,
        )
        .expect("prime validate_action");

    // Rejected OOB recon sweep leaves world_epoch and caches unchanged.
    assert_eq!(
        session
            .apply_recon_sweep(&allies, &[HexId(9_999)])
            .expect_err("OOB sweep fails")
            .code,
        FowErrorCode::OutOfBounds
    );
    assert_eq!(session.world_epoch(), 0);

    // 1. apply_recon_sweep invalidates both caches.
    session
        .apply_recon_sweep(&allies, &[hex_id(4, 1)])
        .expect("recon sweep");
    assert_eq!(session.world_epoch(), 1);
    let after_sweep = session.active_fow_view().expect("after sweep");
    assert_eq!(after_sweep.state_revision, 2);
    assert!(after_sweep.is_hex_visible(hex_id(4, 1)));
    session
        .validate_action(
            &ViewCheckValidator(|view| assert!(view.is_hex_visible(hex_id(4, 1)))),
            &entrench_action,
        )
        .expect("validate_action after sweep");

    // 2. apply_recon_sweep_radius invalidates both caches.
    session
        .apply_recon_sweep_radius(&allies, hex_id(7, 4), 1)
        .expect("radius sweep");
    assert_eq!(session.world_epoch(), 2);
    let after_radius = session.active_fow_view().expect("after radius");
    assert_eq!(after_radius.state_revision, 3);
    assert!(after_radius.is_hex_visible(hex_id(7, 4)));
    session
        .validate_action(
            &ViewCheckValidator(|view| assert!(view.is_hex_visible(hex_id(7, 4)))),
            &entrench_action,
        )
        .expect("validate_action after radius");

    // 3. clear_side_transient_reveals invalidates both caches.
    session
        .clear_side_transient_reveals(&allies)
        .expect("clear reveals");
    assert_eq!(session.world_epoch(), 3);
    let after_clear = session.active_fow_view().expect("after clear");
    assert_eq!(after_clear.state_revision, 4);
    assert!(!after_clear.is_hex_visible(hex_id(4, 1)));
    session
        .validate_action(
            &ViewCheckValidator(|view| assert!(!view.is_hex_visible(hex_id(4, 1)))),
            &entrench_action,
        )
        .expect("validate_action after clear");

    // 4. mutate_world invalidates both caches.
    session
        .mutate_world(|world| {
            world
                .set_hex_owner(hex_id(6, 4), Some(major_nation("uk")))
                .map_err(|_| FowError {
                    code: FowErrorCode::SimCoreError,
                    message: "owner update failed",
                })?;
            Ok(((), Vec::new(), Vec::new()))
        })
        .expect("mutate_world");
    assert_eq!(session.world_epoch(), 4);
    let after_mutate = session.active_fow_view().expect("after mutate_world");
    assert_eq!(after_mutate.state_revision, 5);
    assert!(after_mutate.is_hex_visible(hex_id(6, 4)));
    session
        .validate_action(
            &ViewCheckValidator(|view| assert!(view.is_hex_visible(hex_id(6, 4)))),
            &entrench_action,
        )
        .expect("validate_action after mutate_world");

    // 5. execute_action invalidates both caches.
    let move_action = TurnAction::Ground {
        action: GroundAction::MoveUnit {
            unit_id: slug("uk_infantry_1"),
            path: vec![HexCoord::new(6, 2)],
        },
    };
    session
        .execute_action(&AllowAllValidator, &move_action, |world| {
            world
                .move_ground_unit(&slug("uk_infantry_1"), hex_id(6, 2), 1, false)
                .map_err(|_| FowError {
                    code: FowErrorCode::SimCoreError,
                    message: "move failed",
                })?;
            Ok((Vec::new(), Vec::new()))
        })
        .expect("execute_action");
    assert_eq!(session.world_epoch(), 5);
    let after_execute = session.active_fow_view().expect("after execute_action");
    assert_eq!(after_execute.state_revision, 6);
    assert!(after_execute.is_hex_visible(hex_id(7, 2)));
    session
        .validate_action(
            &ViewCheckValidator(|view| assert!(view.is_hex_visible(hex_id(7, 2)))),
            &entrench_action,
        )
        .expect("validate_action after execute_action");

    // 6. complete_turn invalidates both caches and switches active_power to USA.
    session
        .complete_turn(|world| {
            world
                .advance_turn(1, PlayableSide::Allies, slug("usa"))
                .map_err(|_| FowError {
                    code: FowErrorCode::SimCoreError,
                    message: "advance_turn failed",
                })?;
            Ok((Vec::new(), Vec::new()))
        })
        .expect("complete_turn");
    assert_eq!(session.world_epoch(), 6);
    assert_eq!(session.active_power(), &slug("usa"));
    let after_complete = session.active_fow_view().expect("after complete_turn");
    assert_eq!(after_complete.state_revision, 7);
    assert_eq!(after_complete.active_power, slug("usa"));
    session
        .validate_action(
            &ViewCheckValidator(|view| assert_eq!(view.active_power(), &slug("usa"))),
            &entrench_action,
        )
        .expect("validate_action after complete_turn");
}
