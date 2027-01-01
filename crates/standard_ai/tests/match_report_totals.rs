//! That the record of a game adds up what the reports of its power turns say and credits each power
//! with its own actions, compared with the same game played by hand (design §2.2.5, `MatchSummary`
//! and `PowerActivity`; goal G-4, which is judged on these numbers).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::collections::BTreeMap;

use common::planning::{is_ground_attack, is_production_order, is_research, turn_options};
use common::scenario::{
    MATCH_SEED, add_decision, add_tech_track, at, major_nation, match_job, set_british_factories,
    set_ground_strength, short_war, small_war, start,
};
use fog_of_war::SimulationEngine;
use scenario_schema::EventEffect;
use sim_core::{BPS_SCALE, ScenarioBundle, TurnAction};
use standard_ai::{MatchOptions, MatchSummary, PowerTurnReport, play_power_turn, run_match};
use turn_engine::ReplayStep;

/// Rounds of every game in this file, unless a side wins earlier.
const ROUNDS: u32 = 2;

/// Actions of one power.
#[derive(Debug, Default, PartialEq, Eq)]
struct ActionCounts {
    production_orders: u64,
    research_investments: u64,
    ground_attacks: u64,
}

/// What the reports of one game add up to.
#[derive(Debug, Default, PartialEq, Eq)]
struct GameTotals {
    dropped_candidates: u64,
    degraded_objectives: u64,
    actions_by_power: BTreeMap<String, ActionCounts>,
}

/// Counts the actions in the steps of `report` for which `is_counted` holds.
fn count_steps(report: &PowerTurnReport, is_counted: fn(&TurnAction) -> bool) -> u64 {
    let steps = report.steps.iter();
    steps
        .filter(|step| matches!(step, ReplayStep::Action(action) if is_counted(action)))
        .count() as u64
}

/// Plays the game on `bundle` turn by turn and adds up the reports.
fn totals_by_hand(bundle: ScenarioBundle) -> GameTotals {
    let mut engine = start(bundle);
    let mut totals = GameTotals::default();
    while engine.victor().is_none() && engine.turn() <= ROUNDS {
        let report = play_power_turn(&mut engine, &turn_options()).expect("the turn is played");
        if engine.victor().is_none() {
            engine.end_turn().expect("the turn ends");
        }
        totals.dropped_candidates += u64::from(report.dropped_candidates);
        totals.degraded_objectives += u64::from(report.degraded_objectives);
        let power = report.major_power_id.as_str().to_owned();
        let actions = totals.actions_by_power.entry(power).or_default();
        actions.production_orders += count_steps(&report, is_production_order);
        actions.research_investments += count_steps(&report, is_research);
        actions.ground_attacks += count_steps(&report, is_ground_attack);
    }
    totals
}

/// Lets the match runner play the same game and reads the totals from its record.
fn totals_in_record(bundle: ScenarioBundle) -> GameTotals {
    let options = MatchOptions {
        round_limit: Some(ROUNDS),
        ..MatchOptions::default()
    };
    let summary: MatchSummary = run_match(&match_job(bundle, MATCH_SEED), &options);
    let actions_by_power = summary.power_activity.iter().map(|activity| {
        let actions = ActionCounts {
            production_orders: activity.production_orders,
            research_investments: activity.research_investments,
            ground_attacks: activity.ground_attacks,
        };
        (activity.major_power_id.as_str().to_owned(), actions)
    });
    GameTotals {
        dropped_candidates: summary.dropped_candidates,
        degraded_objectives: summary.degraded_objectives,
        actions_by_power: actions_by_power.collect(),
    }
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

/// Builds a war in which Germany can do less of everything: its only unit, at full strength and with
/// high morale so that both rounds are played, faces five British ones, and it has no factories.
fn lopsided_war() -> ScenarioBundle {
    let mut bundle = short_war();
    set_ground_strength(&mut bundle, "german", BPS_SCALE);
    let germany = bundle.factions.major_powers.get_mut("germany");
    germany
        .expect("fixture: the power exists")
        .initial_morale_bps = BPS_SCALE;
    set_british_factories(&mut bundle, 50);
    add_tech_track(&mut bundle, "engines", 2);
    bundle
}

/// The record adds up the dropped candidates and the degraded objectives of its power turns.
#[test]
fn a_record_adds_up_the_refusals_of_its_power_turns() {
    let by_hand = totals_by_hand(war_with_refusals());
    assert!(by_hand.dropped_candidates > 0, "{by_hand:?}");
    assert!(by_hand.degraded_objectives > 0, "{by_hand:?}");

    assert_eq!(totals_in_record(war_with_refusals()), by_hand);
}

/// Britain attacks, builds and does research more than Germany in the lopsided war, so a record that
/// credits the wrong power shows.
#[test]
fn a_record_credits_each_power_with_its_own_actions() {
    let by_hand = totals_by_hand(lopsided_war());
    let british = &by_hand.actions_by_power["uk"];
    let german = &by_hand.actions_by_power["germany"];
    assert!(
        british.ground_attacks > german.ground_attacks,
        "{by_hand:?}"
    );
    assert!(
        british.production_orders > german.production_orders,
        "{by_hand:?}"
    );
    assert!(
        british.research_investments > german.research_investments,
        "{by_hand:?}"
    );

    assert_eq!(totals_in_record(lopsided_war()), by_hand);
}
