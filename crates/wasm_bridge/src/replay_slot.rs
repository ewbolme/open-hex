//! The replay slot: one finished match that can be stepped through (design §2.2.10).

use match_protocol::{MatchSession, ReplaySession};
use sim_core::DigestHex;

use crate::BridgeCore;
use crate::BridgeError;
use crate::dto::error::BridgeErrorCode;
use crate::dto::replay::{ReplayMoveDto, ReplayStatusDto};
use crate::request_json::{parse_request, to_json};
use crate::save_file::split_save_file;

/// The cache budget of a replay, fixed by the design.
const REPLAY_CACHE_BYTES: u64 = 64 * 1024 * 1024;

/// An open replay with its view epoch.
#[derive(Debug)]
pub(crate) struct OpenReplay {
    /// The replay session of `match_protocol`.
    pub(crate) session: ReplaySession,
    /// The view epoch the replay took when it was opened (design §2.4.1).
    pub(crate) view_epoch: u32,
}

impl OpenReplay {
    /// Builds the `ReplayStatusDto` of the replay.
    fn status(&self) -> ReplayStatusDto {
        let session = &self.session;
        ReplayStatusDto {
            match_id: session.match_id().to_owned(),
            turn_seq: session.current_turn_seq(),
            latest_turn_seq: session.latest_turn_seq(),
            turn: session.turn(),
            active_side: session.active_side(),
            active_power: session.active_power().clone(),
            victor: session.victor(),
            state_hash: DigestHex(session.state_hash().0),
            view_epoch: self.view_epoch,
        }
    }
}

impl BridgeCore {
    /// Returns the open replay, or `REPLAY_NOT_OPEN`.
    pub(crate) fn open_replay(&self) -> Result<&OpenReplay, BridgeError> {
        let replay = self.replay.as_ref();
        replay.ok_or_else(|| BridgeError::new(BridgeErrorCode::ReplayNotOpen))
    }

    /// Opens the replay of the finished live match at turn 0 and returns the `ReplayStatusDto`.
    /// It replaces the open replay; the live match stays.
    ///
    /// # Errors
    ///
    /// `MATCH_NOT_OPEN`; `REPLAY_NOT_FINISHED` while the match has no victor;
    /// `MATCH_PROTOCOL_ERROR` when the won turn cannot be sealed or the replay cannot be built.
    pub fn open_replay_from_match(&mut self) -> Result<String, BridgeError> {
        let live_match = self.live_match_mut()?;
        if !live_match.has_ended() {
            return Err(BridgeError::new(BridgeErrorCode::ReplayNotFinished));
        }
        live_match.seal_if_won()?;
        let replay_session =
            ReplaySession::from_completed_session(&live_match.session, REPLAY_CACHE_BYTES)
                .map_err(|error| BridgeError::match_protocol(&error))?;
        self.put_replay(replay_session)
    }

    /// Opens the replay of a save file of a finished match and returns the `ReplayStatusDto`.
    /// The live match is not touched.
    ///
    /// # Errors
    ///
    /// `SCENARIO_NOT_LOADED`; `SAVE_TOO_LARGE`, `SAVE_FORMAT_INVALID`; `REPLAY_NOT_FINISHED`
    /// for a save whose header names no victor; `MATCH_PROTOCOL_ERROR` when `match_protocol`
    /// refuses the container.
    pub fn open_replay_from_save(&mut self, save: &[u8]) -> Result<String, BridgeError> {
        let static_scenario = self.scenario()?.static_scenario().clone();
        let container = split_save_file(save)?.container;
        let header = MatchSession::inspect_save_header(container)
            .map_err(|error| BridgeError::match_protocol(&error))?;
        // A save of an unfinished match holds both sides' secrets, so it is never replayed.
        if header.victor.is_none() {
            return Err(BridgeError::new(BridgeErrorCode::ReplayNotFinished));
        }
        let replay_session =
            ReplaySession::from_save_bytes(static_scenario, container, REPLAY_CACHE_BYTES)
                .map_err(|error| BridgeError::match_protocol(&error))?;
        self.put_replay(replay_session)
    }

    /// Puts a replay session into the slot under a new view epoch and returns its status.
    fn put_replay(&mut self, replay_session: ReplaySession) -> Result<String, BridgeError> {
        let view_epoch = self.next_view_epoch();
        self.replay = Some(OpenReplay {
            session: replay_session,
            view_epoch,
        });
        self.get_replay_status()
    }

    /// Moves the replay as a `ReplayMoveDto` says and returns the `ReplayStatusDto`.
    ///
    /// # Errors
    ///
    /// `INVALID_REQUEST` for a malformed request; `REPLAY_NOT_OPEN`; `MATCH_PROTOCOL_ERROR`
    /// with `REPLAY_TURN_OUT_OF_RANGE` for a turn the match does not have.
    pub fn move_replay(&mut self, request_json: &str) -> Result<String, BridgeError> {
        let replay_move: ReplayMoveDto = parse_request(request_json)?;
        let replay = self.replay.as_mut();
        let replay = replay.ok_or_else(|| BridgeError::new(BridgeErrorCode::ReplayNotOpen))?;
        let moved = match replay_move {
            ReplayMoveDto::ToTurn { turn_seq } => replay.session.jump_to_turn(turn_seq),
            ReplayMoveDto::StepForward {} => replay.session.step_forward(),
            ReplayMoveDto::StepBackward {} => replay.session.step_backward(),
        };
        moved.map_err(|error| BridgeError::match_protocol(&error))?;
        self.get_replay_status()
    }

    /// Returns the `ReplayStatusDto` of the open replay.
    ///
    /// # Errors
    ///
    /// `REPLAY_NOT_OPEN` when no replay is open.
    pub fn get_replay_status(&mut self) -> Result<String, BridgeError> {
        to_json(&self.open_replay()?.status())
    }

    /// Empties the replay slot.
    ///
    /// # Errors
    ///
    /// None; closing an empty slot succeeds.
    pub fn close_replay(&mut self) -> Result<(), BridgeError> {
        self.replay = None;
        Ok(())
    }
}
