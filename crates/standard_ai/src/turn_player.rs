//! Turn player: plays the active power's turn through any simulation engine.
//!
//! To decide, it reads only the active side's own views, the scenario and the role topology, and it
//! changes the game only through validated actions.

mod engine_session;
mod theater_execution;
mod theater_planning;

use fog_of_war::{FowView, SimulationEngine};
use serde::{Deserialize, Serialize};
use sim_core::MajorPowerId;
use turn_engine::ReplayStep;

use self::engine_session::EngineSession;
use self::theater_execution::execute_theaters;
use self::theater_planning::{TheaterTurn, plan_theaters};
use crate::error::{StandardAiError, StandardAiErrorCode};
use crate::failure::failure;
use crate::planner_input::PlannerInput;
use crate::standing_orders::StandingOrderSummary;
use crate::strategic::plan_strategic_turn;

/// What the caller chooses for one power turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnOptions {
    /// Seed of the AI's random streams.
    pub match_seed: u64,
    /// High Command orders that may bind posture and priority, if the caller has any.
    pub prior_standing_orders: Option<StandingOrderSummary>,
}

/// What one power turn did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerTurnReport {
    /// Power whose turn was played.
    pub major_power_id: MajorPowerId,
    /// Round of the turn.
    pub turn: u32,
    /// Every stage change and action the call committed, in order; never `EndTurn`.
    ///
    /// Left out of the serialized report, because `ReplayStep` has no serialized form; a
    /// deserialized report has no steps.
    #[serde(skip)]
    pub steps: Vec<ReplayStep>,
    /// Standing orders of the turn.
    pub standing_orders: StandingOrderSummary,
    /// Candidates the engine refused.
    pub dropped_candidates: u32,
    /// Objectives the executor degraded, over all theatres.
    pub degraded_objectives: u32,
    /// Executor calls made.
    pub theaters_executed: u32,
    /// Units beyond the executor's caps, which got no order, over all theatres.
    pub units_without_orders: u32,
    /// Whether the game ended during the call.
    pub match_ended: bool,
    /// Whether the power was at war with a hostile hex in reach of at least one theatre.
    pub land_contact: bool,
}

/// Plays the active power's turn on `engine` from any stage; the caller then calls `end_turn`.
///
/// # Errors
///
/// Returns [`StandardAiError`] when the game already has a victor, or when a planner, the engine or
/// the executor fails. Actions applied before the failure stay applied and are listed in
/// [`StandardAiError::steps_applied`]. When [`StandardAiError::stage_on_return`] is `None`, the
/// session may be unusable and the message says so.
pub fn play_power_turn<E: SimulationEngine>(
    engine: &mut E,
    options: &TurnOptions,
) -> Result<PowerTurnReport, StandardAiError> {
    let mut session = EngineSession::new(engine);
    play_stages(&mut session, options).map_err(|error| session.abandon(error))
}

/// Plays the strategic stage and then every theatre, in the order of design §2.2.4.
fn play_stages<E: SimulationEngine>(
    session: &mut EngineSession<'_, E>,
    options: &TurnOptions,
) -> Result<PowerTurnReport, StandardAiError> {
    if session.engine().victor().is_some() {
        return Err(failure(
            StandardAiErrorCode::MatchEnded,
            "the game already has a victor, so no turn can be played",
        ));
    }
    let major_power_id = session.engine().active_power().clone();
    let turn = session.engine().turn();

    session.enter_strategic_stage()?;
    apply_strategic_candidates(session, options)?;
    session.leave_strategic_stage()?;

    // All orders are planned before the first one is carried out, so that every theatre plan reads
    // the same view and no copy of that view is needed.
    let theater_turn = plan_theater_turn(session, options)?;
    let execution = execute_theaters(
        session,
        &major_power_id,
        options.match_seed,
        theater_turn.planned_theaters,
    )?;

    let outcome = session.finish();
    Ok(PowerTurnReport {
        major_power_id,
        turn,
        steps: outcome.steps,
        standing_orders: theater_turn.standing_orders,
        dropped_candidates: outcome.refused_actions,
        degraded_objectives: execution.degraded_objectives,
        theaters_executed: execution.theaters_executed,
        units_without_orders: theater_turn.units_without_orders,
        match_ended: outcome.match_ended,
        land_contact: theater_turn.land_contact,
    })
}

/// Plans the strategic turn on the view of the current stage and applies what the engine accepts.
fn apply_strategic_candidates<E: SimulationEngine>(
    session: &mut EngineSession<'_, E>,
    options: &TurnOptions,
) -> Result<(), StandardAiError> {
    let view = session.decision_view()?;
    let plan = plan_strategic_turn(&planner_input(session.engine(), view, options))?;
    session.apply_valid_actions(&plan.candidates)
}

/// Plans all theatres on the view as the strategic candidates left it. After a victory only the
/// directives are planned, because no theatre acts any more.
fn plan_theater_turn<E: SimulationEngine>(
    session: &EngineSession<'_, E>,
    options: &TurnOptions,
) -> Result<TheaterTurn, StandardAiError> {
    let view = session.live_view()?;
    let input = planner_input(session.engine(), view, options);
    plan_theaters(&input, session.match_ended())
}

/// Gathers what a planner may read about the active power of `engine`.
fn planner_input<'a, E: SimulationEngine>(
    engine: &'a E,
    view: &'a FowView,
    options: &'a TurnOptions,
) -> PlannerInput<'a> {
    PlannerInput {
        view,
        scenario: engine.static_scenario(),
        role_topology: engine.role_topology(),
        major_power_id: engine.active_power(),
        match_seed: options.match_seed,
        prior_standing_orders: options.prior_standing_orders.as_ref(),
    }
}
