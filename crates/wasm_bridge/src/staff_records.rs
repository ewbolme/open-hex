//! The dispatches and memory banks of a language-model staff, kept in the match (design
//! §2.2.11).

use match_protocol::{
    MAX_DISPATCH_TEXT_BYTES, MAX_PBEM_BUNDLE_BYTES, MatchSession, StaffDispatchRecord,
    scan_text_for_credentials,
};
use scenario_schema::{MajorPowerId, SideId};
use sim_core::{MemoryBankKind, MemoryEnvelope};

use crate::BridgeCore;
use crate::BridgeError;
use crate::dto::error::BridgeErrorCode;
use crate::dto::render::ViewSourceDto;
use crate::dto::staff::{
    StaffDispatchDto, StaffDispatchRequestDto, StaffRecordsDto, StaffRecordsRequestDto,
};
use crate::match_slot::LiveMatch;
use crate::request_json::{parse_request, parse_side_id, to_json};

/// The kinds of memory bank, in the order in which they are read back.
const MEMORY_BANK_KINDS: [MemoryBankKind; 2] = [MemoryBankKind::Intel, MemoryBankKind::Strategic];

impl BridgeCore {
    /// Stores one dispatch of a local side from a `StaffDispatchRequestDto`. The bridge assigns
    /// its number, its turn and its round, and cuts a summary that is too long. The whole
    /// summary is scanned for credentials before it is cut, so that the cut hides none.
    ///
    /// # Errors
    ///
    /// `INVALID_REQUEST` for a malformed request and for a power that has had no turn;
    /// `MATCH_NOT_OPEN`; `SIDE_NOT_LOCAL`; `MATCH_PROTOCOL_ERROR` when `match_protocol`
    /// refuses the dispatch, with `CREDENTIAL_REJECTED` for a credential anywhere in the
    /// summary.
    pub fn record_staff_dispatch(&mut self, request_json: &str) -> Result<(), BridgeError> {
        let request: StaffDispatchRequestDto = parse_request(request_json)?;
        self.local_match_of(&request.side_id)?;
        let playable_sides = self.scenario()?.playable_sides();
        let live_match = self.live_match_mut()?;
        let (turn_seq, campaign_turn) = dispatch_turn(live_match, &request.major_power_id)?;
        scan_text_for_credentials(&request.summary_text)
            .map_err(|error| BridgeError::match_protocol(&error))?;
        let dispatch = StaffDispatchRecord {
            sequence: next_dispatch_sequence(live_match, &playable_sides),
            turn_seq,
            campaign_turn,
            side_id: request.side_id,
            major_power_id: request.major_power_id,
            role_id: request.role_id,
            stage_id: request.stage_id,
            summary_text: cut_to_the_text_limit(request.summary_text),
            provenance: request.provenance.into(),
        };
        let stored = live_match.session.record_staff_dispatch(dispatch);
        stored.map_err(|error| BridgeError::match_protocol(&error))
    }

    /// Stores one memory bank of a power of the local side `side_id`; it takes the place of the
    /// older bank of its kind.
    ///
    /// # Errors
    ///
    /// `INVALID_REQUEST` for a malformed side identifier or memory bank, and for a bank whose
    /// text is over 16 MiB, which is refused before it is read; `MATCH_NOT_OPEN`;
    /// `SIDE_NOT_LOCAL`; `MATCH_PROTOCOL_ERROR` when `match_protocol` refuses the bank.
    pub fn set_memory_envelope(
        &mut self,
        side_id: &str,
        memory_bank_json: &str,
    ) -> Result<(), BridgeError> {
        let side_id = parse_side_id(side_id)?;
        if memory_bank_json.len() > MAX_PBEM_BUNDLE_BYTES {
            return Err(BridgeError::invalid_request(
                "the memory bank is over 16 MiB",
            ));
        }
        let memory_bank: MemoryEnvelope = parse_request(memory_bank_json)?;
        self.local_match_of(&side_id)?;
        let session = &mut self.live_match_mut()?.session;
        let stored = session.set_memory_envelope(&side_id, memory_bank);
        stored.map_err(|error| BridgeError::match_protocol(&error))
    }

    /// Returns the `StaffRecordsDto` of one side from a `StaffRecordsRequestDto`: its dispatches
    /// in order and its newest memory banks.
    ///
    /// # Errors
    ///
    /// `INVALID_REQUEST` for a malformed request; `MATCH_NOT_OPEN`, `REPLAY_NOT_OPEN`;
    /// `SIDE_NOT_LOCAL` for a side of the live match that is not local while the match is not
    /// sealed; `MATCH_PROTOCOL_ERROR` when `match_protocol` refuses the read of a memory bank.
    pub fn get_staff_records(&mut self, request_json: &str) -> Result<String, BridgeError> {
        let request: StaffRecordsRequestDto = parse_request(request_json)?;
        let side_id = &request.side_id;
        let staff_records = match request.source {
            ViewSourceDto::Live => {
                let live_match = self.live_match()?;
                if !live_match.is_sealed() && !live_match.is_local(side_id) {
                    return Err(BridgeError::new(BridgeErrorCode::SideNotLocal));
                }
                StaffRecordsDto {
                    dispatches: dispatch_records(
                        live_match.session.staff_dispatches_for_side(side_id),
                    ),
                    memory_envelopes: self.live_memory_banks(live_match, side_id)?,
                }
            }
            ViewSourceDto::Replay => {
                let replay_session = &self.open_replay()?.session;
                let all_banks = replay_session.memory_envelopes().iter();
                let mut side_banks: Vec<MemoryEnvelope> = all_banks
                    .filter(|memory_bank| &memory_bank.side_id == side_id)
                    .cloned()
                    .collect();
                side_banks.sort_by_key(reading_order);
                StaffRecordsDto {
                    dispatches: dispatch_records(replay_session.staff_dispatches_for_side(side_id)),
                    memory_envelopes: side_banks,
                }
            }
        };
        to_json(&staff_records)
    }

    /// Checks that a match is open and that `side_id` is played on this host.
    fn local_match_of(&self, side_id: &SideId) -> Result<(), BridgeError> {
        if self.live_match()?.is_local(side_id) {
            Ok(())
        } else {
            Err(BridgeError::new(BridgeErrorCode::SideNotLocal))
        }
    }

    /// Reads the newest memory banks of one side of the live match, in reading order.
    ///
    /// # Errors
    ///
    /// `SCENARIO_NOT_LOADED`; `MATCH_PROTOCOL_ERROR` when `match_protocol` refuses a read.
    fn live_memory_banks(
        &self,
        live_match: &LiveMatch,
        side_id: &SideId,
    ) -> Result<Vec<MemoryEnvelope>, BridgeError> {
        let mut side_banks = Vec::new();
        for major_power_id in self.scenario()?.major_powers_of(side_id) {
            for bank_kind in MEMORY_BANK_KINDS {
                let stored = live_match
                    .session
                    .memory_envelope(side_id, major_power_id, bank_kind);
                let stored = stored.map_err(|error| BridgeError::match_protocol(&error))?;
                if let Some(memory_bank) = stored {
                    side_banks.push(memory_bank.clone());
                }
            }
        }
        side_banks.sort_by_key(reading_order);
        Ok(side_banks)
    }
}

/// Orders memory banks by power and then by kind, the same for a match and for a replay.
fn reading_order(memory_bank: &MemoryEnvelope) -> (MajorPowerId, usize) {
    let kind_position = MEMORY_BANK_KINDS
        .iter()
        .position(|bank_kind| *bank_kind == memory_bank.bank_kind);
    (
        memory_bank.major_power_id.clone(),
        kind_position.unwrap_or(MEMORY_BANK_KINDS.len()),
    )
}

/// Turns stored dispatches into their wire form.
fn dispatch_records(stored_dispatches: Vec<&StaffDispatchRecord>) -> Vec<StaffDispatchDto> {
    stored_dispatches
        .into_iter()
        .map(StaffDispatchDto::from)
        .collect()
}

/// Reads the stored dispatches of every playable side, side by side.
pub(crate) fn stored_dispatches<'session>(
    session: &'session MatchSession,
    playable_sides: &'session [SideId],
) -> impl Iterator<Item = &'session StaffDispatchRecord> {
    playable_sides
        .iter()
        .flat_map(|side_id| session.staff_dispatches_for_side(side_id))
}

/// Returns the number of the next dispatch: one more than that of the last stored one.
fn next_dispatch_sequence(live_match: &LiveMatch, playable_sides: &[SideId]) -> u32 {
    let stored = stored_dispatches(&live_match.session, playable_sides);
    let last_sequence = stored.map(|dispatch| dispatch.sequence).max();
    last_sequence.unwrap_or(0).saturating_add(1)
}

/// Finds the turn a dispatch of `major_power_id` reports on, with its round: the turn being
/// played when the power is active and its turn is not closed, its last closed turn otherwise.
///
/// # Errors
///
/// `INVALID_REQUEST` when the power has had no turn.
fn dispatch_turn(
    live_match: &LiveMatch,
    major_power_id: &MajorPowerId,
) -> Result<(u32, u32), BridgeError> {
    let session = &live_match.session;
    let closed_turn_count = session.current_turn_seq();
    if session.active_power() == major_power_id && !live_match.is_sealed() {
        return Ok((closed_turn_count.saturating_add(1), session.turn()));
    }
    let closed_turns = (1..=closed_turn_count).rev();
    let mut closed_turn_headers =
        closed_turns.filter_map(|turn_seq| Some(session.export_turn_bundle(turn_seq).ok()?.header));
    closed_turn_headers
        .find(|header| &header.active_power == major_power_id)
        .map(|header| (header.turn_seq, header.campaign_turn))
        .ok_or_else(|| BridgeError::invalid_request("the power has had no turn to report on"))
}

/// Cuts a summary at a character boundary to the limit of `match_protocol`.
fn cut_to_the_text_limit(mut summary_text: String) -> String {
    let mut kept_bytes = summary_text.len().min(MAX_DISPATCH_TEXT_BYTES);
    while !summary_text.is_char_boundary(kept_bytes) {
        kept_bytes = kept_bytes.saturating_sub(1);
    }
    summary_text.truncate(kept_bytes);
    summary_text
}
