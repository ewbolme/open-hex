//! The calendar sweep: every round of the pack without player orders.

use std::collections::BTreeSet;

use campaign_and_events::{
    CampaignError, evaluate_campaign_events, resolve_expired_pending_decisions,
};
use ground_and_supply::{
    GroundError, GroundErrorCode, compute_next_turn_cursor, roll_round_weather,
};
use scenario_schema::{EventId, MajorPowerId};
use sim_core::{SimError, WorldState};

use crate::loaded_pack::LoadedPack;
use crate::release_lists::HarnessLists;
use crate::world_setup::build_start_world;

/// A rule crate refused a step of the calendar sweep.
#[derive(Debug, thiserror::Error)]
pub enum CalendarSweepError {
    /// `sim_core` could not build the world.
    #[error(
        "cannot build the world for the calendar sweep: {0}; load the pack with scenario_schema \
         and correct the entry it rejects"
    )]
    World(#[source] SimError),
    /// `ground_and_supply` could not roll the weather.
    #[error(
        "cannot roll the weather of round {round}: {source}; check the calendar and the season \
         tables of data/weather.toml"
    )]
    Weather {
        /// Round whose weather was rolled.
        round: u32,
        /// Error of `ground_and_supply`.
        source: GroundError,
    },
    /// `campaign_and_events` could not evaluate the events of a round.
    #[error(
        "cannot evaluate the events of round {round}: {source}; run the Events authoring check \
         and correct the events that can fire in this round"
    )]
    Events {
        /// Round whose events were evaluated.
        round: u32,
        /// Error of `campaign_and_events`.
        source: CampaignError,
    },
    /// `campaign_and_events` could not let a power's pending decisions expire.
    #[error(
        "cannot apply the default options of the decisions of {power} in round {round}: \
         {source}; check the default option of each decision of this power"
    )]
    Decisions {
        /// Round in which the decisions expired.
        round: u32,
        /// Major power that had to decide.
        power: MajorPowerId,
        /// Error of `campaign_and_events`.
        source: CampaignError,
    },
    /// `ground_and_supply` found no turn after a power's turn.
    #[error(
        "cannot find the turn after that of {power} in round {round}: {source}; check the \
         calendar and the major powers of the pack"
    )]
    NextTurn {
        /// Round of the turn that ended.
        round: u32,
        /// Major power whose turn ended.
        power: MajorPowerId,
        /// Error of `ground_and_supply`.
        source: GroundError,
    },
    /// `sim_core` could not advance to the next turn.
    #[error(
        "cannot advance to the turn of {power} in round {round}: {source}; check the side of \
         this major power in the pack"
    )]
    Advance {
        /// Round of the turn that should begin.
        round: u32,
        /// Major power whose turn should begin.
        power: MajorPowerId,
        /// Error of `sim_core`.
        source: SimError,
    },
}

/// One firing of an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiredEvent {
    /// Event that fired.
    pub event: EventId,
    /// Round in which it fired, counted from 1.
    pub round: u32,
}

/// What happened in a calendar sweep.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CalendarSweepReport {
    /// Last round that was played.
    pub last_round: u32,
    /// Every firing of an event, in order; an event that fired twice appears twice.
    pub fired_events: Vec<FiredEvent>,
    /// Conditional events of the harness's list that never fired.
    pub conditional_events_not_reached: Vec<EventId>,
}

/// Advances `pack` through every round to its `max_rounds` with no player orders, rolling weather,
/// evaluating events and letting every pending decision expire to its default.
///
/// An event that declares a victor ends the sweep early, in the round that the report names as the
/// last.
///
/// # Errors
///
/// Returns [`CalendarSweepError`] when a rule crate returns an error.
pub fn run_calendar_sweep(
    pack: &LoadedPack,
    lists: &HarnessLists,
) -> Result<CalendarSweepReport, CalendarSweepError> {
    let mut world = build_start_world(pack).map_err(CalendarSweepError::World)?;
    let mut fired_events = Vec::new();
    loop {
        fired_events.extend(begin_round(&mut world)?);
        if !play_power_turns(&mut world)? {
            break;
        }
    }
    Ok(CalendarSweepReport {
        last_round: world.turn_meta().turn,
        conditional_events_not_reached: events_not_reached(lists, &fired_events),
        fired_events,
    })
}

/// Rolls the weather of the current round and returns the events that fire in it.
fn begin_round(world: &mut WorldState) -> Result<Vec<FiredEvent>, CalendarSweepError> {
    let round = world.turn_meta().turn;
    roll_round_weather(world).map_err(|source| CalendarSweepError::Weather { round, source })?;
    let report = evaluate_campaign_events(world)
        .map_err(|source| CalendarSweepError::Events { round, source })?;
    let fired_events = report.triggered_events.into_iter();
    Ok(fired_events
        .map(|event| FiredEvent { event, round })
        .collect())
}

/// Passes the turns of all powers in the current round, and tells whether another round has begun.
fn play_power_turns(world: &mut WorldState) -> Result<bool, CalendarSweepError> {
    let round = world.turn_meta().turn;
    while world.turn_meta().turn == round {
        if world.turn_meta().victor.is_some() {
            return Ok(false);
        }
        expire_decisions_of_active_power(world)?;
        if world.turn_meta().victor.is_some() || !advance_to_next_turn(world)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Applies the default option of every decision that the active power has left open.
fn expire_decisions_of_active_power(world: &mut WorldState) -> Result<(), CalendarSweepError> {
    let round = world.turn_meta().turn;
    let power = world.turn_meta().active_power.clone();
    match resolve_expired_pending_decisions(world, &power) {
        Ok(_) => Ok(()),
        Err(source) => Err(CalendarSweepError::Decisions {
            round,
            power,
            source,
        }),
    }
}

/// Advances to the turn of the next power, and returns `false` when the last round has ended.
fn advance_to_next_turn(world: &mut WorldState) -> Result<bool, CalendarSweepError> {
    let next_turn = match compute_next_turn_cursor(world) {
        Ok(next_turn) => next_turn,
        Err(source) if source.code == GroundErrorCode::MaxRoundsReached => return Ok(false),
        Err(source) => {
            return Err(CalendarSweepError::NextTurn {
                round: world.turn_meta().turn,
                power: world.turn_meta().active_power.clone(),
                source,
            });
        }
    };
    world
        .advance_turn(
            next_turn.turn,
            next_turn.active_side,
            next_turn.active_power.clone(),
        )
        .map_err(|source| CalendarSweepError::Advance {
            round: next_turn.turn,
            power: next_turn.active_power,
            source,
        })?;
    Ok(true)
}

/// Lists the conditional events of the harness's list that are not among the fired events.
fn events_not_reached(lists: &HarnessLists, fired_events: &[FiredEvent]) -> Vec<EventId> {
    let fired: BTreeSet<&EventId> = fired_events.iter().map(|fired| &fired.event).collect();
    lists
        .conditional_events
        .iter()
        .filter(|event| !fired.contains(event))
        .cloned()
        .collect()
}
