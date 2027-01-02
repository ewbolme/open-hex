//! The planners of the Standard AI that the orchestrator's fallback policy calls when a
//! language model fails (design §2.5.2).

use std::collections::BTreeMap;

use fog_of_war::{FowError, FowErrorCode, TurnExecutionStage};
use match_protocol::MatchSession;
use scenario_schema::{CommandNodeId, MajorPowerId, SideId};
use sim_core::{RoleCommandNodeKind, StaticScenario, TurnAction};
use standard_ai::{
    PlannerInput, StandardAiError, StandingOrderSummary, TheaterOrders, plan_strategic_turn,
    plan_theater, plan_theater_directives,
};

use crate::BridgeCore;
use crate::BridgeError;
use crate::dto::error::{BridgeErrorCode, StandardAiCode};
use crate::dto::standard_ai::{
    AiErrorDto, StrategicFallbackDto, StrategicFallbackRequestDto, TheaterFallbackDto,
    TheaterFallbackRequestDto,
};
use crate::fallback_plans::TurnFallbackPlans;
use crate::match_slot::LiveMatch;
use crate::request_json::{parse_request, to_json};

/// The turn a planner request names.
struct RequestedTurn<'request> {
    /// Side of the request.
    side_id: &'request SideId,
    /// Power of the request.
    major_power_id: &'request MajorPowerId,
    /// Round of the request.
    turn: u32,
}

impl BridgeCore {
    /// Plans the strategic fallback of the active power from a `StrategicFallbackRequestDto`
    /// and returns the `StrategicFallbackDto`. It changes nothing in the match.
    ///
    /// # Errors
    ///
    /// `INVALID_REQUEST` for a malformed request; `MATCH_NOT_OPEN`; `SIDE_NOT_LOCAL`;
    /// `MATCH_ENDED`; `NOT_ACTIVE_TURN` when side, power or round is not the active one;
    /// `FOW_ERROR` when the view is refused. A planner that fails is a result, not an error.
    pub fn plan_strategic_fallback(&mut self, request_json: &str) -> Result<String, BridgeError> {
        let request: StrategicFallbackRequestDto = parse_request(request_json)?;
        let live_match = self.live_match()?;
        let static_scenario = self.scenario()?.static_scenario();
        check_requested_turn(
            live_match,
            &RequestedTurn {
                side_id: &request.side_id,
                major_power_id: &request.major_power_id,
                turn: request.turn,
            },
        )?;
        let session = &live_match.session;
        let in_strategic_stage = session.stage() == TurnExecutionStage::Stage2Strategic;
        let view = if in_strategic_stage {
            // This view shows what the orders already applied in the stage have spent.
            let validation_view = session.stage2_validation_view().map_err(refused_view)?;
            validation_view.as_fow_view()
        } else {
            session.active_fow_view().map_err(refused_view)?
        };
        let prior_standing_orders = request
            .prior_standing_orders
            .map(StandingOrderSummary::from);
        let input = PlannerInput {
            view,
            prior_standing_orders: prior_standing_orders.as_ref(),
            ..planner_input(session, static_scenario, view)
        };
        to_json(&strategic_fallback(&input, in_strategic_stage))
    }

    /// Plans the fallback of one theater of the active power from a
    /// `TheaterFallbackRequestDto`, applies the theater's garrison actions as recorded steps
    /// and returns the `TheaterFallbackDto`. A repeated call for the same theater in the same
    /// power turn returns the kept result and applies nothing.
    ///
    /// # Errors
    ///
    /// `INVALID_REQUEST` for a malformed request or a command that is no theater of the active
    /// power; `MATCH_NOT_OPEN`; `SIDE_NOT_LOCAL`; `MATCH_ENDED`; `NOT_ACTIVE_TURN`; `FOW_ERROR`
    /// with `STAGE_VIOLATION` during the strategic stage; `ENGINE_ERROR` with `turn_discarded`
    /// or `match_closed` when a garrison action broke the engine.
    pub fn plan_theater_fallback(&mut self, request_json: &str) -> Result<String, BridgeError> {
        let request: TheaterFallbackRequestDto = parse_request(request_json)?;
        self.live_match()?;
        let static_scenario = self.scenario()?.static_scenario().clone();
        let live_match = self.live_match_mut()?;
        check_requested_turn(
            live_match,
            &RequestedTurn {
                side_id: &request.side_id,
                major_power_id: &request.major_power_id,
                turn: request.turn,
            },
        )?;
        let theater_command_id = request.theater_command_id;
        if !is_theater_of_the_active_power(&live_match.session, &theater_command_id) {
            return Err(BridgeError::invalid_request(
                "theater_command_id is not a theater of the active power",
            ));
        }
        if live_match.session.stage() == TurnExecutionStage::Stage2Strategic {
            return Err(BridgeError::fow_code(FowErrorCode::StageViolation));
        }
        let prior_standing_orders = request
            .prior_standing_orders
            .map(StandingOrderSummary::from);
        keep_turn_plans(live_match, &static_scenario, prior_standing_orders)?;
        let theater_fallback = kept_or_planned(live_match, &static_scenario, &theater_command_id);
        let recovery = self.recover_if_poisoned();
        if !recovery.left_the_match_sound() {
            return Err(recovery.mark(BridgeError::engine(None)));
        }
        to_json(&theater_fallback)
    }
}

/// Turns a refused view into the bridge's error.
fn refused_view(error: FowError) -> BridgeError {
    BridgeError::fow(&error)
}

/// Checks that a planner request is for a local side of a running match and names the turn
/// that is being played.
fn check_requested_turn(
    live_match: &LiveMatch,
    requested: &RequestedTurn<'_>,
) -> Result<(), BridgeError> {
    if !live_match.is_local(requested.side_id) {
        return Err(BridgeError::new(BridgeErrorCode::SideNotLocal));
    }
    if live_match.has_ended() {
        return Err(BridgeError::new(BridgeErrorCode::MatchEnded));
    }
    let session = &live_match.session;
    if session.active_side_id() != requested.side_id
        || session.active_power() != requested.major_power_id
        || session.turn() != requested.turn
    {
        return Err(BridgeError::new(BridgeErrorCode::NotActiveTurn));
    }
    Ok(())
}

/// Builds the input of a planner for the active power on `view`, without prior standing orders.
fn planner_input<'input>(
    session: &'input MatchSession,
    static_scenario: &'input StaticScenario,
    view: &'input fog_of_war::FowView,
) -> PlannerInput<'input> {
    PlannerInput {
        view,
        scenario: static_scenario,
        role_topology: session.role_topology(),
        major_power_id: session.active_power(),
        match_seed: session.match_seed(),
        prior_standing_orders: None,
    }
}

/// Runs the strategic planner, during the strategic stage only, and the directive planner.
fn strategic_fallback(input: &PlannerInput<'_>, in_strategic_stage: bool) -> StrategicFallbackDto {
    let mut fallback = StrategicFallbackDto {
        actions: Vec::new(),
        standing_orders: None,
        planner_error: None,
        prior_standing_orders_used: input.prior_standing_orders.is_some(),
    };
    if in_strategic_stage {
        match plan_strategic_turn(input) {
            Ok(strategic_plan) => fallback.actions = strategic_plan.candidates,
            Err(error) => fallback.planner_error = Some(AiErrorDto::from(&error)),
        }
    }
    match plan_theater_directives(input) {
        Ok(directive_plan) => {
            fallback.standing_orders = Some(directive_plan.standing_orders.into());
        }
        Err(error) => {
            fallback
                .planner_error
                .get_or_insert_with(|| AiErrorDto::from(&error));
        }
    }
    fallback
}

/// Tells whether `command_node_id` is a theater command of the active power.
fn is_theater_of_the_active_power(session: &MatchSession, command_node_id: &CommandNodeId) -> bool {
    let power_topologies = &session.role_topology().major_powers;
    let command_node = power_topologies
        .get(session.active_power())
        .and_then(|power_topology| power_topology.command_tree.get(command_node_id));
    command_node.is_some_and(|node| node.kind == RoleCommandNodeKind::TheaterBranchCommand)
}

/// Makes the directive plan of the power turn on the current view, unless the turn has one.
fn keep_turn_plans(
    live_match: &mut LiveMatch,
    static_scenario: &StaticScenario,
    prior_standing_orders: Option<StandingOrderSummary>,
) -> Result<(), BridgeError> {
    if live_match.fallback_plans.is_some() {
        return Ok(());
    }
    let session = &live_match.session;
    let view = session.active_fow_view().map_err(refused_view)?.clone();
    let input = PlannerInput {
        prior_standing_orders: prior_standing_orders.as_ref(),
        ..planner_input(session, static_scenario, &view)
    };
    let directive_plan = plan_theater_directives(&input).map_err(|error| AiErrorDto::from(&error));
    live_match.fallback_plans = Some(TurnFallbackPlans {
        view,
        prior_standing_orders,
        directive_plan,
        theater_results: BTreeMap::new(),
    });
    Ok(())
}

/// Returns the kept result of a theater, or plans the theater, applies its garrison actions
/// and keeps the result.
fn kept_or_planned(
    live_match: &mut LiveMatch,
    static_scenario: &StaticScenario,
    theater_command_id: &CommandNodeId,
) -> TheaterFallbackDto {
    let kept_results = live_match.fallback_plans.as_ref();
    let kept_result = kept_results.and_then(|kept| kept.theater_results.get(theater_command_id));
    if let Some(kept_result) = kept_result {
        return kept_result.clone();
    }
    let planned = plan_kept_theater(live_match, static_scenario, theater_command_id);
    let prior_standing_orders_used = live_match
        .fallback_plans
        .as_ref()
        .is_some_and(|kept| kept.prior_standing_orders.is_some());
    let mut theater_fallback = TheaterFallbackDto {
        plan: None,
        garrison_actions_applied: 0,
        garrison_actions_refused: 0,
        planner_error: None,
        // No garrison action of this release can end a match (design §2.5.2).
        match_ended: false,
        prior_standing_orders_used,
    };
    match planned {
        Ok(theater_orders) => {
            let session = &mut live_match.session;
            let (applied, refused) =
                apply_garrison_actions(session, &theater_orders.garrison_actions);
            theater_fallback.plan = theater_orders.plan;
            theater_fallback.garrison_actions_applied = applied;
            theater_fallback.garrison_actions_refused = refused;
        }
        Err(planner_error) => theater_fallback.planner_error = Some(planner_error),
    }
    if let Some(kept) = live_match.fallback_plans.as_mut() {
        let kept_result = theater_fallback.clone();
        kept.theater_results
            .insert(theater_command_id.clone(), kept_result);
    }
    theater_fallback
}

/// Plans one theater from the turn's kept directive plan, on the view that plan was made on.
fn plan_kept_theater(
    live_match: &LiveMatch,
    static_scenario: &StaticScenario,
    theater_command_id: &CommandNodeId,
) -> Result<TheaterOrders, AiErrorDto> {
    let no_directive = || AiErrorDto {
        code: StandardAiCode::UnknownTheater,
        message: "the directive plan of the turn has no directive for the theater".to_owned(),
    };
    let turn_plans = live_match
        .fallback_plans
        .as_ref()
        .ok_or_else(no_directive)?;
    let directive_plan = turn_plans.directive_plan.as_ref().map_err(Clone::clone)?;
    let mut theater_directives = directive_plan.theater_directives.iter();
    let directive = theater_directives
        .find(|directive| &directive.theater_command_id == theater_command_id)
        .ok_or_else(no_directive)?;
    let input = PlannerInput {
        prior_standing_orders: turn_plans.prior_standing_orders.as_ref(),
        ..planner_input(&live_match.session, static_scenario, &turn_plans.view)
    };
    plan_theater(&input, directive, directive_plan.national_focus)
        .map_err(|error: StandardAiError| AiErrorDto::from(&error))
}

/// Validates and applies garrison actions as steps of the match; returns how many took effect
/// and how many were refused.
fn apply_garrison_actions(
    session: &mut MatchSession,
    garrison_actions: &[TurnAction],
) -> (u32, u32) {
    let mut applied_count: u32 = 0;
    let mut refused_count: u32 = 0;
    for garrison_action in garrison_actions {
        let took_effect = session.validate_action(garrison_action).is_ok()
            && session.apply_action(garrison_action).is_ok();
        let count = if took_effect {
            &mut applied_count
        } else {
            &mut refused_count
        };
        *count = count.saturating_add(1);
    }
    (applied_count, refused_count)
}
