//! What `play_power_turn` does to a sound engine: its steps from every entry stage, what it drops,
//! when it stops and what it reports (design §2.2.4, goals G-1 and G-3, invariants INV-2, INV-5
//! and INV-6).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::scenario::{
    INFANTRY, MATCH_SEED, UK_MAIN, add_city, add_decision, add_event, add_ground_unit, add_theater,
    at, front_bundle, major_nation, set_peace, slug, small_war, start, static_scenario,
};
use common::watched_engine::{EngineCall, WatchedEngine};
use fog_of_war::{SimulationEngine, TurnExecutionStage};
use scenario_schema::EventEffect;
use sim_core::{
    CampaignAction, EconomyAction, GroundAction, PlayableSide, ScenarioBundle, TurnAction,
};
use standard_ai::{
    PowerTurnReport, StandardAiErrorCode, StandingOrderEntry, StandingOrderSource,
    StandingOrderSummary, TurnOptions, play_power_turn,
};
use tactical_executor::OperationalPosture;
use turn_engine::{ReplayStep, TurnEngine, replay_from_static_scenario};

/// Options without prior orders.
fn options() -> TurnOptions {
    TurnOptions {
        match_seed: MATCH_SEED,
        prior_standing_orders: None,
    }
}

/// Plays the active power's turn and returns the report.
fn play(engine: &mut impl SimulationEngine) -> PowerTurnReport {
    play_power_turn(engine, &options()).expect("the turn is played")
}

/// Starts a game on `bundle` and brings it to `stage`.
fn engine_in_stage(bundle: ScenarioBundle, stage: TurnExecutionStage) -> TurnEngine {
    let mut engine = start(bundle);
    if stage != TurnExecutionStage::TurnStart {
        engine.begin_stage2().expect("fixture: the stage opens");
    }
    if stage == TurnExecutionStage::LiveExecution {
        let _ = engine.finish_stage2().expect("fixture: the stage closes");
    }
    assert_eq!(engine.stage(), stage, "fixture");
    engine
}

/// Lists the stage changes among `steps`, in order.
fn stage_changes(steps: &[ReplayStep]) -> Vec<&ReplayStep> {
    steps
        .iter()
        .filter(|step| !matches!(step, ReplayStep::Action(_)))
        .collect()
}

/// Tells whether `action` answers a decision or spends the economy.
fn is_strategic(action: &TurnAction) -> bool {
    matches!(
        action,
        TurnAction::Economy { .. }
            | TurnAction::Campaign {
                action: CampaignAction::RespondDecision { .. }
            }
    )
}

/// Each entry stage gives its own stage changes; the turn can always be ended afterwards.
#[test]
fn the_entry_stage_decides_which_stage_changes_are_made() {
    use ReplayStep::{BeginStage2, FinishStage2};
    let cases = [
        (
            TurnExecutionStage::TurnStart,
            vec![BeginStage2, FinishStage2],
        ),
        (TurnExecutionStage::Stage2Strategic, vec![FinishStage2]),
        (TurnExecutionStage::LiveExecution, vec![]),
    ];
    for (entry_stage, expected) in cases {
        let mut engine = engine_in_stage(small_war(), entry_stage);

        let report = play(&mut engine);

        let changes: Vec<ReplayStep> = stage_changes(&report.steps).into_iter().cloned().collect();
        assert_eq!(changes, expected, "{entry_stage:?}");
        assert_eq!(engine.stage(), TurnExecutionStage::LiveExecution);
        engine.end_turn().expect("the turn can be ended");
    }
}

/// From every entry stage the candidates come first and the orders of the theatres after them.
#[test]
fn candidates_are_applied_before_the_theatres_act() {
    for entry_stage in [
        TurnExecutionStage::TurnStart,
        TurnExecutionStage::Stage2Strategic,
        TurnExecutionStage::LiveExecution,
    ] {
        let report = play(&mut engine_in_stage(small_war(), entry_stage));

        let kinds: Vec<bool> = report
            .steps
            .iter()
            .filter_map(|step| match step {
                ReplayStep::Action(action) => Some(is_strategic(action)),
                _ => None,
            })
            .collect();
        assert!(kinds.contains(&true), "{entry_stage:?}: candidates applied");
        assert!(kinds.contains(&false), "{entry_stage:?}: orders given");
        assert!(
            kinds.is_sorted_by(|earlier, later| earlier >= later),
            "{entry_stage:?}: {kinds:?}"
        );
    }
}

/// The strategic stage closes after the last candidate and before the first live order.
#[test]
fn the_strategic_stage_holds_exactly_the_candidates() {
    let report = play(&mut start(small_war()));

    let finish = report
        .steps
        .iter()
        .position(|step| *step == ReplayStep::FinishStage2)
        .expect("the stage is closed");
    let is_candidate =
        |step: &ReplayStep| matches!(step, ReplayStep::Action(action) if is_strategic(action));
    assert!(report.steps[1..finish].iter().all(is_candidate));
    assert!(!report.steps[finish + 1..].iter().any(is_candidate));
}

/// The caller ends the turn: the player makes no such call and the same power stays active.
#[test]
fn the_turn_player_never_ends_the_turn() {
    let mut engine = WatchedEngine::new(start(small_war()));

    let report = play(&mut engine);

    assert!(!engine.calls().contains(&EngineCall::EndTurn));
    assert!(!report.steps.contains(&ReplayStep::EndTurn));
    assert_eq!(*engine.engine.active_power(), slug("uk"));
    assert_eq!(engine.engine.turn(), 1);
}

/// Tells whether `action` invests in research.
fn is_research(action: &TurnAction) -> bool {
    matches!(
        action,
        TurnAction::Economy {
            action: EconomyAction::InvestResearch { .. }
        }
    )
}

/// An engine that refuses research makes the player drop that candidate, count it and go on.
#[test]
fn a_refused_candidate_is_dropped_and_counted() {
    let dropped_in_sound_game = play(&mut start(small_war())).dropped_candidates;
    let mut engine = WatchedEngine::new(start(small_war()));
    engine.refuses = is_research;

    let report = play(&mut engine);

    assert_eq!(report.dropped_candidates, dropped_in_sound_game + 1);
    let applies_research =
        |step: &ReplayStep| matches!(step, ReplayStep::Action(action) if is_research(action));
    assert!(!report.steps.iter().any(applies_research));
    assert!(report.theaters_executed > 0, "the turn goes on");
}

/// Every applied action was validated first: the engine sees no fewer validations than
/// applications, and the two never come in the wrong order.
#[test]
fn every_action_is_validated_before_it_is_applied() {
    let mut engine = WatchedEngine::new(start(small_war()));

    play(&mut engine);

    let calls = engine.calls();
    let mut applied = 0;
    let mut validations_since_last_application = 0;
    for call in calls {
        match call {
            EngineCall::ValidateAction => validations_since_last_application += 1,
            EngineCall::ApplyAction => {
                assert!(validations_since_last_application > 0);
                validations_since_last_application = 0;
                applied += 1;
            }
            _ => {}
        }
    }
    assert!(applied > 0);
}

/// A decision whose default option ends the game stops the call at once: no further action, no
/// closed stage, no theatre, and still a summary.
#[test]
fn a_victory_in_the_strategic_stage_stops_the_turn() {
    let mut bundle = small_war();
    let allied_victory = EventEffect::TriggerVictory {
        winner: PlayableSide::Allies,
    };
    add_decision(&mut bundle, "aid_offer", "uk", vec![allied_victory]);
    let mut engine = start(bundle);

    let report = play(&mut engine);

    assert!(report.match_ended);
    assert_eq!(
        report.steps,
        [
            ReplayStep::BeginStage2,
            ReplayStep::Action(TurnAction::Campaign {
                action: CampaignAction::RespondDecision {
                    event_id: slug("aid_offer"),
                    option_id: slug("take"),
                },
            }),
        ]
    );
    assert_eq!(report.theaters_executed, 0);
    assert_eq!(report.standing_orders.major_power_id, slug("uk"));
}

/// A game that is already over is refused before anything changes.
#[test]
fn a_finished_game_is_refused() {
    let mut bundle = small_war();
    let axis_victory = EventEffect::TriggerVictory {
        winner: PlayableSide::Axis,
    };
    add_event(&mut bundle, "coup", 1, vec![axis_victory]);
    let mut engine = start(bundle);
    assert_eq!(engine.victor(), Some(PlayableSide::Axis), "fixture");

    let error = play_power_turn(&mut engine, &options()).expect_err("the game is over");

    assert_eq!(error.code, StandardAiErrorCode::MatchEnded);
    assert_eq!(error.steps_applied, []);
    assert_eq!(engine.stage(), TurnExecutionStage::TurnStart);
}

/// The report says whose turn it was and that each of the two theatres was executed once.
#[test]
fn the_report_names_power_round_and_theatres() {
    let report = play(&mut start(small_war()));

    assert_eq!(report.major_power_id, slug("uk"));
    assert_eq!(report.turn, 1);
    assert_eq!(report.theaters_executed, 2);
    assert_eq!(report.units_without_orders, 0);
    assert!(!report.match_ended);
    assert_eq!(report.standing_orders.major_power_id, slug("uk"));
    assert_eq!(report.standing_orders.theater_directives.len(), 2);
}

/// Land contact needs war and a hostile hex in reach by land.
#[test]
fn land_contact_needs_war_and_a_hostile_hex_in_reach() {
    for (case, unit_hex, at_peace, expected) in [
        ("war in reach", at(12, 0), false, true),
        ("war out of reach", at(1, 1), false, false),
        ("peace in reach", at(12, 0), true, false),
    ] {
        let mut bundle = front_bundle(16, 4);
        add_ground_unit(&mut bundle, "british", INFANTRY, UK_MAIN, unit_hex);
        if at_peace {
            set_peace(&mut bundle);
        }
        assert_eq!(play(&mut start(bundle)).land_contact, expected, "{case}");
    }
}

/// The logs of four power turns, each closed by `EndTurn`, give the same state when `turn_engine`
/// replays them without the AI.
#[test]
fn the_step_logs_reproduce_the_game_without_the_ai() {
    let mut engine = start(small_war());
    let mut steps = Vec::new();
    for _ in 0..4 {
        steps.extend(play(&mut engine).steps);
        engine.end_turn().expect("the turn ends");
        steps.push(ReplayStep::EndTurn);
    }

    let (replayed, outcome) =
        replay_from_static_scenario(static_scenario(small_war()), MATCH_SEED, &steps)
            .expect("the log can be replayed");

    assert_eq!(outcome.steps_applied, steps.len());
    assert_eq!(replayed.state_hash(), engine.state_hash());
}

/// The command tree is sound after every turn of two rounds.
#[test]
fn the_command_tree_stays_sound() {
    let mut engine = start(small_war());
    for _ in 0..4 {
        play(&mut engine);
        let world = engine.world().expect("the session is sound");
        world.verify_cinv6().expect("the command tree is sound");
        engine.end_turn().expect("the turn ends");
    }
}

/// The garrison of York entrenches by an action of the player, not by the executor's fallback.
#[test]
fn garrison_actions_are_applied() {
    let report = play(&mut start(small_war()));

    let entrench = ReplayStep::Action(TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_garrison"),
        },
    });
    let times = report.steps.iter().filter(|step| **step == entrench);
    assert_eq!(times.count(), 1);
}

/// Builds a High Command summary of the first round that gives each theatre a priority.
fn high_command_priorities(priorities: [(&str, u8); 2]) -> StandingOrderSummary {
    let entries = priorities.map(|(theater, priority)| StandingOrderEntry {
        theater_command_id: slug(theater),
        posture_guidance: OperationalPosture::Balanced,
        priority,
        objectives_summary: String::new(),
        constraints: Vec::new(),
    });
    StandingOrderSummary {
        side_id: slug("allies"),
        major_power_id: slug("uk"),
        turn: 1,
        source: StandingOrderSource::HighCommand,
        fallback_reason: None,
        national_intent: String::new(),
        theater_directives: entries.into(),
    }
}

/// The theatre with the better priority acts first, whichever of the two it is. Each theatre has
/// one unit, a garrison, whose order tells when its theatre acted.
#[test]
fn theatres_act_in_the_order_of_their_priorities() {
    for (priorities, expected) in [
        ([(UK_MAIN, 2), ("uk_north", 3)], ["main_unit", "north_unit"]),
        ([(UK_MAIN, 3), ("uk_north", 2)], ["north_unit", "main_unit"]),
    ] {
        let mut bundle = front_bundle(16, 4);
        add_theater(&mut bundle, "uk", "uk_north");
        for (unit, theater, hex) in [
            ("main_unit", UK_MAIN, at(12, 2)),
            ("north_unit", "uk_north", at(12, 0)),
        ] {
            add_city(&mut bundle, hex, unit, 1);
            add_ground_unit(&mut bundle, unit, INFANTRY, theater, hex);
        }
        let options = TurnOptions {
            prior_standing_orders: Some(high_command_priorities(priorities)),
            ..options()
        };

        let report = play_power_turn(&mut start(bundle), &options).expect("the turn is played");

        let entrenched: Vec<&str> = report
            .steps
            .iter()
            .filter_map(|step| match step {
                ReplayStep::Action(TurnAction::Ground {
                    action: GroundAction::EntrenchUnit { unit_id },
                }) => Some(unit_id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(entrenched, expected);
    }
}

/// A decision that brings war is answered first; the same turn is then planned for war.
#[test]
fn directives_reflect_a_war_that_a_decision_has_just_brought() {
    let mut bundle = front_bundle(16, 4);
    add_ground_unit(&mut bundle, "british", INFANTRY, UK_MAIN, at(12, 0));
    set_peace(&mut bundle);
    let joins_war = ["uk", "germany"].map(|power| EventEffect::SetBelligerent {
        nation: major_nation(power),
        belligerent: true,
    });
    add_decision(&mut bundle, "ultimatum", "uk", joins_war.into());

    let report = play(&mut start(bundle));

    assert!(report.land_contact);
    assert_eq!(
        report.standing_orders.theater_directives[0].posture_guidance,
        OperationalPosture::Offensive
    );
}
