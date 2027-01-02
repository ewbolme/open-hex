//! The typed methods that start, describe and close the live match (design §2.2.5).

use std::collections::BTreeSet;

use match_protocol::MatchSession;
use scenario_schema::SideId;

use crate::BridgeCore;
use crate::BridgeError;
use crate::dto::live_match::StartMatchRequestDto;
use crate::match_slot::LiveMatch;
use crate::request_json::{parse_request, to_json};

impl BridgeCore {
    /// Starts a match from a `StartMatchRequestDto` and returns the `MatchStatusDto`.
    ///
    /// # Errors
    ///
    /// `INVALID_REQUEST` for a malformed request, for local sides that are empty, repeated or
    /// not playable, and for a missing or default-form match identifier when not every playable
    /// side is local; `SCENARIO_NOT_LOADED`; `MATCH_PROTOCOL_ERROR` when the session cannot be
    /// made. The match slot then stays as it was.
    pub fn start_match(&mut self, request_json: &str) -> Result<String, BridgeError> {
        let request: StartMatchRequestDto = parse_request(request_json)?;
        let every_side_is_local = self.check_local_sides(&request.local_sides)?;
        let match_seed = request.match_seed.to_u64();
        let match_id = match request.match_id {
            Some(match_id) if every_side_is_local || !is_default_match_id(&match_id) => match_id,
            None if every_side_is_local => default_match_id(match_seed),
            Some(_) | None => {
                return Err(BridgeError::invalid_request(
                    "a match with a side on another host needs a match identifier of its own",
                ));
            }
        };
        let static_scenario = self.scenario()?.static_scenario().clone();
        let session = MatchSession::new(static_scenario, match_id, match_seed)
            .map_err(|error| BridgeError::match_protocol(&error))?;
        self.open_live_match(session, request.local_sides);
        self.get_match_status()
    }

    /// Returns the `MatchStatusDto` of the live match. It is a pure read.
    ///
    /// # Errors
    ///
    /// `MATCH_NOT_OPEN` when no match is open.
    pub fn get_match_status(&mut self) -> Result<String, BridgeError> {
        to_json(&self.live_match()?.status())
    }

    /// Empties the match slot.
    ///
    /// # Errors
    ///
    /// None; closing an empty slot succeeds.
    pub fn close_match(&mut self) -> Result<(), BridgeError> {
        self.live_match = None;
        Ok(())
    }

    /// Puts a session into the match slot as a new state of the live match.
    pub(crate) fn open_live_match(&mut self, session: MatchSession, local_sides: Vec<SideId>) {
        let view_epoch = self.next_view_epoch();
        self.live_match = Some(LiveMatch::new(session, local_sides, view_epoch));
    }

    /// Checks the local sides of a request and tells whether they are all playable sides.
    ///
    /// # Errors
    ///
    /// `SCENARIO_NOT_LOADED`; `INVALID_REQUEST` when the list is empty, names a side twice or
    /// names a side that is not playable.
    pub(crate) fn check_local_sides(&self, local_sides: &[SideId]) -> Result<bool, BridgeError> {
        let playable_sides = self.scenario()?.playable_sides();
        let distinct_sides: BTreeSet<&SideId> = local_sides.iter().collect();
        let each_is_playable = local_sides.iter().all(|side| playable_sides.contains(side));
        if local_sides.is_empty() || distinct_sides.len() != local_sides.len() || !each_is_playable
        {
            return Err(BridgeError::invalid_request(
                "local_sides must name at least one playable side and none twice",
            ));
        }
        Ok(distinct_sides.len() == playable_sides.len())
    }
}

/// Returns the identifier of a match that is played wholly on one host.
pub(crate) fn default_match_id(match_seed: u64) -> String {
    format!("match-{match_seed:016x}")
}

/// Tells whether `match_id` has the form that `default_match_id` gives, which a match with a
/// side on another host must not have: two such matches with one seed could not be told apart.
pub(crate) fn is_default_match_id(match_id: &str) -> bool {
    match_id.strip_prefix("match-").is_some_and(|seed_digits| {
        seed_digits.len() == 16
            && seed_digits
                .bytes()
                .all(|digit| matches!(digit, b'0'..=b'9' | b'a'..=b'f'))
    })
}
