//! Fog-of-War-safe validation of naval and air actions.

use fog_of_war::{DomainActionValidator, ValidationError, ValidationView};
use sim_core::{StaticScenario, TurnAction};

/// Validates the ten `NavalAirAction` variants; mount it with
/// `CompositeActionValidator::with_naval_air`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NavalAirActionValidator;

impl DomainActionValidator for NavalAirActionValidator {
    #[expect(clippy::todo, reason = "red-phase stub")]
    fn validate(
        &self,
        _view: &ValidationView<'_>,
        _scenario: &StaticScenario,
        _action: &TurnAction,
    ) -> Result<(), ValidationError> {
        todo!("red-phase stub: NavalAirActionValidator")
    }
}
