//! Directive planner: posture and priority of every theatre, and the power's main effort.

use serde::{Deserialize, Serialize};
use sim_core::{CommandNodeId, HexCoord, RoleId};
use tactical_executor::OperationalPosture;

use crate::error::{StandardAiError, not_implemented};
use crate::planner_input::PlannerInput;
use crate::standing_orders::StandingOrderSummary;

/// What one theatre is told to do this turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TheaterDirective {
    /// Command node of the theatre.
    pub theater_command_id: CommandNodeId,
    /// Role of the theatre's commander. For a theatre with no bound commander, an identifier
    /// derived from the command node, which is not a role of the power.
    pub role_id: RoleId,
    /// Posture the theatre takes.
    pub posture: OperationalPosture,
    /// Priority from 1 (highest) to 5; several theatres may share one.
    pub priority: u8,
    /// Whether this theatre holds the power's main effort.
    pub main_effort: bool,
}

/// Directives of all theatres of one power for one turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TheaterDirectivePlan {
    /// One directive per theatre, in command-node order.
    pub theater_directives: Vec<TheaterDirective>,
    /// The power's main capture target, or `None` when it has no capture target.
    pub national_focus: Option<HexCoord>,
    /// Summary of these directives for the next turn.
    pub standing_orders: StandingOrderSummary,
}

/// Chooses posture, priority and main effort for every theatre of the power of `input`.
///
/// # Errors
///
/// Returns [`StandardAiError`] when the power is not the view's active power or a calculation
/// overflows. Until the planner is written it always returns an `EngineFault`.
pub fn plan_theater_directives(
    _input: &PlannerInput<'_>,
) -> Result<TheaterDirectivePlan, StandardAiError> {
    Err(not_implemented())
}
