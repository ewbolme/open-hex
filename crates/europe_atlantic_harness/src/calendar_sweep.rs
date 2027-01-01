//! The calendar sweep: every round of the pack without player orders.

use campaign_and_events::CampaignError;
use ground_and_supply::GroundError;
use scenario_schema::EventId;
use sim_core::SimError;

use crate::loaded_pack::LoadedPack;
use crate::release_lists::HarnessLists;

/// A rule crate refused a step of the calendar sweep.
#[derive(Debug, thiserror::Error)]
pub enum CalendarSweepError {
    /// `sim_core` could not build or advance the world.
    #[error(transparent)]
    World(#[from] SimError),
    /// `ground_and_supply` could not roll the weather.
    #[error(transparent)]
    Weather(#[from] GroundError),
    /// `campaign_and_events` could not evaluate events or decisions.
    #[error(transparent)]
    Campaign(#[from] CampaignError),
    /// The calendar sweep is not built yet.
    #[error("the calendar sweep is not built yet")]
    NotBuilt,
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
/// # Errors
///
/// Returns [`CalendarSweepError`] when a rule crate returns an error.
pub fn run_calendar_sweep(
    _pack: &LoadedPack,
    _lists: &HarnessLists,
) -> Result<CalendarSweepReport, CalendarSweepError> {
    Err(CalendarSweepError::NotBuilt)
}
