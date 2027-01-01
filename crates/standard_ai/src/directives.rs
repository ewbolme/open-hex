//! Directive planner: posture and priority of every theatre, and the power's main effort.

mod main_effort;

use serde::{Deserialize, Serialize};
use sim_core::{CommandNodeId, HexCoord, RoleId};
use tactical_executor::OperationalPosture;

use crate::error::StandardAiError;
use crate::planner_input::PlannerInput;
use crate::situation::{PowerSituation, TheaterSituation};
use crate::standing_orders::{StandingOrderSummary, summarize_directives};

use self::main_effort::choose_main_effort;

pub(crate) use self::main_effort::MainEffort;

/// Priority of the theatre with the power's main effort.
const PRIORITY_MAIN_EFFORT: u8 = 1;
/// Priority of any other theatre with a hostile hex in reach.
const PRIORITY_IN_CONTACT: u8 = 2;
/// Priority of a theatre that advances without a hostile hex in reach.
const PRIORITY_ADVANCING: u8 = 3;
/// Priority of a theatre that holds while the power is at war.
const PRIORITY_HOLDING_AT_WAR: u8 = 4;
/// Priority of every theatre of a power not at war.
const PRIORITY_AT_PEACE: u8 = 5;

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
/// Returns [`StandardAiError`] when the power is not the view's active power, when the view does not
/// fit the scenario or when a calculation overflows.
pub fn plan_theater_directives(
    input: &PlannerInput<'_>,
) -> Result<TheaterDirectivePlan, StandardAiError> {
    plan_theater_directives_with(input, &PowerSituation::read(input)?)
}

/// Plans as [`plan_theater_directives`] does from a situation that was already read from `input`.
pub(crate) fn plan_theater_directives_with(
    input: &PlannerInput<'_>,
    situation: &PowerSituation<'_>,
) -> Result<TheaterDirectivePlan, StandardAiError> {
    let main_effort = choose_main_effort(input, situation)?;
    let main_node = main_effort.map(|effort| effort.theater.forces.command_node_id);
    let theater_directives: Vec<TheaterDirective> = situation
        .theaters
        .iter()
        .map(|theater| {
            let has_main_effort = main_node == Some(theater.forces.command_node_id);
            direct_theater(situation, theater, has_main_effort)
        })
        .collect();
    let standing_orders = summarize_directives(input, situation, &theater_directives, main_effort);
    Ok(TheaterDirectivePlan {
        theater_directives,
        national_focus: main_effort.map(|effort| situation.map.coord(effort.target.hex)),
        standing_orders,
    })
}

/// Writes the directive of one theatre.
fn direct_theater(
    situation: &PowerSituation<'_>,
    theater: &TheaterSituation<'_>,
    has_main_effort: bool,
) -> TheaterDirective {
    let bound_priority = theater.binding_order.map(|order| order.priority);
    TheaterDirective {
        theater_command_id: theater.forces.command_node_id.clone(),
        role_id: theater.forces.role_id.clone(),
        posture: theater.posture,
        priority: bound_priority
            .unwrap_or_else(|| computed_priority(situation, theater, has_main_effort)),
        main_effort: has_main_effort,
    }
}

/// Chooses the priority of a theatre that no High Command order binds; the first rule that matches
/// applies.
fn computed_priority(
    situation: &PowerSituation<'_>,
    theater: &TheaterSituation<'_>,
    has_main_effort: bool,
) -> u8 {
    if has_main_effort {
        PRIORITY_MAIN_EFFORT
    } else if theater.has_hostile_hex_in_reach() {
        PRIORITY_IN_CONTACT
    } else if theater.advances(theater.posture) {
        PRIORITY_ADVANCING
    } else if situation.war.is_at_war() {
        PRIORITY_HOLDING_AT_WAR
    } else {
        PRIORITY_AT_PEACE
    }
}
