//! What the record of a game counts and keeps: counters, activity per power, capitulations, round
//! digests and the step log (design §2.2.5, `MatchSummary`, invariant INV-2).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::scenario::{
    add_event, add_power, add_theater, at, major_nation, match_job, short_war, small_war, start,
    static_scenario,
};
use fog_of_war::SimulationEngine;
use scenario_schema::EventEffect;
use sim_core::{EconomyAction, GroundAction, NationId, ScenarioBundle, TurnAction};
use standard_ai::{CapitulationRecord, MatchOptions, MatchOutcome, MatchSummary, run_match};
use turn_engine::{ReplayStep, replay_from_static_scenario};

/// Seed of every game in this file.
const SEED: u64 = 1939;

/// Plays a game on `bundle` to its end and keeps the step log and the round digests.
fn play_recorded(bundle: ScenarioBundle) -> MatchSummary {
    let options = MatchOptions {
        keep_steps: true,
        record_rounds: true,
        ..MatchOptions::default()
    };
    let summary = run_match(&match_job(bundle, SEED), &options);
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
    assert_eq!(summary.seed, SEED);
}

/// The totals of actions, attacks and power turns agree with the kept step log.
#[test]
fn totals_agree_with_the_step_log() {
    let summary = play_recorded(short_war());

    let steps = summary.steps.as_ref().expect("the step log is kept");
    let ended_turns = steps.iter().filter(|step| **step == ReplayStep::EndTurn);
    assert_eq!(u64::from(summary.power_turns), ended_turns.count() as u64);
    assert_eq!(summary.applied_actions, count_actions(&summary, |_| true));
    assert_eq!(
        summary.ground_attacks,
        count_actions(&summary, is_ground_attack)
    );
    assert!(summary.ground_attacks > 0, "Berlin is taken by force");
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
    let total = |count: fn(&standard_ai::PowerActivity) -> u64| -> u64 {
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
        count_actions(&summary, |action| matches!(
            action,
            TurnAction::Economy {
                action: EconomyAction::InvestResearch { .. }
            }
        ))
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
    let job = match_job(small_war(), SEED);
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

/// The kept step log, replayed without the AI, ends in the recorded state.
#[test]
fn the_kept_step_log_reproduces_the_final_hash() {
    let summary = play_recorded(small_war());

    let steps = summary.steps.as_ref().expect("the step log is kept");
    let (_, outcome) = replay_from_static_scenario(static_scenario(small_war()), SEED, steps)
        .expect("the log can be replayed");

    assert_eq!(
        Some(outcome.final_state_hash.to_hex()),
        summary.final_state_hash
    );
}
