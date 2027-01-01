//! Round-rollover Phase A/B closure splitting, `TriggerVictory` short-circuiting across Turn-1
//! init, Step 1 expired decisions, Phase B Step 8, and `Stage2Strategic`, `max_rounds` VP
//! tiebreak (including mid-round `is_end_of_round = false`, convoys before tiebreak, and
//! `u32::MAX`), and defensive capitulated-`completed_power` skipping (`G-2`, `INV-2`, `INV-3`,
//! `INV-7`).

mod common;

use std::collections::BTreeMap;

use common::{
    add_atlantic_convoy_route, major_nation, make_decision_event, sandbox_bundle, sandbox_hex_id,
    slug, spawn_air_wing, with_checkpoint_override,
};
use fog_of_war::{FilteredDomainEvent, SimulationEngine, TurnExecutionStage};
use scenario_schema::{DeclarativeEventDef, EventEffect};
use sim_core::{
    CampaignAction, ConditionExpr, HexCoord, PlayableSide, ProductionQueueItem, TurnAction,
    WorldState,
};
use turn_engine::TurnEngine;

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
/// cursor fields, skips Step 10 economy activation (`uk.available_ic == 0`), and updates
/// `victor()`, `state_hash()`, `active_fow_view()`, and `observer_view()` (`G-2`, `INV-7`).
#[test]
fn phase_b_step_8_victory_keeps_turn_t_snapshot_skips_economy_and_updates_state() {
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
        engine.world().expect("world").economy().stockpiles["uk"].available_ic,
        0,
        "Phase B Step 10 economy turn must be skipped when Step 8 declares victory"
    );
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

/// Verifies a Round-1 event transferring an enemy airfield before `TriggerVictory` reconciles the
/// captured airfield while skipping `evaluate_capitulations` (leaving a 0-morale power
/// uncapitulated) and opening economy activation (`G-2`, `G-3`, `INV-4`, `INV-7`).
#[test]
fn turn_one_event_reconciles_airfield_before_trigger_victory_and_skips_capitulation_and_economy() {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_turn_1_capture_and_win"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![
                EventEffect::TransferHexes {
                    hexes: vec![HexCoord::new(8, 4)],
                    new_owner: major_nation("uk"),
                },
                EventEffect::TriggerVictory {
                    winner: PlayableSide::Allies,
                },
            ],
        },
    );
    scenario_schema::validate_canonical_bundle(&bundle)
        .expect("turn1 victory bundle must be canonical");

    let mut world = WorldState::from_scenario(bundle, 403).expect("world");
    spawn_air_wing(
        &mut world,
        "germany_victory_wing",
        major_nation("germany"),
        "germany_theater_west",
        HexCoord::new(8, 4),
        None,
    );
    world
        .set_nation_morale_bps(&major_nation("germany"), 0)
        .expect("set Germany morale to 0");

    let engine = TurnEngine::new(world).expect("Turn-1 victory init must succeed");
    assert_eq!(engine.victor(), Some(PlayableSide::Allies));
    let post_world = engine.world().expect("world");
    assert_ne!(
        post_world.entities().air_wings["germany_victory_wing"].airfield_hex,
        sandbox_hex_id(8, 4),
        "HexCaptured airfield emitted before TriggerVictory must still reconcile"
    );
    assert!(
        !post_world.diplomacy_weather().major_powers["germany"].capitulated,
        "evaluate_capitulations must be skipped after TriggerVictory"
    );
    assert_eq!(
        post_world.economy().stockpiles["uk"].available_ic,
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

/// Verifies `EventEffect::TriggerVictory` in mid-round Step 1 expired pending decisions
/// short-circuits before Step 2 production advancement and leaves the turn cursor unchanged
/// (`G-2`, `INV-7`).
#[test]
fn step_1_expired_decision_victory_short_circuits_mid_round_skipping_queue() {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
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
    scenario_schema::validate_canonical_bundle(&bundle).expect("bundle must be canonical");
    let world = with_checkpoint_override(
        &WorldState::from_scenario(bundle, 404).expect("world"),
        |dynamic| {
            dynamic
                .diplomacy_weather
                .pending_decisions
                .insert(slug("ev_uk_timeout_win"), slug("uk"));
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
                    target_hex: sandbox_hex_id(0, 0),
                    command_node_id: slug("uk_theater_west"),
                    owner_nation: major_nation("uk"),
                    remaining_ic: 10,
                    total_ic: 40,
                });
        },
    );

    let mut engine = TurnEngine::from_world_unmodified(world);
    let result = engine.end_turn().expect("mid-round Step 1 timeout victory");
    assert_eq!(engine.victor(), Some(PlayableSide::Allies));
    assert_eq!(engine.turn(), 1);
    assert_eq!(engine.active_power(), &slug("uk"));
    assert_eq!(result.next_turn, 1);
    let uk_queue = &engine.world().expect("world").economy().production_queue["uk"];
    assert_eq!(uk_queue.len(), 1, "Step 2 production queue must be skipped");
    assert_eq!(uk_queue[0].remaining_ic, 10);
}

/// Verifies `EventEffect::TriggerVictory` in end-of-round Step 1 expired pending decisions
/// short-circuits before Step 2 production advancement and Step 4 convoy settlement (`G-2`,
/// `INV-7`).
#[test]
fn step_1_expired_decision_victory_short_circuits_end_of_round_skipping_queue_and_convoys() {
    let mut bundle = sandbox_bundle();
    bundle
        .factions
        .major_powers
        .get_mut("usa")
        .expect("usa")
        .initial_belligerent = true;
    add_atlantic_convoy_route(&mut bundle);
    bundle.events.events.insert(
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
    scenario_schema::validate_canonical_bundle(&bundle).expect("bundle must be canonical");
    let world = with_checkpoint_override(
        &WorldState::from_scenario(bundle, 404).expect("world"),
        |dynamic| {
            dynamic.turn_meta.active_side = PlayableSide::Axis;
            dynamic.turn_meta.active_power = slug("germany");
            dynamic
                .diplomacy_weather
                .pending_decisions
                .insert(slug("ev_germany_timeout_win"), slug("germany"));
            dynamic
                .economy
                .stockpiles
                .get_mut("germany")
                .expect("germany")
                .available_ic = 40;
            dynamic
                .economy
                .production_queue
                .get_mut("germany")
                .expect("germany queue")
                .push(ProductionQueueItem {
                    unit_type_id: slug("infantry_div"),
                    target_hex: sandbox_hex_id(11, 0),
                    command_node_id: slug("germany_theater_west"),
                    owner_nation: major_nation("germany"),
                    remaining_ic: 10,
                    total_ic: 40,
                });
        },
    );
    let uk_fuel_before = world.economy().stockpiles["uk"].fuel;

    let mut engine = TurnEngine::from_world_unmodified(world);
    let result = engine
        .end_turn()
        .expect("end-of-round Step 1 timeout victory");
    assert_eq!(engine.victor(), Some(PlayableSide::Axis));
    assert_eq!(engine.turn(), 1);
    assert_eq!(engine.active_power(), &slug("germany"));
    assert_eq!(result.next_turn, 1);

    let post_world = engine.world().expect("world");
    assert_eq!(
        post_world.economy().production_queue["germany"].len(),
        1,
        "Step 2 production queue must be skipped"
    );
    assert_eq!(
        post_world.economy().stockpiles["uk"].fuel,
        uk_fuel_before,
        "Step 4 convoy settlement must be skipped on Step 1 timeout victory"
    );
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
    scenario_schema::validate_canonical_bundle(&bundle).expect("bundle must be canonical");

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

/// Verifies a `max_rounds == 1` campaign built via `from_scenario` passes `is_end_of_round = false`
/// during Turn-1 init and mid-round turns (`uk`, `usa`), then executes Steps 4(a)–4(b) convoys
/// before resolving the VP tiebreak at Germany's end-of-round without advancing `turn` (`G-2`,
/// `INV-7`).
#[test]
fn max_rounds_one_keeps_victor_none_mid_round_then_runs_convoys_and_tiebreak_at_round_end() {
    let mut bundle = sandbox_bundle();
    bundle.meta.calendar.max_rounds = 1;
    bundle
        .factions
        .major_powers
        .get_mut("usa")
        .expect("usa")
        .initial_belligerent = true;
    add_atlantic_convoy_route(&mut bundle);

    let mut engine = TurnEngine::from_scenario(bundle, 409).expect("init max_rounds == 1 engine");
    assert_eq!(
        engine.victor(),
        None,
        "TurnEngine::new must call evaluate_victory with is_end_of_round = false"
    );

    let _ = engine.end_turn().expect("UK -> USA");
    assert_eq!(
        engine.victor(),
        None,
        "mid-round UK end_turn must call evaluate_victory with is_end_of_round = false"
    );

    let _ = engine.end_turn().expect("USA -> Germany");
    assert_eq!(
        engine.victor(),
        None,
        "mid-round USA end_turn must call evaluate_victory with is_end_of_round = false"
    );
    let uk_fuel_before = engine.world().expect("world").economy().stockpiles["uk"].fuel;

    let final_turn_end = engine
        .end_turn()
        .expect("Germany end_turn runs convoys then max_rounds == 1 VP tiebreak");
    assert_eq!(engine.victor(), Some(PlayableSide::Allies));
    assert_eq!(engine.turn(), 1);
    assert_eq!(final_turn_end.next_turn, 1);
    assert!(
        engine.world().expect("world").economy().stockpiles["uk"].fuel > uk_fuel_before,
        "Steps 4(a)-4(b) convoys must execute prior to max_rounds VP tiebreak"
    );
}

/// Verifies a `max_rounds == 2` campaign rolling over from Round 1 Germany to Round 2 UK passes
/// `is_end_of_round = false` in Phase B Step 8 and keeps `victor() == None` (`G-2`, `INV-7`).
#[test]
fn max_rounds_two_keeps_victor_none_across_round_two_rollover() {
    let mut bundle = sandbox_bundle();
    bundle.meta.calendar.max_rounds = 2;

    let mut engine = TurnEngine::from_scenario(bundle, 411).expect("init max_rounds == 2 engine");
    let _ = engine.end_turn().expect("Turn 1 UK -> USA");
    let _ = engine.end_turn().expect("Turn 1 USA -> Germany");
    let rollover = engine
        .end_turn()
        .expect("Turn 1 Germany -> Turn 2 UK rollover");

    assert_eq!(rollover.next_turn, 2);
    assert_eq!(engine.turn(), 2);
    assert_eq!(engine.active_power(), &slug("uk"));
    assert_eq!(
        engine.victor(),
        None,
        "Phase B Step 8 entering final round must pass is_end_of_round = false"
    );
}

/// Verifies `max_rounds == u32::MAX` VP tiebreak triggers cleanly while `turn == u32::MAX`
/// without integer overflow or calling `advance_turn` (`G-2`, `INV-7`).
#[test]
fn max_rounds_u32_max_tiebreak_triggers_without_overflow_or_turn_advance() {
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

    let mut engine = TurnEngine::from_world_unmodified(max_u32_world);
    let end_result = engine
        .end_turn()
        .expect("max_rounds == u32::MAX tiebreak must succeed without overflow");
    assert_eq!(engine.victor(), Some(PlayableSide::Allies));
    assert_eq!(engine.turn(), u32::MAX);
    assert_eq!(end_result.next_turn, u32::MAX);
}

/// Verifies Phase A Steps 1 and 2 defensively skip `resolve_expired_pending_decisions` and
/// `advance_power_production_queue` when `completed_power` is already capitulated in a
/// checkpoint wrapped via `from_world_unmodified` (`G-2`, `INV-7`).
#[test]
fn end_turn_skips_steps_1_and_2_when_completed_power_is_already_capitulated() {
    let mut bundle = sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_capitulated_uk_decision"),
        make_decision_event(
            "uk",
            "opt_grant",
            vec![(
                "opt_grant",
                vec![EventEffect::GrantResources {
                    major_power: slug("uk"),
                    materials: BTreeMap::new(),
                    fuel: 50,
                    manpower: 0,
                }],
            )],
            1,
        ),
    );
    let world = with_checkpoint_override(
        &WorldState::from_scenario(bundle, 412).expect("world"),
        |dynamic| {
            dynamic
                .diplomacy_weather
                .major_powers
                .get_mut("uk")
                .expect("uk")
                .capitulated = true;
            dynamic
                .diplomacy_weather
                .pending_decisions
                .insert(slug("ev_capitulated_uk_decision"), slug("uk"));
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
                    target_hex: sandbox_hex_id(0, 0),
                    command_node_id: slug("uk_theater_west"),
                    owner_nation: major_nation("uk"),
                    remaining_ic: 10,
                    total_ic: 40,
                });
        },
    );
    let uk_fuel_before = world.economy().stockpiles["uk"].fuel;

    let mut engine = TurnEngine::from_world_unmodified(world);
    let transition = engine
        .end_turn()
        .expect("capitulated completed_power must skip Steps 1-2 cleanly");
    assert!(!engine.is_poisoned());
    assert_eq!(transition.next_active_power, slug("usa"));

    let post_world = engine.world().expect("world");
    assert!(
        post_world
            .diplomacy_weather()
            .pending_decisions
            .contains_key("ev_capitulated_uk_decision"),
        "Step 1 must skip pending decisions belonging to an already-capitulated power"
    );
    assert_eq!(post_world.economy().stockpiles["uk"].fuel, uk_fuel_before);
    assert_eq!(
        post_world.economy().production_queue["uk"].len(),
        1,
        "Step 2 must skip production queue advancement for an already-capitulated power"
    );
}
