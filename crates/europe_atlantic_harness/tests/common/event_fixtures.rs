//! Events and decisions that the tests add to a copy of the pack or change in it.

use europe_atlantic_harness::LoadedPack;
use scenario_schema::{
    ConditionExpr, DecisionOptionDef, DecisionSpec, DeclarativeEventDef, EventEffect, EventId,
};

use super::slug;

/// Builds a one-time event without effects.
pub fn plain_event(condition: ConditionExpr) -> DeclarativeEventDef {
    DeclarativeEventDef {
        one_shot: true,
        condition,
        decision_prompt: None,
        effects: Vec::new(),
    }
}

/// Builds a decision with the options `accept`, which has the given effects, and `decline`, which
/// has none.
pub fn accept_or_decline(
    power: &str,
    prompt: &str,
    default_option: &str,
    accept_effects: Vec<EventEffect>,
    decline_label: &str,
) -> DecisionSpec {
    let option = |label: &str, effects| DecisionOptionDef {
        label_key: label.to_owned(),
        effects,
    };
    DecisionSpec {
        target_major_power: slug(power),
        prompt_key: prompt.to_owned(),
        default_option_id: slug(default_option),
        options: [
            (slug("accept"), option("Accept the offer.", accept_effects)),
            (slug("decline"), option(decline_label, Vec::new())),
        ]
        .into(),
    }
}

/// Returns the first decision of the pack, with the identifier of its event.
pub fn first_decision(pack: &mut LoadedPack) -> (EventId, &mut DecisionSpec) {
    let mut events = pack.bundle.events.events.iter_mut();
    events
        .find_map(|(event, definition)| Some((event.clone(), definition.decision_prompt.as_mut()?)))
        .expect("the pack has a decision")
}
