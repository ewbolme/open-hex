//! Integration tests for `evaluate_capitulations` covering two-phase simultaneous-collapse
//! snapshots, capital occupation and belligerent morale collapse, controlling-major cascade,
//! conqueror selection and double-extinction, Phase 2a/2b surviving-ally evacuation, cross-side
//! zero-bias Phase 2b-i/2b-ii/2b-iii sweeps, global `UnitId` evacuation priority, cross-power
//! embarked units, surviving task-force `ShipRecord` sinking via `sink_ships_in_task_force`,
//! `FieldHq`/attachment/decision cleanup, `supply_level == 0`, and `CINV-2` visibility canaries
//! (`G-5`, `INV-2`, `INV-4`).

mod common;

use std::collections::BTreeMap;

use campaign_and_events::{CampaignErrorCode, annotate_campaign_events, evaluate_capitulations};
use common::{
    LandUnitSpawnParams, add_allied_france, add_axis_italy, add_fort_attachment,
    campaign_sandbox_bundle, campaign_sandbox_world, major_nation, minor_nation, sandbox_hex_id,
    slug, spawn_land_unit, spawn_port_ship, world_with_uk_active,
};
use fog_of_war::FowSession;
use scenario_schema::{DecisionOptionDef, DecisionSpec, DeclarativeEventDef};
use sim_core::{ConditionExpr, DomainEvent, GroundUnitLocation, HexCoord, PlayableSide};

/// Verifies `evaluate_capitulations` enforces the `MatchEnded` guard, capital-occupation plus
/// morale threshold boundary, and belligerent `morale_bps == 0` collapse without mutating
/// `action_seq` (`G-5`, `INV-3`, `INV-4`).
#[test]
fn evaluate_capitulations_enforces_match_ended_and_eligibility_thresholds() {
    let mut world = campaign_sandbox_world(501);
    let action_seq_before = world.turn_meta().action_seq;

    // Non-belligerent USA at morale 0 and Belgium at threshold + 1 with occupied capital stay active.
    world
        .set_nation_morale_bps(&major_nation("usa"), 0)
        .expect("set pre-war USA morale to 0");
    world
        .set_hex_owner(sandbox_hex_id(1, 2), Some(major_nation("germany")))
        .expect("Germany occupies Belgium capital (1, 2)");
    world
        .set_nation_morale_bps(&minor_nation("belgium"), 2_001)
        .expect("set Belgium morale 1 bps above capitulation_threshold_bps (2_000)");

    let noop_report = evaluate_capitulations(&mut world).expect("no eligible capitulations");
    assert!(noop_report.capitulated_nations.is_empty());
    assert!(noop_report.events.is_empty());

    // Lower Belgium to exact threshold (2_000) and belligerent Germany to 0 -> both capitulate.
    world
        .set_nation_morale_bps(&minor_nation("belgium"), 2_000)
        .expect("set Belgium morale to exact threshold 2_000");
    world
        .set_nation_morale_bps(&major_nation("germany"), 0)
        .expect("set belligerent Germany morale to 0");
    let report = evaluate_capitulations(&mut world).expect("Belgium and Germany capitulate");
    assert_eq!(
        report.capitulated_nations,
        vec![minor_nation("belgium"), major_nation("germany")]
    );
    assert!(world.diplomacy_weather().minor_nations["belgium"].capitulated);
    assert!(world.diplomacy_weather().major_powers["germany"].capitulated);
    assert!(!world.diplomacy_weather().major_powers["usa"].capitulated);
    assert_eq!(world.turn_meta().action_seq, action_seq_before);
    world
        .verify_cinv6()
        .expect("CINV-6 holds after capitulation");

    world
        .set_victor(PlayableSide::Allies)
        .expect("set Allies victor");
    let hash_before = world.compute_hash();
    let ended_error = evaluate_capitulations(&mut world)
        .expect_err("ended match must reject evaluate_capitulations");
    assert_eq!(ended_error.code, CampaignErrorCode::MatchEnded);
    assert_eq!(world.compute_hash(), hash_before);
}

/// Verifies controlling-major capitulation cascades to active aligned minors in canonical
/// `[Minor ASC, Major ASC]` order, cleans up `FieldHq`s, fixed attachments, pending decisions,
/// ships, and air wings, resets non-friendly hex `supply_level == 0` in `Stage2ValidationView` and
/// `FowView`, and refreshes `FowSession` `CINV-2` visibility (`G-5`, `INV-2`, `INV-4`).
#[test]
fn evaluate_capitulations_cascades_controlling_major_cleans_resources_and_refreshes_fow() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_uk_decision"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 99 },
            decision_prompt: Some(DecisionSpec {
                target_major_power: slug("uk"),
                prompt_key: "uk_prompt".to_owned(),
                default_option_id: slug("opt_a"),
                options: BTreeMap::from([(
                    slug("opt_a"),
                    DecisionOptionDef {
                        label_key: "a".to_owned(),
                        effects: Vec::new(),
                    },
                )]),
            }),
            effects: Vec::new(),
        },
    );
    let mut world = world_with_uk_active(bundle, 502);
    world
        .set_pending_decision(slug("ev_uk_decision"), slug("uk"))
        .expect("register UK pending decision");
    add_fort_attachment(&mut world, "uk_coast_fort", "uk", HexCoord::new(1, 0));
    world
        .set_hex_supply_level(sandbox_hex_id(1, 0), 85)
        .expect("seed high supply on UK (1, 0)");

    world
        .set_hex_owner(sandbox_hex_id(2, 2), Some(major_nation("germany")))
        .expect("give (2, 2) to Germany");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParams {
            unit_slug: "germany_canary_2_2",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("germany"),
            command_node_slug: "germany_theater_west",
            coordinate: HexCoord::new(2, 2),
        },
    );
    world
        .set_hex_owner(sandbox_hex_id(0, 0), Some(major_nation("germany")))
        .expect("Germany occupies London");
    world
        .set_nation_morale_bps(&major_nation("uk"), 2_000)
        .expect("drop UK morale to threshold");

    let mut session = FowSession::new(world);
    assert!(
        session
            .fow_view(&slug("allies"))
            .expect("allies pre-collapse")
            .spotted_ground_units
            .contains_key("germany_canary_2_2")
    );

    let report = session
        .mutate_world(|authoritative_world| {
            let capitulation_report = evaluate_capitulations(authoritative_world)?;
            let annotated = annotate_campaign_events(&capitulation_report.events);
            Ok((capitulation_report, annotated, Vec::new()))
        })
        .expect("UK + aligned minors capitulation in FowSession");

    assert_eq!(
        report.capitulated_nations,
        vec![
            minor_nation("belgium"),
            minor_nation("canada"),
            major_nation("uk"),
        ]
    );
    let capitulation_events: Vec<&DomainEvent> = report
        .events
        .iter()
        .filter(|event| matches!(event, DomainEvent::NationCapitulated { .. }))
        .collect();
    assert_eq!(
        capitulation_events,
        vec![
            &DomainEvent::NationCapitulated {
                nation: minor_nation("belgium"),
                victor_side: PlayableSide::Axis,
            },
            &DomainEvent::NationCapitulated {
                nation: minor_nation("canada"),
                victor_side: PlayableSide::Axis,
            },
            &DomainEvent::NationCapitulated {
                nation: major_nation("uk"),
                victor_side: PlayableSide::Axis,
            },
        ]
    );
    assert!(report.events.iter().any(|event| matches!(
        event,
        DomainEvent::HexCaptured {
            hex,
            new_owner,
            ..
        } if *hex == HexCoord::new(1, 0) && *new_owner == major_nation("germany")
    )));

    let post_world = session.world();
    post_world.verify_cinv6().expect("CINV-6 after cascade");
    assert!(
        !post_world
            .entities()
            .command_nodes
            .contains_key("uk_hq_west")
    );
    assert!(
        !post_world
            .entities()
            .fixed_attachments
            .contains_key("uk_coast_fort")
    );
    assert!(
        !post_world
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_uk_decision")
    );
    assert!(
        post_world
            .entities()
            .port_ships
            .values()
            .all(|ship| ship.owner_nation != major_nation("uk"))
    );
    assert!(
        post_world
            .entities()
            .air_wings
            .values()
            .all(|wing| wing.owner_nation != major_nation("uk"))
    );

    let allies_after = session.fow_view(&slug("allies")).expect("allies after");
    assert!(
        !allies_after
            .spotted_ground_units
            .contains_key("germany_canary_2_2")
    );

    let axis_after = session.fow_view(&slug("axis")).expect("axis after");
    assert_eq!(
        axis_after
            .hex_view(sandbox_hex_id(1, 0))
            .expect("Axis view of captured (1, 0)")
            .supply_level,
        Some(0)
    );
    session
        .mutate_world(|authoritative_world| {
            authoritative_world
                .advance_turn(1, PlayableSide::Axis, slug("germany"))
                .expect("activate Germany");
            Ok(((), Vec::new(), Vec::new()))
        })
        .expect("advance to Germany");
    session.begin_stage2().expect("Germany enters Stage 2");
    assert_eq!(
        session
            .stage2_validation_view()
            .expect("Stage 2 view")
            .as_fow_view()
            .hex_view(sandbox_hex_id(1, 0))
            .expect("Stage 2 view of (1, 0)")
            .supply_level,
        Some(0)
    );
}

/// Verifies conqueror selection falls back to a surviving allied major power when zero opposing
/// major powers survive (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_falls_back_to_surviving_allied_major_when_opposing_side_eliminated() {
    let mut world = campaign_sandbox_world(503);
    world
        .capitulate_nation(&major_nation("germany"))
        .expect("pre-capitulate Germany");
    world
        .set_nation_morale_bps(&major_nation("uk"), 0)
        .expect("collapse belligerent UK");

    let report = evaluate_capitulations(&mut world).expect("surviving-allied fallback");
    assert_eq!(
        report.capitulated_nations,
        vec![
            minor_nation("belgium"),
            minor_nation("canada"),
            major_nation("uk"),
        ]
    );
    let london_owner_slot = world
        .hex_dynamic(sandbox_hex_id(0, 0))
        .expect("London")
        .owner
        .expect("London owned");
    assert_eq!(
        world
            .nation_for_slot(london_owner_slot)
            .expect("resolve slot"),
        &major_nation("usa")
    );
    world
        .verify_cinv6()
        .expect("CINV-6 after surviving-allied fallback");
}

/// Verifies double-extinction (zero surviving major powers on either side) sets
/// `conqueror_power == None`, skips hex transfers with zero `HexCaptured` events, and preserves
/// `verify_cinv6()` (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_skips_hex_transfers_on_double_extinction() {
    let mut world = campaign_sandbox_world(504);
    world
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("USA belligerent");
    for power in ["uk", "usa", "germany"] {
        world
            .set_nation_morale_bps(&major_nation(power), 0)
            .expect("collapse power to morale 0");
    }

    let report = evaluate_capitulations(&mut world).expect("double extinction");
    assert_eq!(
        report.capitulated_nations,
        vec![
            minor_nation("belgium"),
            minor_nation("canada"),
            major_nation("germany"),
            major_nation("uk"),
            major_nation("usa"),
        ]
    );
    assert!(
        report
            .events
            .iter()
            .all(|event| matches!(event, DomainEvent::NationCapitulated { .. })),
        "double extinction must skip hex transfers and emit zero HexCaptured events"
    );
    let berlin_owner_slot = world
        .hex_dynamic(sandbox_hex_id(11, 0))
        .expect("Berlin")
        .owner
        .expect("Berlin still owned by Germany");
    assert_eq!(
        world
            .nation_for_slot(berlin_owner_slot)
            .expect("resolve Berlin slot"),
        &major_nation("germany")
    );
    world
        .verify_cinv6()
        .expect("CINV-6 after double extinction");
}

/// Verifies Phase 2a destroys all doomed batch units before Phase 2b evacuates surviving allied
/// units so doomed units never occupy a surviving ally's only safe hex (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_phase2a_destroys_doomed_units_before_surviving_ally_evacuation() {
    let mut bundle = campaign_sandbox_bundle();
    add_allied_france(&mut bundle);
    let mut world = world_with_uk_active(bundle, 505);

    for row in 0..5 {
        for column in 0..=3 {
            let coord = HexCoord::new(column, row);
            if coord == HexCoord::new(0, 0) || coord == HexCoord::new(3, 3) {
                continue;
            }
            let hex_id = sandbox_hex_id(column, row);
            if let Some(slot) = world.hex_dynamic(hex_id).expect("hex").owner
                && world.nation_for_slot(slot).expect("owner") == &major_nation("uk")
            {
                if coord == HexCoord::new(1, 1) {
                    world
                        .move_field_hq(&slug("uk_hq_west"), sandbox_hex_id(0, 0))
                        .expect("move uk_hq_west to London");
                }
                world
                    .set_hex_owner(hex_id, Some(major_nation("france")))
                    .expect("transfer extra UK hex to France");
            }
        }
    }
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(0, 0), 4, false)
        .expect("uk_infantry_1 occupies (0, 0)");
    world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(5, 5), 5, false)
        .expect("uk_armor_1 occupies (5, 5)");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParams {
            unit_slug: "a_france_doomed_unit",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("france"),
            command_node_slug: "france_theater_home",
            coordinate: HexCoord::new(4, 4),
        },
    );
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParams {
            unit_slug: "z_uk_surviving_ally",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("uk"),
            command_node_slug: "uk_theater_west",
            coordinate: HexCoord::new(4, 3),
        },
    );

    world
        .set_nation_morale_bps(&major_nation("france"), 0)
        .expect("collapse France");
    world
        .set_hex_owner(sandbox_hex_id(1, 2), Some(major_nation("germany")))
        .expect("Germany occupies Brussels");
    world
        .set_nation_morale_bps(&minor_nation("belgium"), 2_000)
        .expect("collapse Belgium");

    evaluate_capitulations(&mut world).expect("simultaneous France + Belgium collapse");
    world.verify_cinv6().expect("CINV-6 holds");

    assert!(
        !world
            .entities()
            .ground_units
            .contains_key("a_france_doomed_unit"),
        "doomed batch unit must be destroyed in Phase 2a"
    );
    let survivor = world
        .entities()
        .ground_units
        .get("z_uk_surviving_ally")
        .expect("surviving UK unit must evacuate intact to sole free hex (3, 3)");
    assert_eq!(
        survivor.location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(3, 3),
        }
    );
}

/// Verifies cross-side simultaneous collapse executes all Phase 2b-i transfers before Phase 2b-ii
/// global evacuation, guaranteeing zero alphabetical survival bias across Allies and Axis
/// (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_cross_side_simultaneous_collapse_has_zero_alphabetical_bias() {
    let mut bundle = campaign_sandbox_bundle();
    add_allied_france(&mut bundle);
    add_axis_italy(&mut bundle, true);
    let mut world = world_with_uk_active(bundle, 506);

    world
        .move_field_hq(&slug("uk_hq_west"), sandbox_hex_id(0, 0))
        .expect("move uk_hq_west to (0, 0)");
    world
        .move_field_hq(&slug("germany_hq_front"), sandbox_hex_id(11, 0))
        .expect("move germany_hq_front to (11, 0)");
    for row in 0..common::SANDBOX_HEIGHT {
        for column in 0..common::SANDBOX_WIDTH {
            let coord = HexCoord::new(column, row);
            let hex_id = sandbox_hex_id(column, row);
            let Some(owner_slot) = world.hex_dynamic(hex_id).expect("hex").owner else {
                continue;
            };
            let owner = world.nation_for_slot(owner_slot).expect("owner").clone();
            if owner == major_nation("uk")
                && coord != HexCoord::new(0, 0)
                && coord != HexCoord::new(5, 5)
            {
                world
                    .set_hex_owner(hex_id, Some(major_nation("france")))
                    .expect("give extra UK hex to France");
            } else if owner == major_nation("germany")
                && coord != HexCoord::new(11, 0)
                && coord != HexCoord::new(7, 5)
            {
                world
                    .set_hex_owner(hex_id, Some(major_nation("italy")))
                    .expect("give extra Germany hex to Italy");
            }
        }
    }
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(0, 0), 4, false)
        .expect("occupy (0, 0)");
    world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(5, 5), 5, false)
        .expect("occupy (5, 5)");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParams {
            unit_slug: "uk_belgium_garrison",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("uk"),
            command_node_slug: "uk_theater_west",
            coordinate: HexCoord::new(1, 2),
        },
    );
    world
        .move_ground_unit(&slug("germany_infantry_1"), sandbox_hex_id(11, 0), 4, false)
        .expect("occupy (11, 0)");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParams {
            unit_slug: "germany_port_garrison",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("germany"),
            command_node_slug: "germany_theater_west",
            coordinate: HexCoord::new(7, 5),
        },
    );

    spawn_land_unit(
        &mut world,
        LandUnitSpawnParams {
            unit_slug: "uk_displaced_on_france",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("uk"),
            command_node_slug: "uk_theater_west",
            coordinate: HexCoord::new(4, 3),
        },
    );
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParams {
            unit_slug: "germany_displaced_on_italy",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("germany"),
            command_node_slug: "germany_theater_west",
            coordinate: HexCoord::new(8, 3),
        },
    );

    world
        .set_nation_morale_bps(&major_nation("france"), 0)
        .expect("collapse France");
    world
        .set_nation_morale_bps(&major_nation("italy"), 0)
        .expect("collapse Italy");

    let report = evaluate_capitulations(&mut world).expect("cross-side collapse");
    assert_eq!(
        report.capitulated_nations,
        vec![major_nation("france"), major_nation("italy")]
    );
    world.verify_cinv6().expect("CINV-6 holds");

    assert!(
        world
            .entities()
            .ground_units
            .contains_key("uk_displaced_on_france"),
        "UK survivor on France must survive by evacuating onto conquered Italian hexes"
    );
    assert!(
        world
            .entities()
            .ground_units
            .contains_key("germany_displaced_on_italy"),
        "Germany survivor on Italy must survive by evacuating onto conquered French hexes"
    );
}

/// Verifies minor+major cascade evacuation resolves the shared batch-wide displaced set in
/// global ascending `UnitId` order rather than per-nation `[Minor, Major]` order (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_minor_major_cascade_evacuates_in_global_unit_id_order() {
    let mut world = campaign_sandbox_world(507);
    world
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("USA enters war for allied basing");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParams {
            unit_slug: "usa_alpha_on_major_uk",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("usa"),
            command_node_slug: "usa_theater_atlantic",
            coordinate: HexCoord::new(2, 2),
        },
    );
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParams {
            unit_slug: "usa_zulu_on_minor_belgium",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("usa"),
            command_node_slug: "usa_theater_atlantic",
            coordinate: HexCoord::new(1, 2),
        },
    );

    world
        .set_nation_morale_bps(&major_nation("uk"), 0)
        .expect("collapse UK");
    evaluate_capitulations(&mut world).expect("UK + minor cascade");
    world.verify_cinv6().expect("CINV-6 holds");

    assert_eq!(
        world
            .entities()
            .ground_units
            .get("usa_alpha_on_major_uk")
            .expect("lower global UnitId must claim sole safe hex")
            .location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(0, 5),
        }
    );
    assert!(
        !world
            .entities()
            .ground_units
            .contains_key("usa_zulu_on_minor_belgium"),
        "higher global UnitId must be destroyed when no safe hex remains"
    );
}

/// Verifies multi-nation batch cross-power embarked ground units aboard capitulating task forces
/// use dynamic per-nation entity queries without `UnknownEntity` or cross-power embarkation
/// errors (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_destroys_multi_nation_cross_power_embarked_units_without_unknown_entity()
{
    let mut bundle = campaign_sandbox_bundle();
    add_allied_france(&mut bundle);
    let mut world = world_with_uk_active(bundle, 508);
    world
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("USA enters war");
    spawn_port_ship(
        &mut world,
        "france_transport_1",
        "transport",
        major_nation("france"),
        "france_theater_home",
        HexCoord::new(4, 4),
    );
    world
        .assemble_task_force(
            slug("uk_task_force_1"),
            major_nation("uk"),
            slug("uk_theater_west"),
            sandbox_hex_id(4, 5),
            &[slug("uk_transport_1")],
        )
        .expect("assemble uk_task_force_1");
    world
        .assemble_task_force(
            slug("france_task_force_1"),
            major_nation("france"),
            slug("france_theater_home"),
            sandbox_hex_id(4, 5),
            &[slug("france_transport_1")],
        )
        .expect("assemble france_task_force_1");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParams {
            unit_slug: "france_embarked_on_uk",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("france"),
            command_node_slug: "france_theater_home",
            coordinate: HexCoord::new(4, 3),
        },
    );
    world
        .embark_ground_unit(&slug("france_embarked_on_uk"), &slug("uk_task_force_1"))
        .expect("embark France unit on UK task force");
    world
        .embark_ground_unit(&slug("usa_infantry_1"), &slug("uk_task_force_1"))
        .expect("embark surviving USA unit on UK task force");
    world
        .embark_ground_unit(&slug("uk_infantry_1"), &slug("france_task_force_1"))
        .expect("embark UK unit on France task force");

    world
        .set_nation_morale_bps(&major_nation("france"), 0)
        .expect("collapse France");
    world
        .set_nation_morale_bps(&major_nation("uk"), 0)
        .expect("collapse UK");
    let report = evaluate_capitulations(&mut world)
        .expect("multi-nation cross-power embarked collapse must succeed without UnknownEntity");
    assert_eq!(
        report.capitulated_nations,
        vec![
            minor_nation("belgium"),
            minor_nation("canada"),
            major_nation("france"),
            major_nation("uk"),
        ]
    );
    assert!(world.entities().task_forces.is_empty());
    assert!(!world.entities().ground_units.contains_key("usa_infantry_1"));
    world.verify_cinv6().expect("CINV-6 after batch embark");
}

/// Verifies aligned-minor capitulation sinks minor-owned `ShipRecord`s inside surviving task
/// forces via `sink_ships_in_task_force`, clearing excess embarked units and removing emptied task
/// forces (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_sinks_minor_ships_in_surviving_task_forces_and_prunes_empty_task_forces()
{
    let mut world = campaign_sandbox_world(509);
    spawn_port_ship(
        &mut world,
        "canada_transport_1",
        "transport",
        minor_nation("canada"),
        "uk_theater_west",
        HexCoord::new(5, 5),
    );
    spawn_port_ship(
        &mut world,
        "canada_destroyer_only",
        "destroyer",
        minor_nation("canada"),
        "uk_theater_west",
        HexCoord::new(5, 5),
    );
    world
        .assemble_task_force(
            slug("uk_mixed_task_force"),
            major_nation("uk"),
            slug("uk_theater_west"),
            sandbox_hex_id(4, 5),
            &[slug("uk_destroyer_1"), slug("canada_transport_1")],
        )
        .expect("assemble uk_mixed_task_force");
    world
        .embark_ground_unit(&slug("uk_infantry_1"), &slug("uk_mixed_task_force"))
        .expect("embark uk_infantry_1");
    world
        .embark_ground_unit(&slug("uk_armor_1"), &slug("uk_mixed_task_force"))
        .expect("embark uk_armor_1");
    world
        .assemble_task_force(
            slug("uk_canada_only_task_force"),
            major_nation("uk"),
            slug("uk_theater_west"),
            sandbox_hex_id(4, 5),
            &[slug("canada_destroyer_only")],
        )
        .expect("assemble uk_canada_only_task_force");

    world
        .set_hex_owner(sandbox_hex_id(0, 2), Some(major_nation("germany")))
        .expect("Germany occupies Ottawa");
    world
        .set_nation_morale_bps(&minor_nation("canada"), 2_000)
        .expect("drop Canada morale to threshold");

    let report = evaluate_capitulations(&mut world).expect("Canada capitulates while UK survives");
    assert_eq!(report.capitulated_nations, vec![minor_nation("canada")]);
    world
        .verify_cinv6()
        .expect("CINV-6 holds after sinking minor ships in surviving task forces");

    let surviving_task_force = world
        .entities()
        .task_forces
        .get("uk_mixed_task_force")
        .expect("uk_mixed_task_force survives with uk_destroyer_1");
    assert_eq!(surviving_task_force.ships.len(), 1);
    assert!(surviving_task_force.ships.contains_key("uk_destroyer_1"));
    assert!(surviving_task_force.embarked_ground_units.is_empty());
    assert!(!world.entities().ground_units.contains_key("uk_infantry_1"));
    assert!(!world.entities().ground_units.contains_key("uk_armor_1"));
    assert!(
        !world
            .entities()
            .task_forces
            .contains_key("uk_canada_only_task_force"),
        "emptied task force must be removed cleanly"
    );
}
