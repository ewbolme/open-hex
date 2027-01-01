//! What the record of a game counts and keeps: counters, activity per power, capitulations, round
//! digests and the step log (design §2.2.5, `MatchSummary`, invariant INV-2).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::collections::BTreeMap;

use common::planning::{is_research, turn_options};
use common::scenario::{
    MATCH_SEED, add_decision, add_event, add_power, add_theater, at, attacking_britain_bundle,
    major_nation, make_sea, match_job, rectangle, set_peace, short_war, small_war, start,
    static_scenario,
};
use fog_of_war::SimulationEngine;
use scenario_schema::EventEffect;
use sim_core::{EconomyAction, GroundAction, NationId, PlayableSide, ScenarioBundle, TurnAction};
use standard_ai::{
    CapitulationRecord, MatchOptions, MatchOutcome, MatchSummary, PowerActivity, play_power_turn,
    run_match,
};
use turn_engine::{ReplayStep, replay_from_static_scenario};

/// Plays a game on `bundle` to its end and keeps the step log and the round digests.
fn play_recorded(bundle: ScenarioBundle) -> MatchSummary {
    let options = MatchOptions {
        keep_steps: true,
        record_rounds: true,
        ..MatchOptions::default()
    };
    let summary = run_match(&match_job(bundle, MATCH_SEED), &options);
    let outcome = &summary.outcome;
    assert!(
        matches!(outcome, MatchOutcome::Victory { .. }),
        "the game ends with a victor: {outcome:?}"
    );
    summary
}

/// Lists the actions of the kept step log.
fn kept_actions(summary: &MatchSummary) -> Vec<&TurnAction> {
    let steps = summary.steps.as_ref().expect("the step log is kept");
    steps
        .iter()
        .filter_map(|step| match step {
            ReplayStep::Action(action) => Some(action),
            _ => None,
        })
        .collect()
}

/// Counts the kept actions for which `is_counted` holds.
fn count_actions(summary: &MatchSummary, is_counted: fn(&TurnAction) -> bool) -> u64 {
    let actions = kept_actions(summary).into_iter();
    actions.filter(|action| is_counted(action)).count() as u64
}

/// Tells whether `action` is a ground attack.
fn is_ground_attack(action: &TurnAction) -> bool {
    matches!(
        action,
        TurnAction::Ground {
            action: GroundAction::AttackHex { .. }
        }
    )
}

/// The record repeats the identifier and the seed of its job.
#[test]
fn a_record_names_its_game() {
    let summary = play_recorded(small_war());

    assert_eq!(summary.scenario_id, "standard_ai_front");
    assert_eq!(summary.seed, MATCH_SEED);
}

/// The totals of actions, attacks and power turns agree with the kept step log. The last power turn
/// has no `EndTurn` when the game is won in the middle of it.
#[test]
fn totals_agree_with_the_step_log() {
    let summary = play_recorded(short_war());

    let steps = summary.steps.as_ref().expect("the step log is kept");
    let ended_turns = steps.iter().filter(|step| **step == ReplayStep::EndTurn);
    let won_in_mid_turn = steps.last() != Some(&ReplayStep::EndTurn);
    assert_eq!(
        summary.power_turns as usize,
        ended_turns.count() + usize::from(won_in_mid_turn)
    );
    assert_eq!(summary.applied_actions, count_actions(&summary, |_| true));
    assert_eq!(
        summary.ground_attacks,
        count_actions(&summary, is_ground_attack)
    );
    assert!(summary.ground_attacks > 0, "Berlin is taken by force");
}

/// A game that the first British decision wins has one power turn, although no turn was ended.
#[test]
fn a_power_turn_that_wins_the_game_is_counted() {
    let mut bundle = small_war();
    let allied_victory = EventEffect::TriggerVictory {
        winner: PlayableSide::Allies,
    };
    add_decision(&mut bundle, "aid_offer", "uk", vec![allied_victory]);

    let summary = play_recorded(bundle);

    assert_eq!(summary.power_turns, 1);
    assert_eq!(summary.applied_actions, 1);
    assert_eq!(summary.final_turn, Some(1));
}

/// The activity of each power covers every round and adds up to the totals of the game.
#[test]
fn activity_of_the_powers_adds_up_to_the_game() {
    let summary = play_recorded(small_war());

    let powers: Vec<&str> = summary
        .power_activity
        .iter()
        .map(|activity| activity.major_power_id.as_str())
        .collect();
    assert_eq!(powers, ["germany", "uk"]);
    for activity in &summary.power_activity {
        assert_eq!(Some(activity.rounds_at_war), summary.final_turn);
        assert!(activity.rounds_with_land_contact <= activity.rounds_at_war);
    }
    let total = |count: fn(&PowerActivity) -> u64| -> u64 {
        summary.power_activity.iter().map(count).sum()
    };
    assert_eq!(
        total(|activity| activity.ground_attacks),
        summary.ground_attacks
    );
    assert_eq!(
        total(|activity| activity.production_orders),
        count_actions(&summary, |action| matches!(
            action,
            TurnAction::Economy {
                action: EconomyAction::QueueProduction { .. }
            }
        ))
    );
    assert_eq!(
        total(|activity| activity.research_investments),
        count_actions(&summary, is_research)
    );
}

/// Both powers of the small war stand within reach of each other from the first round, produce
/// and do research.
#[test]
fn a_war_at_the_front_leaves_activity_of_every_kind() {
    let summary = play_recorded(small_war());

    for activity in &summary.power_activity {
        assert!(activity.rounds_with_land_contact > 0, "{activity:?}");
        assert!(activity.production_orders > 0, "{activity:?}");
        assert!(activity.research_investments > 0, "{activity:?}");
    }
}

/// Plays two rounds on `bundle` and returns the activity of both powers.
fn activity_in_two_rounds(bundle: ScenarioBundle) -> Vec<PowerActivity> {
    let options = MatchOptions {
        round_limit: Some(2),
        ..MatchOptions::default()
    };
    let summary = run_match(&match_job(bundle, MATCH_SEED), &options);
    assert_eq!(summary.outcome, MatchOutcome::RoundLimitReached);
    assert_eq!(summary.power_activity.len(), 2);
    summary.power_activity
}

/// At peace no round counts as a round at war, although a unit stands near foreign ground.
#[test]
fn a_game_at_peace_has_no_rounds_at_war() {
    let mut bundle = attacking_britain_bundle();
    set_peace(&mut bundle);

    for activity in activity_in_two_rounds(bundle) {
        assert_eq!(activity.rounds_at_war, 0, "{activity:?}");
        assert_eq!(activity.rounds_with_land_contact, 0, "{activity:?}");
    }
}

/// A war across a sea counts as rounds at war and not as rounds with land contact.
#[test]
fn a_war_across_a_sea_has_no_land_contact() {
    let mut bundle = attacking_britain_bundle();
    make_sea(&mut bundle, "strait", rectangle(at(13, 0), at(13, 3)));

    for activity in activity_in_two_rounds(bundle) {
        assert_eq!(activity.rounds_at_war, 2, "{activity:?}");
        assert_eq!(activity.rounds_with_land_contact, 0, "{activity:?}");
    }
}

/// Adds Italy to the small war; a revolt in round 2 takes all of its morale.
fn war_with_collapsing_italy() -> ScenarioBundle {
    let mut bundle = small_war();
    add_power(&mut bundle, "italy", "axis", at(15, 4), "Rome");
    add_theater(&mut bundle, "italy", "italy_main");
    let revolt = EventEffect::AdjustMorale {
        nation: major_nation("italy"),
        delta_bps: -10_000,
    };
    add_event(&mut bundle, "revolt", 2, vec![revolt]);
    bundle
}

/// Finds the first round in which a game without any order shows Italy as capitulated.
fn round_of_italian_collapse() -> u32 {
    let mut engine = start(war_with_collapsing_italy());
    loop {
        let view = engine.active_fow_view().expect("fixture: a view");
        if view.diplomacy.major_powers["italy"].capitulated {
            return engine.turn();
        }
        engine.end_turn().expect("fixture: Italy falls in time");
    }
}

/// A nation that falls is recorded once, with the first round in which the public view shows it,
/// and the digest of that round names it.
#[test]
fn a_capitulation_is_recorded_with_its_round() {
    let italy: NationId = major_nation("italy");
    let turn = round_of_italian_collapse();

    let summary = play_recorded(war_with_collapsing_italy());

    let record = CapitulationRecord {
        nation: italy.clone(),
        turn,
    };
    let records = summary.capitulations.iter();
    assert_eq!(records.filter(|other| other.nation == italy).count(), 1);
    assert!(summary.capitulations.contains(&record));
    for digest in summary.rounds.expect("the digests are kept") {
        assert_eq!(
            digest.capitulations.contains(&italy),
            digest.turn == turn,
            "round {}",
            digest.turn
        );
    }
}

/// There is one digest per round, and the digests add up to the totals of the game.
#[test]
fn round_digests_add_up_to_the_game() {
    let summary = play_recorded(short_war());

    let digests = summary.rounds.as_ref().expect("the digests are kept");
    let rounds: Vec<u32> = digests.iter().map(|digest| digest.turn).collect();
    let last_round = summary.final_turn.expect("a final round");
    assert_eq!(rounds, (1..=last_round).collect::<Vec<_>>());
    let actions: u64 = digests.iter().map(|digest| digest.applied_actions).sum();
    assert_eq!(actions, summary.applied_actions);
    let allied_attacks: u64 = digests
        .iter()
        .map(|digest| digest.allied_ground_attacks)
        .sum();
    let axis_attacks: u64 = digests
        .iter()
        .map(|digest| digest.axis_ground_attacks)
        .sum();
    assert_eq!(allied_attacks + axis_attacks, summary.ground_attacks);
    assert!(allied_attacks > 0, "Britain attacks Berlin");
}

/// Step log and digests are left out unless they are asked for.
#[test]
fn step_log_and_digests_are_kept_only_on_request() {
    let job = match_job(small_war(), MATCH_SEED);
    for (keep_steps, record_rounds) in [(false, false), (true, false), (false, true)] {
        let options = MatchOptions {
            round_limit: Some(1),
            keep_steps,
            record_rounds,
            ..MatchOptions::default()
        };
        let summary = run_match(&job, &options);
        assert_eq!(summary.outcome, MatchOutcome::RoundLimitReached);
        assert_eq!(summary.steps.is_some(), keep_steps);
        assert_eq!(summary.rounds.is_some(), record_rounds);
    }
}

/// The kept step log, replayed without the AI, ends in the recorded state and scores.
#[test]
fn the_kept_step_log_reproduces_the_final_values() {
    let summary = play_recorded(small_war());

    let steps = summary.steps.as_ref().expect("the step log is kept");
    let (engine, outcome) =
        replay_from_static_scenario(static_scenario(small_war()), MATCH_SEED, steps)
            .expect("the log can be replayed");

    assert_eq!(
        Some(outcome.final_state_hash.to_hex()),
        summary.final_state_hash
    );
    let (allied_points, axis_points) = engine.victory_points().expect("a sound session");
    assert_ne!(allied_points, axis_points, "swapped scores would show");
    assert_eq!(summary.allied_victory_points, Some(allied_points));
    assert_eq!(summary.axis_victory_points, Some(axis_points));
}

/// The digest of the last round shows the scores with which the game ends.
#[test]
fn the_last_digest_shows_the_final_scores() {
    let summary = play_recorded(small_war());

    let digests = summary.rounds.expect("the digests are kept");
    let last_digest = digests.last().expect("a digest of the last round");
    assert_eq!(
        Some(last_digest.allied_victory_points),
        summary.allied_victory_points
    );
    assert_eq!(
        Some(last_digest.axis_victory_points),
        summary.axis_victory_points
    );
}

/// What the reports of one game add up to, and the ground attacks of each power.
#[derive(Debug, Default, PartialEq, Eq)]
struct ReportTotals {
    dropped_candidates: u64,
    degraded_objectives: u64,
    ground_attacks: BTreeMap<String, u64>,
}

/// Plays `rounds` rounds on `bundle` turn by turn and adds up the reports.
fn totals_of_reports(bundle: ScenarioBundle, rounds: u32) -> ReportTotals {
    let mut engine = start(bundle);
    let mut totals = ReportTotals::default();
    while engine.turn() <= rounds {
        let report = play_power_turn(&mut engine, &turn_options()).expect("the turn is played");
        engine.end_turn().expect("the turn ends");
        totals.dropped_candidates += u64::from(report.dropped_candidates);
        totals.degraded_objectives += u64::from(report.degraded_objectives);
        let is_attack = |step: &&ReplayStep| matches!(step, ReplayStep::Action(action) if is_ground_attack(action));
        let power = report.major_power_id.as_str().to_owned();
        *totals.ground_attacks.entry(power).or_default() +=
            report.steps.iter().filter(is_attack).count() as u64;
    }
    totals
}

/// Builds the small war without fuel for the British wing, whose order the executor must give up,
/// and with a decision that hands London, where the planned units are to arrive, to Germany.
fn war_with_refusals() -> ScenarioBundle {
    let mut bundle = small_war();
    let stock = bundle.economy.initial_stockpiles.get_mut("uk");
    stock.expect("fixture: the power has a stock").fuel = 0;
    let cede_london = EventEffect::TransferHexes {
        hexes: vec![at(0, 0)],
        new_owner: major_nation("germany"),
    };
    add_decision(&mut bundle, "aid_offer", "uk", vec![cede_london]);
    bundle
}

/// The record adds up what the reports of its power turns say, as a game played by hand shows.
#[test]
fn a_record_adds_up_the_reports_of_its_power_turns() {
    let by_hand = totals_of_reports(war_with_refusals(), 2);
    assert!(by_hand.dropped_candidates > 0, "{by_hand:?}");
    assert!(by_hand.degraded_objectives > 0, "{by_hand:?}");

    let options = MatchOptions {
        round_limit: Some(2),
        ..MatchOptions::default()
    };
    let summary = run_match(&match_job(war_with_refusals(), MATCH_SEED), &options);

    let recorded = ReportTotals {
        dropped_candidates: summary.dropped_candidates,
        degraded_objectives: summary.degraded_objectives,
        ground_attacks: summary
            .power_activity
            .iter()
            .map(|activity| {
                let power = activity.major_power_id.as_str().to_owned();
                (power, activity.ground_attacks)
            })
            .collect(),
    };
    assert_eq!(recorded, by_hand);
}
