//! The calendar sweep over every round of the pack without player orders (goal G-6, design §2.6).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::collections::BTreeSet;
use std::sync::LazyLock;

use common::{released_pack, slug, try_released_pack};
use europe_atlantic_harness::{
    CalendarSweepReport, HarnessLists, HistoryEvent, LoadedPack, run_calendar_sweep,
};
use ground_and_supply::calendar_date_for_turn;
use scenario_schema::{CalendarSpec, ConditionExpr, DeclarativeEventDef, EventEffect, EventId};

/// Sweep of the released pack, run once for all tests of this file.
static RELEASED_SWEEP: LazyLock<Result<CalendarSweepReport, String>> =
    LazyLock::new(|| sweep(&try_released_pack()?, &HarnessLists::release()));

/// Runs the sweep and keeps its error as text.
fn sweep(pack: &LoadedPack, lists: &HarnessLists) -> Result<CalendarSweepReport, String> {
    run_calendar_sweep(pack, lists).map_err(|rule_error| rule_error.to_string())
}

/// Returns the sweep of the released pack.
fn released_sweep() -> &'static CalendarSweepReport {
    RELEASED_SWEEP
        .as_ref()
        .expect("the sweep runs without an error")
}

/// Returns the first round that starts on or after the date of a history event.
fn expected_round(calendar: &CalendarSpec, history: &HistoryEvent) -> u32 {
    (1..=calendar.max_rounds)
        .find(|round| {
            let round_start = calendar_date_for_turn(calendar, *round);
            round_start.expect("the round has a date") >= history.date
        })
        .expect("the date lies within the game")
}

/// Lists the rounds in which an event fired.
fn rounds_of(report: &CalendarSweepReport, event: &EventId) -> Vec<u32> {
    let firings = report.fired_events.iter();
    firings
        .filter(|fired| fired.event == *event)
        .map(|fired| fired.round)
        .collect()
}

/// Checks that the sweep meets no error on its way to the last round.
#[test]
fn sweep_reaches_the_last_round() {
    assert_eq!(released_sweep().last_round, 150);
}

/// Checks that no event fires a second time.
#[test]
fn no_event_fires_twice() {
    let fired_events = &released_sweep().fired_events;
    let distinct_events: BTreeSet<&EventId> =
        fired_events.iter().map(|fired| &fired.event).collect();
    assert_eq!(
        distinct_events.len(),
        fired_events.len(),
        "{fired_events:?}"
    );
}

/// Checks every history event against the round of its listed date.
#[test]
fn each_history_event_fires_in_the_round_of_its_date() {
    let report = released_sweep();
    let calendar = released_pack().bundle.meta.calendar;
    let history_events = HarnessLists::release().history_events;
    assert!(!history_events.is_empty(), "the history is written");
    for history in history_events {
        assert_eq!(
            rounds_of(report, &history.event),
            [expected_round(&calendar, &history)],
            "{}",
            history.event
        );
    }
}

/// Checks that each conditional event is accounted for exactly once.
#[test]
fn each_conditional_event_fires_or_is_reported_as_not_reached() {
    let report = released_sweep();
    for event in HarnessLists::release().conditional_events {
        let has_fired = !rounds_of(report, &event).is_empty();
        let is_not_reached = report.conditional_events_not_reached.contains(&event);
        assert!(has_fired != is_not_reached, "{event}");
    }
}

/// Sweeps a shortened pack with one more event, which the harness lists as conditional.
fn sweep_with_event(one_shot: bool, condition: ConditionExpr) -> CalendarSweepReport {
    let mut pack = released_pack();
    pack.bundle.meta.calendar.max_rounds = 12;
    let definition = DeclarativeEventDef {
        one_shot,
        condition,
        decision_prompt: None,
        effects: vec![EventEffect::SetDecisionFlag {
            flag: "added_flag".to_owned(),
            value: true,
        }],
    };
    pack.bundle
        .events
        .events
        .insert(slug("added_event"), definition);
    let mut lists = HarnessLists::release();
    lists.conditional_events.insert(slug("added_event"));
    sweep(&pack, &lists).expect("the sweep runs without an error")
}

/// Checks that the sweep reports an event that fires again, rather than hiding it.
#[test]
fn sweep_reports_every_firing_of_a_repeating_event() {
    let report = sweep_with_event(false, ConditionExpr::TurnAtLeast { turn: 10 });
    let rounds: BTreeSet<u32> = rounds_of(&report, &slug("added_event"))
        .into_iter()
        .collect();
    assert_eq!(rounds, [10, 11, 12].into());
}

/// Checks that an event whose condition never holds is reported as not reached.
#[test]
fn sweep_reports_a_conditional_event_that_is_never_reached() {
    let report = sweep_with_event(true, ConditionExpr::TurnAtLeast { turn: 13 });
    let not_reached = &report.conditional_events_not_reached;
    assert!(
        not_reached.contains(&slug("added_event")),
        "{not_reached:?}"
    );
}
