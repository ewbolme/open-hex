//! Applying steps to a match and counting the ones that took effect.

use match_protocol::MatchSession;
use sim_core::TurnAction;

/// Validates and applies one action as a step of the match; tells whether it took effect.
pub(crate) fn apply_if_valid(session: &mut MatchSession, action: &TurnAction) -> bool {
    session.validate_action(action).is_ok() && session.apply_action(action).is_ok()
}

/// Counts the steps that took effect and those that did not.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EffectTally {
    /// Steps that took effect.
    pub(crate) took_effect: u32,
    /// Steps that were refused or changed nothing.
    pub(crate) without_effect: u32,
}

impl EffectTally {
    /// Counts one step.
    pub(crate) fn count(&mut self, step_took_effect: bool) {
        let counter = if step_took_effect {
            &mut self.took_effect
        } else {
            &mut self.without_effect
        };
        *counter = counter.saturating_add(1);
    }
}
