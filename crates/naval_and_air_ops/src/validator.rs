//! Fog-of-War-safe validation of naval and air actions.

use fog_of_war::{DomainActionValidator, ValidationError, ValidationErrorCode, ValidationView};
use sim_core::{StaticScenario, TurnAction};

use crate::facts_view::ViewFacts;
use crate::rules::check_action;

/// Validates the ten `NavalAirAction` variants; mount it with
/// `CompositeActionValidator::with_naval_air`.
///
/// It reads only the active side's view and the static scenario, so two worlds that look the
/// same to that side get the same verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NavalAirActionValidator;

impl DomainActionValidator for NavalAirActionValidator {
    /// Checks `action` in the order of design section 2.3.2.
    ///
    /// # Errors
    ///
    /// Returns `DomainNotSupported` for an action of another domain, and otherwise the code of
    /// the first rule the action breaks.
    fn validate(
        &self,
        view: &ValidationView<'_>,
        scenario: &StaticScenario,
        action: &TurnAction,
    ) -> Result<(), ValidationError> {
        let TurnAction::NavalAir {
            action: naval_air_action,
        } = action
        else {
            return Err(ValidationError::new(
                ValidationErrorCode::DomainNotSupported,
                "the naval and air validator handles only naval and air actions",
            ));
        };
        check_action(&ViewFacts::new(view, scenario), naval_air_action)
            .map_err(|breach| ValidationError::new(breach.code, breach.message))
    }
}
