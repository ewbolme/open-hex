//! Rule 4: a fixed share of the industrial capacity for the most backward technology track.

use sim_core::{EconomyAction, SafeI64};

use crate::error::StandardAiError;
use crate::planner_input::PlannerInput;
use crate::situation::planner_errors::integer_overflow;
use crate::tuning::{PEACETIME_RESEARCH_CAPACITY_PERCENT, WARTIME_RESEARCH_CAPACITY_PERCENT};

use super::cost::Cost;
use super::spending::Spending;
use super::technology::unlocked_tier;

/// Invests in the track with the lowest unlocked tier, ties by track identifier. Returns `None` when
/// every track is at its highest tier or the share comes to nothing.
pub(super) fn invest(
    input: &PlannerInput<'_>,
    spending: &mut Spending,
) -> Result<Option<EconomyAction>, StandardAiError> {
    let tracks = input.scenario.tech().tracks.iter();
    let lowest_track = tracks
        .map(|(track_id, track)| (unlocked_tier(input, track_id), track_id, track.max_tier))
        .filter(|(tier, _, max_tier)| tier < max_tier)
        .min_by_key(|(tier, track_id, _)| (*tier, *track_id));
    let Some((_, track_id, _)) = lowest_track else {
        return Ok(None);
    };
    let share_percent = if spending.is_at_war() {
        WARTIME_RESEARCH_CAPACITY_PERCENT
    } else {
        PEACETIME_RESEARCH_CAPACITY_PERCENT
    };
    let investment = spending.capacity_share(share_percent)?;
    if investment <= 0 || !spending.try_pay(&Cost::of_capacity(investment)) {
        return Ok(None);
    }
    Ok(Some(EconomyAction::InvestResearch {
        tech_track_id: track_id.clone(),
        ic_spend: SafeI64::new(investment)
            .map_err(|_| integer_overflow("a research investment"))?,
    }))
}
