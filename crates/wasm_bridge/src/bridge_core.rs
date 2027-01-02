//! The dispatch core: the scenario slot, the match slot and the replay slot with their rules.

use crate::BridgeError;

/// One bridge: at most one scenario, one live match and one replay (INV-8).
///
/// Structured requests and results are JSON text; every failure is a [`BridgeError`].
#[derive(Debug)]
pub struct BridgeCore {}

impl Default for BridgeCore {
    fn default() -> Self {
        Self::new()
    }
}

impl BridgeCore {
    /// Creates a bridge with three empty slots.
    #[must_use]
    pub fn new() -> Self {
        Self {}
    }

    /// Returns the `PROTOCOL_ABI_VERSION` that the crate was compiled with.
    #[must_use]
    pub fn abi_version(&self) -> &'static str {
        todo!("wasm_bridge: BridgeCore::abi_version")
    }

    /// Answers one envelope request.
    pub fn handle_request(&mut self, request_json: &str) -> String {
        let _ = request_json;
        todo!("wasm_bridge: BridgeCore::handle_request")
    }

    /// Answers one envelope request of a borrowed transport, for which `shutdown` closes nothing.
    pub fn handle_transport_request(&mut self, request_json: &str) -> String {
        let _ = request_json;
        todo!("wasm_bridge: BridgeCore::handle_transport_request")
    }

    /// Returns the `MemoryStatisticsDto`.
    pub fn get_memory_statistics(&mut self) -> Result<String, BridgeError> {
        todo!("wasm_bridge: BridgeCore::get_memory_statistics")
    }

    /// Fills the scenario slot from an `.openhex` archive and returns the `ScenarioSummaryDto`.
    pub fn load_scenario(&mut self, archive: &[u8]) -> Result<String, BridgeError> {
        let _ = archive;
        todo!("wasm_bridge: BridgeCore::load_scenario")
    }

    /// Returns the `ScenarioSummaryDto` of the loaded scenario.
    pub fn get_scenario_summary(&mut self) -> Result<String, BridgeError> {
        todo!("wasm_bridge: BridgeCore::get_scenario_summary")
    }

    /// Returns the `ScenarioReferenceDto` of the loaded scenario.
    pub fn get_scenario_reference(&mut self) -> Result<String, BridgeError> {
        todo!("wasm_bridge: BridgeCore::get_scenario_reference")
    }

    /// Returns the `AssetManifest` of the loaded pack, or the JSON text `null` for a pack without art.
    pub fn get_asset_manifest(&mut self) -> Result<String, BridgeError> {
        todo!("wasm_bridge: BridgeCore::get_asset_manifest")
    }

    /// Returns the PNG file of one atlas of the loaded pack.
    pub fn get_asset_png(&mut self, atlas_id: &str) -> Result<Vec<u8>, BridgeError> {
        let _ = atlas_id;
        todo!("wasm_bridge: BridgeCore::get_asset_png")
    }

    /// Starts a match from a `StartMatchRequestDto` and returns the `MatchStatusDto`.
    pub fn start_match(&mut self, request_json: &str) -> Result<String, BridgeError> {
        let _ = request_json;
        todo!("wasm_bridge: BridgeCore::start_match")
    }

    /// Returns the `MatchStatusDto` of the live match.
    pub fn get_match_status(&mut self) -> Result<String, BridgeError> {
        todo!("wasm_bridge: BridgeCore::get_match_status")
    }

    /// Empties the match slot.
    pub fn close_match(&mut self) -> Result<(), BridgeError> {
        todo!("wasm_bridge: BridgeCore::close_match")
    }

    /// Answers a `RenderDataRequestDto` with the `RenderDataDto`.
    pub fn get_render_data(&mut self, request_json: &str) -> Result<String, BridgeError> {
        let _ = request_json;
        todo!("wasm_bridge: BridgeCore::get_render_data")
    }

    /// Returns the `ObserverView` of the slot `live` or `replay`.
    pub fn get_observer_view(&mut self, source: &str) -> Result<String, BridgeError> {
        let _ = source;
        todo!("wasm_bridge: BridgeCore::get_observer_view")
    }

    /// Returns one side's `FowView` at the replay's position.
    pub fn get_replay_fow_view(&mut self, side_id: &str) -> Result<String, BridgeError> {
        let _ = side_id;
        todo!("wasm_bridge: BridgeCore::get_replay_fow_view")
    }

    /// Plays and closes the active power's turn and returns the `StandardAiTurnDto`.
    pub fn play_standard_ai_turn(&mut self, request_json: &str) -> Result<String, BridgeError> {
        let _ = request_json;
        todo!("wasm_bridge: BridgeCore::play_standard_ai_turn")
    }

    /// Answers a `StrategicFallbackRequestDto` with the `StrategicFallbackDto`.
    pub fn plan_strategic_fallback(&mut self, request_json: &str) -> Result<String, BridgeError> {
        let _ = request_json;
        todo!("wasm_bridge: BridgeCore::plan_strategic_fallback")
    }

    /// Answers a `TheaterFallbackRequestDto` with the `TheaterFallbackDto`.
    pub fn plan_theater_fallback(&mut self, request_json: &str) -> Result<String, BridgeError> {
        let _ = request_json;
        todo!("wasm_bridge: BridgeCore::plan_theater_fallback")
    }

    /// Returns a save file of the live match.
    pub fn save_match(&mut self) -> Result<Vec<u8>, BridgeError> {
        todo!("wasm_bridge: BridgeCore::save_match")
    }

    /// Returns the `SaveSummaryDto` of a save file from its headers.
    pub fn inspect_save(&mut self, save: &[u8]) -> Result<String, BridgeError> {
        let _ = save;
        todo!("wasm_bridge: BridgeCore::inspect_save")
    }

    /// Replaces the live match by a save file and returns the `LoadMatchReportDto`.
    pub fn load_match(&mut self, save: &[u8], request_json: &str) -> Result<String, BridgeError> {
        let _ = (save, request_json);
        todo!("wasm_bridge: BridgeCore::load_match")
    }

    /// Returns the turn bundle of a closed turn.
    pub fn export_turn_bundle(&mut self, turn_seq: u32) -> Result<String, BridgeError> {
        let _ = turn_seq;
        todo!("wasm_bridge: BridgeCore::export_turn_bundle")
    }

    /// Applies a turn bundle and returns the `ImportTurnBundleReportDto`.
    pub fn import_turn_bundle(&mut self, bundle_json: &str) -> Result<String, BridgeError> {
        let _ = bundle_json;
        todo!("wasm_bridge: BridgeCore::import_turn_bundle")
    }

    /// Opens the replay of the finished live match and returns the `ReplayStatusDto`.
    pub fn open_replay_from_match(&mut self) -> Result<String, BridgeError> {
        todo!("wasm_bridge: BridgeCore::open_replay_from_match")
    }

    /// Opens the replay of a finished save file and returns the `ReplayStatusDto`.
    pub fn open_replay_from_save(&mut self, save: &[u8]) -> Result<String, BridgeError> {
        let _ = save;
        todo!("wasm_bridge: BridgeCore::open_replay_from_save")
    }

    /// Moves the replay as a `ReplayMoveDto` says and returns the `ReplayStatusDto`.
    pub fn move_replay(&mut self, request_json: &str) -> Result<String, BridgeError> {
        let _ = request_json;
        todo!("wasm_bridge: BridgeCore::move_replay")
    }

    /// Returns the `ReplayStatusDto` of the open replay.
    pub fn get_replay_status(&mut self) -> Result<String, BridgeError> {
        todo!("wasm_bridge: BridgeCore::get_replay_status")
    }

    /// Empties the replay slot.
    pub fn close_replay(&mut self) -> Result<(), BridgeError> {
        todo!("wasm_bridge: BridgeCore::close_replay")
    }

    /// Stores one dispatch from a `StaffDispatchRequestDto`.
    pub fn record_staff_dispatch(&mut self, request_json: &str) -> Result<(), BridgeError> {
        let _ = request_json;
        todo!("wasm_bridge: BridgeCore::record_staff_dispatch")
    }

    /// Stores one memory bank of a local side.
    pub fn set_memory_envelope(
        &mut self,
        side_id: &str,
        memory_bank_json: &str,
    ) -> Result<(), BridgeError> {
        let _ = (side_id, memory_bank_json);
        todo!("wasm_bridge: BridgeCore::set_memory_envelope")
    }

    /// Answers a `StaffRecordsRequestDto` with the `StaffRecordsDto`.
    pub fn get_staff_records(&mut self, request_json: &str) -> Result<String, BridgeError> {
        let _ = request_json;
        todo!("wasm_bridge: BridgeCore::get_staff_records")
    }
}
