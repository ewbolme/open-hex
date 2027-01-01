//! Theatre planner: the ground, air and naval orders of one theatre.

use serde::{Deserialize, Serialize};
use sim_core::{HexCoord, TurnAction};
use tactical_executor::TheaterPlanBundle;

use crate::directives::TheaterDirective;
use crate::error::{StandardAiError, not_implemented};
use crate::planner_input::PlannerInput;

/// Orders of one theatre for one turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TheaterOrders {
    /// Plan for the tactical executor, or `None` when the executor's hold fallback covers the
    /// theatre.
    pub plan: Option<TheaterPlanBundle>,
    /// One entrench action per garrison. The caller validates and applies them before it executes
    /// `plan`.
    pub garrison_actions: Vec<TurnAction>,
}

/// Plans the theatre that `directive` names, following the posture it gives.
///
/// `national_focus` is [`crate::TheaterDirectivePlan::national_focus`], or `None` when the caller
/// holds none. Only the air orders of a theatre without ground units use it.
///
/// # Errors
///
/// Returns [`StandardAiError`] when the power is not the view's active power, `directive` names no
/// theatre of the power or a calculation overflows. Until the planner is written it always returns
/// an `EngineFault`.
pub fn plan_theater(
    _input: &PlannerInput<'_>,
    _directive: &TheaterDirective,
    _national_focus: Option<HexCoord>,
) -> Result<TheaterOrders, StandardAiError> {
    Err(not_implemented())
}
