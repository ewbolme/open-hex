//! The Events check: the harness's lists, the dates of history, and the flags of decisions.

use std::collections::BTreeSet;

use ground_and_supply::{CalendarDate, calendar_date_for_turn};
use scenario_schema::{DeclarativeEventDef, EventEffect, EventId, EventsSpec};

use super::Fault;
use super::event_conditions::{can_hold_without, flags_read, latest_required_date};
use super::event_effects::option_effects;
use crate::loaded_pack::LoadedPack;
use crate::release_lists::{HarnessLists, HistoryEvent};

/// Flags that the pack can set, by what sets them.
struct FlagSources<'pack> {
    /// Flags that an option of some decision sets.
    from_options: BTreeSet<&'pack str>,
    /// Flags that an event sets by itself.
    from_events: BTreeSet<&'pack str>,
}

/// Finds the events that contradict the harness's lists or the rules for dates and flags.
pub(super) fn find_faults(pack: &LoadedPack, lists: &HarnessLists) -> Vec<Fault> {
    let events = &pack.bundle.events;
    let history: BTreeSet<&EventId> = lists.history_events.iter().map(|row| &row.event).collect();
    let flag_sources = FlagSources::collect(events);
    let mut faults = find_missing_events(events, &history, lists);
    for (event_id, event) in &events.events {
        let reasons = [
            describe_list_fault(event_id, &history, lists),
            describe_repetition(event_id, event, lists),
            describe_unset_flag(event, &flag_sources),
        ];
        let reasons = reasons
            .into_iter()
            .flatten()
            .chain(describe_follow_up_faults(
                event_id,
                event,
                &flag_sources,
                lists,
            ));
        faults.extend(reasons.map(|reason| Fault::new(event_id.as_str(), reason)));
    }
    faults.extend(find_wrong_dates(pack, lists));
    faults
}

impl<'pack> FlagSources<'pack> {
    /// Collects the flags that events and decision options set; clearing a flag does not count.
    fn collect(events: &'pack EventsSpec) -> Self {
        let definitions = || events.events.values();
        Self {
            from_options: flags_set(definitions().flat_map(option_effects)),
            from_events: flags_set(definitions().flat_map(|event| &event.effects)),
        }
    }

    /// Returns the flags that are set only when a decision took a certain option.
    fn only_from_options(&self) -> BTreeSet<&'pack str> {
        self.from_options
            .difference(&self.from_events)
            .copied()
            .collect()
    }
}

/// Returns the flags that the given effects set.
fn flags_set<'pack>(effects: impl Iterator<Item = &'pack EventEffect>) -> BTreeSet<&'pack str> {
    effects
        .filter_map(|effect| match effect {
            EventEffect::SetDecisionFlag { flag, value: true } => Some(flag.as_str()),
            _ => None,
        })
        .collect()
}

/// Finds the events that one of the harness's lists names and the pack lacks.
fn find_missing_events(
    events: &EventsSpec,
    history: &BTreeSet<&EventId>,
    lists: &HarnessLists,
) -> Vec<Fault> {
    let listed_events: BTreeSet<&EventId> = history
        .iter()
        .copied()
        .chain(&lists.conditional_events)
        .chain(&lists.lapsing_events)
        .chain(&lists.repeatable_events)
        .collect();
    listed_events
        .into_iter()
        .filter(|event_id| !events.events.contains_key(*event_id))
        .map(|event_id| {
            Fault::new(
                event_id.as_str(),
                "the harness lists this event, but the pack has no such event; \
                 add it to data/events.toml or remove it from the lists",
            )
        })
        .collect()
}

/// Says why the history and conditional lists do not account for an event exactly once.
fn describe_list_fault(
    event_id: &EventId,
    history: &BTreeSet<&EventId>,
    lists: &HarnessLists,
) -> Option<String> {
    let is_history = history.contains(event_id);
    let is_conditional = lists.conditional_events.contains(event_id);
    if is_history == is_conditional {
        let listing = if is_history { "both" } else { "neither" };
        return Some(format!(
            "the event is on {listing} of the lists of history and conditional events; \
             list it on exactly one of them"
        ));
    }
    (is_history && lists.lapsing_events.contains(event_id)).then(|| {
        "only a conditional event may lapse; remove this history event from the lapsing events"
            .to_owned()
    })
}

/// Says that an event may fire more than once although the harness does not list it so.
fn describe_repetition(
    event_id: &EventId,
    event: &DeclarativeEventDef,
    lists: &HarnessLists,
) -> Option<String> {
    (!event.one_shot && !lists.repeatable_events.contains(event_id)).then(|| {
        "the event can fire more than once; set one_shot = true or list it as repeatable".to_owned()
    })
}

/// Names a flag that an event reads and nothing in the pack sets.
fn describe_unset_flag(
    event: &DeclarativeEventDef,
    flag_sources: &FlagSources<'_>,
) -> Option<String> {
    let unset_flag = flags_read(&event.condition).into_iter().find(|flag| {
        !flag_sources.from_options.contains(flag) && !flag_sources.from_events.contains(flag)
    })?;
    Some(format!(
        "the event reads the flag {unset_flag}, which no event and no decision option sets; \
         correct its spelling or set it somewhere"
    ))
}

/// Says what is wrong with an event that follows from a decision, which is one that the harness
/// lists as lapsing or that reads a flag of a decision option.
fn describe_follow_up_faults(
    event_id: &EventId,
    event: &DeclarativeEventDef,
    flag_sources: &FlagSources<'_>,
    lists: &HarnessLists,
) -> Vec<String> {
    let is_listed = lists.lapsing_events.contains(event_id);
    let reads_decision = flags_read(&event.condition)
        .iter()
        .any(|flag| flag_sources.from_options.contains(flag));
    let mut reasons = Vec::new();
    if reads_decision && !is_listed {
        reasons.push(
            "the event follows from a decision and lapses when the deciding power falls first; \
             list it as lapsing"
                .to_owned(),
        );
    }
    let decision_flags = flag_sources.only_from_options();
    if (reads_decision || is_listed) && can_hold_without(&event.condition, &decision_flags) {
        reasons.push(
            "the event follows from a decision, but can fire although no decision option has set \
             its flag; require the flag in every branch of the condition, and set the flag only \
             in decision options"
                .to_owned(),
        );
    }
    reasons
}

/// Finds the history events whose date condition or listed date is wrong.
fn find_wrong_dates(pack: &LoadedPack, lists: &HarnessLists) -> Vec<Fault> {
    let calendar = &pack.bundle.meta.calendar;
    // The Scope check reports a calendar that gives no date.
    let first_day = calendar_date_for_turn(calendar, 1).ok();
    let last_round = calendar_date_for_turn(calendar, calendar.max_rounds).ok();
    let mut faults = Vec::new();
    for row in &lists.history_events {
        let event = pack.bundle.events.events.get(&row.event);
        let reasons = [
            describe_date_outside_game(row, first_day, last_round),
            event.and_then(|event| describe_date_mismatch(row, event)),
        ];
        let row_faults = reasons.into_iter().flatten();
        faults.extend(row_faults.map(|reason| Fault::new(row.event.as_str(), reason)));
    }
    faults
}

/// Says that no round after the first day starts on or after the listed date.
fn describe_date_outside_game(
    row: &HistoryEvent,
    first_day: Option<CalendarDate>,
    last_round: Option<CalendarDate>,
) -> Option<String> {
    let listed_date = date_text(row.date);
    if let Some(first_day) = first_day.filter(|first_day| row.date <= *first_day) {
        return Some(format!(
            "the listed date {listed_date} is not later than the first day of the game, {}; \
             list a later date or start the game with the event's outcome",
            date_text(first_day)
        ));
    }
    let last_round = last_round.filter(|last_round| row.date > *last_round)?;
    Some(format!(
        "the listed date {listed_date} is later than the last round, which starts on {}; \
         list an earlier date or remove the event",
        date_text(last_round)
    ))
}

/// Says that the date which a history event requires is not its listed date.
fn describe_date_mismatch(row: &HistoryEvent, event: &DeclarativeEventDef) -> Option<String> {
    let required_date = latest_required_date(&event.condition);
    if required_date == Some(row.date) {
        return None;
    }
    let required_text = required_date.map_or_else(
        || "requires no date".to_owned(),
        |date| format!("requires the date {}", date_text(date)),
    );
    Some(format!(
        "the history event is listed for {}, but its condition {required_text}; \
         give it a date_at_least condition of the listed date",
        date_text(row.date)
    ))
}

/// Writes a date as year, month and day.
fn date_text(date: CalendarDate) -> String {
    format!("{}-{:02}-{:02}", date.year, date.month, date.day)
}
