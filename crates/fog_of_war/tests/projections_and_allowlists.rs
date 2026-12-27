//! Allowlist projection matrix, zero-leak JSON canary checks, `FowView` lookup/ZOC helpers,
//! fail-closed `from_json_str` structural parsers, and `TheaterFowSlice` validation precedence and
//! dynamic Area-of-Operations derivation (`INV-2 / G-2`, `INV-4 / G-4`).

mod common;

use std::collections::BTreeSet;

use common::{
    assert_no_canary_in_json, baseline_world, hex_id, hex_id_for, major_nation, minor_nation,
    multi_chunk_world, slug,
};
use fog_of_war::{
    DEFAULT_THEATER_AO_MARGIN_HEXES, FowErrorCode, FowSession, FowTracker, FowView,
    GroundUnitLocationView, HexVisibility, MAX_THEATER_AO_RADIUS, ObserverView, TheaterFowSlice,
    apply_recon_sweep,
};
use sim_core::{
    CombatSupportInput, CommandableEntityRef, DiplomaticStatusView, FixedAttachmentState,
    GroundUnitLocation, GroundUnitState, HexId, HexRect, NationId, PlayableSide,
    ProductionQueueItem, SideId, VeterancyXp, WorldState,
};

/// Verifies §2.4 #4 diplomacy, economy (including enemy `production_queue`/`tech_progress_ic`),
/// convoy interdiction, and combat support allowlists on `FowView` (`INV-2 / G-2`).
#[test]
fn fow_view_enforces_diplomacy_and_economy_allowlists() {
    let mut world = baseline_world(101);
    let allies: SideId = slug("allies");
    let axis: SideId = slug("axis");

    world
        .set_tech_progress_ic(&slug("uk"), &slug("armor"), 25)
        .expect("uk tech progress");
    world
        .set_tech_progress_ic(&slug("germany"), &slug("armor"), 40)
        .expect("germany tech progress");
    world
        .set_production_queue(
            &slug("uk"),
            vec![ProductionQueueItem {
                unit_type_id: slug("infantry_div"),
                target_hex: hex_id(0, 1),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
                remaining_ic: 10,
                total_ic: 10,
            }],
        )
        .expect("uk queue");
    world
        .set_production_queue(
            &slug("germany"),
            vec![ProductionQueueItem {
                unit_type_id: slug("infantry_div"),
                target_hex: hex_id(7, 0),
                command_node_id: slug("germany_theater_west"),
                owner_nation: major_nation("germany"),
                remaining_ic: 10,
                total_ic: 10,
            }],
        )
        .expect("germany queue");
    world
        .set_pending_decision(slug("event_usa_entry"), slug("usa"))
        .expect("usa pending");
    world
        .set_pending_decision(slug("event_germany_decision"), slug("germany"))
        .expect("germany pending");
    world
        .set_convoy_interdiction_bps(&slug("atlantic_lend_lease"), 1_250)
        .expect("convoy interdiction");
    world
        .set_combat_support(CombatSupportInput {
            target_hex: hex_id(4, 1),
            attacker_side: PlayableSide::Allies,
            cas_attack_bonus_bps: 500,
            cas_defense_penalty_bps: 200,
            shore_bombardment_attack_bonus_bps: 0,
            shore_bombardment_defense_penalty_bps: 0,
            supporting_air_wings: BTreeSet::from([slug("uk_air_wing_1")]),
            supporting_task_forces: BTreeSet::new(),
        })
        .expect("combat support");

    let mut tracker = FowTracker::new(world.static_scenario().bundle_hash());
    let allies_view = tracker
        .project_fow_view(&world, &allies)
        .expect("project allies");
    let axis_view = tracker
        .project_fow_view(&world, &axis)
        .expect("project axis");

    assert!(
        allies_view.diplomacy.major_powers["uk"]
            .morale_bps
            .is_some()
    );
    assert!(
        allies_view.diplomacy.major_powers["usa"]
            .mobilization_bps
            .is_some()
    );
    assert_eq!(
        allies_view.diplomacy.major_powers["germany"].morale_bps,
        None
    );
    assert_eq!(
        allies_view.diplomacy.major_powers["germany"].mobilization_bps,
        None
    );
    assert!(
        allies_view.diplomacy.minor_nations["canada"]
            .default_command_node_id
            .is_some()
    );
    assert_eq!(
        axis_view.diplomacy.minor_nations["canada"].default_command_node_id,
        None
    );
    assert!(
        allies_view
            .diplomacy
            .pending_decisions
            .contains_key("event_usa_entry")
    );
    assert!(
        !allies_view
            .diplomacy
            .pending_decisions
            .contains_key("event_germany_decision")
    );
    assert!(
        axis_view
            .diplomacy
            .pending_decisions
            .contains_key("event_germany_decision")
    );

    assert!(allies_view.economy.stockpiles.contains_key("uk"));
    assert!(allies_view.economy.stockpiles.contains_key("usa"));
    assert!(!allies_view.economy.stockpiles.contains_key("germany"));
    assert!(
        !allies_view
            .economy
            .unlocked_tech_tier
            .contains_key("germany")
    );
    assert_eq!(
        allies_view.economy.tech_progress_ic["uk"]["armor"].get(),
        25
    );
    assert!(!allies_view.economy.tech_progress_ic.contains_key("germany"));
    assert_eq!(allies_view.economy.production_queue["uk"].len(), 1);
    assert!(!allies_view.economy.production_queue.contains_key("germany"));
    assert_eq!(
        allies_view
            .economy
            .convoy_interdiction_bps
            .get("atlantic_lend_lease"),
        Some(&1_250)
    );
    assert!(axis_view.economy.convoy_interdiction_bps.is_empty());
    assert!(allies_view.combat_support.is_some());
    assert!(axis_view.combat_support.is_none());
}

/// Verifies all 7 dynamic hex fields across own-active, spotted enemy, unseen enemy, and unseen
/// unowned hexes on `FowView` (`INV-2 / G-2`).
#[test]
fn fow_view_enforces_all_seven_dynamic_hex_fields_by_ownership_and_visibility() {
    let mut world = baseline_world(110);
    let allies: SideId = slug("allies");

    world
        .set_hex_supply_level(hex_id(0, 2), 80)
        .expect("canada supply");
    world
        .set_hex_infra_damage(hex_id(0, 2), 4)
        .expect("canada infra");
    world
        .set_hex_air_interdiction(hex_id(0, 2), 7)
        .expect("canada air");
    world
        .set_hex_fort_level(hex_id(0, 2), 2)
        .expect("canada fort");
    world
        .set_hex_factories(hex_id(0, 2), 1, 2)
        .expect("canada factories");
    world
        .set_hex_mine_developed(hex_id(0, 2), true)
        .expect("canada mine");

    world
        .set_hex_supply_level(hex_id(4, 1), 77)
        .expect("front supply");
    world
        .set_hex_infra_damage(hex_id(4, 1), 12)
        .expect("front infra");
    world
        .set_hex_air_interdiction(hex_id(4, 1), 9)
        .expect("front air");
    world
        .set_hex_fort_level(hex_id(4, 1), 3)
        .expect("front fort");
    world
        .set_hex_factories(hex_id(4, 1), 1, 2)
        .expect("front factories");

    world
        .set_hex_supply_level(hex_id(7, 2), 66)
        .expect("rear supply");
    world
        .set_hex_infra_damage(hex_id(7, 2), 33)
        .expect("rear infra");
    world
        .set_hex_air_interdiction(hex_id(7, 2), 11)
        .expect("rear air");
    world
        .set_hex_fort_level(hex_id(7, 2), 2)
        .expect("rear fort");
    world
        .set_hex_factories(hex_id(7, 2), 1, 1)
        .expect("rear factories");
    world
        .set_hex_mine_developed(hex_id(7, 2), true)
        .expect("rear mine");

    apply_recon_sweep(&mut world, &allies, &[hex_id(4, 1)]).expect("reveal (4, 1)");
    let mut tracker = FowTracker::new(world.static_scenario().bundle_hash());
    let allies_view = tracker
        .project_fow_view(&world, &allies)
        .expect("project allies");

    let canada_hex = allies_view.hex_view(hex_id(0, 2)).expect("Canada hex");
    assert_eq!(canada_hex.supply_level, Some(80));
    assert_eq!(canada_hex.infra_damage, Some(4));
    assert_eq!(canada_hex.air_interdiction, Some(7));
    assert_eq!(canada_hex.fort_level, Some(2));
    assert_eq!(canada_hex.civilian_factories, Some(1));
    assert_eq!(canada_hex.military_factories, Some(2));
    assert_eq!(canada_hex.mine_developed, Some(true));

    let spotted_enemy_hex = allies_view
        .hex_view(hex_id(4, 1))
        .expect("spotted enemy hex");
    assert_eq!(spotted_enemy_hex.visibility, HexVisibility::Transient);
    assert_eq!(spotted_enemy_hex.supply_level, None);
    assert_eq!(spotted_enemy_hex.infra_damage, Some(12));
    assert_eq!(spotted_enemy_hex.air_interdiction, Some(9));
    assert_eq!(spotted_enemy_hex.fort_level, Some(3));
    assert_eq!(spotted_enemy_hex.civilian_factories, Some(1));
    assert_eq!(spotted_enemy_hex.military_factories, Some(2));
    assert_eq!(spotted_enemy_hex.mine_developed, Some(false));

    let unseen_enemy_hex = allies_view
        .hex_view(hex_id(7, 2))
        .expect("unseen enemy hex");
    assert_eq!(unseen_enemy_hex.visibility, HexVisibility::Unseen);
    assert_eq!(unseen_enemy_hex.owner, Some(major_nation("germany")));
    assert_eq!(unseen_enemy_hex.supply_level, None);
    assert_eq!(unseen_enemy_hex.infra_damage, None);
    assert_eq!(unseen_enemy_hex.air_interdiction, None);
    assert_eq!(unseen_enemy_hex.fort_level, None);
    assert_eq!(unseen_enemy_hex.civilian_factories, None);
    assert_eq!(unseen_enemy_hex.military_factories, None);
    assert_eq!(unseen_enemy_hex.mine_developed, None);
    assert!(allies_view.hex_view(hex_id(7, 4)).is_none());
    assert!(
        allies_view
            .hexes
            .windows(2)
            .all(|pair| pair[0].hex_id < pair[1].hex_id)
    );
}

/// Verifies spotted entity redaction, embarked enemy exclusion, zero-leak JSON canaries across all
/// three projections, and `spotted_air_wings` visibility once `(7, 0)` is revealed (`INV-2 / G-2`).
#[test]
fn fow_view_projects_spotted_entities_redacts_embarked_and_passes_zero_leak_canaries() {
    let mut world = baseline_world(102);
    let allies: SideId = slug("allies");
    let full_viewport = HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 7,
        max_y: 4,
    };

    world
        .set_decision_flag("secret_axis_plan_canary", true)
        .expect("set secret flag");
    world
        .mark_one_shot_event_fired(&slug("event_germany_decision"))
        .expect("mark one-shot fired");
    world
        .set_pending_decision(slug("event_germany_decision"), slug("germany"))
        .expect("set enemy pending decision");
    world
        .embark_ground_unit(&slug("germany_armor_1"), &slug("germany_task_force_1"))
        .expect("embark germany_armor_1 onto spotted task force");
    apply_recon_sweep(&mut world, &allies, &[hex_id(4, 0), hex_id(4, 1)])
        .expect("reveal front-line Axis hexes");

    let mut tracker = FowTracker::new(world.static_scenario().bundle_hash());
    let allies_view = tracker
        .project_fow_view(&world, &allies)
        .expect("project FowView");
    let spotted_task_force = &allies_view.spotted_task_forces["germany_task_force_1"];
    assert_eq!(spotted_task_force.ship_count, 2);
    assert!(
        spotted_task_force
            .ships
            .windows(2)
            .all(|pair| pair[0].ship_id < pair[1].ship_id)
    );
    assert!(
        !allies_view
            .spotted_ground_units
            .contains_key("germany_armor_1")
    );
    assert!(
        allies_view
            .spotted_port_ships
            .contains_key("germany_port_ship_1")
    );
    assert!(
        allies_view
            .spotted_field_hqs
            .contains_key("germany_hq_front")
    );
    assert!(
        allies_view
            .spotted_fixed_attachments
            .contains_key("coastal_battery_germany")
    );

    let forbidden_canaries = &[
        "germany_armor_1",
        "germany_reserve_1",
        "germany_air_wing_1",
        "germany_hq_berlin",
        "berlin_flak_germany",
        "event_germany_decision",
        "secret_axis_plan_canary",
        "action_seq",
        "next_entity_seq",
        "match_seed",
        "fired_one_shot_events",
        "decision_flags",
    ];
    assert_no_canary_in_json(
        &serde_json::to_string(&allies_view).expect("serialize FowView"),
        forbidden_canaries,
    );
    let theater_slice = tracker
        .project_theater_fow_slice(&world, &allies, &slug("uk"), &slug("uk_theater_west"), None)
        .expect("project TheaterFowSlice");
    assert_no_canary_in_json(
        &serde_json::to_string(&theater_slice).expect("serialize TheaterFowSlice"),
        forbidden_canaries,
    );
    let render_slice = tracker
        .project_render_slice(&world, &allies, full_viewport)
        .expect("project RenderSlice");
    assert_no_canary_in_json(
        &serde_json::to_string(&render_slice).expect("serialize RenderSlice"),
        forbidden_canaries,
    );

    // Revealing Berlin (7, 0) surfaces spotted_air_wings across FowView, TheaterFowSlice, RenderSlice.
    apply_recon_sweep(&mut world, &allies, &[hex_id(7, 0)]).expect("reveal Berlin (7, 0)");
    let revealed_fow = tracker
        .project_fow_view(&world, &allies)
        .expect("revealed FowView");
    let revealed_theater = tracker
        .project_theater_fow_slice(
            &world,
            &allies,
            &slug("uk"),
            &slug("uk_theater_west"),
            Some(8),
        )
        .expect("revealed TheaterFowSlice");
    let revealed_render = tracker
        .project_render_slice(&world, &allies, full_viewport)
        .expect("revealed RenderSlice");
    assert!(
        revealed_fow
            .spotted_air_wings
            .contains_key("germany_air_wing_1")
    );
    assert!(
        revealed_theater
            .spotted_air_wings
            .contains_key("germany_air_wing_1")
    );
    assert!(
        revealed_render.chunks()[0]
            .spotted_air_wings
            .iter()
            .any(|wing| wing.air_wing_id == slug("germany_air_wing_1"))
    );
}

/// Verifies capitulated allies, aligned minors (`canada`), and enemies are stripped from friendly
/// projections, `command_links`, hex `supply_level`, and `spotted_*` across all views (`INV-2`).
#[test]
fn projections_strip_capitulated_allies_aligned_minors_and_enemies_across_views() {
    let mut world = baseline_world(103);
    let allies: SideId = slug("allies");
    let full_viewport = HexRect {
        min_x: 0,
        min_y: 0,
        max_x: 7,
        max_y: 4,
    };

    world
        .reassign_command(
            CommandableEntityRef::GroundUnit {
                id: slug("canada_infantry_1"),
            },
            slug("uk_hq_london"),
        )
        .expect("attach canada_infantry_1 to uk_hq_london");
    world
        .set_hex_supply_level(hex_id(0, 2), 70)
        .expect("set Canada supply");
    apply_recon_sweep(&mut world, &allies, &[hex_id(4, 0), hex_id(4, 1)])
        .expect("reveal Axis front hexes");

    let mut tracker = FowTracker::new(world.static_scenario().bundle_hash());
    let before_render = tracker
        .project_render_slice(&world, &allies, full_viewport)
        .expect("before capitulation render");
    assert!(
        before_render
            .command_links()
            .iter()
            .any(|link| link.subordinate
                == CommandableEntityRef::GroundUnit {
                    id: slug("canada_infantry_1"),
                })
    );

    world
        .capitulate_nation(&minor_nation("canada"))
        .expect("capitulate Canada");
    world
        .capitulate_nation(&major_nation("usa"))
        .expect("capitulate USA");
    world
        .capitulate_nation(&major_nation("germany"))
        .expect("capitulate Germany");

    let after_fow = tracker
        .project_fow_view(&world, &allies)
        .expect("post-capitulation FowView");
    let after_theater = tracker
        .project_theater_fow_slice(
            &world,
            &allies,
            &slug("uk"),
            &slug("uk_theater_west"),
            Some(8),
        )
        .expect("post-capitulation TheaterFowSlice");
    let after_render = tracker
        .project_render_slice(&world, &allies, full_viewport)
        .expect("post-capitulation RenderSlice");

    // Capitulated aligned minor and ally stripped from friendly collections, links, and supply_level.
    for stripped_unit in ["canada_infantry_1", "usa_infantry_1"] {
        assert!(!after_fow.friendly_ground_units.contains_key(stripped_unit));
        assert!(
            !after_theater
                .subtree_ground_units
                .contains_key(stripped_unit)
        );
        assert!(
            !after_theater
                .allied_in_ao_ground_units
                .contains_key(stripped_unit)
        );
        assert!(
            !after_render.chunks()[0]
                .detailed_ground_units
                .iter()
                .any(|unit| unit.unit_id == slug(stripped_unit))
        );
    }
    assert!(
        !after_fow
            .friendly_port_ships
            .contains_key("usa_destroyer_1")
    );
    assert!(
        !after_render
            .command_links()
            .iter()
            .any(|link| link.subordinate
                == CommandableEntityRef::GroundUnit {
                    id: slug("canada_infantry_1"),
                })
    );
    assert_eq!(
        after_fow
            .hex_view(hex_id(0, 2))
            .expect("Ottawa")
            .supply_level,
        None
    );

    // Capitulated enemy stripped from spotted_* across all three views.
    assert!(after_fow.spotted_ground_units.is_empty());
    assert!(after_fow.spotted_port_ships.is_empty());
    assert!(after_fow.spotted_task_forces.is_empty());
    assert!(after_theater.spotted_ground_units.is_empty());
    assert!(after_theater.spotted_task_forces.is_empty());
    assert!(after_render.chunks()[0].spotted_ground_units.is_empty());
    assert!(after_render.chunks()[0].spotted_task_forces.is_empty());
}

/// Verifies `FowView` lookup helpers (embarked exclusion, `map_width == 0` guard, out-of-bounds
/// defaults) and all positive/negative controls for `is_hex_in_spotted_enemy_zoc` (`INV-2`, `RSK-121`).
#[test]
fn fow_view_lookup_helpers_handle_embarked_zero_width_bounds_and_spotted_zoc() {
    let mut world = baseline_world(104);
    let allies: SideId = slug("allies");
    let axis: SideId = slug("axis");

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
    world
        .embark_ground_unit(&slug("uk_infantry_1"), &uk_task_force_id)
        .expect("embark uk_infantry_1");
    apply_recon_sweep(&mut world, &allies, &[hex_id(4, 1)]).expect("reveal (4, 1)");
    apply_recon_sweep(&mut world, &axis, &[hex_id(0, 0)]).expect("reveal (0, 0) to Axis");

    let mut tracker = FowTracker::new(world.static_scenario().bundle_hash());
    let allies_view = tracker
        .project_fow_view(&world, &allies)
        .expect("project allies FowView");
    let axis_view = tracker
        .project_fow_view(&world, &axis)
        .expect("project axis FowView");

    assert_eq!(
        allies_view.friendly_ground_units["uk_infantry_1"].location,
        GroundUnitLocationView::Embarked {
            task_force_id: uk_task_force_id,
        }
    );
    assert!(allies_view.friendly_ground_unit_at(hex_id(1, 1)).is_none());
    assert!(allies_view.friendly_ground_unit_at(hex_id(0, 2)).is_some());
    assert_eq!(allies_view.friendly_port_ship_count(hex_id(1, 2)), 1);
    assert_eq!(allies_view.friendly_port_ship_count(HexId(9_999)), 0);
    assert_eq!(allies_view.friendly_air_wing_count(hex_id(0, 1)), 1);
    assert_eq!(allies_view.friendly_air_wing_count(HexId(9_999)), 0);
    assert_eq!(
        allies_view.hex_owner(hex_id(0, 1)),
        Some(&major_nation("uk"))
    );
    assert_eq!(allies_view.hex_owner(HexId(9_999)), None);
    assert!(!allies_view.is_hex_visible(HexId(9_999)));
    assert!(
        allies_view
            .nation_diplomatic_status(&major_nation("uk"))
            .is_some()
    );

    // Zero map_width guard returns None/Unseen/false/0 cleanly without panic.
    let mut zero_width_view = allies_view.clone();
    zero_width_view.map_width = 0;
    assert!(zero_width_view.hex_view(hex_id(0, 1)).is_none());
    assert_eq!(
        zero_width_view.hex_visibility(hex_id(0, 1)),
        HexVisibility::Unseen
    );
    assert!(!zero_width_view.is_hex_visible(hex_id(0, 1)));
    assert_eq!(zero_width_view.hex_owner(hex_id(0, 1)), None);
    assert!(
        zero_width_view
            .friendly_ground_unit_at(hex_id(0, 2))
            .is_none()
    );
    assert_eq!(zero_width_view.friendly_port_ship_count(hex_id(1, 2)), 0);
    assert_eq!(zero_width_view.friendly_air_wing_count(hex_id(0, 1)), 0);

    let scenario = world.static_scenario();
    // Positive: belligerent UK adjacent to spotted belligerent germany_armor_1 at (4, 1).
    assert!(
        allies_view
            .is_hex_in_spotted_enemy_zoc(scenario, hex_id(5, 1), &slug("uk"))
            .expect("belligerent UK sees spotted German ZOC")
    );
    // Negative 1: non-belligerent USA adjacent to spotted belligerent germany_armor_1.
    assert!(
        !allies_view
            .is_hex_in_spotted_enemy_zoc(scenario, hex_id(5, 1), &slug("usa"))
            .expect("non-belligerent USA is not in enemy ZOC")
    );
    // Negative 2: belligerent UK adjacent to UNSPOTTED belligerent germany_reserve_1 at (7, 2).
    assert!(
        !allies_view
            .is_hex_in_spotted_enemy_zoc(scenario, hex_id(6, 2), &slug("uk"))
            .expect("unspotted enemy must not project spotted ZOC")
    );
    // Negative 3: belligerent Germany adjacent to SPOTTED non-belligerent usa_infantry_1 at (0, 0).
    // Note uk_infantry_1 is embarked, so usa_infantry_1 is the sole enemy unit adjacent to (1, 0).
    assert!(
        !axis_view
            .is_hex_in_spotted_enemy_zoc(scenario, hex_id(1, 0), &slug("germany"))
            .expect("spotted non-belligerent enemy must not project ZOC")
    );
    assert_eq!(
        allies_view
            .is_hex_in_spotted_enemy_zoc(scenario, HexId(9_999), &slug("uk"))
            .expect_err("OOB hex must fail")
            .code,
        FowErrorCode::OutOfBounds
    );
    assert_eq!(
        allies_view
            .is_hex_in_spotted_enemy_zoc(scenario, hex_id(5, 1), &slug("unknown_power"))
            .expect_err("unknown power must fail")
            .code,
        FowErrorCode::UnknownPower
    );
}

/// Verifies fail-closed `from_json_str` structural validation across `FowView`, `TheaterFowSlice`,
/// and `ObserverView` with zero input reflection (`INV-2`, `INV-4`).
#[test]
fn from_json_str_validates_fow_view_theater_slice_and_observer_view_fail_closed() {
    let mut world = baseline_world(105);
    world.set_victor(PlayableSide::Allies).expect("set victor");
    let mut tracker = FowTracker::new(world.static_scenario().bundle_hash());
    let valid_fow = tracker
        .project_fow_view(&world, &slug("allies"))
        .expect("project FowView");
    let valid_theater = tracker
        .project_theater_fow_slice(
            &world,
            &slug("allies"),
            &slug("uk"),
            &slug("uk_theater_west"),
            None,
        )
        .expect("project TheaterFowSlice");
    let valid_observer = tracker
        .project_live_observer_view(&world)
        .expect("project ObserverView");

    assert_eq!(
        FowView::from_json_str(&serde_json::to_string(&valid_fow).expect("ser fow"))
            .expect("round-trip FowView"),
        valid_fow
    );
    assert_eq!(
        TheaterFowSlice::from_json_str(
            &serde_json::to_string(&valid_theater).expect("ser theater")
        )
        .expect("round-trip TheaterFowSlice"),
        valid_theater
    );
    assert_eq!(
        ObserverView::from_json_str(&serde_json::to_string(&valid_observer).expect("ser observer"))
            .expect("round-trip ObserverView"),
        valid_observer
    );

    type JsonMutationCase = (&'static str, fn(&mut serde_json::Value));
    let full_map_mutations: &[JsonMutationCase] = &[
        ("unknown_field_canary", |json| {
            json.as_object_mut()
                .expect("object")
                .insert("secret_canary_999".to_owned(), serde_json::json!(true));
        }),
        ("zero_map_width", |json| {
            json["map_width"] = serde_json::json!(0);
        }),
        ("zero_map_height", |json| {
            json["map_height"] = serde_json::json!(0);
        }),
        ("duplicate_hex_id", |json| {
            let hexes = json["hexes"].as_array_mut().expect("hexes array");
            let first = hexes[0].clone();
            hexes.insert(1, first);
        }),
        ("descending_hex_id", |json| {
            let hexes = json["hexes"].as_array_mut().expect("hexes array");
            hexes.swap(0, 1);
        }),
        ("exact_out_of_bounds_hex_id", |json| {
            let hexes = json["hexes"].as_array_mut().expect("hexes array");
            let last_entry = hexes.last_mut().expect("non-empty hexes");
            // hex_id 40 == map_width(8) * map_height(5) with consistent coord (0, 5) isolates bounds.
            last_entry["hex_id"] = serde_json::json!(40);
            last_entry["coord"] = serde_json::json!({ "x": 0, "y": 5 });
        }),
        ("inconsistent_coord", |json| {
            let hexes = json["hexes"].as_array_mut().expect("hexes array");
            hexes[0]["coord"] = serde_json::json!({ "x": 7, "y": 4 });
        }),
    ];
    for &(case_name, mutate_json) in full_map_mutations {
        let mut fow_value = serde_json::to_value(&valid_fow).expect("fow to_value");
        mutate_json(&mut fow_value);
        let fow_error = FowView::from_json_str(&serde_json::to_string(&fow_value).expect("ser"))
            .expect_err(&format!("invalid FowView `{case_name}` must fail"));
        assert_eq!(
            fow_error.code,
            FowErrorCode::SerializationError,
            "{case_name}"
        );
        assert!(!fow_error.message.contains("secret_canary_999"));

        let mut observer_value = serde_json::to_value(&valid_observer).expect("obs to_value");
        mutate_json(&mut observer_value);
        let observer_error =
            ObserverView::from_json_str(&serde_json::to_string(&observer_value).expect("ser"))
                .expect_err(&format!("invalid ObserverView `{case_name}` must fail"));
        assert_eq!(
            observer_error.code,
            FowErrorCode::SerializationError,
            "observer {case_name}"
        );
        assert!(!observer_error.message.contains("secret_canary_999"));
    }

    let theater_mutations: &[JsonMutationCase] = &[
        ("inverted_x_ao_bounds", |json| {
            json["ao_bounds"] =
                serde_json::json!({ "min_x": 4, "min_y": 0, "max_x": 2, "max_y": 3 });
        }),
        ("inverted_y_ao_bounds", |json| {
            json["ao_bounds"] =
                serde_json::json!({ "min_x": 0, "min_y": 4, "max_x": 2, "max_y": 1 });
        }),
        ("duplicate_hex_id", |json| {
            let hexes = json["hexes"].as_array_mut().expect("hexes array");
            let first = hexes[0].clone();
            hexes.insert(1, first);
        }),
        ("descending_hex_id", |json| {
            let hexes = json["hexes"].as_array_mut().expect("hexes array");
            hexes.swap(0, 1);
        }),
        ("unknown_field_canary", |json| {
            json.as_object_mut()
                .expect("object")
                .insert("secret_canary_999".to_owned(), serde_json::json!(true));
        }),
    ];
    for &(case_name, mutate_json) in theater_mutations {
        let mut theater_value = serde_json::to_value(&valid_theater).expect("theater to_value");
        mutate_json(&mut theater_value);
        let theater_error =
            TheaterFowSlice::from_json_str(&serde_json::to_string(&theater_value).expect("ser"))
                .expect_err(&format!("invalid TheaterFowSlice `{case_name}` must fail"));
        assert_eq!(
            theater_error.code,
            FowErrorCode::SerializationError,
            "theater {case_name}"
        );
        assert!(!theater_error.message.contains("secret_canary_999"));
    }
}

/// Verifies all 6 steps of `TheaterFowSlice` validation precedence using compound invalid inputs
/// (`INV-4`).
#[test]
fn theater_fow_slice_enforces_six_step_validation_precedence() {
    let mut world = baseline_world(106);
    world
        .capitulate_nation(&major_nation("usa"))
        .expect("capitulate USA for step-5 precedence");
    let mut session = FowSession::new(world);
    session.begin_stage2().expect("enter Stage 2 as UK/Allies");

    let precedence_cases: &[(&str, &str, &str, &str, FowErrorCode)] = &[
        (
            "step1_unknown_side_beats_stage2_and_bad_power",
            "unknown_side",
            "unknown_power",
            "unknown_node",
            FowErrorCode::UnknownSide,
        ),
        (
            "step1_inactive_neutral_beats_stage2_and_bad_power",
            "neutral_poland",
            "unknown_power",
            "unknown_node",
            FowErrorCode::InactiveSide,
        ),
        (
            "step2_stage2_non_active_side_beats_bad_power_and_node",
            "axis",
            "unknown_power",
            "unknown_node",
            FowErrorCode::StageViolation,
        ),
        (
            "step3_unknown_power_beats_bad_node",
            "allies",
            "unknown_power",
            "unknown_node",
            FowErrorCode::UnknownPower,
        ),
        (
            "step4_power_side_mismatch_beats_bad_node",
            "allies",
            "germany",
            "unknown_node",
            FowErrorCode::OwnershipMismatch,
        ),
        (
            "step5_capitulated_power_beats_bad_node",
            "allies",
            "usa",
            "unknown_node",
            FowErrorCode::InactiveSide,
        ),
        (
            "step6a_unknown_command_node",
            "allies",
            "uk",
            "missing_theater",
            FowErrorCode::UnknownCommandNode,
        ),
        (
            "step6b_node_owned_by_other_power",
            "allies",
            "uk",
            "usa_theater_atlantic",
            FowErrorCode::OwnershipMismatch,
        ),
        (
            "step6c_non_theater_high_command_kind",
            "allies",
            "uk",
            "uk_high_command",
            FowErrorCode::InvalidCommandNodeKind,
        ),
        (
            "step6d_non_theater_field_hq_kind",
            "allies",
            "uk",
            "uk_hq_london",
            FowErrorCode::InvalidCommandNodeKind,
        ),
    ];

    for &(case_name, side_slug, power_slug, node_slug, expected_code) in precedence_cases {
        let error = session
            .theater_fow_slice(&slug(side_slug), &slug(power_slug), &slug(node_slug), None)
            .expect_err(&format!("precedence case `{case_name}` must fail"));
        assert_eq!(error.code, expected_code, "case `{case_name}`");
    }
}

/// Verifies `TheaterFowSlice` populates concrete subtree entities, friendly fixed attachments,
/// all 6 `spotted_*` maps (including `spotted_air_wings`), and excludes embarked ground units from
/// `allied_in_ao_ground_units` and `spotted_ground_units` (`INV-2`, `INV-4`).
#[test]
fn theater_fow_slice_projects_all_subtree_and_spotted_maps_and_excludes_embarked() {
    let mut world = baseline_world(107);
    let allies: SideId = slug("allies");

    // Seed friendly fixed attachment, UK task force under uk_theater_west, embarked non-subtree UK
    // unit, and embarked German unit aboard germany_task_force_1.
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
    let embarked_reserve_id = world.allocate_unit_id().expect("allocate reserve unit");
    world
        .spawn_ground_unit(
            embarked_reserve_id.clone(),
            GroundUnitState {
                unit_type_id: slug("infantry_div"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_reserve"),
                location: GroundUnitLocation::LandHex { hex: hex_id(0, 3) },
                strength_bps: 10_000,
                veterancy: VeterancyXp::ZERO,
                entrenchment: 0,
                movement_points_remaining: 3,
                has_acted: false,
                refit_tier: 0,
            },
        )
        .expect("spawn non-subtree UK unit");
    world
        .embark_ground_unit(&embarked_reserve_id, &uk_task_force_id)
        .expect("embark non-subtree UK unit");
    world
        .embark_ground_unit(&slug("germany_armor_1"), &slug("germany_task_force_1"))
        .expect("embark German unit onto spotted task force");

    apply_recon_sweep(
        &mut world,
        &allies,
        &[hex_id(4, 0), hex_id(4, 1), hex_id(7, 0), hex_id(7, 2)],
    )
    .expect("reveal Axis entities across map");

    let mut tracker = FowTracker::new(world.static_scenario().bundle_hash());
    let slice = tracker
        .project_theater_fow_slice(
            &world,
            &allies,
            &slug("uk"),
            &slug("uk_theater_west"),
            Some(8),
        )
        .expect("project populated TheaterFowSlice");

    assert!(slice.subtree_command_nodes.contains_key("uk_theater_west"));
    assert!(slice.subtree_command_nodes.contains_key("uk_hq_london"));
    assert!(!slice.subtree_command_nodes.contains_key("uk_high_command"));
    assert!(slice.subtree_ground_units.contains_key("uk_infantry_1"));
    assert!(slice.subtree_ground_units.contains_key("canada_infantry_1"));
    assert!(slice.subtree_port_ships.contains_key("uk_destroyer_1"));
    assert!(slice.subtree_task_forces.contains_key(&uk_task_force_id));
    assert!(slice.subtree_air_wings.contains_key("uk_air_wing_1"));
    assert!(
        slice
            .friendly_fixed_attachments
            .contains_key("uk_aa_london")
    );
    assert!(
        slice
            .allied_in_ao_ground_units
            .contains_key("usa_infantry_1")
    );
    assert!(
        !slice
            .allied_in_ao_ground_units
            .contains_key(&embarked_reserve_id),
        "embarked non-subtree friendly unit must be excluded from allied_in_ao_ground_units"
    );

    assert!(slice.spotted_ground_units.contains_key("germany_reserve_1"));
    assert!(
        !slice.spotted_ground_units.contains_key("germany_armor_1"),
        "embarked enemy unit must be excluded from TheaterFowSlice spotted_ground_units"
    );
    assert!(slice.spotted_port_ships.contains_key("germany_port_ship_1"));
    assert!(
        slice
            .spotted_task_forces
            .contains_key("germany_task_force_1")
    );
    assert_eq!(
        slice.spotted_task_forces["germany_task_force_1"].ship_count,
        2
    );
    assert!(slice.spotted_air_wings.contains_key("germany_air_wing_1"));
    assert!(slice.spotted_field_hqs.contains_key("germany_hq_front"));
    assert!(
        slice
            .spotted_fixed_attachments
            .contains_key("coastal_battery_germany")
    );
    assert!(
        slice
            .spotted_fixed_attachments
            .contains_key("berlin_flak_germany")
    );
}

/// Verifies dynamic AO derivation across empty-anchor theaters, default `None` margin (`4`),
/// `Some(0)`, and `Some(1)` allied-in-AO expansion (`INV-4`).
#[test]
fn theater_fow_slice_derives_empty_default_and_tight_ao_bounds() {
    assert_eq!(DEFAULT_THEATER_AO_MARGIN_HEXES, 4);
    assert_eq!(MAX_THEATER_AO_RADIUS, 16);

    let mut world = baseline_world(108);
    let allies: SideId = slug("allies");
    let mut tracker = FowTracker::new(world.static_scenario().bundle_hash());

    let empty_slice = tracker
        .project_theater_fow_slice(
            &world,
            &allies,
            &slug("uk"),
            &slug("uk_theater_reserve"),
            None,
        )
        .expect("empty-anchor theater succeeds");
    assert_eq!(empty_slice.ao_bounds, None);
    assert!(empty_slice.hexes.is_empty());
    assert!(empty_slice.weather_zones.is_empty());
    assert_eq!(empty_slice.subtree_command_nodes.len(), 1);

    world
        .set_production_queue(
            &slug("uk"),
            vec![ProductionQueueItem {
                unit_type_id: slug("infantry_div"),
                target_hex: hex_id(0, 1),
                command_node_id: slug("uk_theater_reserve"),
                owner_nation: NationId::Major { id: slug("uk") },
                remaining_ic: 10,
                total_ic: 10,
            }],
        )
        .expect("enqueue production under uk_theater_reserve");

    let default_margin_slice = tracker
        .project_theater_fow_slice(
            &world,
            &allies,
            &slug("uk"),
            &slug("uk_theater_reserve"),
            None,
        )
        .expect("default margin theater slice");
    assert_eq!(
        default_margin_slice.ao_bounds,
        Some(HexRect {
            min_x: 0,
            min_y: 0,
            max_x: 4,
            max_y: 4,
        })
    );

    let tight_slice = tracker
        .project_theater_fow_slice(
            &world,
            &allies,
            &slug("uk"),
            &slug("uk_theater_reserve"),
            Some(0),
        )
        .expect("margin-0 theater slice");
    assert_eq!(
        tight_slice.ao_bounds,
        Some(HexRect {
            min_x: 0,
            min_y: 1,
            max_x: 0,
            max_y: 1,
        })
    );
    assert_eq!(tight_slice.hexes.len(), 1);
    assert!(tight_slice.allied_in_ao_ground_units.is_empty());
    assert!(tight_slice.weather_zones.contains_key("temperate"));
    assert!(!tight_slice.weather_zones.contains_key("continental"));

    let adjacent_slice = tracker
        .project_theater_fow_slice(
            &world,
            &allies,
            &slug("uk"),
            &slug("uk_theater_reserve"),
            Some(1),
        )
        .expect("margin-1 theater slice");
    assert!(
        adjacent_slice
            .allied_in_ao_ground_units
            .contains_key("uk_infantry_1")
    );
    assert!(
        adjacent_slice
            .allied_in_ao_ground_units
            .contains_key("canada_infantry_1")
    );
    assert!(
        adjacent_slice
            .allied_in_ao_ground_units
            .contains_key("usa_infantry_1")
    );
}

/// Verifies embarked ground-unit anchors resolve via their carrying task force's sea hex,
/// `FieldHq`/port-ship/task-force/air-wing anchors expand AO bounds, and `Some(u8::MAX)` clamps
/// strictly to `MAX_THEATER_AO_RADIUS` (`16`) on `34x20` `multi_chunk_world` (`INV-4`).
#[test]
fn theater_fow_slice_anchors_embarked_units_all_domains_and_clamps_max_radius() {
    let mut world = baseline_world(109);
    let allies: SideId = slug("allies");
    let mut tracker = FowTracker::new(world.static_scenario().bundle_hash());

    let carrier_task_force_id = world.allocate_task_force_id().expect("allocate carrier");
    world
        .assemble_task_force(
            carrier_task_force_id.clone(),
            major_nation("uk"),
            slug("uk_theater_west"),
            hex_id(2, 2),
            &[slug("uk_transport_1")],
        )
        .expect("assemble UK transport");
    world
        .move_task_force(&carrier_task_force_id, hex_id(3, 4), 1, false)
        .expect("move carrier to (3, 4)");
    let embarked_unit_id = world.allocate_unit_id().expect("allocate embarked unit");
    world
        .spawn_ground_unit(
            embarked_unit_id.clone(),
            GroundUnitState {
                unit_type_id: slug("infantry_div"),
                owner_nation: major_nation("uk"),
                command_node_id: slug("uk_theater_reserve"),
                location: GroundUnitLocation::LandHex { hex: hex_id(0, 3) },
                strength_bps: 10_000,
                veterancy: VeterancyXp::ZERO,
                entrenchment: 0,
                movement_points_remaining: 3,
                has_acted: false,
                refit_tier: 0,
            },
        )
        .expect("spawn unit under uk_theater_reserve");
    world
        .embark_ground_unit(&embarked_unit_id, &carrier_task_force_id)
        .expect("embark unit onto carrier at (3, 4)");

    // Embarked anchor under uk_theater_reserve resolves via carrier sea hex (3, 4).
    let embarked_bounds = tracker
        .project_theater_fow_slice(
            &world,
            &allies,
            &slug("uk"),
            &slug("uk_theater_reserve"),
            Some(0),
        )
        .expect("embarked anchor slice")
        .ao_bounds
        .expect("embarked unit provides carrying task force anchor");
    assert!(
        embarked_bounds.min_x <= 3
            && embarked_bounds.max_x >= 3
            && embarked_bounds.min_y <= 4
            && embarked_bounds.max_y >= 4,
        "embarked anchor AO must cover carrying task force hex (3, 4), got {embarked_bounds:?}"
    );
    assert!(embarked_bounds.min_x >= 2 && embarked_bounds.min_y >= 3);

    // uk_theater_west combines FieldHq (1, 1), port ship (1, 2), air wing (0, 1), and task force (3, 4).
    let west_bounds = tracker
        .project_theater_fow_slice(
            &world,
            &allies,
            &slug("uk"),
            &slug("uk_theater_west"),
            Some(0),
        )
        .expect("uk_theater_west anchor slice")
        .ao_bounds
        .expect("uk_theater_west has active anchors");
    assert_eq!(west_bounds.min_x, 0);
    assert_eq!(west_bounds.min_y, 0);
    assert!(west_bounds.max_x >= 3 && west_bounds.max_y == 4);

    // Some(u8::MAX) on 34x20 multi_chunk_world clamps strictly to MAX_THEATER_AO_RADIUS (16).
    let mut large_world = multi_chunk_world(111);
    large_world
        .set_production_queue(
            &slug("uk"),
            vec![ProductionQueueItem {
                unit_type_id: slug("infantry_div"),
                target_hex: hex_id_for(34, 0, 1),
                command_node_id: slug("uk_theater_reserve"),
                owner_nation: major_nation("uk"),
                remaining_ic: 10,
                total_ic: 10,
            }],
        )
        .expect("enqueue production at (0, 1) on 34x20 map");
    let mut large_tracker = FowTracker::new(large_world.static_scenario().bundle_hash());
    let clamped_slice = large_tracker
        .project_theater_fow_slice(
            &large_world,
            &allies,
            &slug("uk"),
            &slug("uk_theater_reserve"),
            Some(u8::MAX),
        )
        .expect("max margin clamps cleanly on 34x20");
    assert_eq!(
        clamped_slice.ao_bounds,
        Some(HexRect {
            min_x: 0,
            min_y: 0,
            max_x: 16,
            max_y: 17,
        })
    );
}

/// Verifies `TheaterFowSlice` derives exact `Some(HexRect { ... })` AO bounds with
/// `ao_margin_hexes = Some(0)` for each individual anchor domain (`FieldHq`, land `GroundUnit`,
/// `PortShip`, `TaskForce`, `AirWing`) attached solely to `uk_theater_reserve` (`INV-4`).
#[test]
fn theater_fow_slice_derives_exact_ao_bounds_for_each_anchor_domain() {
    type AnchorDomainCase = (&'static str, fn(&mut WorldState), HexRect);
    let anchor_cases: &[AnchorDomainCase] = &[
        (
            "field_hq_anchor_range_1",
            |world| {
                world
                    .set_hex_owner(hex_id(5, 2), Some(major_nation("uk")))
                    .expect("grant (5, 2) to UK");
                world
                    .add_field_hq(
                        slug("uk_hq_reserve"),
                        slug("uk"),
                        slug("uk_theater_reserve"),
                        hex_id(5, 2),
                    )
                    .expect("add FieldHq at (5, 2)");
            },
            HexRect {
                min_x: 4,
                min_y: 1,
                max_x: 6,
                max_y: 3,
            },
        ),
        (
            "land_ground_unit_anchor_range_2",
            |world| {
                world
                    .set_hex_owner(hex_id(5, 2), Some(major_nation("uk")))
                    .expect("grant (5, 2) to UK");
                let armor_unit_id = world.allocate_unit_id().expect("allocate armor unit");
                world
                    .spawn_ground_unit(
                        armor_unit_id,
                        GroundUnitState {
                            unit_type_id: slug("armor_div"),
                            owner_nation: major_nation("uk"),
                            command_node_id: slug("uk_theater_reserve"),
                            location: GroundUnitLocation::LandHex { hex: hex_id(5, 2) },
                            strength_bps: 10_000,
                            veterancy: VeterancyXp::ZERO,
                            entrenchment: 0,
                            movement_points_remaining: 4,
                            has_acted: false,
                            refit_tier: 0,
                        },
                    )
                    .expect("spawn armor_div at (5, 2)");
            },
            HexRect {
                min_x: 3,
                min_y: 0,
                max_x: 7,
                max_y: 4,
            },
        ),
        (
            "port_ship_anchor_range_2",
            |world| {
                world
                    .reassign_command(
                        CommandableEntityRef::PortShip {
                            id: slug("uk_destroyer_1"),
                        },
                        slug("uk_theater_reserve"),
                    )
                    .expect("reassign uk_destroyer_1 to uk_theater_reserve");
            },
            HexRect {
                min_x: 0,
                min_y: 0,
                max_x: 3,
                max_y: 4,
            },
        ),
        (
            "task_force_anchor_range_1",
            |world| {
                let task_force_id = world.allocate_task_force_id().expect("allocate task force");
                world
                    .assemble_task_force(
                        task_force_id.clone(),
                        major_nation("uk"),
                        slug("uk_theater_reserve"),
                        hex_id(2, 2),
                        &[slug("uk_transport_1")],
                    )
                    .expect("assemble UK transport task force");
                world
                    .move_task_force(&task_force_id, hex_id(3, 2), 1, false)
                    .expect("move transport task force to (3, 2)");
            },
            HexRect {
                min_x: 2,
                min_y: 1,
                max_x: 4,
                max_y: 3,
            },
        ),
        (
            "air_wing_anchor_range_2",
            |world| {
                world
                    .reassign_command(
                        CommandableEntityRef::AirWing {
                            id: slug("uk_air_wing_1"),
                        },
                        slug("uk_theater_reserve"),
                    )
                    .expect("reassign uk_air_wing_1 to uk_theater_reserve");
            },
            HexRect {
                min_x: 0,
                min_y: 0,
                max_x: 2,
                max_y: 3,
            },
        ),
    ];

    let allies: SideId = slug("allies");
    for &(label, attach_anchor, expected_bounds) in anchor_cases {
        let mut world = baseline_world(112);
        attach_anchor(&mut world);
        let mut tracker = FowTracker::new(world.static_scenario().bundle_hash());
        let slice = tracker
            .project_theater_fow_slice(
                &world,
                &allies,
                &slug("uk"),
                &slug("uk_theater_reserve"),
                Some(0),
            )
            .unwrap_or_else(|error| panic!("anchor case `{label}` failed: {error}"));
        assert_eq!(
            slice.ao_bounds,
            Some(expected_bounds),
            "exact AO bounds mismatch for `{label}`"
        );
    }
}
