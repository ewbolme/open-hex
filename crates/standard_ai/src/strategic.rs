//! Strategic planner: decision answers and the spending of the economy.

use serde::{Deserialize, Serialize};
use sim_core::TurnAction;

use crate::error::{StandardAiError, not_implemented};
use crate::planner_input::PlannerInput;

/// Actions proposed for the strategic part of a power turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrategicTurnPlan {
    /// At most 64 candidates in the order to apply them: decision answers first, then economy
    /// actions. The engine has not validated them.
    pub candidates: Vec<TurnAction>,
}

/// Proposes decision answers and economy actions for the power of `input`.
///
/// The caller validates each candidate against the engine and drops those it refuses.
///
/// # Errors
///
/// Returns [`StandardAiError`] when the power is not the view's active power or a calculation
/// overflows. Until the planner is written it always returns an `EngineFault`.
pub fn plan_strategic_turn(
    _input: &PlannerInput<'_>,
) -> Result<StrategicTurnPlan, StandardAiError> {
    Err(not_implemented())
}
