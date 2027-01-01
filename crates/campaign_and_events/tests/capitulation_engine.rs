//! Integration tests for `evaluate_capitulations` covering two-phase simultaneous-collapse
//! snapshots, eligibility controls, capital occupation and belligerent morale collapse,
//! controlling-major cascade, conqueror selection rules (i)–(iv), unaligned neutral collapse,
//! Phase 2a/2b surviving-ally unit and `FieldHq` evacuation, cross-side zero-bias Phase
//! 2b-i/2b-ii/2b-iii sweeps, global `UnitId` evacuation priority, cross-power embarked units,
//! surviving task-force `ShipRecord` sinking via `sink_ships_in_task_force`,
//! `FieldHq`/attachment/decision cleanup, `supply_level == 0`, and `CINV-2` visibility canaries
//! (`G-5`, `INV-2`, `INV-4`).

mod common;

use campaign_and_events::{CampaignErrorCode, annotate_campaign_events, evaluate_capitulations};
use common::{
    LandUnitSpawnParameters, SANDBOX_HEIGHT, SANDBOX_WIDTH, add_allied_france, add_axis_italy,
    add_fort_attachment, campaign_sandbox_bundle, campaign_sandbox_world, major_nation,
    make_decision_event, minor_nation, sandbox_hex_id, slug, spawn_land_unit, spawn_port_ship,
    world_with_uk_active,
};
use fog_of_war::FowSession;
use sim_core::{
    CommandNodeKind, DomainEvent, GroundUnitLocation, HexCoord, NationId, PlayableSide, WorldState,
};

/// Reassigns all land hexes currently owned by `from_power` to `to_power` except `keep_coords`.
fn reassign_power_hexes_except(
    world: &mut WorldState,
    from_power: &str,
    to_power: &str,
    keep_coords: &[HexCoord],
) {
    let source_nation = major_nation(from_power);
    let destination_nation = major_nation(to_power);
    for row in 0..SANDBOX_HEIGHT {
        for column in 0..SANDBOX_WIDTH {
            let coord = HexCoord::new(column, row);
            if keep_coords.contains(&coord) {
                continue;
            }
            let hex_id = sandbox_hex_id(column, row);
            let Some(owner_slot) = world.hex_dynamic(hex_id).expect("hex").owner else {
                continue;
            };
            if world.nation_for_slot(owner_slot).expect("owner") == &source_nation {
                world
                    .set_hex_owner(hex_id, Some(destination_nation.clone()))
                    .expect("reassign power hex");
            }
        }
    }
}

/// Resolves the current owning [`NationId`] of `coord` on `world`.
fn owner_at_coord(world: &WorldState, coord: HexCoord) -> NationId {
    let hex_id = sandbox_hex_id(coord.x, coord.y);
    let owner_slot = world
        .hex_dynamic(hex_id)
        .expect("valid hex")
        .owner
        .expect("owned land hex");
    world.nation_for_slot(owner_slot).expect("owner").clone()
}

/// Verifies `evaluate_capitulations` enforces the `MatchEnded` guard, Rule (a) interior and exact
/// threshold morale bounds (`1_500 < 2_000` and `2_000 == 2_000`), and Rule (b) belligerent
/// `morale_bps == 0` collapse without mutating `action_seq` (`G-5`, `INV-3`, `INV-4`).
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

    // Canada with occupied capital at strict interior morale 1_500 (0 < 1_500 < 2_000) capitulates.
    world
        .set_hex_owner(sandbox_hex_id(0, 2), Some(major_nation("germany")))
        .expect("Germany occupies Ottawa (0, 2)");
    world
        .set_nation_morale_bps(&minor_nation("canada"), 1_500)
        .expect("set Canada morale strictly between 0 and threshold 2_000");
    let interior_report =
        evaluate_capitulations(&mut world).expect("Canada capitulates at morale 1_500");
    assert_eq!(
        interior_report.capitulated_nations,
        vec![minor_nation("canada")]
    );
    assert!(world.diplomacy_weather().minor_nations["canada"].capitulated);
    assert!(!world.diplomacy_weather().minor_nations["belgium"].capitulated);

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

/// Table-driven negative eligibility controls verifying intact capitals at low morale and capitals
/// held by same-side allies, neutral minors, or capitulated enemies never trigger capitulation
/// (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_skips_ineligible_intact_and_non_enemy_capital_controls() {
    type SetupFn = fn(&mut WorldState);
    let cases: [(&str, SetupFn); 5] = [
        (
            "belligerent Germany with intact capital at morale 1 stays active",
            |world| {
                world
                    .set_nation_morale_bps(&major_nation("germany"), 1)
                    .expect("set Germany morale to 1");
            },
        ),
        (
            "belligerent UK with intact capital at exact threshold 2_000 stays active",
            |world| {
                world
                    .set_nation_morale_bps(&major_nation("uk"), 2_000)
                    .expect("set UK morale to exact threshold");
            },
        ),
        (
            "Belgium at morale 1_500 with capital held by same-side ally UK stays active",
            |world| {
                world
                    .set_hex_owner(sandbox_hex_id(1, 2), Some(major_nation("uk")))
                    .expect("ally UK holds Brussels");
                world
                    .set_nation_morale_bps(&minor_nation("belgium"), 1_500)
                    .expect("set Belgium morale below threshold");
            },
        ),
        (
            "Belgium at morale 1_500 with capital held by neutral minor Norway stays active",
            |world| {
                world
                    .set_hex_owner(sandbox_hex_id(1, 2), Some(minor_nation("norway")))
                    .expect("neutral Norway holds Brussels");
                world
                    .set_nation_morale_bps(&minor_nation("belgium"), 1_500)
                    .expect("set Belgium morale below threshold");
            },
        ),
        (
            "Belgium at morale 1_500 with capital held by capitulated enemy Italy stays active",
            |world| {
                world
                    .set_hex_owner(sandbox_hex_id(1, 2), Some(major_nation("italy")))
                    .expect("Italy holds Brussels");
                world
                    .capitulate_nation(&major_nation("italy"))
                    .expect("pre-capitulate Italy");
                world
                    .set_nation_morale_bps(&minor_nation("belgium"), 1_500)
                    .expect("set Belgium morale below threshold");
            },
        ),
    ];

    for (label, setup) in cases {
        let mut bundle = campaign_sandbox_bundle();
        add_axis_italy(&mut bundle, true);
        let mut world = world_with_uk_active(bundle, 502);
        setup(&mut world);
        let hash_before = world.compute_hash();
        let report = evaluate_capitulations(&mut world).expect(label);
        assert!(report.capitulated_nations.is_empty(), "{label}");
        assert!(report.events.is_empty(), "{label}");
        assert_eq!(world.compute_hash(), hash_before, "{label}");
    }
}

/// Verifies controlling-major capitulation cascades to active aligned minors in canonical
/// `[Minor ASC, Major ASC]` order and cleans up `FieldHq`s, fixed attachments, pending decisions,
/// port ships, and air wings (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_cascades_controlling_major_and_cleans_entities_attachments_decisions() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_uk_decision"),
        make_decision_event("uk", "opt_a", Vec::new()),
    );
    let mut world = world_with_uk_active(bundle, 503);
    world
        .set_pending_decision(slug("ev_uk_decision"), slug("uk"))
        .expect("register UK pending decision");
    add_fort_attachment(&mut world, "uk_coast_fort", "uk", HexCoord::new(1, 0));
    world
        .set_hex_owner(sandbox_hex_id(0, 0), Some(major_nation("germany")))
        .expect("Germany occupies London");
    world
        .set_nation_morale_bps(&major_nation("uk"), 2_000)
        .expect("drop UK morale to threshold");

    let report = evaluate_capitulations(&mut world).expect("UK + aligned minors capitulation");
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

    world.verify_cinv6().expect("CINV-6 after cascade");
    assert!(!world.entities().command_nodes.contains_key("uk_hq_west"));
    assert!(
        !world
            .entities()
            .fixed_attachments
            .contains_key("uk_coast_fort")
    );
    assert!(
        !world
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_uk_decision")
    );
    assert!(
        world
            .entities()
            .port_ships
            .values()
            .all(|ship| ship.owner_nation != major_nation("uk"))
    );
    assert!(
        world
            .entities()
            .air_wings
            .values()
            .all(|wing| wing.owner_nation != major_nation("uk"))
    );
}

/// Verifies `evaluate_capitulations` inside `FowSession::mutate_world` refreshes `CINV-2`
/// visibility cleanly and resets transferred hex `supply_level == 0` in both Axis `FowView` and
/// `Stage2ValidationView` (`G-5`, `INV-2`, `INV-4`).
#[test]
fn evaluate_capitulations_refreshes_fow_visibility_and_resets_supply_in_stage2_and_fow_views() {
    let mut world = campaign_sandbox_world(504);
    world
        .set_hex_supply_level(sandbox_hex_id(1, 0), 85)
        .expect("seed high supply on UK (1, 0)");
    world
        .set_hex_owner(sandbox_hex_id(2, 2), Some(major_nation("germany")))
        .expect("give (2, 2) to Germany");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParameters {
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

    session
        .mutate_world(|authoritative_world| {
            let capitulation_report = evaluate_capitulations(authoritative_world)?;
            let annotated = annotate_campaign_events(&capitulation_report.events);
            Ok((capitulation_report, annotated, Vec::new()))
        })
        .expect("UK capitulation in FowSession");

    assert!(
        !session
            .fow_view(&slug("allies"))
            .expect("allies after collapse")
            .spotted_ground_units
            .contains_key("germany_canary_2_2")
    );
    assert_eq!(
        session
            .fow_view(&slug("axis"))
            .expect("axis after collapse")
            .hex_view(sandbox_hex_id(1, 0))
            .expect("Axis FowView of captured (1, 0)")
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

/// Verifies conqueror selection Rule (i) awards conquered territory to the capital occupier
/// (`italy`) over lexicographically earlier surviving opposing major `germany` (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_conqueror_rule_i_prefers_capital_occupier_over_lower_axis_id() {
    let mut bundle = campaign_sandbox_bundle();
    add_axis_italy(&mut bundle, true);
    let mut world = world_with_uk_active(bundle, 505);
    world
        .set_hex_owner(sandbox_hex_id(0, 0), Some(major_nation("italy")))
        .expect("belligerent Italy occupies London");
    world
        .set_nation_morale_bps(&major_nation("uk"), 2_000)
        .expect("drop UK morale to threshold");

    let report = evaluate_capitulations(&mut world).expect("UK capitulates to occupier Italy");
    assert_eq!(
        report.capitulated_nations,
        vec![
            minor_nation("belgium"),
            minor_nation("canada"),
            major_nation("uk"),
        ]
    );
    assert_eq!(
        owner_at_coord(&world, HexCoord::new(1, 0)),
        major_nation("italy"),
        "Rule (i) must award UK territory to capital occupier Italy over lexicographically earlier Germany"
    );
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies conqueror selection Rule (ii) prefers belligerent opposing major `italy` over
/// lexicographically earlier non-belligerent `germany` when the capital is intact (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_conqueror_rule_ii_prefers_belligerent_opposing_major() {
    let mut bundle = campaign_sandbox_bundle();
    bundle
        .factions
        .major_powers
        .get_mut("germany")
        .expect("germany")
        .initial_belligerent = false;
    add_axis_italy(&mut bundle, true);
    let mut world = world_with_uk_active(bundle, 506);
    world
        .set_nation_morale_bps(&major_nation("uk"), 0)
        .expect("collapse UK with intact capital");

    let report = evaluate_capitulations(&mut world).expect("UK collapses under Rule (b)");
    assert_eq!(
        report.capitulated_nations,
        vec![
            minor_nation("belgium"),
            minor_nation("canada"),
            major_nation("uk"),
        ]
    );
    assert_eq!(
        owner_at_coord(&world, HexCoord::new(0, 0)),
        major_nation("italy"),
        "Rule (ii) must prefer belligerent Italy over non-belligerent Germany"
    );
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies unaligned neutral minor `norway` capitulates under Rule (a) when its capital is
/// occupied by a playable-side nation and morale reaches its threshold (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_collapses_unaligned_neutral_under_capital_occupation() {
    let mut world = campaign_sandbox_world(507);
    world
        .set_hex_owner(sandbox_hex_id(0, 4), Some(major_nation("germany")))
        .expect("Germany occupies Oslo (0, 4)");
    world
        .set_nation_morale_bps(&minor_nation("norway"), 3_000)
        .expect("drop Norway morale to threshold 3_000");

    let report = evaluate_capitulations(&mut world).expect("unaligned Norway capitulates");
    assert_eq!(report.capitulated_nations, vec![minor_nation("norway")]);
    assert!(world.diplomacy_weather().minor_nations["norway"].capitulated);
    assert!(report.events.contains(&DomainEvent::NationCapitulated {
        nation: minor_nation("norway"),
        victor_side: PlayableSide::Axis,
    }));
    assert!(report.events.iter().any(|event| matches!(
        event,
        DomainEvent::HexCaptured {
            hex,
            new_owner,
            ..
        } if *hex == HexCoord::new(1, 4) && *new_owner == major_nation("germany")
    )));
    assert_eq!(
        owner_at_coord(&world, HexCoord::new(1, 4)),
        major_nation("germany")
    );
    world.verify_cinv6().expect("CINV-6 after neutral collapse");
}

/// Verifies conqueror selection Rule (iii) falls back to a surviving allied major power when zero
/// opposing major powers survive (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_falls_back_to_surviving_allied_major_when_opposing_side_eliminated() {
    let mut world = campaign_sandbox_world(508);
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
    assert_eq!(
        owner_at_coord(&world, HexCoord::new(0, 0)),
        major_nation("usa")
    );
    world
        .verify_cinv6()
        .expect("CINV-6 after surviving-allied fallback");
}

/// Verifies double-extinction (Rule (iv), zero surviving major powers on either side) sets
/// `conqueror_power == None`, skips hex transfers with zero `HexCaptured` events, and preserves
/// `verify_cinv6()` (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_skips_hex_transfers_on_double_extinction() {
    let mut world = campaign_sandbox_world(509);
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
    assert_eq!(
        owner_at_coord(&world, HexCoord::new(11, 0)),
        major_nation("germany")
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
    let mut world = world_with_uk_active(bundle, 510);

    world
        .move_field_hq(&slug("uk_hq_west"), sandbox_hex_id(0, 0))
        .expect("move uk_hq_west to London");
    reassign_power_hexes_except(
        &mut world,
        "uk",
        "france",
        &[
            HexCoord::new(0, 0),
            HexCoord::new(3, 3),
            HexCoord::new(5, 5),
        ],
    );
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(0, 0), 4, false)
        .expect("uk_infantry_1 occupies (0, 0)");
    world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(5, 5), 5, false)
        .expect("uk_armor_1 occupies (5, 5)");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParameters {
            unit_slug: "a_france_doomed_unit",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("france"),
            command_node_slug: "france_theater_home",
            coordinate: HexCoord::new(4, 4),
        },
    );
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParameters {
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
    assert_eq!(
        world
            .entities()
            .ground_units
            .get("z_uk_surviving_ally")
            .expect("surviving UK unit must evacuate intact to sole free hex (3, 3)")
            .location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(3, 3),
        }
    );
}

/// Verifies Phase 2b-ii evacuates surviving-ally `FieldHq`s in global ascending `CommandNodeId`
/// order, prefers farther empty hexes over closer occupied hexes, stacks onto closer occupied
/// hexes once empty hexes fill, and excludes previously capitulated and batch nations' hexes
/// (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_evacuates_surviving_ally_field_hqs_in_id_order_excluding_inactive_hexes()
{
    let mut bundle = campaign_sandbox_bundle();
    add_allied_france(&mut bundle);
    let mut world = world_with_uk_active(bundle, 511);

    // Pre-capitulate Canada owning (3, 2) right next to (4, 3) so it would win if not excluded.
    world
        .destroy_ground_unit(&slug("canada_infantry_1"))
        .expect("remove Canada unit");
    world
        .set_hex_owner(sandbox_hex_id(3, 2), Some(minor_nation("canada")))
        .expect("give (3, 2) to Canada");
    world
        .capitulate_nation(&minor_nation("canada"))
        .expect("pre-capitulate Canada");

    // Leave UK owning strictly empty (0, 0) (farther) and HQ-occupied (3, 3) (closer to (4, 3)).
    world
        .remove_port_ship(&slug("uk_destroyer_1"))
        .expect("remove uk_destroyer_1");
    world
        .remove_port_ship(&slug("uk_transport_1"))
        .expect("remove uk_transport_1");
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(0, 0), 4, false)
        .expect("move uk_infantry_1 to (0, 0)");
    world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(3, 3), 5, false)
        .expect("move uk_armor_1 to (3, 3)");
    world
        .move_field_hq(&slug("uk_hq_west"), sandbox_hex_id(3, 3))
        .expect("place uk_hq_west on closer (3, 3)");
    reassign_power_hexes_except(
        &mut world,
        "uk",
        "france",
        &[HexCoord::new(0, 0), HexCoord::new(3, 3)],
    );
    world
        .add_field_hq(
            slug("uk_hq_alpha"),
            slug("uk"),
            slug("uk_theater_west"),
            sandbox_hex_id(4, 3),
        )
        .expect("place uk_hq_alpha on France (4, 3)");
    world
        .add_field_hq(
            slug("uk_hq_beta"),
            slug("uk"),
            slug("uk_theater_west"),
            sandbox_hex_id(4, 3),
        )
        .expect("place uk_hq_beta on France (4, 3)");
    world
        .verify_cinv6()
        .expect("pre-capitulation setup satisfies CINV-6");

    world
        .set_nation_morale_bps(&major_nation("france"), 0)
        .expect("collapse France");
    world
        .set_hex_owner(sandbox_hex_id(1, 2), Some(major_nation("germany")))
        .expect("Germany occupies Brussels");
    world
        .set_nation_morale_bps(&minor_nation("belgium"), 2_000)
        .expect("collapse Belgium in same Phase-1 batch");

    evaluate_capitulations(&mut world).expect("France + Belgium collapse with UK FieldHqs");
    world
        .verify_cinv6()
        .expect("CINV-6 after FieldHq evacuation");

    assert_eq!(
        world.entities().command_nodes["uk_hq_alpha"].kind,
        CommandNodeKind::FieldHq {
            hex: HexCoord::new(0, 0),
        },
        "uk_hq_alpha (first by ID) must choose empty (0, 0), excluding capitulated Canada (3, 2)"
    );
    assert_eq!(
        world.entities().command_nodes["uk_hq_beta"].kind,
        CommandNodeKind::FieldHq {
            hex: HexCoord::new(3, 3),
        },
        "uk_hq_beta (second by ID) must stack onto closer occupied (3, 3) once (0, 0) fills"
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
    let mut world = world_with_uk_active(bundle, 512);

    world
        .move_field_hq(&slug("uk_hq_west"), sandbox_hex_id(0, 0))
        .expect("move uk_hq_west to (0, 0)");
    world
        .move_field_hq(&slug("germany_hq_front"), sandbox_hex_id(11, 0))
        .expect("move germany_hq_front to (11, 0)");
    reassign_power_hexes_except(
        &mut world,
        "uk",
        "france",
        &[HexCoord::new(0, 0), HexCoord::new(5, 5)],
    );
    reassign_power_hexes_except(
        &mut world,
        "germany",
        "italy",
        &[HexCoord::new(11, 0), HexCoord::new(7, 5)],
    );
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(0, 0), 4, false)
        .expect("occupy (0, 0)");
    world
        .move_ground_unit(&slug("uk_armor_1"), sandbox_hex_id(5, 5), 5, false)
        .expect("occupy (5, 5)");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParameters {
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
        LandUnitSpawnParameters {
            unit_slug: "germany_port_garrison",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("germany"),
            command_node_slug: "germany_theater_west",
            coordinate: HexCoord::new(7, 5),
        },
    );
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParameters {
            unit_slug: "uk_displaced_on_france",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("uk"),
            command_node_slug: "uk_theater_west",
            coordinate: HexCoord::new(4, 3),
        },
    );
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParameters {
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
            .contains_key("uk_displaced_on_france")
    );
    assert!(
        world
            .entities()
            .ground_units
            .contains_key("germany_displaced_on_italy")
    );
}

/// Verifies minor+major cascade evacuation resolves the shared batch-wide displaced set in
/// global ascending `UnitId` order rather than per-nation `[Minor, Major]` order (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_minor_major_cascade_evacuates_in_global_unit_id_order() {
    let mut world = campaign_sandbox_world(513);
    world
        .set_nation_belligerent_true(&major_nation("usa"))
        .expect("USA enters war for allied basing");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParameters {
            unit_slug: "usa_alpha_on_major_uk",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("usa"),
            command_node_slug: "usa_theater_atlantic",
            coordinate: HexCoord::new(2, 2),
        },
    );
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParameters {
            unit_slug: "usa_zulu_on_minor_belgium",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("usa"),
            command_node_slug: "usa_theater_atlantic",
            coordinate: HexCoord::new(1, 2),
        },
    );

    world
        .set_nation_morale_bps(&minor_nation("belgium"), 0)
        .expect("make Belgium directly eligible alongside UK while USA survives");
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
    let mut world = world_with_uk_active(bundle, 514);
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
        LandUnitSpawnParameters {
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
        .set_nation_morale_bps(&minor_nation("belgium"), 0)
        .expect("make Belgium directly eligible alongside UK while USA survives");
    world
        .set_nation_morale_bps(&minor_nation("canada"), 0)
        .expect("make Canada directly eligible alongside UK while USA survives");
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
    let mut world = campaign_sandbox_world(515);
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

/// Verifies `evaluate_capitulations` destroys a displaced unit owned by a previously capitulated
/// major power (outside the current batch) instead of relocating it onto that nation's remaining
/// capitulated hex (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_destroys_displaced_unit_of_previously_capitulated_major() {
    let mut bundle = campaign_sandbox_bundle();
    add_allied_france(&mut bundle);
    let mut world = world_with_uk_active(bundle, 516);

    // Give (4, 3) to Belgium while France keeps (4, 4), place a French unit on (4, 3), and
    // pre-capitulate France outside the upcoming capitulation batch.
    world
        .set_hex_owner(sandbox_hex_id(4, 3), Some(minor_nation("belgium")))
        .expect("assign (4, 3) to Belgium");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParameters {
            unit_slug: "france_remnant_on_belgium",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("france"),
            command_node_slug: "france_theater_home",
            coordinate: HexCoord::new(4, 3),
        },
    );
    world
        .capitulate_nation(&major_nation("france"))
        .expect("pre-capitulate France outside batch");
    world
        .verify_cinv6()
        .expect("pre-capitulation setup with capitulated France remnant satisfies CINV-6");

    // Capitulate Belgium alone (Germany conquers Belgium's hex (4, 3), displacing France's unit).
    world
        .set_hex_owner(sandbox_hex_id(1, 2), Some(major_nation("germany")))
        .expect("Germany occupies Brussels");
    world
        .set_nation_morale_bps(&minor_nation("belgium"), 2_000)
        .expect("drop Belgium morale to threshold");

    let report = evaluate_capitulations(&mut world).expect("Belgium capitulation succeeds");
    assert_eq!(report.capitulated_nations, vec![minor_nation("belgium")]);
    assert_eq!(
        owner_at_coord(&world, HexCoord::new(4, 3)),
        major_nation("germany")
    );
    assert_eq!(
        owner_at_coord(&world, HexCoord::new(4, 4)),
        major_nation("france")
    );
    assert!(
        !world
            .entities()
            .ground_units
            .contains_key("france_remnant_on_belgium"),
        "displaced unit owned by previously capitulated France must be destroyed, not relocated"
    );
    assert!(world.ground_unit_at_coord(HexCoord::new(4, 4)).is_none());
    world
        .verify_cinv6()
        .expect("CINV-6 holds after destroying capitulated-nation remnant");
}

/// Verifies valid active neighbor: when `evaluate_capitulations` transfers a hex holding an active
/// non-belligerent aligned minor's ground unit, that unit evacuates onto its own remaining active
/// hex (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_evacuates_active_minor_unit_onto_own_remaining_hex() {
    let mut world = campaign_sandbox_world(517);
    world
        .align_or_spawn_minor_nation(&slug("norway"), &slug("usa"), None)
        .expect("align Norway under non-belligerent USA");
    world
        .set_hex_owner(sandbox_hex_id(0, 3), Some(minor_nation("belgium")))
        .expect("assign (0, 3) to Belgium");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParameters {
            unit_slug: "norway_active_on_belgium",
            unit_type_slug: "infantry_div",
            owner_nation: minor_nation("norway"),
            command_node_slug: "minor_theater_norway",
            coordinate: HexCoord::new(0, 3),
        },
    );
    world
        .verify_cinv6()
        .expect("pre-capitulation setup satisfies CINV-6");

    world
        .set_hex_owner(sandbox_hex_id(1, 2), Some(major_nation("germany")))
        .expect("Germany occupies Brussels");
    world
        .set_nation_morale_bps(&minor_nation("belgium"), 2_000)
        .expect("drop Belgium morale to threshold");

    let report = evaluate_capitulations(&mut world).expect("Belgium capitulation succeeds");
    assert_eq!(report.capitulated_nations, vec![minor_nation("belgium")]);
    assert_eq!(
        world
            .entities()
            .ground_units
            .get("norway_active_on_belgium")
            .expect("active Norway unit must evacuate onto its own remaining active hex")
            .location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(0, 4),
        }
    );
    world
        .verify_cinv6()
        .expect("CINV-6 holds after active minor evacuation");
}

/// Collects expected canonical `HexCaptured` and `NationCapitulated` events plus transferred
/// coordinates for `cascade_order` before `evaluate_capitulations` runs.
fn collect_expected_cascade_events(
    world: &WorldState,
    cascade_order: &[NationId],
    conqueror: &NationId,
    victor_side: PlayableSide,
) -> (Vec<DomainEvent>, Vec<HexCoord>) {
    let mut expected_events = Vec::new();
    let mut transferred_coordinates = Vec::new();
    for nation in cascade_order {
        for row in 0..SANDBOX_HEIGHT {
            for column in 0..SANDBOX_WIDTH {
                let coordinate = HexCoord::new(column, row);
                let hex_id = sandbox_hex_id(column, row);
                let static_hex = world
                    .static_scenario()
                    .static_hex(hex_id)
                    .expect("valid sandbox hex");
                if !static_hex.terrain.is_land() {
                    continue;
                }
                let Some(owner_slot) = world.hex_dynamic(hex_id).expect("hex dynamic").owner else {
                    continue;
                };
                if world.nation_for_slot(owner_slot).expect("owner nation") == nation {
                    transferred_coordinates.push(coordinate);
                    expected_events.push(DomainEvent::HexCaptured {
                        hex: coordinate,
                        old_owner: Some(nation.clone()),
                        new_owner: conqueror.clone(),
                        has_port: static_hex.port_level > 0,
                        has_airfield: static_hex.airfield_level > 0,
                    });
                }
            }
        }
    }
    for nation in cascade_order {
        expected_events.push(DomainEvent::NationCapitulated {
            nation: nation.clone(),
            victor_side,
        });
    }
    (expected_events, transferred_coordinates)
}

/// Verifies a major power controlling multiple aligned minors (`belgium` and `canada`) cascades in
/// canonical `[Minor ASC, Major ASC]` order and emits every `HexCaptured` (in `[Minor ASC, Major
/// ASC]` / ascending `HexId` order) followed by `NationCapitulated` in exact canonical order
/// (`G-5`, `INV-1`, `INV-4`).
#[test]
fn evaluate_capitulations_multi_minor_cascade_emits_canonical_hex_and_capitulation_order() {
    let mut world = campaign_sandbox_world(518);
    // Give Belgium a second hex (2, 3) and Canada a second hex (3, 2) so hex IDs interleave
    // across UK (HexId 0), Canada (HexId 24, 27), and Belgium (HexId 25, 38).
    world
        .set_hex_owner(sandbox_hex_id(2, 3), Some(minor_nation("belgium")))
        .expect("assign (2, 3) to Belgium");
    world
        .set_hex_owner(sandbox_hex_id(3, 2), Some(minor_nation("canada")))
        .expect("assign (3, 2) to Canada");

    let cascade_order = [
        minor_nation("belgium"),
        minor_nation("canada"),
        major_nation("uk"),
    ];
    let (expected_events, transferred_coordinates) = collect_expected_cascade_events(
        &world,
        &cascade_order,
        &major_nation("germany"),
        PlayableSide::Axis,
    );

    world
        .set_nation_morale_bps(&major_nation("uk"), 0)
        .expect("collapse belligerent UK");
    let report = evaluate_capitulations(&mut world).expect("UK multi-minor cascade");

    assert_eq!(report.capitulated_nations, cascade_order.to_vec());
    assert_eq!(
        report.events, expected_events,
        "all HexCaptured and NationCapitulated events must follow [Minor ASC, Major ASC] and ascending HexId order"
    );
    // Explicitly pin the outer-order boundary: Belgium (1, 2), (2, 3) precede Canada (0, 2), (3, 2),
    // which precede UK's lower HexId (0, 0).
    let captured_coordinates: Vec<HexCoord> = report
        .events
        .iter()
        .filter_map(|event| match event {
            DomainEvent::HexCaptured { hex, .. } => Some(*hex),
            _ => None,
        })
        .collect();
    assert_eq!(
        &captured_coordinates[..5],
        &[
            HexCoord::new(1, 2),
            HexCoord::new(2, 3),
            HexCoord::new(0, 2),
            HexCoord::new(3, 2),
            HexCoord::new(0, 0),
        ]
    );
    for coordinate in transferred_coordinates {
        assert_eq!(owner_at_coord(&world, coordinate), major_nation("germany"));
    }
    world
        .verify_cinv6()
        .expect("CINV-6 holds after multi-minor cascade");
}

/// Verifies neutral minor `norway` collapsing in the same batch as its sole opposing occupier
/// `germany` triggers conqueror Rule (iv) (`None`) even while Allies majors `uk` and `usa` survive
/// (Rule (iii) side mismatch), leaving Norway's remaining hex untransferred (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_skips_neutral_minor_transfer_under_rule_iv_with_other_side_surviving() {
    let mut world = campaign_sandbox_world(519);
    world
        .set_hex_owner(sandbox_hex_id(0, 4), Some(major_nation("germany")))
        .expect("Germany occupies Oslo (0, 4)");
    world
        .set_nation_morale_bps(&minor_nation("norway"), 3_000)
        .expect("drop Norway morale to threshold 3_000");
    world
        .set_nation_morale_bps(&major_nation("germany"), 0)
        .expect("collapse sole Axis major Germany in the same batch");

    let report =
        evaluate_capitulations(&mut world).expect("simultaneous Norway + Germany collapse");
    assert_eq!(
        report.capitulated_nations,
        vec![minor_nation("norway"), major_nation("germany")]
    );
    assert!(world.diplomacy_weather().minor_nations["norway"].capitulated);
    assert!(world.diplomacy_weather().major_powers["germany"].capitulated);
    assert_eq!(
        owner_at_coord(&world, HexCoord::new(1, 4)),
        minor_nation("norway"),
        "Rule (iv) must skip transferring neutral Norway's hex to surviving Allies powers UK or USA"
    );
    assert!(
        !report.events.iter().any(|event| matches!(
            event,
            DomainEvent::HexCaptured { old_owner, .. } if old_owner.as_ref() == Some(&minor_nation("norway"))
        )),
        "zero HexCaptured events may transfer neutral Norway's territory under Rule (iv)"
    );
    assert!(report.events.contains(&DomainEvent::NationCapitulated {
        nation: minor_nation("norway"),
        victor_side: PlayableSide::Axis,
    }));
    assert!(report.events.contains(&DomainEvent::NationCapitulated {
        nation: major_nation("germany"),
        victor_side: PlayableSide::Allies,
    }));
    world
        .verify_cinv6()
        .expect("CINV-6 holds after neutral Rule (iv) skip");
}

/// Verifies that when `france` capitulates while belligerent `uk` survives, France-controlled
/// `norway` (not directly eligible) transfers to `uk` with its ground unit, port ship, and hexes
/// intact before France's `FieldHq` is removed, emitting `MinorAligned` (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_transfers_surviving_minor_to_allied_major_before_hq_removal() {
    let mut bundle = campaign_sandbox_bundle();
    add_allied_france(&mut bundle);
    let mut world = world_with_uk_active(bundle, 520);
    world
        .add_field_hq(
            slug("france_hq_west"),
            slug("france"),
            slug("france_theater_home"),
            sandbox_hex_id(4, 3),
        )
        .expect("add France FieldHq");
    world
        .align_or_spawn_minor_nation(
            &slug("norway"),
            &slug("france"),
            Some(slug("france_hq_west")),
        )
        .expect("align Norway under France FieldHq");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParameters {
            unit_slug: "norway_guard_1",
            unit_type_slug: "infantry_div",
            owner_nation: minor_nation("norway"),
            command_node_slug: "france_hq_west",
            coordinate: HexCoord::new(0, 4),
        },
    );
    spawn_port_ship(
        &mut world,
        "norway_destroyer_1",
        "destroyer",
        minor_nation("norway"),
        "france_hq_west",
        HexCoord::new(4, 4),
    );
    world
        .set_nation_morale_bps(&major_nation("france"), 0)
        .expect("collapse France while UK fights on");

    let report = evaluate_capitulations(&mut world).expect("France capitulation transfers Norway");
    assert_eq!(report.capitulated_nations, vec![major_nation("france")]);
    assert!(world.diplomacy_weather().major_powers["france"].capitulated);
    assert!(!world.diplomacy_weather().minor_nations["norway"].capitulated);
    assert_eq!(
        world.diplomacy_weather().minor_nations["norway"].controlling_major_power,
        Some(slug("uk"))
    );
    assert_eq!(
        owner_at_coord(&world, HexCoord::new(0, 4)),
        minor_nation("norway")
    );
    assert!(world.entities().ground_units.contains_key("norway_guard_1"));
    assert!(
        world
            .entities()
            .port_ships
            .contains_key("norway_destroyer_1")
    );
    assert!(
        !world
            .entities()
            .command_nodes
            .contains_key("france_hq_west")
    );
    assert!(report.events.iter().any(|event| matches!(
        event,
        DomainEvent::MinorAligned {
            minor_nation_id,
            controlling_major_power,
            ..
        } if minor_nation_id == &slug("norway") && controlling_major_power == &slug("uk")
    )));
    world
        .verify_cinv6()
        .expect("CINV-6 holds after surviving minor transfer");
}

/// Verifies that a directly eligible minor still capitulates alongside its controller even while a
/// surviving allied major receives another non-eligible minor (`G-5`, `INV-4`).
#[test]
fn evaluate_capitulations_cascades_minor_only_when_no_matching_belligerent_ally_survives() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.factions.major_powers.remove("uk");
    bundle
        .oob
        .command_nodes
        .retain(|_, node| node.major_power_id != slug("uk"));
    bundle.roles.power_roles.remove("uk");
    bundle.economy.initial_stockpiles.remove("uk");
    bundle
        .oob
        .ground_units
        .retain(|_, unit| unit.owner_nation != major_nation("uk"));
    bundle
        .oob
        .port_ships
        .retain(|_, ship| ship.owner_nation != major_nation("uk"));
    bundle
        .oob
        .air_wings
        .retain(|_, wing| wing.owner_nation != major_nation("uk"));
    bundle.oob.ground_units.retain(|_, unit| {
        unit.owner_nation != minor_nation("canada") && unit.owner_nation != minor_nation("belgium")
    });
    bundle.oob.port_ships.retain(|_, ship| {
        ship.owner_nation != minor_nation("canada") && ship.owner_nation != minor_nation("belgium")
    });
    bundle.factions.minor_nations.remove("canada");
    bundle.factions.minor_nations.remove("belgium");
    for hex_override in bundle.map.hex_overrides.values_mut() {
        if matches!(
            hex_override.initial_owner.as_ref(),
            Some(owner) if owner == &major_nation("uk")
                || owner == &minor_nation("canada")
                || owner == &minor_nation("belgium")
        ) {
            hex_override.initial_owner = Some(major_nation("usa"));
        }
    }
    add_allied_france(&mut bundle);
    let mut world = common::world_with_active_power(bundle, 521, PlayableSide::Allies, "france");
    world
        .align_or_spawn_minor_nation(&slug("norway"), &slug("france"), None)
        .expect("align belligerent Norway under France while USA is pre-war");
    world
        .set_nation_morale_bps(&major_nation("france"), 0)
        .expect("collapse France with only non-belligerent USA remaining");

    let report = evaluate_capitulations(&mut world)
        .expect("France + Norway cascade with no belligerent ally");
    assert_eq!(
        report.capitulated_nations,
        vec![minor_nation("norway"), major_nation("france")]
    );
    assert!(world.diplomacy_weather().minor_nations["norway"].capitulated);
    assert!(!world.diplomacy_weather().major_powers["usa"].capitulated);
    world
        .verify_cinv6()
        .expect("CINV-6 holds after last-belligerent-major cascade");
}
