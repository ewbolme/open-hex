//! Rule 1: answers to the pending decisions of the power.

use sim_core::CampaignAction;

use crate::planner_input::PlannerInput;

/// Answers every pending decision of the power with the event's default option, in event order.
/// Decisions of an ally on the same side are left to that ally.
pub(super) fn default_answers(input: &PlannerInput<'_>) -> impl Iterator<Item = CampaignAction> {
    let events = &input.scenario.events().events;
    let pending_decisions = input.view.diplomacy.pending_decisions.iter();
    pending_decisions
        .filter(|(_, owner)| *owner == input.major_power_id)
        .filter_map(|(event_id, _)| {
            let prompt = events.get(event_id)?.decision_prompt.as_ref()?;
            Some(CampaignAction::RespondDecision {
                event_id: event_id.clone(),
                option_id: prompt.default_option_id.clone(),
            })
        })
}
