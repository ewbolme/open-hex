//! A whole power turn of the Standard AI, which always leaves the match without a turn that
//! still takes orders (design §2.5.1).

use fog_of_war::{EndTurnResult, TurnExecutionStage};
use scenario_schema::{MajorPowerId, SideId};
use sim_core::DigestHex;
use standard_ai::{
    PowerTurnReport, StandardAiError, StandardAiErrorCode, StandingOrderSummary, TurnOptions,
    play_power_turn,
};
use tactical_executor::EndTurnWireResult;
use turn_engine::ReplayStep;

use crate::BridgeCore;
use crate::BridgeError;
use crate::dto::error::BridgeErrorCode;
use crate::dto::standard_ai::{AiErrorDto, StandardAiTurnDto, StandardAiTurnRequestDto};
use crate::match_slot::LiveMatch;
use crate::request_json::{parse_request, to_json};

/// Whose turn a call plays, read before the AI changes anything.
#[derive(Debug, Clone)]
struct PlayedTurn {
    /// Side of the power that plays.
    side_id: SideId,
    /// Power that plays.
    major_power_id: MajorPowerId,
    /// Round of the turn.
    turn: u32,
    /// Number of the turn.
    turn_seq: u32,
    /// Whether the request's prior standing orders reached the AI.
    prior_standing_orders_used: bool,
}

impl BridgeCore {
    /// Plays the active power's turn with the Standard AI from a `StandardAiTurnRequestDto`,
    /// closes the turn and returns the `StandardAiTurnDto`.
    ///
    /// # Errors
    ///
    /// `INVALID_REQUEST` for a malformed request; `MATCH_NOT_OPEN`; `MATCH_ENDED` on a match
    /// that already has a victor; `SIDE_NOT_LOCAL`; `STANDARD_AI_ERROR` when the AI failed and
    /// the turn could not be closed; `MATCH_PROTOCOL_ERROR` when a finished turn could not be
    /// ended. The last two carry `turn_discarded` or `match_closed`.
    pub fn play_standard_ai_turn(&mut self, request_json: &str) -> Result<String, BridgeError> {
        let request: StandardAiTurnRequestDto = parse_request(request_json)?;
        let live_match = self.live_match_mut()?;
        if !live_match.active_side_is_local() {
            return Err(BridgeError::new(BridgeErrorCode::SideNotLocal));
        }
        if live_match.has_ended() {
            return Err(BridgeError::new(BridgeErrorCode::MatchEnded));
        }
        let prior_standing_orders = request
            .prior_standing_orders
            .map(StandingOrderSummary::from);
        let played_turn = PlayedTurn::read(live_match, prior_standing_orders.is_some());
        let options = TurnOptions {
            match_seed: live_match.session.match_seed(),
            prior_standing_orders,
        };
        live_match.fallback_plans = None;
        let played = play_power_turn(&mut live_match.session.recording_engine_mut(), &options);
        let turn_report = match played {
            Ok(report) => close_finished_turn(live_match, played_turn, &report),
            Err(ai_error) => close_failed_turn(live_match, played_turn, &ai_error),
        };
        match turn_report {
            Ok(mut turn_report) => {
                turn_report.status = self.live_match()?.status();
                to_json(&turn_report)
            }
            Err(error) => Err(self.abandon_open_turn(error)),
        }
    }

    /// Makes sure that no half-played turn takes orders after a failed close: restores the
    /// clean boundary of a session that an engine fault broke, and closes the match otherwise.
    fn abandon_open_turn(&mut self, error: BridgeError) -> BridgeError {
        let recovery = self.recover_if_poisoned();
        if recovery.left_the_match_sound() {
            self.live_match = None;
            return error.match_closed();
        }
        recovery.mark(error)
    }
}

impl PlayedTurn {
    /// Reads whose turn is about to be played.
    fn read(live_match: &LiveMatch, prior_standing_orders_used: bool) -> Self {
        let session = &live_match.session;
        Self {
            side_id: session.active_side_id().clone(),
            major_power_id: session.active_power().clone(),
            turn: session.turn(),
            turn_seq: session.current_turn_seq().saturating_add(1),
            prior_standing_orders_used,
        }
    }

    /// Starts the report of the turn; the caller fills what the AI and the close gave.
    fn report(self, live_match: &LiveMatch, steps: &[ReplayStep]) -> StandardAiTurnDto {
        let is_action = |step: &&ReplayStep| matches!(step, ReplayStep::Action(_));
        StandardAiTurnDto {
            side_id: self.side_id,
            major_power_id: self.major_power_id,
            turn: self.turn,
            turn_seq: self.turn_seq,
            actions_applied: u32::try_from(steps.iter().filter(is_action).count())
                .unwrap_or(u32::MAX),
            dropped_candidates: None,
            degraded_objectives: None,
            theaters_executed: None,
            units_without_orders: None,
            land_contact: None,
            standing_orders: None,
            end_turn: None,
            ai_error: None,
            prior_standing_orders_used: self.prior_standing_orders_used,
            status: live_match.status(),
        }
    }
}

/// Closes a turn that the AI finished: seals it when it won the match, ends it otherwise.
///
/// # Errors
///
/// `MATCH_PROTOCOL_ERROR` when the turn cannot be ended.
fn close_finished_turn(
    live_match: &mut LiveMatch,
    played_turn: PlayedTurn,
    report: &PowerTurnReport,
) -> Result<StandardAiTurnDto, BridgeError> {
    let end_turn = close_turn(live_match)?;
    Ok(StandardAiTurnDto {
        dropped_candidates: Some(report.dropped_candidates),
        degraded_objectives: Some(report.degraded_objectives),
        theaters_executed: Some(report.theaters_executed),
        units_without_orders: Some(report.units_without_orders),
        land_contact: Some(report.land_contact),
        standing_orders: Some(report.standing_orders.clone().into()),
        end_turn,
        ..played_turn.report(live_match, &report.steps)
    })
}

/// Closes a turn in which the AI failed: the applied steps stay, the strategic stage is left
/// and the turn is ended once, so that the AI is not called again in it.
///
/// # Errors
///
/// `MATCH_ENDED` when the AI refused an ended match; `STANDARD_AI_ERROR` with the AI's code
/// when the turn cannot be closed.
fn close_failed_turn(
    live_match: &mut LiveMatch,
    played_turn: PlayedTurn,
    ai_error: &StandardAiError,
) -> Result<StandardAiTurnDto, BridgeError> {
    if ai_error.code == StandardAiErrorCode::MatchEnded {
        return Err(BridgeError::new(BridgeErrorCode::MatchEnded));
    }
    let cannot_close = || BridgeError::standard_ai(ai_error.code);
    let session = &mut live_match.session;
    if session.is_poisoned() {
        return Err(cannot_close());
    }
    if session.stage() == TurnExecutionStage::Stage2Strategic && session.finish_stage2().is_err() {
        return Err(cannot_close());
    }
    let end_turn = close_turn(live_match).map_err(|_| cannot_close())?;
    Ok(StandardAiTurnDto {
        end_turn,
        ai_error: Some(AiErrorDto::from(ai_error)),
        ..played_turn.report(live_match, &ai_error.steps_applied)
    })
}

/// Seals the open turn of a won match, or ends the open turn with the bridge's key. A seal
/// that fails leaves the match "ended, not sealed" (design §2.3.2) and is no error here.
///
/// # Errors
///
/// `MATCH_PROTOCOL_ERROR` when the turn cannot be ended.
fn close_turn(live_match: &mut LiveMatch) -> Result<Option<EndTurnWireResult>, BridgeError> {
    if live_match.has_ended() {
        let _seal_result = live_match.seal_if_won();
        return Ok(None);
    }
    let turn_key = live_match.turn_key();
    let ended = live_match.session.end_turn(turn_key);
    let (result, _turn_bundle) = ended.map_err(|error| BridgeError::match_protocol(&error))?;
    live_match.fallback_plans = None;
    Ok(Some(end_turn_wire_result(live_match, result)))
}

/// Gives the result of an ended turn its wire form, with the state hash after it.
pub(crate) fn end_turn_wire_result(
    live_match: &LiveMatch,
    result: EndTurnResult,
) -> EndTurnWireResult {
    EndTurnWireResult {
        completed_turn: result.completed_turn,
        completed_power: result.completed_power,
        completed_side_id: result.completed_side_id,
        transient_reveals_cleared: result.transient_reveals_cleared,
        turn_event_log: result.turn_event_log,
        combat_reports: result.combat_reports,
        next_turn: result.next_turn,
        next_active_side: result.next_active_side,
        next_active_power: result.next_active_power,
        state_hash: DigestHex(live_match.session.state_hash().0),
    }
}
