//! The match slot: one recorded live match with the sides played on this host.

use fog_of_war::TurnExecutionStage;
use match_protocol::{MatchProtocolError, MatchSession, ProtocolReplayStep};
use scenario_schema::SideId;
use sim_core::{DigestHex, SafeI64};
use tactical_executor::{EndTurnWireResult, MatchSeedHex};

use crate::BridgeError;
use crate::dto::live_match::{MatchStatusDto, VictoryPointsDto};
use crate::fallback_plans::TurnFallbackPlans;

/// A live match and what the bridge keeps beside its session.
#[derive(Debug)]
pub(crate) struct LiveMatch {
    /// The recorded match.
    pub(crate) session: MatchSession,
    /// The sides played on this host.
    local_sides: Vec<SideId>,
    /// The view epoch of the current state (design §2.4.1).
    view_epoch: u32,
    /// The fallback plans kept for the open power turn.
    pub(crate) fallback_plans: Option<TurnFallbackPlans>,
}

impl LiveMatch {
    /// Takes a session as the live match, with its local sides and a new view epoch.
    pub(crate) fn new(session: MatchSession, local_sides: Vec<SideId>, view_epoch: u32) -> Self {
        Self {
            session,
            local_sides,
            view_epoch,
            fallback_plans: None,
        }
    }

    /// Tells whether `side_id` is played on this host.
    pub(crate) fn is_local(&self, side_id: &SideId) -> bool {
        self.local_sides.contains(side_id)
    }

    /// Tells whether the side whose power is active is played on this host.
    pub(crate) fn active_side_is_local(&self) -> bool {
        self.is_local(self.session.active_side_id())
    }

    /// Tells whether the match has a victor.
    pub(crate) fn has_ended(&self) -> bool {
        self.session.victor().is_some()
    }

    /// Tells whether the match has ended and its last turn is closed.
    pub(crate) fn is_sealed(&self) -> bool {
        self.has_ended() && self.session.pending_steps().is_empty()
    }

    /// Returns the view epoch of the current state.
    pub(crate) const fn view_epoch(&self) -> u32 {
        self.view_epoch
    }

    /// Gives the match a new state: a new view epoch and no kept fallback plans.
    pub(crate) fn enter_new_state(&mut self, view_epoch: u32) {
        self.view_epoch = view_epoch;
        self.fallback_plans = None;
    }

    /// Returns the idempotency key of the turn being played (design §2.3.3).
    pub(crate) fn turn_key(&self) -> String {
        format!("turn-{}", self.session.current_turn_seq().saturating_add(1))
    }

    /// Ends the open turn with the bridge's key and forgets the turn's fallback plans; returns
    /// the result in its wire form, with the state hash after the turn.
    ///
    /// # Errors
    ///
    /// The refusal of `match_protocol`; the turn is then still open.
    pub(crate) fn end_turn(&mut self) -> Result<EndTurnWireResult, MatchProtocolError> {
        let turn_key = self.turn_key();
        let (result, _turn_bundle) = self.session.end_turn(turn_key)?;
        self.fallback_plans = None;
        Ok(EndTurnWireResult {
            completed_turn: result.completed_turn,
            completed_power: result.completed_power,
            completed_side_id: result.completed_side_id,
            transient_reveals_cleared: result.transient_reveals_cleared,
            turn_event_log: result.turn_event_log,
            combat_reports: result.combat_reports,
            next_turn: result.next_turn,
            next_active_side: result.next_active_side,
            next_active_power: result.next_active_power,
            state_hash: DigestHex(self.session.state_hash().0),
        })
    }

    /// Closes the open turn of a match that was won inside it; does nothing otherwise.
    ///
    /// # Errors
    ///
    /// `MATCH_PROTOCOL_ERROR` when `match_protocol` refuses the seal.
    pub(crate) fn seal_if_won(&mut self) -> Result<(), BridgeError> {
        if !self.has_ended() || self.is_sealed() {
            return Ok(());
        }
        let turn_key = self.turn_key();
        let sealed = self.session.seal_terminal_turn(turn_key);
        self.fallback_plans = None;
        sealed
            .map(|_turn_bundle| ())
            .map_err(|error| BridgeError::match_protocol(&error))
    }

    /// Counts the actions of the open turn that took effect, stage changes not counted.
    pub(crate) fn open_turn_action_count(&self) -> u32 {
        let pending_steps = self.session.pending_steps().iter();
        let action_count = pending_steps
            .filter(|step| matches!(step, ProtocolReplayStep::ApplyAction { .. }))
            .count();
        u32::try_from(action_count).unwrap_or(u32::MAX)
    }

    /// Counts the actions applied in the strategic stage that is open; 0 outside that stage.
    pub(crate) fn strategic_stage_action_count(&self) -> u32 {
        if self.session.stage() != TurnExecutionStage::Stage2Strategic {
            return 0;
        }
        // The strategic stage is the first of a turn, so every action so far belongs to it.
        self.open_turn_action_count()
    }

    /// Builds the `MatchStatusDto` of the match.
    pub(crate) fn status(&self) -> MatchStatusDto {
        let session = &self.session;
        let open_turn_steps = u32::try_from(session.pending_steps().len()).unwrap_or(u32::MAX);
        MatchStatusDto {
            match_id: session.match_id().to_owned(),
            match_seed: MatchSeedHex::from_u64(session.match_seed()),
            local_sides: self.local_sides.clone(),
            turn_seq: session.current_turn_seq(),
            turn: session.turn(),
            active_side_id: session.active_side_id().clone(),
            active_power: session.active_power().clone(),
            stage: session.stage(),
            open_turn_steps,
            sealed: self.is_sealed(),
            victor: session.victor(),
            victory_points: self.victory_points(),
            view_epoch: self.view_epoch,
        }
    }

    /// Reads the victory points; none during the strategic stage, when the engine gives none,
    /// and none when the engine refuses the read or a total does not fit the wire's safe integer
    /// (neither is reachable in a sound match).
    fn victory_points(&self) -> Option<VictoryPointsDto> {
        if self.session.stage() == TurnExecutionStage::Stage2Strategic {
            return None;
        }
        let (allies, axis) = self.session.victory_points().ok()?;
        Some(VictoryPointsDto {
            allies: SafeI64::new(allies).ok()?,
            axis: SafeI64::new(axis).ok()?,
        })
    }
}
