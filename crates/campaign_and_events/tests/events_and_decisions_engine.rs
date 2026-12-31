//! Integration tests for `evaluate_campaign_events` and `resolve_expired_pending_decisions`
//! across all 11 `EventEffect` variants, `SetBelligerent` propagation and no-ops, deferred FIFO
//! `SpawnMinorNation` mobilization, two-sub-pass `TransferHexes` (hostile, friendly, no-op,
//! `FieldHq` evacuation and reparenting), `SpawnUnit` (ground/naval/air + `owner_default` +
//! removed `FieldHq`), `one_shot` vs recurring events, multi-option timeout defaults, pass-wide
//! cumulative headroom and calendar overflow atomicity, and `CINV-2` visibility canaries (`G-3`,
//! `G-4`, `INV-2`, `INV-4`, `INV-5`).

mod common;

use campaign_and_events::{
    CampaignErrorCode, annotate_campaign_events, evaluate_campaign_events, execute_campaign_action,
    resolve_expired_pending_decisions,
};
use common::{
    AlignedMinorParameters, LandUnitSpawnParameters, add_aligned_minor, add_allied_france,
    add_axis_italy, add_fort_attachment, add_italy_minor_albania, add_spawnable_czech,
    campaign_sandbox_bundle, composite_with_campaign, live_entity_count, major_nation,
    make_decision_event, make_multi_option_decision_event, material_map, minor_nation,
    sandbox_hex_id, set_power_stockpile, slug, spawn_air_wing, spawn_land_unit, spawn_port_ship,
    with_checkpoint_override, world_with_uk_active,
};
use fog_of_war::{FowErrorCode, FowSession};
use scenario_schema::{DeclarativeEventDef, EventEffect, MobilizationUnitDef};
use sim_core::{
    CampaignAction, CommandNodeKind, CommandableEntityRef, ConditionExpr, DomainEvent,
    GroundUnitLocation, HexCoord, MAX_JS_SAFE_INT, PlayableSide, TurnAction,
};

/// Adds a second aligned minor `croatia` under `italy` owning `(9, 2)`.
fn add_italy_minor_croatia(bundle: &mut sim_core::ScenarioBundle, initial_belligerent: bool) {
    add_aligned_minor(
        bundle,
        AlignedMinorParameters {
            minor_slug: "croatia",
            side_slug: "axis",
            controller_slug: "italy",
            default_command_node_slug: "italy_theater_med",
            initial_belligerent,
            capital_coord: HexCoord::new(9, 2),
            city_name: "Zagreb",
            victory_points: 1,
            weather_zone_slug: Some("continental"),
        },
    );
}

/// Builds a sandbox bundle with two multi-option UK pending-decision spawn events (`ev_dec_a`,
/// `ev_dec_b`) where `default_option_id = opt_beta` (non-first!) spawns 2 units each, plus one
/// Germany pending decision (`ev_dec_other_power`).
fn bundle_with_two_multi_option_uk_decisions() -> sim_core::ScenarioBundle {
    let mut bundle = campaign_sandbox_bundle();
    for (event_slug, alpha_flag, beta_coords) in [
        (
            "ev_dec_a",
            "alpha_a_must_not_run",
            [HexCoord::new(1, 0), HexCoord::new(2, 0)],
        ),
        (
            "ev_dec_b",
            "alpha_b_must_not_run",
            [HexCoord::new(3, 0), HexCoord::new(0, 1)],
        ),
    ] {
        let beta_effects: Vec<EventEffect> = beta_coords
            .into_iter()
            .map(|coordinate| EventEffect::SpawnUnit {
                unit: MobilizationUnitDef {
                    unit_type_id: slug("infantry_div"),
                    hex: coordinate,
                },
                owner_nation: major_nation("uk"),
                command_node_id: Some(slug("uk_theater_west")),
            })
            .collect();
        bundle.events.events.insert(
            slug(event_slug),
            make_multi_option_decision_event(
                "uk",
                "opt_beta",
                vec![
                    (
                        "opt_alpha",
                        vec![EventEffect::SetDecisionFlag {
                            flag: alpha_flag.to_owned(),
                            value: true,
                        }],
                    ),
                    ("opt_beta", beta_effects),
                ],
                99,
            ),
        );
    }
    bundle.events.events.insert(
        slug("ev_dec_other_power"),
        make_decision_event("germany", "opt_keep", Vec::new()),
    );
    bundle
}

/// Verifies phase entrypoints enforce `MatchEnded`, unknown/capitulated `power` guards, and do
/// not require a matching `active_power` (`G-4`, `INV-3`).
#[test]
fn event_phase_guards_reject_ended_match_and_invalid_powers_while_allowing_non_active_power() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_germany_timeout"),
        make_decision_event(
            "germany",
            "opt_default",
            vec![EventEffect::SetDecisionFlag {
                flag: "germany_timed_out".to_owned(),
                value: true,
            }],
        ),
    );
    let mut world = world_with_uk_active(bundle, 401);
    world
        .set_pending_decision(slug("ev_germany_timeout"), slug("germany"))
        .expect("register Germany pending decision");

    let report = resolve_expired_pending_decisions(&mut world, &slug("germany"))
        .expect("resolve_expired_pending_decisions must not require active_power match");
    assert!(report.triggered_events.is_empty());
    assert!(report.registered_decisions.is_empty());
    assert_eq!(report.resolved_decisions, vec![slug("ev_germany_timeout")]);
    assert_eq!(
        world
            .diplomacy_weather()
            .decision_flags
            .get("germany_timed_out"),
        Some(&true)
    );

    let hash_before = world.compute_hash();
    assert_eq!(
        resolve_expired_pending_decisions(&mut world, &slug("unknown_power"))
            .expect_err("unknown power must fail with PreconditionFailed")
            .code,
        CampaignErrorCode::PreconditionFailed
    );
    assert_eq!(world.compute_hash(), hash_before);

    world
        .capitulate_nation(&major_nation("usa"))
        .expect("capitulate USA");
    assert_eq!(
        resolve_expired_pending_decisions(&mut world, &slug("usa"))
            .expect_err("capitulated power must fail with InactivePower")
            .code,
        CampaignErrorCode::InactivePower
    );

    world
        .set_victor(PlayableSide::Allies)
        .expect("declare victor");
    let ended_hash = world.compute_hash();
    assert_eq!(
        evaluate_campaign_events(&mut world)
            .expect_err("ended match must fail evaluate_campaign_events")
            .code,
        CampaignErrorCode::MatchEnded
    );
    assert_eq!(
        resolve_expired_pending_decisions(&mut world, &slug("uk"))
            .expect_err("ended match must fail resolve_expired_pending_decisions")
            .code,
        CampaignErrorCode::MatchEnded
    );
    assert_eq!(world.compute_hash(), ended_hash);
}

/// Verifies `EventEffect::SetBelligerent` flips a non-belligerent major power (or flips a minor's
/// non-belligerent controller first) and emits `WarEntered` in ascending `MinorNationId` order
/// (`G-3`, `G-4`, `INV-5`).
#[test]
fn set_belligerent_propagates_major_and_minor_in_ascending_order() {
    for (label, target_nation) in [
        (
            "SetBelligerent on non-belligerent major Italy",
            major_nation("italy"),
        ),
        (
            "SetBelligerent on non-belligerent minor Croatia flips Italy first",
            minor_nation("croatia"),
        ),
    ] {
        let mut bundle = campaign_sandbox_bundle();
        add_axis_italy(&mut bundle, false);
        add_italy_minor_albania(&mut bundle, false);
        add_italy_minor_croatia(&mut bundle, false);
        bundle.events.events.insert(
            slug("ev_italy_enters"),
            DeclarativeEventDef {
                one_shot: true,
                condition: ConditionExpr::TurnAtLeast { turn: 1 },
                decision_prompt: None,
                effects: vec![EventEffect::SetBelligerent {
                    nation: target_nation,
                    belligerent: true,
                }],
            },
        );
        let mut world = world_with_uk_active(bundle, 402);
        let report = evaluate_campaign_events(&mut world).expect(label);
        assert_eq!(
            report.events,
            vec![
                DomainEvent::WarEntered {
                    nation: major_nation("italy"),
                    side_id: slug("axis"),
                },
                DomainEvent::WarEntered {
                    nation: minor_nation("albania"),
                    side_id: slug("axis"),
                },
                DomainEvent::WarEntered {
                    nation: minor_nation("croatia"),
                    side_id: slug("axis"),
                },
            ],
            "{label}"
        );
        assert!(world.diplomacy_weather().major_powers["italy"].belligerent);
        assert!(world.diplomacy_weather().minor_nations["albania"].belligerent);
        assert!(world.diplomacy_weather().minor_nations["croatia"].belligerent);
    }
}

/// Verifies `EventEffect::SetBelligerent` gracefully no-ops with zero `WarEntered` events for
/// already-belligerent, capitulated, and capitulated-controller targets (`G-4`, `INV-5`).
#[test]
fn set_belligerent_graceful_noops_emit_no_events_and_preserve_state() {
    let mut bundle = campaign_sandbox_bundle();
    add_allied_france(&mut bundle);
    add_axis_italy(&mut bundle, false);
    add_italy_minor_albania(&mut bundle, false);
    bundle.events.events.insert(
        slug("ev_belligerent_noops"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![
                EventEffect::SetBelligerent {
                    nation: major_nation("uk"),
                    belligerent: true,
                },
                EventEffect::SetBelligerent {
                    nation: minor_nation("canada"),
                    belligerent: true,
                },
                EventEffect::SetBelligerent {
                    nation: major_nation("france"),
                    belligerent: true,
                },
                EventEffect::SetBelligerent {
                    nation: minor_nation("belgium"),
                    belligerent: true,
                },
                EventEffect::SetBelligerent {
                    nation: minor_nation("albania"),
                    belligerent: true,
                },
            ],
        },
    );
    let mut world = world_with_uk_active(bundle, 403);
    world
        .capitulate_nation(&major_nation("france"))
        .expect("capitulate France");
    world
        .capitulate_nation(&minor_nation("belgium"))
        .expect("capitulate Belgium");
    world
        .capitulate_nation(&major_nation("italy"))
        .expect("capitulate Italy while Albania stays non-belligerent");

    let report = evaluate_campaign_events(&mut world).expect("graceful SetBelligerent no-ops");
    assert_eq!(report.triggered_events, vec![slug("ev_belligerent_noops")]);
    assert!(report.events.is_empty());
    assert!(!world.diplomacy_weather().minor_nations["albania"].belligerent);
}

/// Verifies `evaluate_campaign_events` applies `AlignMinor`, `DeclareWar`, non-clamping and
/// clamping `AdjustMorale`/`AdjustMobilization`, `SetDecisionFlag`, and `GrantResources`
/// (`MAX_JS_SAFE_INT` saturation without clobbering unrelated stockpile fields) (`G-3`, `G-4`,
/// `INV-5`).
#[test]
fn evaluate_campaign_events_applies_diplomacy_gauges_and_grant_resources_saturation() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_gauges_and_aid"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![
                EventEffect::AlignMinor {
                    minor_nation: slug("norway"),
                    controlling_major_power: slug("uk"),
                },
                EventEffect::DeclareWar {
                    aggressor: slug("usa"),
                    target: major_nation("germany"),
                },
                EventEffect::AdjustMorale {
                    nation: major_nation("uk"),
                    delta_bps: 5_000,
                },
                EventEffect::AdjustMorale {
                    nation: minor_nation("belgium"),
                    delta_bps: -9_000,
                },
                EventEffect::AdjustMobilization {
                    nation: major_nation("usa"),
                    delta_bps: 750,
                },
                EventEffect::AdjustMobilization {
                    nation: minor_nation("canada"),
                    delta_bps: -500,
                },
                EventEffect::AdjustMobilization {
                    nation: major_nation("uk"),
                    delta_bps: 9_000,
                },
                EventEffect::AdjustMobilization {
                    nation: minor_nation("belgium"),
                    delta_bps: -9_000,
                },
                EventEffect::SetDecisionFlag {
                    flag: "aid_delivered".to_owned(),
                    value: true,
                },
                EventEffect::GrantResources {
                    major_power: slug("uk"),
                    materials: material_map(&[("steel", 1_000)]),
                    fuel: 1_000,
                    manpower: 1_000,
                },
            ],
        },
    );

    let mut world = world_with_uk_active(bundle, 404);
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 120), ("steel", MAX_JS_SAFE_INT - 5)]),
        MAX_JS_SAFE_INT - 2,
        MAX_JS_SAFE_INT - 1,
        42,
        7_500,
    );

    let report = evaluate_campaign_events(&mut world).expect("gauges and aid event");
    assert_eq!(report.triggered_events, vec![slug("ev_gauges_and_aid")]);
    assert!(world.diplomacy_weather().major_powers["usa"].belligerent);
    assert_eq!(
        world.diplomacy_weather().minor_nations["norway"].controlling_major_power,
        Some(slug("uk"))
    );
    assert_eq!(
        world.diplomacy_weather().major_powers["uk"].morale_bps,
        10_000
    );
    assert_eq!(
        world.diplomacy_weather().minor_nations["belgium"].morale_bps,
        0
    );
    assert_eq!(
        world.diplomacy_weather().major_powers["usa"].mobilization_bps,
        3_750
    );
    assert_eq!(
        world.diplomacy_weather().minor_nations["canada"].mobilization_bps,
        4_500
    );
    assert_eq!(
        world.diplomacy_weather().major_powers["uk"].mobilization_bps,
        10_000
    );
    assert_eq!(
        world.diplomacy_weather().minor_nations["belgium"].mobilization_bps,
        0
    );
    assert_eq!(
        world
            .diplomacy_weather()
            .decision_flags
            .get("aid_delivered"),
        Some(&true)
    );

    let uk_economy = &world.economy().stockpiles["uk"];
    assert_eq!(uk_economy.materials.get("raw_materials"), Some(&120));
    assert_eq!(uk_economy.materials.get("steel"), Some(&MAX_JS_SAFE_INT));
    assert_eq!(uk_economy.fuel, MAX_JS_SAFE_INT);
    assert_eq!(uk_economy.manpower, MAX_JS_SAFE_INT);
    assert_eq!(uk_economy.available_ic, 42);
    assert_eq!(uk_economy.last_ic_headroom_bps, 7_500);
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies `one_shot: true` events never re-fire, `one_shot: false` recurring events are excluded
/// from `fired_one_shot_events` and re-fire once not pending, pending decisions never duplicate,
/// and prompts targeting a capitulated major power (`france`) are skipped (`G-4`, `INV-5`).
#[test]
fn evaluate_campaign_events_enforces_one_shot_refires_recurring_and_skips_capitulated_prompt() {
    let mut bundle = campaign_sandbox_bundle();
    add_allied_france(&mut bundle);

    bundle.events.events.insert(
        slug("ev_01_one_shot"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::AdjustMorale {
                nation: major_nation("uk"),
                delta_bps: 200,
            }],
        },
    );
    bundle.events.events.insert(
        slug("ev_02_recurring_promptless"),
        DeclarativeEventDef {
            one_shot: false,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::AdjustMorale {
                nation: major_nation("usa"),
                delta_bps: 100,
            }],
        },
    );
    let mut recurring_prompt = make_decision_event("uk", "opt_ack", Vec::new());
    recurring_prompt.one_shot = false;
    recurring_prompt.condition = ConditionExpr::TurnAtLeast { turn: 1 };
    bundle
        .events
        .events
        .insert(slug("ev_03_recurring_decision"), recurring_prompt);
    let mut capitulated_prompt = make_decision_event("france", "opt_skip", Vec::new());
    capitulated_prompt.condition = ConditionExpr::TurnAtLeast { turn: 1 };
    bundle
        .events
        .events
        .insert(slug("ev_04_capitulated_france_prompt"), capitulated_prompt);

    let mut world = world_with_uk_active(bundle, 405);
    world
        .capitulate_nation(&major_nation("france"))
        .expect("capitulate France");

    let first_report = evaluate_campaign_events(&mut world).expect("pass 1");
    assert_eq!(
        first_report.triggered_events,
        vec![
            slug("ev_01_one_shot"),
            slug("ev_02_recurring_promptless"),
            slug("ev_03_recurring_decision"),
            slug("ev_04_capitulated_france_prompt"),
        ]
    );
    assert_eq!(
        first_report.registered_decisions,
        vec![slug("ev_03_recurring_decision")]
    );
    assert!(
        world
            .diplomacy_weather()
            .fired_one_shot_events
            .contains("ev_01_one_shot")
    );
    assert!(
        !world
            .diplomacy_weather()
            .fired_one_shot_events
            .contains("ev_02_recurring_promptless")
    );
    assert!(
        !world
            .diplomacy_weather()
            .fired_one_shot_events
            .contains("ev_03_recurring_decision")
    );
    assert!(
        !world
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_04_capitulated_france_prompt")
    );
    assert_eq!(
        world.diplomacy_weather().major_powers["uk"].morale_bps,
        8_200
    );
    assert_eq!(
        world.diplomacy_weather().major_powers["usa"].morale_bps,
        7_600
    );

    // Pass 2 while ev_03 is still pending: only promptless recurring ev_02 re-fires.
    let second_report = evaluate_campaign_events(&mut world).expect("pass 2");
    assert_eq!(
        second_report.triggered_events,
        vec![slug("ev_02_recurring_promptless")]
    );
    assert!(second_report.registered_decisions.is_empty());
    assert_eq!(
        world.diplomacy_weather().major_powers["uk"].morale_bps,
        8_200
    );
    assert_eq!(
        world.diplomacy_weather().major_powers["usa"].morale_bps,
        7_700
    );

    // Pass 3 after clearing ev_03: both recurring events re-fire and ev_03 re-registers.
    world
        .clear_pending_decision(&slug("ev_03_recurring_decision"))
        .expect("clear recurring decision");
    let third_report = evaluate_campaign_events(&mut world).expect("pass 3");
    assert_eq!(
        third_report.triggered_events,
        vec![
            slug("ev_02_recurring_promptless"),
            slug("ev_03_recurring_decision"),
        ]
    );
    assert_eq!(
        third_report.registered_decisions,
        vec![slug("ev_03_recurring_decision")]
    );
}

/// Verifies runtime graceful no-ops across `DeclareWar`, `AlignMinor`, `SpawnMinorNation`,
/// `SpawnUnit`, `AdjustMorale`, `AdjustMobilization`, and `GrantResources` return `Ok` with zero
/// unintended mutations (`G-4`, `INV-5`).
#[test]
fn evaluate_campaign_events_runtime_graceful_noops_preserve_state_without_error() {
    let mut bundle = campaign_sandbox_bundle();
    add_allied_france(&mut bundle);
    add_spawnable_czech(&mut bundle);
    bundle.events.events.insert(
        slug("ev_runtime_noops"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![
                EventEffect::DeclareWar {
                    aggressor: slug("france"),
                    target: major_nation("germany"),
                },
                EventEffect::DeclareWar {
                    aggressor: slug("uk"),
                    target: major_nation("germany"),
                },
                EventEffect::AlignMinor {
                    minor_nation: slug("norway"),
                    controlling_major_power: slug("france"),
                },
                EventEffect::SpawnMinorNation {
                    minor_nation: slug("poland"),
                    controlling_major_power: slug("france"),
                },
                EventEffect::SpawnUnit {
                    unit: MobilizationUnitDef {
                        unit_type_id: slug("infantry_div"),
                        hex: HexCoord::new(10, 4),
                    },
                    owner_nation: minor_nation("czech"),
                    command_node_id: None,
                },
                EventEffect::SpawnUnit {
                    unit: MobilizationUnitDef {
                        unit_type_id: slug("infantry_div"),
                        hex: HexCoord::new(1, 2),
                    },
                    owner_nation: minor_nation("belgium"),
                    command_node_id: Some(slug("uk_theater_reserve")),
                },
                EventEffect::AdjustMorale {
                    nation: minor_nation("czech"),
                    delta_bps: 500,
                },
                EventEffect::AdjustMorale {
                    nation: minor_nation("belgium"),
                    delta_bps: -500,
                },
                EventEffect::AdjustMobilization {
                    nation: minor_nation("czech"),
                    delta_bps: 500,
                },
                EventEffect::AdjustMobilization {
                    nation: minor_nation("belgium"),
                    delta_bps: -500,
                },
                EventEffect::GrantResources {
                    major_power: slug("france"),
                    materials: material_map(&[("steel", 50)]),
                    fuel: 50,
                    manpower: 500,
                },
            ],
        },
    );

    let mut world = world_with_uk_active(bundle, 406);
    world
        .capitulate_nation(&major_nation("france"))
        .expect("capitulate France");
    world
        .capitulate_nation(&minor_nation("belgium"))
        .expect("capitulate Belgium");
    let france_stockpile_before = world.economy().stockpiles["france"].clone();
    let belgium_morale_before = world.diplomacy_weather().minor_nations["belgium"].morale_bps;
    let ground_unit_count_before = world.entities().ground_units.len();

    let report = evaluate_campaign_events(&mut world).expect("all runtime no-ops succeed");
    assert_eq!(report.triggered_events, vec![slug("ev_runtime_noops")]);
    assert!(report.events.is_empty());
    assert_eq!(
        world.economy().stockpiles["france"],
        france_stockpile_before
    );
    assert_eq!(
        world.diplomacy_weather().minor_nations["belgium"].morale_bps,
        belgium_morale_before
    );
    assert_eq!(
        world.entities().ground_units.len(),
        ground_unit_count_before
    );
    assert!(!world.diplomacy_weather().minor_nations["poland"].spawned);
    assert_eq!(
        world.diplomacy_weather().minor_nations["norway"].controlling_major_power,
        None
    );
}

/// Verifies `SpawnMinorNation` defers dormant mobilization FIFO to the end of the effect slice
/// across interleaved `SetDecisionFlag` and multi-recipient `TransferHexes` partitions (`G-3`,
/// `G-4`, `INV-4`).
#[test]
fn spawn_minor_nation_defers_fifo_mobilization_across_interleaved_flags_and_transfers() {
    let mut bundle = campaign_sandbox_bundle();
    add_spawnable_czech(&mut bundle);
    bundle.oob.minor_mobilization_forces.insert(
        slug("poland"),
        vec![MobilizationUnitDef {
            unit_type_id: slug("infantry_div"),
            hex: HexCoord::new(11, 5),
        }],
    );
    bundle.oob.minor_mobilization_forces.insert(
        slug("czech"),
        vec![MobilizationUnitDef {
            unit_type_id: slug("infantry_div"),
            hex: HexCoord::new(10, 4),
        }],
    );
    bundle.events.events.insert(
        slug("ev_breakaway_partition"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![
                EventEffect::SpawnMinorNation {
                    minor_nation: slug("poland"),
                    controlling_major_power: slug("uk"),
                },
                EventEffect::SetDecisionFlag {
                    flag: "poland_spawned_first".to_owned(),
                    value: true,
                },
                EventEffect::TransferHexes {
                    hexes: vec![HexCoord::new(11, 5)],
                    new_owner: minor_nation("poland"),
                },
                EventEffect::SpawnMinorNation {
                    minor_nation: slug("czech"),
                    controlling_major_power: slug("uk"),
                },
                EventEffect::TransferHexes {
                    hexes: vec![HexCoord::new(10, 4)],
                    new_owner: minor_nation("czech"),
                },
            ],
        },
    );

    let mut world = world_with_uk_active(bundle, 407);
    let report = evaluate_campaign_events(&mut world).expect("breakaway partition event");
    assert_eq!(
        report.triggered_events,
        vec![slug("ev_breakaway_partition")]
    );
    assert_eq!(
        report.events,
        vec![
            DomainEvent::MinorSpawned {
                minor_nation_id: slug("poland"),
                controlling_major_power: slug("uk"),
                command_node_id: slug("minor_theater_poland"),
            },
            DomainEvent::WarEntered {
                nation: minor_nation("poland"),
                side_id: slug("allies"),
            },
            DomainEvent::HexCaptured {
                hex: HexCoord::new(11, 5),
                old_owner: None,
                new_owner: minor_nation("poland"),
                has_port: false,
                has_airfield: false,
            },
            DomainEvent::MinorSpawned {
                minor_nation_id: slug("czech"),
                controlling_major_power: slug("uk"),
                command_node_id: slug("minor_theater_czech"),
            },
            DomainEvent::WarEntered {
                nation: minor_nation("czech"),
                side_id: slug("allies"),
            },
            DomainEvent::HexCaptured {
                hex: HexCoord::new(10, 4),
                old_owner: Some(major_nation("germany")),
                new_owner: minor_nation("czech"),
                has_port: false,
                has_airfield: false,
            },
        ]
    );

    let poland_unit_id = world
        .ground_unit_at_coord(HexCoord::new(11, 5))
        .expect("Poland unit mobilized onto (11, 5)")
        .clone();
    let czech_unit_id = world
        .ground_unit_at_coord(HexCoord::new(10, 4))
        .expect("Czech unit mobilized onto (10, 4)")
        .clone();
    assert!(
        poland_unit_id < czech_unit_id,
        "FIFO mobilization flush must allocate Poland's unit ID before Czech's"
    );
    assert_eq!(
        world.entities().ground_units[&poland_unit_id].owner_nation,
        minor_nation("poland")
    );
    assert_eq!(
        world.entities().ground_units[&czech_unit_id].owner_nation,
        minor_nation("czech")
    );
    world.verify_cinv6().expect("CINV-6 after FIFO breakaways");
}

/// Verifies `EventEffect::TriggerVictory` halts remaining effects, skips queued FIFO minor
/// mobilization, and halts all subsequent events in `evaluate_campaign_events` (`G-4`, `INV-6`).
#[test]
fn trigger_victory_skips_queued_minor_mobilization_and_halts_subsequent_events() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.oob.minor_mobilization_forces.insert(
        slug("poland"),
        vec![MobilizationUnitDef {
            unit_type_id: slug("infantry_div"),
            hex: HexCoord::new(11, 5),
        }],
    );
    bundle.events.events.insert(
        slug("ev_01_spawn_and_victory"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![
                EventEffect::SpawnMinorNation {
                    minor_nation: slug("poland"),
                    controlling_major_power: slug("uk"),
                },
                EventEffect::TransferHexes {
                    hexes: vec![HexCoord::new(11, 5)],
                    new_owner: minor_nation("poland"),
                },
                EventEffect::TriggerVictory {
                    winner: PlayableSide::Allies,
                },
            ],
        },
    );
    bundle.events.events.insert(
        slug("ev_02_must_not_trigger"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::SetDecisionFlag {
                flag: "ran_after_victory".to_owned(),
                value: true,
            }],
        },
    );

    let mut world = world_with_uk_active(bundle, 408);
    let report = evaluate_campaign_events(&mut world).expect("victory event");
    assert_eq!(
        report.triggered_events,
        vec![slug("ev_01_spawn_and_victory")]
    );
    assert_eq!(world.turn_meta().victor, Some(PlayableSide::Allies));
    assert!(
        !world
            .entities()
            .ground_units
            .values()
            .any(|unit| unit.owner_nation == minor_nation("poland")),
        "queued FIFO mobilization must be skipped once TriggerVictory sets victor"
    );
    assert!(
        !world
            .diplomacy_weather()
            .decision_flags
            .contains_key("ran_after_victory")
    );
}

/// Verifies `EventEffect::SpawnUnit` applies 2-tier expanding-ring hex fallback, stamps unlocked
/// `refit_tier` and tier-adjusted movement points, resolves runtime-removed `FieldHq` via lowest
/// `TheaterBranchCommand`, and skips naval spawns with zero friendly ports (`G-4`, `INV-4`).
#[test]
fn spawn_unit_uses_two_tier_hex_fallback_tech_tier_and_runtime_removed_field_hq_fallback() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_spawn_reinforcements"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![
                EventEffect::SpawnUnit {
                    unit: MobilizationUnitDef {
                        unit_type_id: slug("armor_div"),
                        hex: HexCoord::new(2, 1),
                    },
                    owner_nation: major_nation("uk"),
                    command_node_id: Some(slug("uk_hq_west")),
                },
                EventEffect::SpawnUnit {
                    unit: MobilizationUnitDef {
                        unit_type_id: slug("destroyer"),
                        hex: HexCoord::new(5, 5),
                    },
                    owner_nation: major_nation("uk"),
                    command_node_id: Some(slug("uk_theater_west")),
                },
            ],
        },
    );
    let mut world = world_with_uk_active(bundle, 409);
    world
        .advance_unlocked_tech_tier(&slug("uk"), &slug("armor"), 1)
        .expect("unlock UK armor tier 1");
    world
        .reassign_command(
            CommandableEntityRef::GroundUnit {
                id: slug("uk_infantry_1"),
            },
            slug("uk_theater_west"),
        )
        .expect("detach uk_infantry_1");
    world
        .remove_field_hq(&slug("uk_hq_west"))
        .expect("remove uk_hq_west before event fires");
    world
        .remove_port_ship(&slug("uk_destroyer_1"))
        .expect("remove uk_destroyer_1");
    world
        .remove_port_ship(&slug("uk_transport_1"))
        .expect("remove uk_transport_1");
    world
        .set_hex_owner(sandbox_hex_id(5, 5), Some(major_nation("germany")))
        .expect("transfer port (5, 5) to Germany");

    let report = evaluate_campaign_events(&mut world).expect("SpawnUnit event must succeed");
    assert_eq!(
        report.triggered_events,
        vec![slug("ev_spawn_reinforcements")]
    );
    let spawned_unit_id = world
        .ground_unit_at_coord(HexCoord::new(1, 0))
        .expect("2-tier fallback must pick lowest HexId in distance-1 ring (1, 0)");
    let spawned = &world.entities().ground_units[spawned_unit_id];
    assert_eq!(spawned.unit_type_id, slug("armor_div"));
    assert_eq!(spawned.command_node_id, slug("uk_theater_reserve"));
    assert_eq!(spawned.refit_tier, 1);
    assert_eq!(spawned.movement_points_remaining, 6);
    assert_eq!(spawned.strength_bps, sim_core::BPS_SCALE);
    assert!(!spawned.has_acted);
    assert!(
        world
            .entities()
            .port_ships
            .values()
            .all(|ship| ship.owner_nation != major_nation("uk"))
    );
    world.verify_cinv6().expect("CINV-6 holds after SpawnUnit");
}

/// Verifies `EventEffect::SpawnUnit` resolves an aligned minor's `default_command_node_id` ahead
/// of lowest theater (both via `command_node_id: None` on a runtime-aligned minor and via removed
/// `FieldHq` fallback on `canada`), and handles air-wing spawning and zero-airfield graceful skip
/// (`G-4`, `INV-4`).
#[test]
fn spawn_unit_resolves_minor_owner_default_and_handles_air_wing_spawn_and_skip() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_minor_and_air_spawns"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![
                // Norway starts unaligned so command_node_id: None is canonical; aligned at runtime to uk_theater_west.
                EventEffect::SpawnUnit {
                    unit: MobilizationUnitDef {
                        unit_type_id: slug("infantry_div"),
                        hex: HexCoord::new(0, 4),
                    },
                    owner_nation: minor_nation("norway"),
                    command_node_id: None,
                },
                // Air wing on UK airfield (0, 0) -> spawns cleanly.
                EventEffect::SpawnUnit {
                    unit: MobilizationUnitDef {
                        unit_type_id: slug("fighter_wing"),
                        hex: HexCoord::new(0, 0),
                    },
                    owner_nation: major_nation("uk"),
                    command_node_id: Some(slug("uk_theater_west")),
                },
                // German air wing when Germany's sole airfield (11, 0) is lost -> graceful skip.
                EventEffect::SpawnUnit {
                    unit: MobilizationUnitDef {
                        unit_type_id: slug("fighter_wing"),
                        hex: HexCoord::new(11, 0),
                    },
                    owner_nation: major_nation("germany"),
                    command_node_id: Some(slug("germany_theater_west")),
                },
            ],
        },
    );
    let mut world = world_with_uk_active(bundle, 410);
    world
        .align_or_spawn_minor_nation(&slug("norway"), &slug("uk"), Some(slug("uk_theater_west")))
        .expect("align Norway under uk_theater_west (higher than uk_theater_reserve)");
    world
        .set_hex_owner(sandbox_hex_id(11, 0), Some(major_nation("uk")))
        .expect("remove Germany's only airfield");
    let german_air_count_before = world
        .entities()
        .air_wings
        .values()
        .filter(|wing| wing.owner_nation == major_nation("germany"))
        .count();

    evaluate_campaign_events(&mut world).expect("minor owner_default and air spawn");
    world.verify_cinv6().expect("CINV-6 holds");

    let norway_unit_id = world
        .ground_unit_at_coord(HexCoord::new(0, 4))
        .expect("Norway ground unit spawned at (0, 4)");
    assert_eq!(
        world.entities().ground_units[norway_unit_id].command_node_id,
        slug("uk_theater_west"),
        "aligned minor SpawnUnit with command_node_id: None must pick owner default over lowest theater"
    );
    let uk_air_count_after = world
        .entities()
        .air_wings
        .values()
        .filter(|wing| {
            wing.owner_nation == major_nation("uk")
                && wing.airfield_hex == sandbox_hex_id(0, 0)
                && wing.directive.is_none()
                && !wing.has_acted
        })
        .count();
    assert_eq!(uk_air_count_after, 2);
    let german_air_count_after = world
        .entities()
        .air_wings
        .values()
        .filter(|wing| wing.owner_nation == major_nation("germany"))
        .count();
    assert_eq!(
        german_air_count_after, german_air_count_before,
        "air SpawnUnit with zero friendly airfields must skip gracefully"
    );
}

/// Verifies two-sub-pass hostile `TransferHexes` evacuates displaced ground units (preserving
/// movement points and `has_acted`), spreads co-located `FieldHq`s onto empty hexes, removes
/// non-friendly `FixedAttachmentState`s, emits `HexCaptured`, and resets `supply_level == 0` in
/// both `Stage2ValidationView` and `FowView` (`G-4`, `INV-2`, `INV-4`).
#[test]
fn transfer_hexes_two_sub_pass_evacuates_units_colocated_hqs_attachments_and_resets_supply() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_rhineland_transfer"),
        make_decision_event(
            "uk",
            "opt_seize",
            vec![EventEffect::TransferHexes {
                hexes: vec![
                    HexCoord::new(9, 1),
                    HexCoord::new(10, 1),
                    HexCoord::new(10, 2),
                ],
                new_owner: major_nation("uk"),
            }],
        ),
    );
    let mut world = world_with_uk_active(bundle, 411);
    world
        .set_pending_decision(slug("ev_rhineland_transfer"), slug("uk"))
        .expect("register UK transfer decision");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParameters {
            unit_slug: "germany_infantry_2",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("germany"),
            command_node_slug: "germany_theater_west",
            coordinate: HexCoord::new(10, 2),
        },
    );
    world
        .set_ground_unit_mp_and_acted(&slug("germany_infantry_1"), 2, true)
        .expect("set custom movement points and acted flag");
    world
        .add_field_hq(
            slug("germany_hq_colocated"),
            slug("germany"),
            slug("germany_theater_west"),
            sandbox_hex_id(10, 1),
        )
        .expect("add co-located German FieldHq on (10, 1)");
    add_fort_attachment(
        &mut world,
        "german_westwall",
        "germany",
        HexCoord::new(9, 1),
    );
    world
        .set_hex_supply_level(sandbox_hex_id(9, 1), 80)
        .expect("seed high supply on (9, 1)");

    let mut session = FowSession::new(world);
    session.begin_stage2().expect("enter Stage 2");
    let validator = composite_with_campaign();
    let respond_action = CampaignAction::RespondDecision {
        event_id: slug("ev_rhineland_transfer"),
        option_id: slug("opt_seize"),
    };
    session
        .execute_action(
            &validator,
            &TurnAction::Campaign {
                action: respond_action.clone(),
            },
            |authoritative_world| {
                let outcome = execute_campaign_action(authoritative_world, &respond_action)?;
                assert_eq!(outcome.events.len(), 3);
                Ok((annotate_campaign_events(&outcome.events), Vec::new()))
            },
        )
        .expect("Stage 2 RespondDecision TransferHexes must succeed");

    assert_eq!(
        session
            .stage2_validation_view()
            .expect("Stage 2 view")
            .as_fow_view()
            .hex_view(sandbox_hex_id(9, 1))
            .expect("transferred hex (9, 1) in Stage2ValidationView")
            .supply_level,
        Some(0)
    );
    let post_stage2_fow = session.finish_stage2().expect("finish Stage 2");
    assert_eq!(
        post_stage2_fow
            .hex_view(sandbox_hex_id(9, 1))
            .expect("transferred hex (9, 1) in FowView")
            .supply_level,
        Some(0)
    );

    let final_world = session.world();
    final_world
        .verify_cinv6()
        .expect("CINV-6 after TransferHexes");
    assert!(
        !final_world
            .entities()
            .fixed_attachments
            .contains_key("german_westwall")
    );
    let relocated_unit_1 = &final_world.entities().ground_units["germany_infantry_1"];
    assert_eq!(relocated_unit_1.movement_points_remaining, 2);
    assert!(relocated_unit_1.has_acted);
    assert!(matches!(
        relocated_unit_1.location,
        GroundUnitLocation::LandHex { hex }
            if hex != sandbox_hex_id(9, 1)
                && hex != sandbox_hex_id(10, 1)
                && hex != sandbox_hex_id(10, 2)
    ));
    let colocated_coord = match final_world.entities().command_nodes["germany_hq_colocated"].kind {
        CommandNodeKind::FieldHq { hex } => hex,
        _ => panic!("expected FieldHq"),
    };
    let front_coord = match final_world.entities().command_nodes["germany_hq_front"].kind {
        CommandNodeKind::FieldHq { hex } => hex,
        _ => panic!("expected FieldHq"),
    };
    assert_ne!(colocated_coord, HexCoord::new(10, 1));
    assert_ne!(front_coord, HexCoord::new(10, 1));
    assert_ne!(colocated_coord, front_coord);
}

/// Verifies friendly `TransferHexes` preserves units, `FieldHq`s, fixed attachments, and non-zero
/// `supply_level` while emitting `HexCaptured`, and same-owner / unspawned / capitulated
/// recipients no-op cleanly (`G-4`, `INV-4`).
#[test]
fn transfer_hexes_preserves_friendly_assets_and_skips_same_owner_or_inactive_recipients() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_friendly_and_noop_transfers"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![
                EventEffect::TransferHexes {
                    hexes: vec![HexCoord::new(1, 1), HexCoord::new(2, 1)],
                    new_owner: minor_nation("canada"),
                },
                // Same-owner repeat on (1, 1) and unspawned/capitulated recipients must no-op.
                EventEffect::TransferHexes {
                    hexes: vec![HexCoord::new(1, 1)],
                    new_owner: minor_nation("canada"),
                },
                EventEffect::TransferHexes {
                    hexes: vec![HexCoord::new(0, 0)],
                    new_owner: minor_nation("poland"),
                },
                EventEffect::TransferHexes {
                    hexes: vec![HexCoord::new(0, 0)],
                    new_owner: minor_nation("belgium"),
                },
            ],
        },
    );

    let mut world = world_with_uk_active(bundle, 412);
    world
        .capitulate_nation(&minor_nation("belgium"))
        .expect("capitulate Belgium");
    add_fort_attachment(&mut world, "uk_friendly_fort", "uk", HexCoord::new(1, 1));
    world
        .set_hex_supply_level(sandbox_hex_id(1, 1), 70)
        .expect("seed friendly supply on (1, 1)");

    let report = evaluate_campaign_events(&mut world).expect("friendly and noop transfers");
    assert_eq!(
        report.events.len(),
        2,
        "only the two actual UK->Canada transfers emit HexCaptured"
    );
    assert_eq!(
        world
            .hex_dynamic(sandbox_hex_id(1, 1))
            .expect("(1, 1)")
            .supply_level,
        70
    );
    assert!(
        world
            .entities()
            .fixed_attachments
            .contains_key("uk_friendly_fort")
    );
    assert_eq!(
        world.entities().command_nodes["uk_hq_west"].kind,
        CommandNodeKind::FieldHq {
            hex: HexCoord::new(1, 1),
        }
    );
    assert_eq!(
        world.entities().ground_units["uk_infantry_1"].location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(2, 1),
        }
    );
    world
        .verify_cinv6()
        .expect("CINV-6 after friendly transfer");
}

/// Verifies `TransferHexes` `FieldHq` evacuation prefers a farther empty friendly hex over a
/// closer `FieldHq`-occupied hex, and stacks onto an occupied friendly hex when zero empty hexes
/// remain (`G-4`, `INV-4`).
#[test]
fn transfer_hexes_field_hq_evacuation_prefers_empty_hex_over_closer_occupied_and_stacks_when_full()
{
    let mut bundle = campaign_sandbox_bundle();
    let mut non_retained_german_hexes = Vec::new();
    for row in 0..common::SANDBOX_HEIGHT {
        for column in 0..common::SANDBOX_WIDTH {
            let coord = HexCoord::new(column, row);
            let hex_id = sandbox_hex_id(column, row);
            if bundle
                .map
                .hex_overrides
                .get(&hex_id)
                .and_then(|hex_override| hex_override.initial_owner.as_ref())
                == Some(&major_nation("germany"))
                && coord != HexCoord::new(11, 1)
                && coord != HexCoord::new(11, 3)
            {
                non_retained_german_hexes.push(coord);
            }
        }
    }
    bundle.events.events.insert(
        slug("ev_evacuate_to_empty"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::TransferHexes {
                hexes: non_retained_german_hexes,
                new_owner: major_nation("uk"),
            }],
        },
    );
    bundle.events.events.insert(
        slug("ev_force_stack"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 2 },
            decision_prompt: None,
            effects: vec![EventEffect::TransferHexes {
                hexes: vec![HexCoord::new(11, 3)],
                new_owner: major_nation("uk"),
            }],
        },
    );

    let mut world = world_with_uk_active(bundle, 413);
    world
        .add_field_hq(
            slug("germany_hq_closer"),
            slug("germany"),
            slug("germany_theater_west"),
            sandbox_hex_id(11, 1),
        )
        .expect("place existing German FieldHq on closer hex (11, 1)");

    // Turn 1: Germany keeps (11, 1) [distance 1 from (10, 1), has FieldHq] and (11, 3) [distance 2, empty].
    evaluate_campaign_events(&mut world).expect("evacuate to empty hex");
    assert_eq!(
        world.entities().command_nodes["germany_hq_front"].kind,
        CommandNodeKind::FieldHq {
            hex: HexCoord::new(11, 3),
        },
        "FieldHq must prefer empty (11, 3) over closer occupied (11, 1)"
    );

    // Turn 2: Transfer (11, 3) -> only German hex left is (11, 1) [occupied by germany_hq_closer] -> stacks!
    world
        .advance_turn(2, PlayableSide::Allies, slug("uk"))
        .expect("advance to Turn 2");
    evaluate_campaign_events(&mut world).expect("evacuate and stack onto (11, 1)");
    assert_eq!(
        world.entities().command_nodes["germany_hq_front"].kind,
        CommandNodeKind::FieldHq {
            hex: HexCoord::new(11, 1),
        },
        "FieldHq must stack onto sole remaining friendly hex rather than being destroyed"
    );
    world.verify_cinv6().expect("CINV-6 holds");
}

/// Verifies last-hex `TransferHexes` `FieldHq` removal reparents ALL FOUR `CommandableEntityRef`
/// subordinate kinds (`GroundUnit`, `PortShip`, `TaskForce`, `AirWing`) to the parent
/// `TheaterBranchCommand` and destroys trapped land ground units (`G-4`, `INV-4`).
#[test]
fn transfer_hexes_last_hex_field_hq_removal_reparents_all_four_subordinate_kinds() {
    let mut bundle = campaign_sandbox_bundle();
    let mut german_hexes: Vec<HexCoord> = Vec::new();
    for row in 0..common::SANDBOX_HEIGHT {
        for column in 0..common::SANDBOX_WIDTH {
            let hex_id = sandbox_hex_id(column, row);
            if bundle
                .map
                .hex_overrides
                .get(&hex_id)
                .and_then(|hex_override| hex_override.initial_owner.as_ref())
                == Some(&major_nation("germany"))
            {
                german_hexes.push(HexCoord::new(column, row));
            }
        }
    }
    bundle.events.events.insert(
        slug("ev_annex_all_germany"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::TransferHexes {
                hexes: german_hexes,
                new_owner: major_nation("uk"),
            }],
        },
    );

    let mut world = world_with_uk_active(bundle, 414);
    spawn_port_ship(
        &mut world,
        "germany_port_dd",
        "destroyer",
        major_nation("germany"),
        "germany_hq_front",
        HexCoord::new(7, 5),
    );
    world
        .assemble_task_force(
            slug("germany_task_force_1"),
            major_nation("germany"),
            slug("germany_hq_front"),
            sandbox_hex_id(6, 5),
            &[slug("germany_transport_1")],
        )
        .expect("assemble germany_task_force_1");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParameters {
            unit_slug: "germany_embarked_1",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("germany"),
            command_node_slug: "germany_hq_front",
            coordinate: HexCoord::new(7, 5),
        },
    );
    world
        .embark_ground_unit(&slug("germany_embarked_1"), &slug("germany_task_force_1"))
        .expect("embark germany_embarked_1");
    world
        .reassign_command(
            CommandableEntityRef::AirWing {
                id: slug("germany_air_wing_1"),
            },
            slug("germany_hq_front"),
        )
        .expect("assign germany_air_wing_1 to germany_hq_front");
    spawn_air_wing(
        &mut world,
        "germany_air_wing_2",
        major_nation("germany"),
        "germany_hq_front",
        HexCoord::new(11, 0),
    );

    evaluate_campaign_events(&mut world).expect("annexation transfer must reparent and remove HQ");
    world
        .verify_cinv6()
        .expect("CINV-6 after last-hex HQ removal");

    assert!(
        !world
            .entities()
            .ground_units
            .contains_key("germany_infantry_1"),
        "trapped land ground unit with zero friendly hexes must be destroyed"
    );
    assert!(
        !world
            .entities()
            .command_nodes
            .contains_key("germany_hq_front")
    );
    assert_eq!(
        world.entities().ground_units["germany_embarked_1"].command_node_id,
        slug("germany_theater_west")
    );
    assert_eq!(
        world.entities().port_ships["germany_port_dd"].command_node_id,
        slug("germany_theater_west")
    );
    assert_eq!(
        world.entities().task_forces["germany_task_force_1"].command_node_id,
        slug("germany_theater_west")
    );
    assert_eq!(
        world.entities().air_wings["germany_air_wing_1"].command_node_id,
        slug("germany_theater_west")
    );
    assert_eq!(
        world.entities().air_wings["germany_air_wing_2"].command_node_id,
        slug("germany_theater_west")
    );
}

/// Verifies `evaluate_campaign_events` computes pass-wide cumulative `next_entity_seq` headroom
/// strictly over candidate events' top-level effects (excluding fired one-shots, pending events,
/// and unchosen `decision_prompt.options`) and fails closed on calendar overflow (`G-4`, `INV-3`).
#[test]
fn evaluate_campaign_events_enforces_pass_wide_headroom_exclusion_and_calendar_overflow_guard() {
    let make_spawn = |coordinate: HexCoord| EventEffect::SpawnUnit {
        unit: MobilizationUnitDef {
            unit_type_id: slug("infantry_div"),
            hex: coordinate,
        },
        owner_nation: major_nation("uk"),
        command_node_id: Some(slug("uk_theater_west")),
    };

    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_already_fired"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![
                make_spawn(HexCoord::new(1, 0)),
                make_spawn(HexCoord::new(2, 0)),
                make_spawn(HexCoord::new(3, 0)),
            ],
        },
    );
    let mut already_pending = make_decision_event("uk", "opt_p", Vec::new());
    already_pending.effects = vec![
        make_spawn(HexCoord::new(1, 0)),
        make_spawn(HexCoord::new(2, 0)),
        make_spawn(HexCoord::new(3, 0)),
    ];
    bundle
        .events
        .events
        .insert(slug("ev_already_pending"), already_pending);
    let mut candidate_with_heavy_option = make_decision_event(
        "uk",
        "opt_heavy",
        vec![
            make_spawn(HexCoord::new(1, 0)),
            make_spawn(HexCoord::new(2, 0)),
            make_spawn(HexCoord::new(3, 0)),
            make_spawn(HexCoord::new(0, 1)),
        ],
    );
    candidate_with_heavy_option.condition = ConditionExpr::TurnAtLeast { turn: 1 };
    candidate_with_heavy_option.effects = vec![make_spawn(HexCoord::new(1, 0))];
    bundle
        .events
        .events
        .insert(slug("ev_candidate_1"), candidate_with_heavy_option);
    bundle.events.events.insert(
        slug("ev_candidate_2"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![
                make_spawn(HexCoord::new(2, 0)),
                make_spawn(HexCoord::new(3, 0)),
            ],
        },
    );

    let mut base_world = world_with_uk_active(bundle, 415);
    base_world
        .mark_one_shot_event_fired(&slug("ev_already_fired"))
        .expect("mark ev_already_fired");
    base_world
        .set_pending_decision(slug("ev_already_pending"), slug("uk"))
        .expect("register ev_already_pending");
    let live_count = live_entity_count(&base_world);

    // Total candidate top-level spawns = 1 + 2 = 3. At u64::MAX - live_count - 3 -> overflows!
    let mut overflow_world = with_checkpoint_override(&base_world, |dynamic_state| {
        dynamic_state.turn_meta.next_entity_seq = u64::MAX - live_count - 3;
    });
    let hash_before = overflow_world.compute_hash();
    assert_eq!(
        evaluate_campaign_events(&mut overflow_world)
            .expect_err("cumulative 3 candidate spawns must overflow")
            .code,
        CampaignErrorCode::IntegerOverflow
    );
    assert_eq!(overflow_world.compute_hash(), hash_before);

    // At u64::MAX - live_count - 4 -> fits 3 spawns (< u64::MAX), proving excluded events/options are NOT counted!
    let mut exact_fit_world = with_checkpoint_override(&base_world, |dynamic_state| {
        dynamic_state.turn_meta.next_entity_seq = u64::MAX - live_count - 4;
    });
    let report =
        evaluate_campaign_events(&mut exact_fit_world).expect("exact headroom for 3 spawns fits");
    assert_eq!(
        report.triggered_events,
        vec![slug("ev_candidate_1"), slug("ev_candidate_2")]
    );

    // Upfront calendar overflow check fails atomically before applying TurnAtLeast effects.
    let mut calendar_bundle = campaign_sandbox_bundle();
    calendar_bundle.meta.calendar.start_year = 9_999;
    calendar_bundle.meta.calendar.days_per_round = u16::MAX;
    calendar_bundle.events.events.insert(
        slug("ev_flag_must_not_run"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::SetDecisionFlag {
                flag: "ran_despite_bad_calendar".to_owned(),
                value: true,
            }],
        },
    );
    let base_calendar_world = world_with_uk_active(calendar_bundle, 416);
    let mut calendar_overflow_world =
        with_checkpoint_override(&base_calendar_world, |dynamic_state| {
            dynamic_state.turn_meta.turn = u32::MAX;
        });
    let calendar_hash = calendar_overflow_world.compute_hash();
    assert_eq!(
        evaluate_campaign_events(&mut calendar_overflow_world)
            .expect_err("upfront calendar overflow must abort with IntegerOverflow")
            .code,
        CampaignErrorCode::IntegerOverflow
    );
    assert_eq!(calendar_overflow_world.compute_hash(), calendar_hash);
}

/// Verifies `resolve_expired_pending_decisions` performs one pass-wide cumulative `next_entity_seq`
/// headroom check across all expiring decisions before clearing any pending decision (`G-4`,
/// `INV-3`, `INV-5`).
#[test]
fn resolve_expired_pending_decisions_aborts_atomically_on_cumulative_headroom_overflow() {
    let mut base_world = world_with_uk_active(bundle_with_two_multi_option_uk_decisions(), 417);
    base_world
        .set_pending_decision(slug("ev_dec_b"), slug("uk"))
        .expect("register ev_dec_b");
    base_world
        .set_pending_decision(slug("ev_dec_a"), slug("uk"))
        .expect("register ev_dec_a");

    let live_count = live_entity_count(&base_world);
    let mut tight_world = with_checkpoint_override(&base_world, |dynamic_state| {
        dynamic_state.turn_meta.next_entity_seq = u64::MAX - live_count - 3;
    });
    let hash_before = tight_world.compute_hash();

    let overflow_error = resolve_expired_pending_decisions(&mut tight_world, &slug("uk"))
        .expect_err("cumulative +4 spawns must overflow pass-wide headroom check");
    assert_eq!(overflow_error.code, CampaignErrorCode::IntegerOverflow);
    assert!(
        tight_world
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_dec_a")
    );
    assert!(
        tight_world
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_dec_b")
    );
    assert_eq!(tight_world.compute_hash(), hash_before);
}

/// Verifies `resolve_expired_pending_decisions` resolves all pending decisions targeting `power`
/// in ascending `EventId` order using explicit `default_option_id` (`opt_beta`, NOT
/// lexicographically-first `opt_alpha`), leaving other powers' decisions intact (`G-4`, `INV-5`).
#[test]
fn resolve_expired_pending_decisions_applies_default_option_in_ascending_order() {
    let mut world = world_with_uk_active(bundle_with_two_multi_option_uk_decisions(), 418);
    world
        .set_pending_decision(slug("ev_dec_b"), slug("uk"))
        .expect("register ev_dec_b");
    world
        .set_pending_decision(slug("ev_dec_a"), slug("uk"))
        .expect("register ev_dec_a");
    world
        .set_pending_decision(slug("ev_dec_other_power"), slug("germany"))
        .expect("register Germany decision");

    let report = resolve_expired_pending_decisions(&mut world, &slug("uk"))
        .expect("resolve UK expired decisions");
    assert!(report.triggered_events.is_empty());
    assert!(report.registered_decisions.is_empty());
    assert_eq!(
        report.resolved_decisions,
        vec![slug("ev_dec_a"), slug("ev_dec_b")]
    );
    assert!(
        !world
            .diplomacy_weather()
            .decision_flags
            .contains_key("alpha_a_must_not_run")
    );
    assert!(
        !world
            .diplomacy_weather()
            .decision_flags
            .contains_key("alpha_b_must_not_run")
    );
    assert!(
        world
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_dec_other_power")
    );
    for coordinate in [
        HexCoord::new(1, 0),
        HexCoord::new(2, 0),
        HexCoord::new(3, 0),
        HexCoord::new(0, 1),
    ] {
        assert!(world.ground_unit_at_coord(coordinate).is_some());
    }
    world
        .verify_cinv6()
        .expect("CINV-6 after timeout resolution");
}

/// Verifies `resolve_expired_pending_decisions` halts before resolving subsequent decisions once
/// an earlier expiring decision executes `EventEffect::TriggerVictory` (`G-4`, `INV-6`).
#[test]
fn resolve_expired_pending_decisions_halts_remaining_decisions_after_trigger_victory() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_timeout_a"),
        make_decision_event(
            "uk",
            "opt_win",
            vec![EventEffect::TriggerVictory {
                winner: PlayableSide::Allies,
            }],
        ),
    );
    bundle.events.events.insert(
        slug("ev_timeout_b"),
        make_decision_event(
            "uk",
            "opt_after",
            vec![EventEffect::SetDecisionFlag {
                flag: "must_not_run_after_timeout_victory".to_owned(),
                value: true,
            }],
        ),
    );
    let mut world = world_with_uk_active(bundle, 419);
    world
        .set_pending_decision(slug("ev_timeout_a"), slug("uk"))
        .expect("register ev_timeout_a");
    world
        .set_pending_decision(slug("ev_timeout_b"), slug("uk"))
        .expect("register ev_timeout_b");

    let report = resolve_expired_pending_decisions(&mut world, &slug("uk"))
        .expect("timeout resolution halting on victory");
    assert_eq!(report.resolved_decisions, vec![slug("ev_timeout_a")]);
    assert_eq!(world.turn_meta().victor, Some(PlayableSide::Allies));
    assert!(
        world
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_timeout_b"),
        "later expiring decision must remain untouched after TriggerVictory"
    );
    assert!(
        !world
            .diplomacy_weather()
            .decision_flags
            .contains_key("must_not_run_after_timeout_victory")
    );
}

/// Verifies `CINV-2` `FowSession` visibility-refresh canaries across war entry, breakaway minor
/// spawning, and `TransferHexes` attachment cleanup (`G-3`, `G-4`, `INV-2`).
#[test]
fn fow_session_cinv2_visibility_canaries_refresh_across_war_spawn_and_transfer() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_spawn_poland_and_seize_fort"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 2 },
            decision_prompt: None,
            effects: vec![
                EventEffect::SpawnMinorNation {
                    minor_nation: slug("poland"),
                    controlling_major_power: slug("uk"),
                },
                EventEffect::TransferHexes {
                    hexes: vec![HexCoord::new(8, 3), HexCoord::new(11, 5)],
                    new_owner: minor_nation("poland"),
                },
            ],
        },
    );
    let mut world = world_with_uk_active(bundle, 420);
    add_fort_attachment(
        &mut world,
        "german_fort_8_3",
        "germany",
        HexCoord::new(8, 3),
    );
    world
        .set_hex_owner(sandbox_hex_id(7, 3), Some(major_nation("uk")))
        .expect("give (7, 3) to UK");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParameters {
            unit_slug: "uk_scout_7_3",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("uk"),
            command_node_slug: "uk_theater_west",
            coordinate: HexCoord::new(7, 3),
        },
    );

    let mut session = FowSession::new(world);
    let validator = composite_with_campaign();
    assert!(session.fow_view(&slug("neutral_norway")).is_ok());
    assert!(
        !session
            .fow_view(&slug("allies"))
            .expect("allies before")
            .spotted_ground_units
            .contains_key("germany_infantry_1")
    );
    assert!(
        session
            .fow_view(&slug("axis"))
            .expect("axis before")
            .spotted_ground_units
            .contains_key("uk_scout_7_3")
    );

    let declare_action = CampaignAction::DeclareWar {
        target: minor_nation("norway"),
    };
    session
        .execute_action(
            &validator,
            &TurnAction::Campaign {
                action: declare_action.clone(),
            },
            |authoritative_world| {
                let outcome = execute_campaign_action(authoritative_world, &declare_action)?;
                Ok((annotate_campaign_events(&outcome.events), Vec::new()))
            },
        )
        .expect("DeclareWar on Norway via FowSession");
    assert_eq!(
        session
            .fow_view(&slug("neutral_norway"))
            .expect_err("vacated neutral side must fail with InactiveSide")
            .code,
        FowErrorCode::InactiveSide
    );
    assert!(
        session
            .fow_view(&slug("axis"))
            .expect("axis after Norway")
            .is_hex_visible(sandbox_hex_id(0, 4))
    );

    session
        .mutate_world(|authoritative_world| {
            authoritative_world
                .advance_turn(2, PlayableSide::Allies, slug("uk"))
                .expect("advance to Turn 2");
            let report = evaluate_campaign_events(authoritative_world)?;
            let annotated = annotate_campaign_events(&report.events);
            Ok((report, annotated, Vec::new()))
        })
        .expect("breakaway spawn and TransferHexes in FowSession");

    let allies_after = session
        .fow_view(&slug("allies"))
        .expect("allies after spawn");
    assert!(allies_after.is_hex_visible(sandbox_hex_id(11, 5)));
    assert!(
        !allies_after
            .spotted_ground_units
            .contains_key("germany_infantry_1")
    );
    assert_eq!(
        allies_after
            .hex_view(sandbox_hex_id(8, 3))
            .expect("(8, 3) visible to Allies")
            .supply_level,
        Some(0)
    );

    let axis_after = session
        .fow_view(&slug("axis"))
        .expect("axis after transfer");
    assert!(
        !axis_after
            .friendly_fixed_attachments
            .contains_key("german_fort_8_3")
    );
    assert!(!axis_after.spotted_ground_units.contains_key("uk_scout_7_3"));
}

/// Reassigns all land hexes currently owned by `germany` to `uk` except `retained_coordinates`.
fn reassign_german_hexes_except(
    world: &mut sim_core::WorldState,
    retained_coordinates: &[HexCoord],
) {
    for row in 0..common::SANDBOX_HEIGHT {
        for column in 0..common::SANDBOX_WIDTH {
            let coordinate = HexCoord::new(column, row);
            if retained_coordinates.contains(&coordinate) {
                continue;
            }
            let hex_id = sandbox_hex_id(column, row);
            let Some(owner_slot) = world.hex_dynamic(hex_id).expect("valid hex").owner else {
                continue;
            };
            if world.nation_for_slot(owner_slot).expect("owner nation") == &major_nation("germany")
            {
                world
                    .set_hex_owner(hex_id, Some(major_nation("uk")))
                    .expect("reassign German hex to UK");
            }
        }
    }
}

/// Verifies `TransferHexes` destroys a displaced ground unit owned by a previously capitulated
/// major power instead of relocating it onto that nation's remaining capitulated hex (`G-4`,
/// `INV-4`).
#[test]
fn transfer_hexes_destroys_displaced_unit_of_capitulated_major_power() {
    let mut bundle = campaign_sandbox_bundle();
    add_allied_france(&mut bundle);
    bundle.events.events.insert(
        slug("ev_seize_french_hex"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::TransferHexes {
                hexes: vec![HexCoord::new(4, 3)],
                new_owner: major_nation("germany"),
            }],
        },
    );
    let mut world = world_with_uk_active(bundle, 421);
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParameters {
            unit_slug: "france_remnant_1",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("france"),
            command_node_slug: "france_theater_home",
            coordinate: HexCoord::new(4, 3),
        },
    );
    world
        .capitulate_nation(&major_nation("france"))
        .expect("capitulate France while owning (4, 3) and (4, 4)");
    world
        .verify_cinv6()
        .expect("pre-transfer setup with capitulated France unit satisfies CINV-6");

    evaluate_campaign_events(&mut world).expect("TransferHexes must succeed");
    assert!(
        !world
            .entities()
            .ground_units
            .contains_key("france_remnant_1"),
        "displaced unit of capitulated France must be destroyed instead of relocated to (4, 4)"
    );
    assert!(world.ground_unit_at_coord(HexCoord::new(4, 4)).is_none());
    world
        .verify_cinv6()
        .expect("CINV-6 holds after destroying capitulated major unit");
}

/// Verifies `TransferHexes` destroys a displaced ground unit owned by an aligned minor whose
/// controlling major power has already capitulated instead of relocating it onto the minor's
/// remaining hex (`G-4`, `INV-4`).
#[test]
fn transfer_hexes_destroys_displaced_unit_of_minor_with_capitulated_controller() {
    let mut bundle = campaign_sandbox_bundle();
    add_axis_italy(&mut bundle, true);
    add_italy_minor_albania(&mut bundle, true);
    bundle.events.events.insert(
        slug("ev_seize_albanian_hex"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::TransferHexes {
                hexes: vec![HexCoord::new(8, 1)],
                new_owner: major_nation("uk"),
            }],
        },
    );
    let mut world = world_with_uk_active(bundle, 422);
    world
        .set_hex_owner(sandbox_hex_id(8, 2), Some(minor_nation("albania")))
        .expect("give Albania second land hex (8, 2)");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParameters {
            unit_slug: "albania_remnant_1",
            unit_type_slug: "infantry_div",
            owner_nation: minor_nation("albania"),
            command_node_slug: "italy_theater_med",
            coordinate: HexCoord::new(8, 1),
        },
    );
    world
        .capitulate_nation(&major_nation("italy"))
        .expect("capitulate controlling major power Italy");
    world
        .verify_cinv6()
        .expect("pre-transfer setup satisfies CINV-6");

    evaluate_campaign_events(&mut world).expect("TransferHexes must succeed");
    assert!(
        !world
            .entities()
            .ground_units
            .contains_key("albania_remnant_1"),
        "displaced unit of minor with capitulated controller must be destroyed, not relocated"
    );
    assert!(world.ground_unit_at_coord(HexCoord::new(8, 2)).is_none());
    world
        .verify_cinv6()
        .expect("CINV-6 holds after destroying capitulated-controller minor unit");
}

/// Verifies valid active neighbor: `TransferHexes` evacuates an active non-belligerent aligned
/// minor's ground unit onto its own remaining active hex (`G-4`, `INV-4`).
#[test]
fn transfer_hexes_evacuates_active_minor_unit_onto_own_remaining_hex() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_seize_oslo"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::TransferHexes {
                hexes: vec![HexCoord::new(0, 4)],
                new_owner: major_nation("germany"),
            }],
        },
    );
    let mut world = world_with_uk_active(bundle, 423);
    world
        .align_or_spawn_minor_nation(&slug("norway"), &slug("usa"), None)
        .expect("align Norway under non-belligerent USA");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParameters {
            unit_slug: "norway_active_garrison",
            unit_type_slug: "infantry_div",
            owner_nation: minor_nation("norway"),
            command_node_slug: "minor_theater_norway",
            coordinate: HexCoord::new(0, 4),
        },
    );
    world
        .verify_cinv6()
        .expect("pre-transfer active minor setup satisfies CINV-6");

    evaluate_campaign_events(&mut world).expect("TransferHexes must succeed");
    assert_eq!(
        world
            .entities()
            .ground_units
            .get("norway_active_garrison")
            .expect("active Norway unit must evacuate onto remaining active hex (1, 4)")
            .location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(1, 4),
        }
    );
    world
        .verify_cinv6()
        .expect("CINV-6 holds after active minor evacuation");
}

/// Verifies `EventEffect::DeclareWar` targeting unaligned neutral `norway` with dormant
/// `minor_mobilization_forces` aligns it under the opposing controller, emits `WarEntered` +
/// `MinorAligned` + `WarEntered` in exact order, and spawns its mobilization roster (`G-3`,
/// `G-4`, `INV-4`).
#[test]
fn event_effect_declare_war_on_neutral_minor_aligns_opposing_controller_and_mobilizes() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.oob.minor_mobilization_forces.insert(
        slug("norway"),
        vec![MobilizationUnitDef {
            unit_type_id: slug("infantry_div"),
            hex: HexCoord::new(0, 4),
        }],
    );
    bundle.events.events.insert(
        slug("ev_usa_invades_norway"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::DeclareWar {
                aggressor: slug("usa"),
                target: minor_nation("norway"),
            }],
        },
    );

    let mut world = world_with_uk_active(bundle, 424);
    let report =
        evaluate_campaign_events(&mut world).expect("DeclareWar on neutral Norway succeeds");
    assert_eq!(
        report.events,
        vec![
            DomainEvent::WarEntered {
                nation: major_nation("usa"),
                side_id: slug("allies"),
            },
            DomainEvent::MinorAligned {
                minor_nation_id: slug("norway"),
                controlling_major_power: slug("germany"),
                command_node_id: slug("minor_theater_norway"),
            },
            DomainEvent::WarEntered {
                nation: minor_nation("norway"),
                side_id: slug("axis"),
            },
        ]
    );
    assert_eq!(
        world.diplomacy_weather().minor_nations["norway"].controlling_major_power,
        Some(slug("germany"))
    );
    assert!(world.diplomacy_weather().minor_nations["norway"].belligerent);
    let mobilized_unit_id = world
        .ground_unit_at_coord(HexCoord::new(0, 4))
        .expect("Norway dormant roster must spawn at (0, 4)");
    let mobilized_unit = &world.entities().ground_units[mobilized_unit_id];
    assert_eq!(mobilized_unit.owner_nation, minor_nation("norway"));
    assert_eq!(mobilized_unit.command_node_id, slug("minor_theater_norway"));
    world
        .verify_cinv6()
        .expect("CINV-6 holds after neutral DeclareWar mobilization");
}

/// Verifies `EventEffect::DeclareWar` targeting a minor with dormant mobilization forces aborts
/// pre-commit with `IntegerOverflow` near `u64::MAX` without mutating `WorldState`, while fitting
/// headroom succeeds (`G-4`, `INV-3`).
#[test]
fn event_effect_declare_war_on_minor_aborts_atomically_on_headroom_overflow() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.oob.minor_mobilization_forces.insert(
        slug("norway"),
        vec![
            MobilizationUnitDef {
                unit_type_id: slug("infantry_div"),
                hex: HexCoord::new(0, 4),
            },
            MobilizationUnitDef {
                unit_type_id: slug("infantry_div"),
                hex: HexCoord::new(1, 4),
            },
        ],
    );
    bundle.events.events.insert(
        slug("ev_uk_war_norway"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::DeclareWar {
                aggressor: slug("uk"),
                target: minor_nation("norway"),
            }],
        },
    );

    let base_world = world_with_uk_active(bundle, 425);
    let live_count = live_entity_count(&base_world);
    let mut overflow_world = with_checkpoint_override(&base_world, |dynamic_state| {
        dynamic_state.turn_meta.next_entity_seq = u64::MAX - live_count - 2;
    });
    let hash_before = overflow_world.compute_hash();
    let overflow_error = evaluate_campaign_events(&mut overflow_world)
        .expect_err("DeclareWar minor mobilization lacking headroom must abort");
    assert_eq!(overflow_error.code, CampaignErrorCode::IntegerOverflow);
    assert_eq!(overflow_world.compute_hash(), hash_before);
    assert!(
        !overflow_world
            .diplomacy_weather()
            .fired_one_shot_events
            .contains("ev_uk_war_norway")
    );
    assert_eq!(
        overflow_world.diplomacy_weather().minor_nations["norway"].controlling_major_power,
        None
    );

    let mut exact_fit_world = with_checkpoint_override(&base_world, |dynamic_state| {
        dynamic_state.turn_meta.next_entity_seq = u64::MAX - live_count - 3;
    });
    evaluate_campaign_events(&mut exact_fit_world)
        .expect("DeclareWar with exact headroom for 2 mobilization units must succeed");
    assert!(
        exact_fit_world
            .ground_unit_at_coord(HexCoord::new(0, 4))
            .is_some()
    );
    assert!(
        exact_fit_world
            .ground_unit_at_coord(HexCoord::new(1, 4))
            .is_some()
    );
    exact_fit_world
        .verify_cinv6()
        .expect("CINV-6 holds after exact-headroom DeclareWar");
}

/// Table-driven check verifying `EventEffect::DeclareWar` runtime graceful no-ops (capitulated
/// target, unspawned target, neutral aligned onto aggressor's side, and zero surviving opposing
/// major powers) emit zero events and preserve `WorldStateHash` (`G-4`, `INV-5`).
#[test]
fn event_effect_declare_war_runtime_noops_emit_zero_events_and_preserve_state() {
    type SetupFn = fn(&mut sim_core::WorldState);
    let cases: [(&str, sim_core::NationId, SetupFn); 4] = [
        (
            "capitulated opposing major target no-ops",
            major_nation("italy"),
            |world| {
                world
                    .capitulate_nation(&major_nation("italy"))
                    .expect("capitulate Italy");
            },
        ),
        (
            "unspawned midgame minor target no-ops",
            minor_nation("poland"),
            |_| {},
        ),
        (
            "neutral minor aligned onto aggressor's own side at runtime no-ops",
            minor_nation("norway"),
            |world| {
                world
                    .align_or_spawn_minor_nation(&slug("norway"), &slug("uk"), None)
                    .expect("align Norway under UK");
            },
        ),
        (
            "neutral minor with zero surviving opposing major powers no-ops",
            minor_nation("norway"),
            |world| {
                world
                    .capitulate_nation(&major_nation("germany"))
                    .expect("capitulate Germany");
                world
                    .capitulate_nation(&major_nation("italy"))
                    .expect("capitulate Italy");
            },
        ),
    ];

    for (label, target_nation, setup) in cases {
        let mut bundle = campaign_sandbox_bundle();
        add_axis_italy(&mut bundle, true);
        bundle.events.events.insert(
            slug("ev_declare_war_noop"),
            DeclarativeEventDef {
                one_shot: false,
                condition: ConditionExpr::TurnAtLeast { turn: 1 },
                decision_prompt: None,
                effects: vec![EventEffect::DeclareWar {
                    aggressor: slug("uk"),
                    target: target_nation,
                }],
            },
        );
        let mut world = world_with_uk_active(bundle, 426);
        setup(&mut world);
        let hash_before = world.compute_hash();

        let report = evaluate_campaign_events(&mut world).expect(label);
        assert_eq!(
            report.triggered_events,
            vec![slug("ev_declare_war_noop")],
            "{label}"
        );
        assert!(report.events.is_empty(), "{label}");
        assert_eq!(world.compute_hash(), hash_before, "{label}");
    }
}

/// Table row `(label, effect, setup)` for active-controller runtime graceful no-op tests.
type RuntimeNoopCase = (&'static str, EventEffect, fn(&mut sim_core::WorldState));

/// Builds table-driven active-controller runtime graceful no-op cases across remaining effects.
fn active_controller_runtime_noop_cases() -> Vec<RuntimeNoopCase> {
    vec![
        (
            "AlignMinor no-ops when minor is already aligned at runtime under active controller",
            EventEffect::AlignMinor {
                minor_nation: slug("norway"),
                controlling_major_power: slug("uk"),
            },
            |world| {
                world
                    .align_or_spawn_minor_nation(&slug("norway"), &slug("usa"), None)
                    .expect("align Norway under USA");
            },
        ),
        (
            "AlignMinor no-ops when minor is capitulated under active controller",
            EventEffect::AlignMinor {
                minor_nation: slug("norway"),
                controlling_major_power: slug("uk"),
            },
            |world| {
                world
                    .capitulate_nation(&minor_nation("norway"))
                    .expect("capitulate Norway");
            },
        ),
        (
            "SpawnMinorNation no-ops when minor is already spawned under active controller",
            EventEffect::SpawnMinorNation {
                minor_nation: slug("poland"),
                controlling_major_power: slug("uk"),
            },
            |world| {
                world
                    .align_or_spawn_minor_nation(&slug("poland"), &slug("usa"), None)
                    .expect("spawn Poland under USA");
            },
        ),
        (
            "SpawnMinorNation no-ops when minor is capitulated under active controller",
            EventEffect::SpawnMinorNation {
                minor_nation: slug("poland"),
                controlling_major_power: slug("uk"),
            },
            |world| {
                world
                    .align_or_spawn_minor_nation(&slug("poland"), &slug("usa"), None)
                    .expect("spawn Poland");
                world
                    .capitulate_nation(&minor_nation("poland"))
                    .expect("capitulate Poland");
            },
        ),
        (
            "SpawnUnit no-ops when owner_nation is an unaligned spawned minor",
            EventEffect::SpawnUnit {
                unit: MobilizationUnitDef {
                    unit_type_id: slug("infantry_div"),
                    hex: HexCoord::new(0, 4),
                },
                owner_nation: minor_nation("norway"),
                command_node_id: None,
            },
            |_| {},
        ),
        (
            "SpawnUnit no-ops when owner_nation is a capitulated major power",
            EventEffect::SpawnUnit {
                unit: MobilizationUnitDef {
                    unit_type_id: slug("infantry_div"),
                    hex: HexCoord::new(4, 3),
                },
                owner_nation: major_nation("france"),
                command_node_id: Some(slug("france_theater_home")),
            },
            |world| {
                world
                    .capitulate_nation(&major_nation("france"))
                    .expect("capitulate France");
            },
        ),
        (
            "AdjustMorale no-ops when targeting a capitulated major power",
            EventEffect::AdjustMorale {
                nation: major_nation("france"),
                delta_bps: 1_000,
            },
            |world| {
                world
                    .capitulate_nation(&major_nation("france"))
                    .expect("capitulate France");
            },
        ),
        (
            "AdjustMobilization no-ops when targeting a capitulated major power",
            EventEffect::AdjustMobilization {
                nation: major_nation("france"),
                delta_bps: -1_000,
            },
            |world| {
                world
                    .capitulate_nation(&major_nation("france"))
                    .expect("capitulate France");
            },
        ),
        (
            "TransferHexes no-ops when targeting a capitulated major power",
            EventEffect::TransferHexes {
                hexes: vec![HexCoord::new(0, 0)],
                new_owner: major_nation("france"),
            },
            |world| {
                world
                    .capitulate_nation(&major_nation("france"))
                    .expect("capitulate France");
            },
        ),
    ]
}

/// Table-driven check verifying remaining `EventEffect` runtime graceful no-ops with active
/// controllers (`AlignMinor`, `SpawnMinorNation`, `SpawnUnit`, `AdjustMorale`,
/// `AdjustMobilization`, `TransferHexes`) emit zero events and preserve `WorldStateHash` (`G-4`,
/// `INV-5`).
#[test]
fn evaluate_campaign_events_remaining_runtime_noops_with_active_controllers() {
    for (label, effect, setup) in active_controller_runtime_noop_cases() {
        let mut bundle = campaign_sandbox_bundle();
        add_allied_france(&mut bundle);
        bundle.events.events.insert(
            slug("ev_active_controller_noop"),
            DeclarativeEventDef {
                one_shot: false,
                condition: ConditionExpr::TurnAtLeast { turn: 1 },
                decision_prompt: None,
                effects: vec![effect],
            },
        );
        let mut world = world_with_uk_active(bundle, 427);
        setup(&mut world);
        let hash_before = world.compute_hash();

        let report = evaluate_campaign_events(&mut world).expect(label);
        assert_eq!(
            report.triggered_events,
            vec![slug("ev_active_controller_noop")],
            "{label}"
        );
        assert!(report.events.is_empty(), "{label}");
        assert_eq!(world.compute_hash(), hash_before, "{label}");
    }
}

/// Verifies `TransferHexes` `FieldHq` evacuation skips a closer friendly land hex occupied by a
/// non-friendly ground unit and selects the next legal friendly land hex (`G-4`, `INV-4`).
#[test]
fn transfer_hexes_field_hq_skips_friendly_hex_occupied_by_non_friendly_unit() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_displace_hq_past_blocker"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::TransferHexes {
                hexes: vec![HexCoord::new(10, 1)],
                new_owner: major_nation("uk"),
            }],
        },
    );
    let mut world = world_with_uk_active(bundle, 428);
    world
        .destroy_ground_unit(&slug("germany_infantry_1"))
        .expect("remove unrelated German ground unit");
    reassign_german_hexes_except(
        &mut world,
        &[
            HexCoord::new(10, 1),
            HexCoord::new(11, 1),
            HexCoord::new(11, 3),
        ],
    );
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(11, 1), 4, false)
        .expect("place hostile UK unit on closer German hex (11, 1)");
    world
        .verify_cinv6()
        .expect("pre-transfer setup satisfies CINV-6");

    evaluate_campaign_events(&mut world).expect("TransferHexes must evacuate HQ past blocker");
    assert_eq!(
        world.entities().command_nodes["germany_hq_front"].kind,
        CommandNodeKind::FieldHq {
            hex: HexCoord::new(11, 3),
        },
        "FieldHq must skip closer friendly hex (11, 1) occupied by hostile UK unit"
    );
    world
        .verify_cinv6()
        .expect("CINV-6 holds after skipping hostile-occupied friendly hex");
}

/// Verifies `TransferHexes` reparents subordinates and removes a displaced `FieldHq` when the
/// only remaining friendly land hex is occupied by a non-friendly ground unit (`G-4`, `INV-4`).
#[test]
fn transfer_hexes_field_hq_reparents_and_removes_when_sole_friendly_hex_has_hostile_unit() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_displace_hq_all_blocked"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::TransferHexes {
                hexes: vec![HexCoord::new(10, 1)],
                new_owner: major_nation("uk"),
            }],
        },
    );
    let mut world = world_with_uk_active(bundle, 429);
    world
        .destroy_ground_unit(&slug("germany_infantry_1"))
        .expect("remove unrelated German ground unit");
    world
        .reassign_command(
            CommandableEntityRef::AirWing {
                id: slug("germany_air_wing_1"),
            },
            slug("germany_hq_front"),
        )
        .expect("attach germany_air_wing_1 to germany_hq_front");
    reassign_german_hexes_except(&mut world, &[HexCoord::new(10, 1), HexCoord::new(11, 0)]);
    world
        .move_ground_unit(&slug("uk_infantry_1"), sandbox_hex_id(11, 0), 4, false)
        .expect("place hostile UK unit on Germany's only other land hex (11, 0)");
    world
        .verify_cinv6()
        .expect("pre-transfer setup satisfies CINV-6");

    evaluate_campaign_events(&mut world)
        .expect("TransferHexes must reparent subordinates and remove blocked FieldHq");
    assert!(
        !world
            .entities()
            .command_nodes
            .contains_key("germany_hq_front"),
        "FieldHq with only a hostile-occupied friendly hex must be removed"
    );
    assert_eq!(
        world.entities().air_wings["germany_air_wing_1"].command_node_id,
        slug("germany_theater_west"),
        "subordinate air wing must be reparented to parent TheaterBranchCommand"
    );
    world
        .verify_cinv6()
        .expect("CINV-6 holds after fallback FieldHq removal");
}

/// Verifies `TransferHexes` populates exact `has_port` and `has_airfield` flags on emitted
/// `DomainEvent::HexCaptured` records for real airfield `(0, 0)` and port `(1, 4)` hexes (`G-4`).
#[test]
fn transfer_hexes_emits_hex_captured_with_exact_port_and_airfield_flags() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_capture_facilities"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::TransferHexes {
                hexes: vec![HexCoord::new(0, 0), HexCoord::new(1, 4)],
                new_owner: major_nation("germany"),
            }],
        },
    );
    let mut world = world_with_uk_active(bundle, 430);
    let report = evaluate_campaign_events(&mut world).expect("facility TransferHexes must succeed");
    assert_eq!(
        report.events,
        vec![
            DomainEvent::HexCaptured {
                hex: HexCoord::new(0, 0),
                old_owner: Some(major_nation("uk")),
                new_owner: major_nation("germany"),
                has_port: false,
                has_airfield: true,
            },
            DomainEvent::HexCaptured {
                hex: HexCoord::new(1, 4),
                old_owner: Some(minor_nation("norway")),
                new_owner: major_nation("germany"),
                has_port: true,
                has_airfield: false,
            },
        ]
    );
    world
        .verify_cinv6()
        .expect("CINV-6 holds after facility capture");
}

/// Verifies `EventEffect::SetDecisionFlag { value: false }` clears a previously `true` flag from
/// `world.diplomacy_weather().decision_flags` (`G-4`, `INV-5`).
#[test]
fn set_decision_flag_false_clears_previously_set_flag() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_clear_flag"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::SetDecisionFlag {
                flag: "winter_offensive_active".to_owned(),
                value: false,
            }],
        },
    );
    let mut world = world_with_uk_active(bundle, 431);
    world
        .set_decision_flag("winter_offensive_active", true)
        .expect("seed winter_offensive_active to true");
    assert_eq!(
        world
            .diplomacy_weather()
            .decision_flags
            .get("winter_offensive_active"),
        Some(&true)
    );

    let report = evaluate_campaign_events(&mut world).expect("clearing flag must succeed");
    assert_eq!(report.triggered_events, vec![slug("ev_clear_flag")]);
    assert!(
        !world
            .diplomacy_weather()
            .decision_flags
            .contains_key("winter_offensive_active"),
        "SetDecisionFlag {{ value: false }} must clear previously true flag"
    );
    assert_eq!(
        campaign_and_events::evaluate_condition(
            &world,
            &ConditionExpr::DecisionFlagSet {
                flag: "winter_offensive_active".to_owned(),
            },
        ),
        Ok(false)
    );
}
