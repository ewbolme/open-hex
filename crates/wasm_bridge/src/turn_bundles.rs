//! Turn bundles: the closed turns that two hosts of one match exchange (design §2.2.9).

use match_protocol::{ImportBundleOutcome, MatchSession, PbemTurnBundle};

use crate::BridgeCore;
use crate::BridgeError;
use crate::dto::error::BridgeErrorCode;
use crate::dto::live_match::{ImportOutcomeDto, ImportTurnBundleReportDto};
use crate::request_json::to_json;

impl BridgeCore {
    /// Returns the bundle of the closed turn `turn_seq` as JSON text. The won turn of a match
    /// that is not sealed is sealed first.
    ///
    /// # Errors
    ///
    /// `MATCH_NOT_OPEN`; `SIDE_NOT_LOCAL` for a turn of a side that is not local while the
    /// match is not sealed; `MATCH_PROTOCOL_ERROR` when the seal fails, the turn is not closed
    /// or the bundle cannot be written.
    pub fn export_turn_bundle(&mut self, turn_seq: u32) -> Result<String, BridgeError> {
        let refused = |error| BridgeError::match_protocol(&error);
        let live_match = self.live_match_mut()?;
        if turn_seq > live_match.session.current_turn_seq() {
            live_match.seal_if_won()?;
        }
        let turn_bundle = live_match
            .session
            .export_turn_bundle(turn_seq)
            .map_err(refused)?;
        if !self.live_match()?.is_sealed() && !self.is_turn_of_a_local_side(&turn_bundle)? {
            return Err(BridgeError::new(BridgeErrorCode::SideNotLocal));
        }
        MatchSession::encode_turn_bundle_json(&turn_bundle).map_err(refused)
    }

    /// Applies the bundle of the match's next turn, or reports that the turn was applied
    /// before, and returns the `ImportTurnBundleReportDto`. An applied turn is a new state of
    /// the match.
    ///
    /// # Errors
    ///
    /// `MATCH_NOT_OPEN`; `INVALID_REQUEST` for a turn of a local side; `MATCH_PROTOCOL_ERROR`
    /// when the text is no bundle or `match_protocol` refuses it, with the match unchanged.
    pub fn import_turn_bundle(&mut self, bundle_json: &str) -> Result<String, BridgeError> {
        let refused = |error| BridgeError::match_protocol(&error);
        self.live_match()?;
        let turn_bundle = MatchSession::decode_turn_bundle_json(bundle_json).map_err(refused)?;
        if self.is_turn_of_a_local_side(&turn_bundle)? {
            return Err(BridgeError::invalid_request(
                "the turn belongs to a local side; its turns come from play or from a save",
            ));
        }
        let imported = self
            .live_match_mut()?
            .session
            .import_turn_bundle(&turn_bundle);
        let outcome = match imported {
            Ok(ImportBundleOutcome::Applied) => ImportOutcomeDto::Applied,
            Ok(ImportBundleOutcome::AlreadyApplied) => ImportOutcomeDto::AlreadyApplied,
            Err(error) => return Err(self.recover_if_poisoned().mark(refused(error))),
        };
        if outcome == ImportOutcomeDto::Applied {
            let view_epoch = self.next_view_epoch();
            self.live_match_mut()?.enter_new_state(view_epoch);
        }
        let status = self.live_match()?.status();
        to_json(&ImportTurnBundleReportDto { outcome, status })
    }

    /// Tells whether the turn of a bundle belongs to a side played on this host.
    fn is_turn_of_a_local_side(&self, turn_bundle: &PbemTurnBundle) -> Result<bool, BridgeError> {
        let scenario = self.scenario()?;
        let turn_side = scenario.side_playing_as(turn_bundle.header.active_side);
        let live_match = self.live_match()?;
        Ok(turn_side.is_some_and(|side_id| live_match.is_local(side_id)))
    }
}
