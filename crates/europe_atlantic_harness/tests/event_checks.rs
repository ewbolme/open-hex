//! The Events check: the harness's lists, dates, flags and decisions, each broken in one respect
//! by events added to the released pack (goal G-5, design §2.5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::event_fixtures::{accept_or_decline, plain_event};
use common::{assert_names_item, major, released_pack, slug};
use europe_atlantic_harness::{
    AuthoringCheck, AuthoringFailure, HarnessLists, HistoryEvent, LoadedPack, run_authoring_check,
};
use ground_and_supply::CalendarDate;
use scenario_schema::{ConditionExpr, EventEffect};

/// Flag that only an option of the added decision sets.
const DECISION_FLAG: &str = "offer_accepted";

/// A date after the start of the game.
const JUNE_1941: CalendarDate = CalendarDate {
    year: 1941,
    month: 6,
    day: 22,
};

/// Builds the condition that a date has been reached.
fn from_date(date: CalendarDate) -> ConditionExpr {
    ConditionExpr::DateAtLeast {
        year: date.year,
        month: date.month,
        day: date.day,
    }
}

/// Builds the condition that the added decision was accepted.
fn offer_accepted() -> ConditionExpr {
    ConditionExpr::DecisionFlagSet {
        flag: DECISION_FLAG.to_owned(),
    }
}

/// Builds the condition that a power has capitulated.
fn has_fallen(power: &str) -> ConditionExpr {
    ConditionExpr::NationCapitulated {
        nation: major(power),
    }
}

/// Builds the condition that all of the given conditions hold.
fn all(conditions: Vec<ConditionExpr>) -> ConditionExpr {
    ConditionExpr::All { conditions }
}

/// Builds the condition that one of the given conditions holds.
fn any(conditions: Vec<ConditionExpr>) -> ConditionExpr {
    ConditionExpr::Any { conditions }
}

/// Builds the condition that the given condition does not hold.
fn not(condition: ConditionExpr) -> ConditionExpr {
    ConditionExpr::Not {
        condition: Box::new(condition),
    }
}

/// Builds the effect that sets or clears a flag.
fn set_flag(flag: &str, value: bool) -> EventEffect {
    EventEffect::SetDecisionFlag {
        flag: flag.to_owned(),
        value,
    }
}

/// Adds a one-time event without effects.
fn add_event(pack: &mut LoadedPack, event: &str, condition: ConditionExpr) {
    let events = &mut pack.bundle.events.events;
    events.insert(slug(event), plain_event(condition));
}

/// Adds a listed decision of the USSR whose option to accept sets [`DECISION_FLAG`].
fn add_decision(pack: &mut LoadedPack, lists: &mut HarnessLists) {
    add_event(pack, "added_offer", has_fallen("france"));
    lists.conditional_events.insert(slug("added_offer"));
    let added_offer = pack.bundle.events.events.get_mut("added_offer");
    added_offer.expect("the offer was added").decision_prompt = Some(accept_or_decline(
        "ussr",
        "The USSR decides whether to accept the offer, which it declines by default.",
        "decline",
        vec![set_flag(DECISION_FLAG, true)],
        "Decline the offer.",
    ));
}

/// Runs the Events check on the released pack and lists after an edit of both.
fn failures_after(edit: fn(&mut LoadedPack, &mut HarnessLists)) -> Vec<AuthoringFailure> {
    let mut pack = released_pack();
    let mut lists = HarnessLists::release();
    edit(&mut pack, &mut lists);
    run_authoring_check(AuthoringCheck::Events, &pack, &lists)
}

/// Runs the Events check with an added decision and an event, listed as lapsing, that follows
/// from it under the given condition.
fn failures_with_follow_up(condition: ConditionExpr) -> Vec<AuthoringFailure> {
    let mut pack = released_pack();
    let mut lists = HarnessLists::release();
    add_decision(&mut pack, &mut lists);
    add_event(&mut pack, "added_event", condition);
    lists.conditional_events.insert(slug("added_event"));
    lists.lapsing_events.insert(slug("added_event"));
    run_authoring_check(AuthoringCheck::Events, &pack, &lists)
}

/// Lists an event as a history event of the given date.
fn list_as_history(lists: &mut HarnessLists, date: CalendarDate) {
    lists.history_events.push(HistoryEvent {
        event: slug("added_event"),
        date,
    });
}

/// One broken rule: what is wrong, and the edit that adds `added_event` at fault.
type EventFault = (&'static str, fn(&mut LoadedPack, &mut HarnessLists));

/// Asserts that the check names `added_event` for each fault.
fn assert_added_event_is_named(faults: &[EventFault]) {
    for (fault, edit) in faults {
        let failures = failures_after(*edit);
        assert_names_item(&failures, AuthoringCheck::Events, "added_event", fault);
    }
}

/// Adds a conditional event that may fire more than once.
fn add_repeating_event(pack: &mut LoadedPack, lists: &mut HarnessLists) {
    add_event(pack, "added_event", has_fallen("france"));
    lists.conditional_events.insert(slug("added_event"));
    let added_event = pack.bundle.events.events.get_mut("added_event");
    added_event.expect("the event was added").one_shot = false;
}

/// Checks events that the harness's lists do not account for.
#[test]
fn events_check_names_an_event_that_contradicts_the_lists() {
    assert_added_event_is_named(&[
        ("on neither list", |pack, _| {
            add_event(pack, "added_event", has_fallen("france"));
        }),
        ("on both lists", |pack, lists| {
            add_event(pack, "added_event", from_date(JUNE_1941));
            list_as_history(lists, JUNE_1941);
            lists.conditional_events.insert(slug("added_event"));
        }),
        (
            "listed as conditional but missing from the pack",
            |_, lists| {
                lists.conditional_events.insert(slug("added_event"));
            },
        ),
        ("fires repeatedly and is not listed so", add_repeating_event),
        (
            "follows from a decision and is not listed as lapsing",
            |pack, lists| {
                add_decision(pack, lists);
                add_event(pack, "added_event", offer_accepted());
                lists.conditional_events.insert(slug("added_event"));
            },
        ),
        ("listed as history but missing from the pack", |_, lists| {
            list_as_history(lists, JUNE_1941);
        }),
        ("listed as history and as lapsing", |pack, lists| {
            // The event needs the flag of a decision, so that only its listing is at fault.
            add_decision(pack, lists);
            let condition = all(vec![from_date(JUNE_1941), offer_accepted()]);
            add_event(pack, "added_event", condition);
            list_as_history(lists, JUNE_1941);
            lists.lapsing_events.insert(slug("added_event"));
        }),
    ]);
}

/// Checks history events whose date condition does not match their entry.
#[test]
fn events_check_names_a_history_event_with_a_wrong_date() {
    assert_added_event_is_named(&[
        ("no date condition", |pack, lists| {
            add_event(pack, "added_event", has_fallen("france"));
            list_as_history(lists, JUNE_1941);
        }),
        ("one day late", |pack, lists| {
            let next_day = CalendarDate {
                day: JUNE_1941.day + 1,
                ..JUNE_1941
            };
            add_event(pack, "added_event", from_date(next_day));
            list_as_history(lists, JUNE_1941);
        }),
        ("one day early", |pack, lists| {
            let day_before = CalendarDate {
                day: JUNE_1941.day - 1,
                ..JUNE_1941
            };
            add_event(pack, "added_event", from_date(day_before));
            list_as_history(lists, JUNE_1941);
        }),
        ("dated on the first day of the game", |pack, lists| {
            let first_day = CalendarDate {
                year: 1939,
                month: 9,
                day: 1,
            };
            add_event(pack, "added_event", from_date(first_day));
            list_as_history(lists, first_day);
        }),
        (
            "dated on the day after the last round starts",
            |pack, lists| {
                let day_after_last_round = CalendarDate {
                    year: 1945,
                    month: 5,
                    day: 19,
                };
                add_event(pack, "added_event", from_date(day_after_last_round));
                list_as_history(lists, day_after_last_round);
            },
        ),
    ]);
}

/// Checks flags that no event and no decision can have set.
#[test]
fn events_check_names_an_event_that_reads_a_flag_nobody_sets() {
    assert_added_event_is_named(&[
        ("a flag that nothing mentions", |pack, lists| {
            let condition = ConditionExpr::DecisionFlagSet {
                flag: "forgotten_flag".to_owned(),
            };
            add_event(
                pack,
                "added_event",
                all(vec![from_date(JUNE_1941), condition]),
            );
            lists.conditional_events.insert(slug("added_event"));
        }),
        ("a flag that is only ever cleared", |pack, lists| {
            let condition = ConditionExpr::DecisionFlagSet {
                flag: "cleared_flag".to_owned(),
            };
            add_event(pack, "added_event", condition);
            lists.conditional_events.insert(slug("added_event"));
            let added_event = pack.bundle.events.events.get_mut("added_event");
            let effects = &mut added_event.expect("the event was added").effects;
            effects.push(set_flag("cleared_flag", false));
        }),
    ]);
}

/// Checks every shape of condition that fires a follow-up event without its decision's flag.
#[test]
fn events_check_names_a_follow_up_event_that_can_fire_without_its_flag() {
    let from_june = || from_date(JUNE_1941);
    let fallbacks = [
        ("no flag at all", from_june()),
        (
            "the flag or a date",
            any(vec![offer_accepted(), from_june()]),
        ),
        (
            "the flag with a date, or the date alone",
            any(vec![all(vec![offer_accepted(), from_june()]), from_june()]),
        ),
        (
            "the flag or a date, written with negations",
            not(all(vec![not(offer_accepted()), not(from_june())])),
        ),
        (
            "the flag or a round number",
            any(vec![
                offer_accepted(),
                ConditionExpr::TurnAtLeast { turn: 40 },
            ]),
        ),
        (
            "the flag or another condition",
            any(vec![offer_accepted(), has_fallen("france")]),
        ),
    ];
    for (fault, condition) in fallbacks {
        let failures = failures_with_follow_up(condition);
        assert_names_item(&failures, AuthoringCheck::Events, "added_event", fault);
    }
}

/// Checks that conditions which only narrow the flag are accepted.
#[test]
fn events_check_accepts_a_follow_up_event_that_needs_its_flag() {
    let sound_conditions = [
        ("the flag alone", offer_accepted()),
        (
            "the flag and a date",
            all(vec![from_date(JUNE_1941), offer_accepted()]),
        ),
        (
            "the flag unless the power has fallen",
            all(vec![offer_accepted(), not(has_fallen("ussr"))]),
        ),
        (
            "the flag with either of two dates",
            any(vec![
                all(vec![offer_accepted(), from_date(JUNE_1941)]),
                all(vec![offer_accepted(), has_fallen("france")]),
            ]),
        ),
    ];
    for (label, condition) in sound_conditions {
        assert_eq!(failures_with_follow_up(condition), [], "{label}");
    }
}

/// Checks that an event may read a flag that another event sets, without being a follow-up.
#[test]
fn events_check_accepts_a_flag_set_by_another_event() {
    let failures = failures_after(|pack, lists| {
        add_event(pack, "flag_setter", has_fallen("france"));
        let flag_setter = pack.bundle.events.events.get_mut("flag_setter");
        let effects = &mut flag_setter.expect("the event was added").effects;
        effects.push(set_flag("france_is_out", true));
        let condition = ConditionExpr::DecisionFlagSet {
            flag: "france_is_out".to_owned(),
        };
        add_event(pack, "added_event", condition);
        for event in ["flag_setter", "added_event"] {
            lists.conditional_events.insert(slug(event));
        }
    });
    assert_eq!(failures, []);
}

/// Checks that an event may fire repeatedly when the harness lists it so.
#[test]
fn events_check_accepts_a_repeating_event_that_is_listed_as_repeatable() {
    let failures = failures_after(|pack, lists| {
        add_repeating_event(pack, lists);
        lists.repeatable_events.insert(slug("added_event"));
    });
    assert_eq!(failures, []);
}

/// Checks that the release lists no repeatable event.
#[test]
fn release_lists_no_repeatable_event() {
    let lists = HarnessLists::release();
    assert!(!lists.history_events.is_empty(), "the lists are written");
    assert_eq!(lists.repeatable_events, [].into());
}
