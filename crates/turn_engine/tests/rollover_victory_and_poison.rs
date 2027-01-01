//! Round-rollover Phase A/B closure splitting, `TriggerVictory` short-circuiting across Turn-1
//! init, Step 1 expired decisions, and `Stage2Strategic`, round-end convoy phase ordering,
//! side-half interdiction and power-start mission expiry, once-per-round campaign event cadence,
//! `max_rounds` VP tiebreak (including `u32::MAX`), and fail-closed `SessionPoisoned` write-fence
//! enforcement (`G-2`, `G-7`, `INV-2`, `INV-3`, `INV-7`).

mod common;

use std::collections::BTreeMap;

use common::{
    add_atlantic_convoy_route, insert_task_force_via_checkpoint, major_nation, make_decision_event,
    minor_nation, sandbox_bundle, sandbox_hex_id, sandbox_viewport, sandbox_world, slug,
    with_checkpoint_override,
};
use fog_of_war::{
    ApplyActionError, FilteredDomainEvent, FowErrorCode, SimulationEngine, TurnExecutionStage,
    ValidationErrorCode,
};
use scenario_schema::{DeclarativeEventDef, EventEffect, MobilizationUnitDef};
use sim_core::{
    ActiveAirDirective, ActiveAirDirectiveKind, ActiveConvoyMissionKind, CampaignAction,
    ConditionExpr, GroundAction, HexCoord, NavalAirAction, PlayableSide, ProductionQueueItem,
    TurnAction, WorldState,
};
use turn_engine::{TurnEngine, TurnEngineErrorCode};

/// Asserts that a poisoned `TurnEngine` reports `is_poisoned() == true`, rejects `world()` and
/// `victory_points()` with `SessionPoisoned`, returns `RuleViolation` from `validate_action`, and
/// fails closed with `FowErrorCode::SimCoreError` on every fallible `SimulationEngine` method.
fn assert_poisoned_engine_fails_closed(engine: &mut TurnEngine, case_label: &str) {
    assert!(
        engine.is_poisoned(),
        "{case_label}: is_poisoned must be true"
    );
    assert_eq!(
        engine.world().expect_err(case_label).code,
        TurnEngineErrorCode::SessionPoisoned,
        "{case_label}: world() must return SessionPoisoned"
    );
    assert_eq!(
        engine.victory_points().expect_err(case_label).code,
        TurnEngineErrorCode::SessionPoisoned,
        "{case_label}: victory_points() must return SessionPoisoned"
    );

    let probe_action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };
    assert_eq!(
        engine
            .validate_action(&probe_action)
            .expect_err(case_label)
            .code(),
        ValidationErrorCode::RuleViolation,
        "{case_label}: validate_action must return RuleViolation when poisoned"
    );
    assert!(matches!(
        engine.apply_action(&probe_action),
        Err(ApplyActionError::Engine(ref fow_error))
            if fow_error.code == FowErrorCode::SimCoreError
    ));

    let allies_side = slug("allies");
    let viewport = sandbox_viewport();
    let fallible_codes = [
        engine.active_fow_view().expect_err(case_label).code,
        engine.fow_view(&allies_side).expect_err(case_label).code,
        engine
            .theater_fow_slice(&allies_side, &slug("uk"), &slug("uk_theater_west"), None)
            .expect_err(case_label)
            .code,
        engine
            .render_slice(&allies_side, viewport)
            .expect_err(case_label)
            .code,
        engine.stage2_validation_view().expect_err(case_label).code,
        engine.observer_view().expect_err(case_label).code,
        engine
            .observer_render_slice(viewport)
            .expect_err(case_label)
            .code,
        engine
            .turn_event_log(&allies_side)
            .expect_err(case_label)
            .code,
        engine
            .combat_reports(&allies_side)
            .expect_err(case_label)
            .code,
        engine.begin_stage2().expect_err(case_label).code,
        engine.finish_stage2().expect_err(case_label).code,
        engine.end_turn().expect_err(case_label).code,
    ];
    for error_code in fallible_codes {
        assert_eq!(
            error_code,
            FowErrorCode::SimCoreError,
            "{case_label}: fallible SimulationEngine method must return SimCoreError when poisoned"
        );
    }
}

/// Verifies Phase A/B round-rollover splitting isolates Round `T+1` events into Turn `T+1` logs
/// across `Allies`, `Axis`, and isolated neutral `MinorNation` `SideId`s, keeps them out of Turn
/// `T`'s `EndTurnResult.turn_event_log`, and clears expired Round `T` transient reveals before
/// Phase B runs (`G-2`, `INV-2`, `INV-7`).
#[test]
fn round_rollover_phase_a_and_b_split_isolates_logs_and_clears_transient_reveals() {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_turn_2_usa_enters"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 2 },
            decision_prompt: None,
            effects: vec![EventEffect::SetBelligerent {
                nation: major_nation("usa"),
                belligerent: true,
            }],
        },
    );

    let mut world = WorldState::from_scenario(bundle, 401).expect("world");
    world
        .apply_transient_reveals(&slug("axis"), &[sandbox_hex_id(2, 1)])
        .expect("seed Round 1 Axis transient reveal");
    let world = with_checkpoint_override(&world, |dynamic| {
        dynamic.turn_meta.active_side = PlayableSide::Axis;
        dynamic.turn_meta.active_power = slug("germany");
    });

    let mut engine = TurnEngine::from_world_unmodified(world);
    let rollover = engine
        .end_turn()
        .expect("Germany Turn 1 -> Turn 2 UK rollover");

    assert_eq!(rollover.completed_turn, 1);
    assert_eq!(rollover.next_turn, 2);
    assert!(rollover.transient_reveals_cleared);
    assert!(
        !engine
            .world()
            .expect("world")
            .transient_reveals()
            .contains_key("axis"),
        "Round 1 Axis transient reveal must be cleared before Phase B"
    );

    let is_usa_war_entry = |entry: &fog_of_war::TurnEventEntry| {
        matches!(
            &entry.event,
            FilteredDomainEvent::WarEntered { nation, .. } if *nation == major_nation("usa")
        )
    };
    assert!(
        !rollover.turn_event_log.entries.iter().any(is_usa_war_entry),
        "Round 2 event must not leak into Turn 1 EndTurnResult.turn_event_log"
    );

    for side_slug in ["allies", "axis", "neutral_norway"] {
        let log = engine
            .turn_event_log(&slug(side_slug))
            .expect("active side Turn 2 event log");
        assert_eq!(log.turn, 2, "{side_slug} log must be stamped Turn 2");
        assert!(
            log.entries.iter().any(is_usa_war_entry),
            "Round 2 WarEntered event must survive in {side_slug} Turn 2 log"
        );
    }
}

/// Verifies Phase B Step 8 victory leaves Turn `T` snapshot fields intact, refreshes next-turn
/// cursor fields on `EndTurnResult`, and updates `victor()`, `state_hash()`, and
/// `active_fow_view()` consistently (`G-2`, `INV-7`).
#[test]
fn phase_b_step_8_victory_keeps_turn_t_snapshot_and_updates_engine_state() {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_turn_2_axis_victory"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 2 },
            decision_prompt: None,
            effects: vec![EventEffect::TriggerVictory {
                winner: PlayableSide::Axis,
            }],
        },
    );
    let world = with_checkpoint_override(
        &WorldState::from_scenario(bundle, 402).expect("world"),
        |dynamic| {
            dynamic.turn_meta.active_side = PlayableSide::Axis;
            dynamic.turn_meta.active_power = slug("germany");
        },
    );

    let mut engine = TurnEngine::from_world_unmodified(world);
    let rollover = engine
        .end_turn()
        .expect("Germany Turn 1 -> Turn 2 Step 8 victory");

    assert_eq!(rollover.completed_turn, 1);
    assert_eq!(rollover.completed_power, slug("germany"));
    assert_eq!(rollover.next_turn, 2);
    assert_eq!(rollover.next_active_side, PlayableSide::Allies);
    assert_eq!(rollover.next_active_power, slug("uk"));
    assert!(
        !rollover
            .turn_event_log
            .entries
            .iter()
            .any(|entry| matches!(entry.event, FilteredDomainEvent::VictoryTriggered { .. })),
        "Round 2 VictoryTriggered must not appear in Turn 1 EndTurnResult.turn_event_log"
    );

    assert_eq!(engine.victor(), Some(PlayableSide::Axis));
    assert_eq!(
        engine.active_fow_view().expect("active_fow_view").victor,
        Some(PlayableSide::Axis)
    );
    assert_eq!(
        engine.state_hash(),
        engine.world().expect("world").compute_hash()
    );
    assert_eq!(
        engine
            .observer_view()
            .expect("observer_view unlocked")
            .victor,
        Some(PlayableSide::Axis)
    );
}

/// Verifies `EventEffect::TriggerVictory` short-circuits cleanly during Turn-1 initialization
/// (`TurnEngine::new`) without running opening economy activation (`G-2`, `INV-7`).
#[test]
fn trigger_victory_in_turn_one_init_short_circuits_opening_economy() {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_turn_1_instant_win"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::TriggerVictory {
                winner: PlayableSide::Allies,
            }],
        },
    );

    scenario_schema::validate_canonical_bundle(&bundle)
        .expect("turn1 victory bundle must be canonical");
    let engine = TurnEngine::from_scenario(bundle, 403).expect("Turn-1 victory init must succeed");
    assert_eq!(engine.victor(), Some(PlayableSide::Allies));
    assert_eq!(
        engine.world().expect("world").economy().stockpiles["uk"].available_ic,
        0,
        "opening economy turn must be skipped when Turn-1 event declares victory"
    );
    assert!(
        engine
            .turn_event_log(&slug("allies"))
            .expect("allies log")
            .entries
            .iter()
            .any(|entry| matches!(
                entry.event,
                FilteredDomainEvent::VictoryTriggered {
                    winner: PlayableSide::Allies
                }
            ))
    );
}

/// Verifies `EventEffect::TriggerVictory` inside Step 1 expired pending decisions short-circuits
/// both mid-round (`uk`) and end-of-round (`germany`) without advancing the turn cursor (`G-2`,
/// `INV-7`).
#[test]
fn step_1_expired_decision_victory_short_circuits_mid_round_and_end_of_round() {
    // Mid-round: UK pending decision expires into Allies victory on UK's end_turn.
    let mut mid_round_bundle = sandbox_bundle();
    mid_round_bundle.events.events.insert(
        slug("ev_uk_timeout_win"),
        make_decision_event(
            "uk",
            "opt_win",
            vec![(
                "opt_win",
                vec![EventEffect::TriggerVictory {
                    winner: PlayableSide::Allies,
                }],
            )],
            1,
        ),
    );
    scenario_schema::validate_canonical_bundle(&mid_round_bundle)
        .expect("mid_round_bundle must be canonical");
    let mut mid_round_engine =
        TurnEngine::from_scenario(mid_round_bundle, 404).expect("init mid-round engine");
    let mid_round_result = mid_round_engine
        .end_turn()
        .expect("mid-round Step 1 timeout victory");
    assert_eq!(mid_round_engine.victor(), Some(PlayableSide::Allies));
    assert_eq!(mid_round_engine.turn(), 1);
    assert_eq!(mid_round_engine.active_power(), &slug("uk"));
    assert_eq!(mid_round_result.next_turn, 1);

    // End-of-round: Germany pending decision expires into Axis victory on Germany's end_turn.
    let mut end_round_bundle = sandbox_bundle();
    end_round_bundle.events.events.insert(
        slug("ev_germany_timeout_win"),
        make_decision_event(
            "germany",
            "opt_win",
            vec![(
                "opt_win",
                vec![EventEffect::TriggerVictory {
                    winner: PlayableSide::Axis,
                }],
            )],
            1,
        ),
    );
    scenario_schema::validate_canonical_bundle(&end_round_bundle)
        .expect("end_round_bundle must be canonical");
    let mut end_round_engine =
        TurnEngine::from_scenario(end_round_bundle, 404).expect("init end-of-round engine");
    let _ = end_round_engine.end_turn().expect("UK -> USA");
    let _ = end_round_engine.end_turn().expect("USA -> Germany");
    let end_round_result = end_round_engine
        .end_turn()
        .expect("end-of-round Step 1 timeout victory");
    assert_eq!(end_round_engine.victor(), Some(PlayableSide::Axis));
    assert_eq!(end_round_engine.turn(), 1);
    assert_eq!(end_round_engine.active_power(), &slug("germany"));
    assert_eq!(end_round_result.next_turn, 1);
}

/// Verifies `EventEffect::TriggerVictory` executed via `CampaignAction::RespondDecision` during
/// `Stage2Strategic` auto-exits the session to `TurnExecutionStage::LiveExecution` (`G-2`,
/// `INV-3`).
#[test]
fn stage2_respond_decision_victory_auto_exits_to_live_execution() {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_stage2_armistice"),
        make_decision_event(
            "uk",
            "opt_accept",
            vec![(
                "opt_accept",
                vec![EventEffect::TriggerVictory {
                    winner: PlayableSide::Allies,
                }],
            )],
            1,
        ),
    );

    scenario_schema::validate_canonical_bundle(&bundle)
        .expect("stage2 armistice bundle must be canonical");
    let mut engine = TurnEngine::from_scenario(bundle, 405).expect("init engine");
    engine.begin_stage2().expect("enter Stage 2");
    assert_eq!(engine.stage(), TurnExecutionStage::Stage2Strategic);

    let _ = engine
        .apply_action(&TurnAction::Campaign {
            action: CampaignAction::RespondDecision {
                event_id: slug("ev_stage2_armistice"),
                option_id: slug("opt_accept"),
            },
        })
        .expect("Stage 2 RespondDecision victory must succeed");

    assert_eq!(engine.victor(), Some(PlayableSide::Allies));
    assert_eq!(engine.stage(), TurnExecutionStage::LiveExecution);
}

/// Verifies round-end convoys execute `resolve_convoy_operations` before `resolve_convoy_routes`
/// so newly computed raider interdiction reduces economic deliveries on that same rollover (`G-2`,
/// `INV-7`).
#[test]
fn round_end_convoys_resolve_operations_before_economic_routes() {
    let mut bundle = sandbox_bundle();
    bundle
        .factions
        .major_powers
        .get_mut("usa")
        .expect("usa")
        .initial_belligerent = true;
    add_atlantic_convoy_route(&mut bundle);

    let world = WorldState::from_scenario(bundle, 406).expect("world");
    let world = insert_task_force_via_checkpoint(
        &world,
        "germany_raider_task_force",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(6, 5),
        &[(
            "germany_raider_destroyer",
            "destroyer",
            major_nation("germany"),
        )],
        Some(("atlantic_convoy", ActiveConvoyMissionKind::Raid)),
    );
    let world = with_checkpoint_override(&world, |dynamic| {
        dynamic.turn_meta.active_side = PlayableSide::Axis;
        dynamic.turn_meta.active_power = slug("germany");
    });

    let uk_fuel_before = world.economy().stockpiles["uk"].fuel;
    let mut engine = TurnEngine::from_world_unmodified(world);
    let _ = engine
        .end_turn()
        .expect("round rollover executes convoy operations before convoy routes");

    let post_world = engine.world().expect("world");
    let interdiction_bps = post_world.economy().convoy_interdiction_bps["atlantic_convoy"];
    assert!(
        interdiction_bps > 0,
        "resolve_convoy_operations must update convoy_interdiction_bps from surviving German raider"
    );
    let fuel_delivered = post_world.economy().stockpiles["uk"].fuel - uk_fuel_before;
    assert!(
        fuel_delivered > 0 && fuel_delivered < 30,
        "resolve_convoy_routes must apply the freshly computed interdiction ({fuel_delivered} < 30)"
    );
}

/// Verifies side-half `expire_air_interdiction` runs before `run_land_turn_transition` recomputes
/// supply, and `expire_power_missions` clears only the entering power's directives (`G-2`,
/// `INV-7`).
#[test]
fn side_half_interdiction_expires_before_supply_and_power_missions_expire_on_entry() {
    let mut world = sandbox_world(407);
    // Seed interdiction on UK land hex (1, 0) (inflicted by Axis) and active directives on both sides.
    world
        .set_hex_air_interdiction(sandbox_hex_id(1, 0), 80)
        .expect("seed air interdiction on UK hex (1, 0)");
    let world = with_checkpoint_override(&world, |dynamic| {
        dynamic.turn_meta.active_side = PlayableSide::Allies;
        dynamic.turn_meta.active_power = slug("usa");
        dynamic
            .entities
            .air_wings
            .get_mut("uk_air_wing_1")
            .expect("uk_air_wing_1")
            .directive = Some(ActiveAirDirective {
            directive: ActiveAirDirectiveKind::AirSuperiority,
            target_hex: sandbox_hex_id(2, 1),
            radius_hexes: 1,
        });
        dynamic
            .entities
            .air_wings
            .get_mut("germany_air_wing_1")
            .expect("germany_air_wing_1")
            .directive = Some(ActiveAirDirective {
            directive: ActiveAirDirectiveKind::AirSuperiority,
            target_hex: sandbox_hex_id(9, 1),
            radius_hexes: 1,
        });
    });

    let mut engine = TurnEngine::from_world_unmodified(world);
    // USA -> Germany starts Axis's side half: Step 5 expires Axis's prior interdiction on UK hex
    // (1, 0) BEFORE Step 6 recomputes supply, and Step 7 expires Germany's missions (not UK's!).
    let transition = engine.end_turn().expect("USA -> Germany");
    assert_eq!(transition.next_active_power, slug("germany"));

    let post_world = engine.world().expect("world");
    let corridor_hex = post_world
        .hex_dynamic(sandbox_hex_id(1, 0))
        .expect("UK hex (1, 0)");
    assert_eq!(corridor_hex.air_interdiction, 0);
    assert_eq!(
        corridor_hex.supply_level, 85,
        "supply recomputation must observe cleared air_interdiction (100 - 15 Plains cost = 85)"
    );
    assert!(
        post_world.entities().air_wings["germany_air_wing_1"]
            .directive
            .is_none(),
        "entering power Germany must have its prior missions expired"
    );
    assert!(
        post_world.entities().air_wings["uk_air_wing_1"]
            .directive
            .is_some(),
        "opposing power UK must keep its missions until UK's next turn starts"
    );
}

/// Verifies `evaluate_campaign_events` runs strictly once per round while pending decisions stay
/// open across earlier powers' turns and resolve at the owning power's end-of-turn Step 1 (`G-2`,
/// `INV-7`).
#[test]
fn campaign_events_run_once_per_round_and_decisions_expire_at_owner_end_turn() {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_recurring_lend_lease"),
        DeclarativeEventDef {
            one_shot: false,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::GrantResources {
                major_power: slug("uk"),
                materials: BTreeMap::new(),
                fuel: 10,
                manpower: 0,
            }],
        },
    );
    bundle.events.events.insert(
        slug("ev_usa_prompt"),
        make_decision_event(
            "usa",
            "opt_default",
            vec![(
                "opt_default",
                vec![EventEffect::GrantResources {
                    major_power: slug("usa"),
                    materials: BTreeMap::new(),
                    fuel: 25,
                    manpower: 0,
                }],
            )],
            1,
        ),
    );

    scenario_schema::validate_canonical_bundle(&bundle).expect("cadence bundle must be canonical");
    let mut engine = TurnEngine::from_scenario(bundle, 408).expect("init engine");
    assert_eq!(
        engine.world().expect("world").economy().stockpiles["uk"].fuel,
        250
    );
    assert!(
        engine
            .world()
            .expect("world")
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_usa_prompt")
    );

    // UK -> USA: recurring event must NOT re-fire; USA's prompt stays open for USA's Stage 2.
    let _ = engine.end_turn().expect("UK -> USA");
    assert_eq!(
        engine.world().expect("world").economy().stockpiles["uk"].fuel,
        250
    );
    assert!(
        engine
            .world()
            .expect("world")
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_usa_prompt")
    );
    engine.begin_stage2().expect("USA enters Stage 2");
    let _ = engine.finish_stage2().expect("USA exits Stage 2");

    // USA -> Germany: Step 1 resolves USA's expired prompt (+25 fuel); recurring event still 1x.
    let _ = engine.end_turn().expect("USA -> Germany");
    assert_eq!(
        engine.world().expect("world").economy().stockpiles["usa"].fuel,
        425
    );
    assert_eq!(
        engine.world().expect("world").economy().stockpiles["uk"].fuel,
        250
    );
    assert!(
        !engine
            .world()
            .expect("world")
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_usa_prompt")
    );

    // Germany -> Turn 2 UK: Phase B Step 8 fires recurring event its second time (+10 fuel).
    let _ = engine.end_turn().expect("Germany -> Turn 2 UK");
    assert_eq!(
        engine.world().expect("world").economy().stockpiles["uk"].fuel,
        260
    );
}

/// Verifies `max_rounds` VP tiebreak triggers while `turn == max_rounds` without calling
/// `advance_turn`, including at `max_rounds == u32::MAX` (`G-2`, `INV-7`).
#[test]
fn max_rounds_vp_tiebreak_triggers_without_advancing_turn_including_u32_max() {
    let mut one_round_bundle = sandbox_bundle();
    one_round_bundle.meta.calendar.max_rounds = 1;
    let one_round_world = with_checkpoint_override(
        &WorldState::from_scenario(one_round_bundle, 409).expect("one_round_world"),
        |dynamic| {
            dynamic.turn_meta.active_side = PlayableSide::Axis;
            dynamic.turn_meta.active_power = slug("germany");
        },
    );
    let mut one_round_engine = TurnEngine::from_world_unmodified(one_round_world);
    let one_round_end = one_round_engine
        .end_turn()
        .expect("max_rounds == 1 tiebreak must succeed");
    assert_eq!(one_round_engine.victor(), Some(PlayableSide::Allies));
    assert_eq!(one_round_engine.turn(), 1);
    assert_eq!(one_round_end.next_turn, 1);

    let mut max_u32_bundle = sandbox_bundle();
    max_u32_bundle.meta.calendar.max_rounds = u32::MAX;
    let max_u32_world = with_checkpoint_override(
        &WorldState::from_scenario(max_u32_bundle, 409).expect("max_u32_world"),
        |dynamic| {
            dynamic.turn_meta.turn = u32::MAX;
            dynamic.turn_meta.active_side = PlayableSide::Axis;
            dynamic.turn_meta.active_power = slug("germany");
        },
    );
    let mut max_u32_engine = TurnEngine::from_world_unmodified(max_u32_world);
    let max_u32_end = max_u32_engine
        .end_turn()
        .expect("max_rounds == u32::MAX tiebreak must succeed without overflow");
    assert_eq!(max_u32_engine.victor(), Some(PlayableSide::Allies));
    assert_eq!(max_u32_engine.turn(), u32::MAX);
    assert_eq!(max_u32_end.next_turn, u32::MAX);
}

/// Fault operation exercised by the table-driven `SessionPoisoned` write-fence test.
enum PoisonFaultTrigger {
    /// Invoke `apply_action` with the supplied [`TurnAction`].
    ApplyAction(TurnAction),
    /// Invoke `end_turn` to trigger a Phase A Step 1, Step 2, or Step 3 fault.
    EndTurn,
}

/// Builds a world holding a pending UK spawn decision with `next_entity_seq == u64::MAX`.
fn build_pending_decision_overflow_world(match_seed: u64) -> WorldState {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_spawn_overflow"),
        make_decision_event(
            "uk",
            "opt_spawn",
            vec![(
                "opt_spawn",
                vec![EventEffect::SpawnUnit {
                    unit: MobilizationUnitDef {
                        unit_type_id: slug("infantry_div"),
                        hex: HexCoord::new(3, 1),
                    },
                    owner_nation: major_nation("uk"),
                    command_node_id: Some(slug("uk_theater_west")),
                }],
            )],
            1,
        ),
    );
    with_checkpoint_override(
        &WorldState::from_scenario(bundle, match_seed).expect("decision overflow world"),
        |dynamic| {
            dynamic.turn_meta.next_entity_seq = u64::MAX;
            dynamic
                .diplomacy_weather
                .pending_decisions
                .insert(slug("ev_spawn_overflow"), slug("uk"));
        },
    )
}

/// Builds a world whose UK production queue completes at `next_entity_seq == u64::MAX`.
fn build_production_queue_overflow_world(match_seed: u64) -> WorldState {
    with_checkpoint_override(&sandbox_world(match_seed), |dynamic| {
        dynamic.turn_meta.next_entity_seq = u64::MAX;
        dynamic
            .economy
            .stockpiles
            .get_mut("uk")
            .expect("uk")
            .available_ic = 40;
        dynamic
            .economy
            .production_queue
            .get_mut("uk")
            .expect("uk queue")
            .push(ProductionQueueItem {
                unit_type_id: slug("infantry_div"),
                target_hex: sandbox_hex_id(3, 1),
                command_node_id: slug("uk_theater_west"),
                owner_nation: major_nation("uk"),
                remaining_ic: 10,
                total_ic: 40,
            });
    })
}

/// Builds a world where UK capitulates in Step 3 and fails post-write minor custody transfer
/// because Canada's Task Force carries a Belgium ship while belligerent USA survives.
fn build_step_3_post_write_capitulation_fault_world(match_seed: u64) -> WorldState {
    let mut bundle = sandbox_bundle();
    bundle
        .factions
        .major_powers
        .get_mut("usa")
        .expect("usa")
        .initial_belligerent = true;
    let base_world = WorldState::from_scenario(bundle, match_seed).expect("step 3 base world");
    let mixed_fleet_world = insert_task_force_via_checkpoint(
        &base_world,
        "canada_mixed_minor_task_force",
        minor_nation("canada"),
        "uk_theater_west",
        HexCoord::new(6, 5),
        &[(
            "belgium_guest_destroyer",
            "destroyer",
            minor_nation("belgium"),
        )],
        None,
    );
    with_checkpoint_override(&mixed_fleet_world, |dynamic| {
        dynamic
            .diplomacy_weather
            .major_powers
            .get_mut("uk")
            .expect("uk")
            .morale_bps = 0;
    })
}

/// Verifies post-write / executor faults across `apply_action` and `end_turn` (Steps 1, 2, and 3)
/// latch `SessionPoisoned` and fail closed on every subsequent fallible query and mutation (`G-7`,
/// `INV-3`).
#[test]
fn apply_action_and_end_turn_faults_latch_session_poisoned_and_fail_closed() {
    let decision_overflow_world = build_pending_decision_overflow_world(410);
    let assemble_overflow_world = with_checkpoint_override(&sandbox_world(410), |dynamic| {
        dynamic.turn_meta.next_entity_seq = u64::MAX;
    });

    let fault_cases = [
        (
            "apply_action_respond_decision",
            decision_overflow_world.clone(),
            PoisonFaultTrigger::ApplyAction(TurnAction::Campaign {
                action: CampaignAction::RespondDecision {
                    event_id: slug("ev_spawn_overflow"),
                    option_id: slug("opt_spawn"),
                },
            }),
            FowErrorCode::IntegerOverflow,
        ),
        (
            "apply_action_assemble_task_force",
            assemble_overflow_world,
            PoisonFaultTrigger::ApplyAction(TurnAction::NavalAir {
                action: NavalAirAction::AssembleTaskForce {
                    port_hex: HexCoord::new(5, 5),
                    ship_ids: vec![slug("uk_destroyer_1")],
                    sea_hex: HexCoord::new(6, 5),
                    command_node_id: slug("uk_theater_west"),
                    owner_nation: major_nation("uk"),
                },
            }),
            FowErrorCode::IntegerOverflow,
        ),
        (
            "end_turn_step_1_expired_decision",
            decision_overflow_world,
            PoisonFaultTrigger::EndTurn,
            FowErrorCode::IntegerOverflow,
        ),
        (
            "end_turn_step_2_production_queue",
            build_production_queue_overflow_world(410),
            PoisonFaultTrigger::EndTurn,
            FowErrorCode::IntegerOverflow,
        ),
        (
            "end_turn_step_3_post_write_capitulation",
            build_step_3_post_write_capitulation_fault_world(410),
            PoisonFaultTrigger::EndTurn,
            FowErrorCode::SimCoreError,
        ),
    ];

    for (case_label, fault_world, trigger, expected_fow_code) in fault_cases {
        let mut engine = TurnEngine::from_world_unmodified(fault_world);
        let observed_fow_code = match trigger {
            PoisonFaultTrigger::ApplyAction(action) => match engine.apply_action(&action) {
                Err(ApplyActionError::Engine(fow_error)) => fow_error.code,
                other => panic!("{case_label}: expected Engine fault, got {other:?}"),
            },
            PoisonFaultTrigger::EndTurn => engine.end_turn().expect_err(case_label).code,
        };
        assert_eq!(observed_fow_code, expected_fow_code, "{case_label}");
        assert_poisoned_engine_fails_closed(&mut engine, case_label);
    }
}
