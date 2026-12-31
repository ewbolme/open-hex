//! Integration tests for `evaluate_campaign_events` and `resolve_expired_pending_decisions`
//! across all 11 `EventEffect` variants, deferred FIFO `SpawnMinorNation` mobilization, two-sub-pass
//! `TransferHexes` batch evacuation and `FieldHq` reparenting, `one_shot` and pending decision
//! lifecycles, cumulative `next_entity_seq` headroom atomicity, and `CINV-2` `FowSession`
//! visibility-refresh canaries (`G-3`, `G-4`, `INV-2`, `INV-4`, `INV-5`).

mod common;

use std::collections::BTreeMap;

use campaign_and_events::{
    CampaignErrorCode, annotate_campaign_events, evaluate_campaign_events, execute_campaign_action,
    resolve_expired_pending_decisions,
};
use common::{
    LandUnitSpawnParams, add_axis_italy, add_fort_attachment, add_italy_minor_albania,
    add_spawnable_czech, campaign_sandbox_bundle, composite_with_campaign, live_entity_count,
    major_nation, material_map, minor_nation, sandbox_hex_id, set_power_stockpile, slug,
    spawn_air_wing, spawn_land_unit, spawn_port_ship, with_checkpoint_override,
    world_with_uk_active,
};
use fog_of_war::{FowErrorCode, FowSession};
use scenario_schema::{
    DecisionOptionDef, DecisionSpec, DeclarativeEventDef, EventEffect, MobilizationUnitDef,
};
use sim_core::{
    CampaignAction, CommandableEntityRef, ConditionExpr, DomainEvent, GroundUnitLocation, HexCoord,
    MAX_JS_SAFE_INT, PlayableSide, TurnAction,
};

/// Builds a sandbox bundle with two UK pending-decision spawn events (`ev_dec_a`, `ev_dec_b`,
/// spawning 2 units each) and one Germany pending decision (`ev_dec_other_power`).
fn bundle_with_two_uk_spawn_decisions() -> sim_core::ScenarioBundle {
    let mut bundle = campaign_sandbox_bundle();
    for (event_slug, coordinates) in [
        ("ev_dec_a", [HexCoord::new(1, 0), HexCoord::new(2, 0)]),
        ("ev_dec_b", [HexCoord::new(3, 0), HexCoord::new(0, 1)]),
    ] {
        bundle.events.events.insert(
            slug(event_slug),
            DeclarativeEventDef {
                one_shot: true,
                condition: ConditionExpr::TurnAtLeast { turn: 99 },
                decision_prompt: Some(DecisionSpec {
                    target_major_power: slug("uk"),
                    prompt_key: event_slug.to_owned(),
                    default_option_id: slug("opt_spawn_two"),
                    options: BTreeMap::from([(
                        slug("opt_spawn_two"),
                        DecisionOptionDef {
                            label_key: "spawn_two".to_owned(),
                            effects: coordinates
                                .into_iter()
                                .map(|coord| EventEffect::SpawnUnit {
                                    unit: MobilizationUnitDef {
                                        unit_type_id: slug("infantry_div"),
                                        hex: coord,
                                    },
                                    owner_nation: major_nation("uk"),
                                    command_node_id: Some(slug("uk_theater_west")),
                                })
                                .collect(),
                        },
                    )]),
                }),
                effects: Vec::new(),
            },
        );
    }
    bundle.events.events.insert(
        slug("ev_dec_other_power"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 99 },
            decision_prompt: Some(DecisionSpec {
                target_major_power: slug("germany"),
                prompt_key: "germany_keep".to_owned(),
                default_option_id: slug("opt_keep"),
                options: BTreeMap::from([(
                    slug("opt_keep"),
                    DecisionOptionDef {
                        label_key: "keep".to_owned(),
                        effects: Vec::new(),
                    },
                )]),
            }),
            effects: Vec::new(),
        },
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
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 99 },
            decision_prompt: Some(DecisionSpec {
                target_major_power: slug("germany"),
                prompt_key: "germany_timeout".to_owned(),
                default_option_id: slug("opt_default"),
                options: BTreeMap::from([(
                    slug("opt_default"),
                    DecisionOptionDef {
                        label_key: "default".to_owned(),
                        effects: vec![EventEffect::SetDecisionFlag {
                            flag: "germany_timed_out".to_owned(),
                            value: true,
                        }],
                    },
                )]),
            }),
            effects: Vec::new(),
        },
    );
    let mut world = world_with_uk_active(bundle, 401);
    world
        .set_pending_decision(slug("ev_germany_timeout"), slug("germany"))
        .expect("register Germany pending decision");

    // Active power is UK (Allies), yet resolving Germany's expired decisions succeeds cleanly.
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

    // Unknown power -> PreconditionFailed; capitulated power -> InactivePower.
    let hash_before = world.compute_hash();
    let unknown_error = resolve_expired_pending_decisions(&mut world, &slug("unknown_power"))
        .expect_err("unknown power must return PreconditionFailed");
    assert_eq!(unknown_error.code, CampaignErrorCode::PreconditionFailed);
    assert_eq!(world.compute_hash(), hash_before);

    world
        .capitulate_nation(&major_nation("usa"))
        .expect("capitulate USA");
    let inactive_error = resolve_expired_pending_decisions(&mut world, &slug("usa"))
        .expect_err("capitulated power must return InactivePower");
    assert_eq!(inactive_error.code, CampaignErrorCode::InactivePower);

    // Post-victory MatchEnded guard on both entrypoints.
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

/// Verifies `evaluate_campaign_events` across `SetBelligerent`, `DeclareWar`, `AlignMinor`,
/// `AdjustMorale`, `AdjustMobilization`, `SetDecisionFlag`, `GrantResources` (`MAX_JS_SAFE_INT`
/// saturation), ascending `EventId` order, `one_shot` non-refiring, pending decision
/// non-duplication, and skipping prompt registration for capitulated target powers (`G-3`, `G-4`,
/// `INV-5`).
#[test]
fn evaluate_campaign_events_applies_core_effects_clamps_saturates_and_enforces_one_shot() {
    let mut bundle = campaign_sandbox_bundle();
    add_axis_italy(&mut bundle, false);
    add_italy_minor_albania(&mut bundle, false);

    bundle.events.events.insert(
        slug("ev_01_diplomacy_and_gauges"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![
                EventEffect::SetBelligerent {
                    nation: minor_nation("albania"),
                    belligerent: true,
                },
                EventEffect::AlignMinor {
                    minor_nation: slug("norway"),
                    controlling_major_power: slug("uk"),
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
                    delta_bps: 9_000,
                },
                EventEffect::AdjustMobilization {
                    nation: minor_nation("canada"),
                    delta_bps: -9_000,
                },
                EventEffect::SetDecisionFlag {
                    flag: "step_one_done".to_owned(),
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
    bundle.events.events.insert(
        slug("ev_02_recurring_decision"),
        DeclarativeEventDef {
            one_shot: false,
            condition: ConditionExpr::DecisionFlagSet {
                flag: "step_one_done".to_owned(),
            },
            decision_prompt: Some(DecisionSpec {
                target_major_power: slug("uk"),
                prompt_key: "uk_recurring".to_owned(),
                default_option_id: slug("opt_clear"),
                options: BTreeMap::from([(
                    slug("opt_clear"),
                    DecisionOptionDef {
                        label_key: "clear".to_owned(),
                        effects: vec![EventEffect::SetDecisionFlag {
                            flag: "step_one_done".to_owned(),
                            value: false,
                        }],
                    },
                )]),
            }),
            effects: vec![EventEffect::DeclareWar {
                aggressor: slug("usa"),
                target: major_nation("germany"),
            }],
        },
    );
    bundle.events.events.insert(
        slug("ev_03_capitulated_target_prompt"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: Some(DecisionSpec {
                target_major_power: slug("italy"),
                prompt_key: "italy_skip".to_owned(),
                default_option_id: slug("opt_skip"),
                options: BTreeMap::from([(
                    slug("opt_skip"),
                    DecisionOptionDef {
                        label_key: "skip".to_owned(),
                        effects: Vec::new(),
                    },
                )]),
            }),
            effects: Vec::new(),
        },
    );

    let mut world = world_with_uk_active(bundle, 402);
    world
        .capitulate_nation(&major_nation("italy"))
        .expect("capitulate Italy so ev_03 skips prompt registration");
    set_power_stockpile(
        &mut world,
        "uk",
        material_map(&[("raw_materials", 120), ("steel", MAX_JS_SAFE_INT - 5)]),
        MAX_JS_SAFE_INT - 2,
        MAX_JS_SAFE_INT - 1,
        42,
        7_500,
    );

    let first_report =
        evaluate_campaign_events(&mut world).expect("first evaluate_campaign_events pass");
    assert_eq!(
        first_report.triggered_events,
        vec![
            slug("ev_01_diplomacy_and_gauges"),
            slug("ev_02_recurring_decision"),
            slug("ev_03_capitulated_target_prompt"),
        ]
    );
    assert_eq!(
        first_report.registered_decisions,
        vec![slug("ev_02_recurring_decision")]
    );
    assert!(first_report.resolved_decisions.is_empty());
    assert!(
        !world
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_03_capitulated_target_prompt"),
        "decision prompt for capitulated major power must not be registered"
    );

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
        10_000
    );
    assert_eq!(
        world.diplomacy_weather().minor_nations["canada"].mobilization_bps,
        0
    );

    let uk_economy = &world.economy().stockpiles["uk"];
    assert_eq!(uk_economy.materials.get("raw_materials"), Some(&120));
    assert_eq!(uk_economy.materials.get("steel"), Some(&MAX_JS_SAFE_INT));
    assert_eq!(uk_economy.fuel, MAX_JS_SAFE_INT);
    assert_eq!(uk_economy.manpower, MAX_JS_SAFE_INT);
    assert_eq!(uk_economy.available_ic, 42);
    assert_eq!(uk_economy.last_ic_headroom_bps, 7_500);

    // Second pass: one_shot ev_01/ev_03 do not re-fire, and pending ev_02 does not duplicate.
    let second_report =
        evaluate_campaign_events(&mut world).expect("second evaluate_campaign_events pass");
    assert!(second_report.triggered_events.is_empty());
    assert!(second_report.registered_decisions.is_empty());
    assert!(second_report.events.is_empty());
    world.verify_cinv6().expect("CINV-6 holds after events");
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

    let mut world = world_with_uk_active(bundle, 403);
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

    // FIFO deferred flush mobilizes Poland (`dyn_u_1`) onto (11, 5) then Czech (`dyn_u_2`) onto (10, 4).
    let poland_unit = &world.entities().ground_units["dyn_u_1"];
    assert_eq!(poland_unit.owner_nation, minor_nation("poland"));
    assert_eq!(
        poland_unit.location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(11, 5),
        }
    );
    let czech_unit = &world.entities().ground_units["dyn_u_2"];
    assert_eq!(czech_unit.owner_nation, minor_nation("czech"));
    assert_eq!(
        czech_unit.location,
        GroundUnitLocation::LandHex {
            hex: sandbox_hex_id(10, 4),
        }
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

    let mut world = world_with_uk_active(bundle, 404);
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
/// `TheaterBranchCommand`, and skips gracefully when zero legal hexes exist (`G-4`, `INV-4`).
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
    let mut world = world_with_uk_active(bundle, 405);
    world
        .advance_unlocked_tech_tier(&slug("uk"), &slug("armor"), 1)
        .expect("unlock UK armor tier 1 (+1 movement_points)");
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
    // Distance-1 odd-q neighbors of (2, 1): smallest unoccupied friendly HexId is (1, 0) = HexId(1).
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
            .all(|ship| ship.owner_nation != major_nation("uk")),
        "naval SpawnUnit with zero friendly ports must skip gracefully"
    );
    world.verify_cinv6().expect("CINV-6 holds after SpawnUnit");
}

/// Verifies two-sub-pass `TransferHexes` over a multi-hex batch evacuates displaced ground units
/// (preserving movement points and `has_acted`), evacuates co-located `FieldHq`s preferring empty
/// hexes, removes non-friendly `FixedAttachmentState`s, emits `HexCaptured`, and resets
/// `supply_level == 0` immediately in both `Stage2ValidationView` and `FowView` (`G-4`, `INV-2`,
/// `INV-4`).
#[test]
fn transfer_hexes_two_sub_pass_evacuates_units_colocated_hqs_attachments_and_resets_supply() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_rhineland_transfer"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 99 },
            decision_prompt: Some(DecisionSpec {
                target_major_power: slug("uk"),
                prompt_key: "rhineland".to_owned(),
                default_option_id: slug("opt_seize"),
                options: BTreeMap::from([(
                    slug("opt_seize"),
                    DecisionOptionDef {
                        label_key: "seize".to_owned(),
                        effects: vec![EventEffect::TransferHexes {
                            hexes: vec![
                                HexCoord::new(9, 1),
                                HexCoord::new(10, 1),
                                HexCoord::new(10, 2),
                            ],
                            new_owner: major_nation("uk"),
                        }],
                    },
                )]),
            }),
            effects: Vec::new(),
        },
    );
    let mut world = world_with_uk_active(bundle, 406);
    world
        .set_pending_decision(slug("ev_rhineland_transfer"), slug("uk"))
        .expect("register UK transfer decision");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParams {
            unit_slug: "germany_infantry_2",
            unit_type_slug: "infantry_div",
            owner_nation: major_nation("germany"),
            command_node_slug: "germany_theater_west",
            coordinate: HexCoord::new(10, 2),
        },
    );
    world
        .set_ground_unit_mp_and_acted(&slug("germany_infantry_1"), 2, true)
        .expect("set custom movement points and acted flag on germany_infantry_1");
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
    world
        .set_hex_supply_level(sandbox_hex_id(10, 1), 75)
        .expect("seed high supply on (10, 1)");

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

    let stage2_view = session.stage2_validation_view().expect("Stage 2 view");
    assert_eq!(
        stage2_view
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
            .contains_key("german_westwall"),
        "non-friendly fixed attachment must be removed"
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
    let colocated_field_hq_coord =
        match final_world.entities().command_nodes["germany_hq_colocated"].kind {
            sim_core::CommandNodeKind::FieldHq { hex } => hex,
            _ => panic!("expected FieldHq"),
        };
    let front_field_hq_coord = match final_world.entities().command_nodes["germany_hq_front"].kind {
        sim_core::CommandNodeKind::FieldHq { hex } => hex,
        _ => panic!("expected FieldHq"),
    };
    assert_ne!(colocated_field_hq_coord, HexCoord::new(10, 1));
    assert_ne!(front_field_hq_coord, HexCoord::new(10, 1));
    assert_ne!(
        colocated_field_hq_coord, front_field_hq_coord,
        "co-located FieldHqs should spread onto distinct friendly hexes when available"
    );
}

/// Verifies last-hex `TransferHexes` `FieldHq` removal reparents ALL FOUR `CommandableEntityRef`
/// subordinate kinds (`GroundUnit` [land + embarked], `PortShip`, `TaskForce`, `AirWing`) to the
/// parent `TheaterBranchCommand` before calling `remove_field_hq` (`G-4`, `INV-4`).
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

    let mut world = world_with_uk_active(bundle, 407);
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
        .expect("assemble germany_task_force_1 under germany_hq_front");
    spawn_land_unit(
        &mut world,
        LandUnitSpawnParams {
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
            .command_nodes
            .contains_key("germany_hq_front"),
        "displaced last-hex FieldHq must be removed"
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

/// Verifies `resolve_expired_pending_decisions` performs one pass-wide cumulative `next_entity_seq`
/// headroom check across all expiring decisions before clearing any pending decision (`G-4`,
/// `INV-3`, `INV-5`).
#[test]
fn resolve_expired_pending_decisions_aborts_atomically_on_cumulative_headroom_overflow() {
    let mut base_world = world_with_uk_active(bundle_with_two_uk_spawn_decisions(), 408);
    base_world
        .set_pending_decision(slug("ev_dec_b"), slug("uk"))
        .expect("register ev_dec_b");
    base_world
        .set_pending_decision(slug("ev_dec_a"), slug("uk"))
        .expect("register ev_dec_a");

    // 1 decision (+2 spawns) would fit, but 2 decisions (+4 spawns) exceed `< u64::MAX`.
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
/// in ascending `EventId` order via `default_option_id` while leaving other powers' decisions
/// intact (`G-4`, `INV-5`).
#[test]
fn resolve_expired_pending_decisions_resolves_power_decisions_in_ascending_order() {
    let mut world = world_with_uk_active(bundle_with_two_uk_spawn_decisions(), 409);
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
            .pending_decisions
            .contains_key("ev_dec_a")
    );
    assert!(
        !world
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_dec_b")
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
    let mut world = world_with_uk_active(bundle, 410);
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
        LandUnitSpawnParams {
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
    let allies_before = session.fow_view(&slug("allies")).expect("allies before");
    assert!(
        !allies_before
            .spotted_ground_units
            .contains_key("germany_infantry_1")
    );
    let axis_before = session.fow_view(&slug("axis")).expect("axis before");
    assert!(
        axis_before
            .spotted_ground_units
            .contains_key("uk_scout_7_3")
    );

    // 1. War entry aligns neutral Norway under Axis Germany -> neutral_norway side is vacated.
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
    let axis_after_norway = session.fow_view(&slug("axis")).expect("axis after Norway");
    assert!(axis_after_norway.is_hex_visible(sandbox_hex_id(0, 4)));

    // 2. Advance to Turn 2 and run breakaway spawn + TransferHexes seizing (8, 3) & (11, 5).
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
            .contains_key("germany_infantry_1"),
        "distant unspotted German unit must remain hidden to Allies"
    );

    // Axis lost german_fort_8_3 on (8, 3); ensure its attachment and adjacent vision are gone.
    let axis_after = session
        .fow_view(&slug("axis"))
        .expect("axis after transfer");
    assert!(
        !axis_after
            .friendly_fixed_attachments
            .contains_key("german_fort_8_3")
    );
    assert!(
        !axis_after.spotted_ground_units.contains_key("uk_scout_7_3"),
        "removing enemy fixed attachment must revoke its adjacent sensor vision"
    );
    assert_eq!(
        allies_after
            .hex_view(sandbox_hex_id(8, 3))
            .expect("(8, 3) visible to Allies")
            .supply_level,
        Some(0)
    );
}
