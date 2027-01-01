//! Access to every effect that an event can have.

use scenario_schema::{DeclarativeEventDef, EventEffect};

/// Lists the effects of the options of an event's decision.
pub(super) fn option_effects(event: &DeclarativeEventDef) -> impl Iterator<Item = &EventEffect> {
    event
        .decision_prompt
        .iter()
        .flat_map(|decision| decision.options.values())
        .flat_map(|option| &option.effects)
}

/// Lists the effects of an event and of every option of its decision.
pub(super) fn all_effects(event: &DeclarativeEventDef) -> impl Iterator<Item = &EventEffect> {
    event.effects.iter().chain(option_effects(event))
}
