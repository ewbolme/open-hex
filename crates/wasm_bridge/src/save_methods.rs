//! Saving, inspecting and loading a match (design §2.2.8, §2.6).

use match_protocol::{MatchSession, ProtocolReplayStep, StaffDispatchRecord};
use scenario_schema::SideId;
use sim_core::DigestHex;
use tactical_executor::MatchSeedHex;

use crate::BridgeCore;
use crate::BridgeError;
use crate::dto::error::BridgeErrorCode;
use crate::dto::live_match::{LoadMatchReportDto, LoadMatchRequestDto, SaveSummaryDto};
use crate::match_methods::is_default_match_id;
use crate::match_slot::LiveMatch;
use crate::request_json::{parse_request, to_json};
use crate::save_file::{
    DraftSection, SaveFileParts, TurnDraft, check_save_file_size, join_save_file, split_save_file,
};

/// What replaying the draft of a save did to the session being loaded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct DraftReplay {
    /// Steps that took effect again.
    steps_applied: u32,
    /// Steps that no longer applied.
    steps_dropped: u32,
    /// Dispatches that `match_protocol` refused.
    records_dropped: u32,
    /// Whether the file held a draft that was left out on request.
    discarded: bool,
    /// Whether the state after the replay has the saved hash.
    state_hash_matches: bool,
}

impl BridgeCore {
    /// Returns a save file of the live match: the container of `match_protocol` at a clean
    /// boundary, and the container of the last boundary behind the open turn's draft otherwise.
    ///
    /// # Errors
    ///
    /// `MATCH_NOT_OPEN`; `MATCH_PROTOCOL_ERROR` when the won turn cannot be sealed or the
    /// container cannot be written; `SAVE_TOO_LARGE` when the file would be over the limit.
    pub fn save_match(&mut self) -> Result<Vec<u8>, BridgeError> {
        self.live_match()?;
        let playable_sides = self.scenario()?.playable_sides();
        let live_match = self.live_match_mut()?;
        live_match.seal_if_won()?;
        let session = &live_match.session;
        let refused = |error| BridgeError::match_protocol(&error);
        let turn_draft = open_turn_draft(session, &playable_sides);
        // A turn is open as soon as it has a step or a dispatch of its own.
        let save_file = if turn_draft.steps.is_empty() && turn_draft.staff_dispatches.is_empty() {
            session.to_save_bytes().map_err(refused)?
        } else {
            let container = session.last_clean_turn_save_bytes().map_err(refused)?;
            join_save_file(&turn_draft, &container)?
        };
        check_save_file_size(save_file.len())?;
        Ok(save_file)
    }

    /// Reads the headers of a save file of either form and returns the `SaveSummaryDto`. It
    /// needs no scenario and changes nothing.
    ///
    /// # Errors
    ///
    /// `SAVE_TOO_LARGE`, `SAVE_FORMAT_INVALID`; `MATCH_PROTOCOL_ERROR` when `match_protocol`
    /// refuses the container's header.
    pub fn inspect_save(&mut self, save: &[u8]) -> Result<String, BridgeError> {
        let SaveFileParts { draft, container } = split_save_file(save)?;
        let header = MatchSession::inspect_save_header(container)
            .map_err(|error| BridgeError::match_protocol(&error))?;
        let match_seed = u64::from_str_radix(&header.match_seed, 16)
            .map_err(|_| BridgeError::new(BridgeErrorCode::SaveFormatInvalid))?;
        to_json(&SaveSummaryDto {
            has_draft: draft != DraftSection::Absent,
            protocol_version: header.protocol_version,
            ruleset_version: header.ruleset_version,
            scenario_bundle_hash: DigestHex(header.scenario_bundle_hash.0),
            match_id: header.match_id,
            match_seed: MatchSeedHex::from_u64(match_seed),
            turn_seq: header.turn_seq,
            victor: header.victor,
        })
    }

    /// Loads a save file as the live match, replays its draft and returns the
    /// `LoadMatchReportDto`. The open match is replaced only when every step has succeeded.
    ///
    /// # Errors
    ///
    /// `INVALID_REQUEST` for a malformed request, for local sides that break the rule of a
    /// start request, and for a save with a match identifier of the default form when not
    /// every playable side is local; `SCENARIO_NOT_LOADED`; `SAVE_TOO_LARGE`;
    /// `SAVE_FORMAT_INVALID` for a file of neither form, a draft that is damaged or belongs to
    /// another boundary, and a draft that breaks the engine; `SIDE_NOT_LOCAL` for a draft of a
    /// side that is not local; `MATCH_PROTOCOL_ERROR` when `match_protocol` refuses the
    /// container.
    pub fn load_match(&mut self, save: &[u8], request_json: &str) -> Result<String, BridgeError> {
        let request: LoadMatchRequestDto = parse_request(request_json)?;
        let every_side_is_local = self.check_local_sides(&request.local_sides)?;
        let static_scenario = self.scenario()?.static_scenario().clone();
        let SaveFileParts { draft, container } = split_save_file(save)?;
        let mut session = MatchSession::from_save_bytes(static_scenario, container)
            .map_err(|error| BridgeError::match_protocol(&error))?;
        if is_default_match_id(session.match_id()) && !every_side_is_local {
            return Err(BridgeError::invalid_request(
                "a match with an identifier of the default form needs every side as a local side",
            ));
        }
        let draft_replay = replay_draft(&mut session, draft, &request)?;
        self.open_live_match(session, request.local_sides);
        let live_match = self.live_match()?;
        to_json(&load_report(live_match, draft_replay))
    }
}

/// Builds the draft of the open turn: its steps and the dispatches the container leaves out.
fn open_turn_draft(session: &MatchSession, playable_sides: &[SideId]) -> TurnDraft {
    let boundary_turn_seq = session.current_turn_seq();
    let dispatches_by_side = playable_sides
        .iter()
        .flat_map(|side_id| session.staff_dispatches_for_side(side_id));
    let mut stored_dispatches: Vec<&StaffDispatchRecord> = dispatches_by_side.collect();
    stored_dispatches.sort_by_key(|dispatch| dispatch.sequence);
    let left_out_of_the_container = stored_dispatches
        .into_iter()
        .skip_while(|dispatch| dispatch.turn_seq <= boundary_turn_seq);
    TurnDraft {
        match_id: session.match_id().to_owned(),
        turn_seq: boundary_turn_seq,
        state_hash: session.state_hash(),
        steps: session.pending_steps().to_vec(),
        staff_dispatches: left_out_of_the_container.cloned().collect(),
    }
}

/// Replays the draft of a save file on the session loaded from its container (design §2.6.3,
/// steps 2 to 4).
fn replay_draft(
    session: &mut MatchSession,
    draft: DraftSection<'_>,
    request: &LoadMatchRequestDto,
) -> Result<DraftReplay, BridgeError> {
    let without_draft = |discarded| DraftReplay {
        discarded,
        state_hash_matches: true,
        ..DraftReplay::default()
    };
    if draft == DraftSection::Absent {
        return Ok(without_draft(false));
    }
    if request.discard_draft {
        return Ok(without_draft(true));
    }
    let turn_draft = read_draft(draft, session)?;
    if !request.local_sides.contains(session.active_side_id()) {
        return Err(BridgeError::new(BridgeErrorCode::SideNotLocal));
    }
    let mut draft_replay = DraftReplay::default();
    for step in turn_draft.steps {
        let took_effect = replay_step(session, step)?;
        let step_count = if took_effect {
            &mut draft_replay.steps_applied
        } else {
            &mut draft_replay.steps_dropped
        };
        *step_count = step_count.saturating_add(1);
    }
    draft_replay.records_dropped = store_draft_dispatches(session, turn_draft.staff_dispatches);
    draft_replay.state_hash_matches = session.state_hash() == turn_draft.state_hash;
    Ok(draft_replay)
}

/// Reads a draft and checks that it is whole and belongs to the loaded container.
fn read_draft(draft: DraftSection<'_>, session: &MatchSession) -> Result<TurnDraft, BridgeError> {
    let damaged = || BridgeError::new(BridgeErrorCode::SaveFormatInvalid);
    let DraftSection::Whole(draft_bytes) = draft else {
        return Err(damaged());
    };
    let turn_draft: TurnDraft = serde_json::from_slice(draft_bytes).map_err(|_| damaged())?;
    let closes_a_turn = |step: &ProtocolReplayStep| matches!(step, ProtocolReplayStep::EndTurn {});
    if turn_draft.match_id != session.match_id()
        || turn_draft.turn_seq != session.current_turn_seq()
        || turn_draft.steps.iter().any(closes_a_turn)
    {
        return Err(damaged());
    }
    Ok(turn_draft)
}

/// Validates and applies one step of a draft; tells whether it took effect.
///
/// # Errors
///
/// `SAVE_FORMAT_INVALID` when the step leaves the session unusable.
fn replay_step(session: &mut MatchSession, step: ProtocolReplayStep) -> Result<bool, BridgeError> {
    let took_effect = match step {
        ProtocolReplayStep::BeginStage2 {} => session.begin_stage2().is_ok(),
        ProtocolReplayStep::FinishStage2 {} => session.finish_stage2().is_ok(),
        ProtocolReplayStep::ApplyAction { action } => {
            session.validate_action(&action).is_ok() && session.apply_action(&action).is_ok()
        }
        ProtocolReplayStep::EndTurn {} => false,
    };
    if session.is_poisoned() {
        return Err(BridgeError::new(BridgeErrorCode::SaveFormatInvalid));
    }
    Ok(took_effect)
}

/// Stores the dispatches of a draft that the container does not hold; counts those refused.
fn store_draft_dispatches(
    session: &mut MatchSession,
    draft_dispatches: Vec<StaffDispatchRecord>,
) -> u32 {
    let mut refused_count: u32 = 0;
    for dispatch in draft_dispatches {
        let side_dispatches = session.staff_dispatches_for_side(&dispatch.side_id);
        if side_dispatches.contains(&&dispatch) {
            continue;
        }
        if session.record_staff_dispatch(dispatch).is_err() {
            refused_count = refused_count.saturating_add(1);
        }
    }
    refused_count
}

/// Builds the report of a finished load.
fn load_report(live_match: &LiveMatch, draft_replay: DraftReplay) -> LoadMatchReportDto {
    LoadMatchReportDto {
        draft_steps_applied: draft_replay.steps_applied,
        draft_steps_dropped: draft_replay.steps_dropped,
        draft_records_dropped: draft_replay.records_dropped,
        draft_discarded: draft_replay.discarded,
        state_hash: DigestHex(live_match.session.state_hash().0),
        state_hash_matches: draft_replay.state_hash_matches,
        status: live_match.status(),
    }
}
