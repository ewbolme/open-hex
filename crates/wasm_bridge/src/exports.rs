//! The export layer for `wasm32`: every call hands its result or its failure over as a value.

use wasm_bindgen::prelude::wasm_bindgen;

/// Result of one call into the module: an error, or a text, or bytes, or nothing.
#[wasm_bindgen]
#[derive(Debug)]
pub struct CallOutcome {}

#[wasm_bindgen]
impl CallOutcome {
    /// Returns the `BridgeErrorDto` as JSON text when the call failed.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn error_json(&self) -> Option<String> {
        todo!("wasm_bridge: CallOutcome::error_json")
    }

    /// Returns the text of a call that gives text.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn text(&self) -> Option<String> {
        todo!("wasm_bridge: CallOutcome::text")
    }

    /// Returns a copy of the bytes of a call that gives bytes.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn bytes(&self) -> Option<Vec<u8>> {
        todo!("wasm_bridge: CallOutcome::bytes")
    }
}

/// The exported form of [`crate::BridgeCore`]; no method of it throws.
#[wasm_bindgen]
#[derive(Debug)]
pub struct WasmBridgeExports {}

impl Default for WasmBridgeExports {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl WasmBridgeExports {
    /// Creates a bridge with three empty slots.
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new() -> Self {
        Self {}
    }

    /// Hands over the outcome of `BridgeCore::abi_version`.
    pub fn abi_version(&mut self) -> CallOutcome {
        todo!("wasm_bridge: WasmBridgeExports::abi_version")
    }

    /// Hands over the outcome of `BridgeCore::handle_request`.
    pub fn handle_request(&mut self, request_json: &str) -> CallOutcome {
        let _ = request_json;
        todo!("wasm_bridge: WasmBridgeExports::handle_request")
    }

    /// Hands over the outcome of `BridgeCore::handle_transport_request`.
    pub fn handle_transport_request(&mut self, request_json: &str) -> CallOutcome {
        let _ = request_json;
        todo!("wasm_bridge: WasmBridgeExports::handle_transport_request")
    }

    /// Hands over the outcome of `BridgeCore::get_memory_statistics`.
    pub fn get_memory_statistics(&mut self) -> CallOutcome {
        todo!("wasm_bridge: WasmBridgeExports::get_memory_statistics")
    }

    /// Hands over the outcome of `BridgeCore::load_scenario`.
    pub fn load_scenario(&mut self, archive: &[u8]) -> CallOutcome {
        let _ = archive;
        todo!("wasm_bridge: WasmBridgeExports::load_scenario")
    }

    /// Hands over the outcome of `BridgeCore::get_scenario_summary`.
    pub fn get_scenario_summary(&mut self) -> CallOutcome {
        todo!("wasm_bridge: WasmBridgeExports::get_scenario_summary")
    }

    /// Hands over the outcome of `BridgeCore::get_scenario_reference`.
    pub fn get_scenario_reference(&mut self) -> CallOutcome {
        todo!("wasm_bridge: WasmBridgeExports::get_scenario_reference")
    }

    /// Hands over the outcome of `BridgeCore::get_asset_manifest`.
    pub fn get_asset_manifest(&mut self) -> CallOutcome {
        todo!("wasm_bridge: WasmBridgeExports::get_asset_manifest")
    }

    /// Hands over the outcome of `BridgeCore::get_asset_png`.
    pub fn get_asset_png(&mut self, atlas_id: &str) -> CallOutcome {
        let _ = atlas_id;
        todo!("wasm_bridge: WasmBridgeExports::get_asset_png")
    }

    /// Hands over the outcome of `BridgeCore::start_match`.
    pub fn start_match(&mut self, request_json: &str) -> CallOutcome {
        let _ = request_json;
        todo!("wasm_bridge: WasmBridgeExports::start_match")
    }

    /// Hands over the outcome of `BridgeCore::get_match_status`.
    pub fn get_match_status(&mut self) -> CallOutcome {
        todo!("wasm_bridge: WasmBridgeExports::get_match_status")
    }

    /// Hands over the outcome of `BridgeCore::close_match`.
    pub fn close_match(&mut self) -> CallOutcome {
        todo!("wasm_bridge: WasmBridgeExports::close_match")
    }

    /// Hands over the outcome of `BridgeCore::get_render_data`.
    pub fn get_render_data(&mut self, request_json: &str) -> CallOutcome {
        let _ = request_json;
        todo!("wasm_bridge: WasmBridgeExports::get_render_data")
    }

    /// Hands over the outcome of `BridgeCore::get_observer_view`.
    pub fn get_observer_view(&mut self, source: &str) -> CallOutcome {
        let _ = source;
        todo!("wasm_bridge: WasmBridgeExports::get_observer_view")
    }

    /// Hands over the outcome of `BridgeCore::get_replay_fow_view`.
    pub fn get_replay_fow_view(&mut self, side_id: &str) -> CallOutcome {
        let _ = side_id;
        todo!("wasm_bridge: WasmBridgeExports::get_replay_fow_view")
    }

    /// Hands over the outcome of `BridgeCore::play_standard_ai_turn`.
    pub fn play_standard_ai_turn(&mut self, request_json: &str) -> CallOutcome {
        let _ = request_json;
        todo!("wasm_bridge: WasmBridgeExports::play_standard_ai_turn")
    }

    /// Hands over the outcome of `BridgeCore::plan_strategic_fallback`.
    pub fn plan_strategic_fallback(&mut self, request_json: &str) -> CallOutcome {
        let _ = request_json;
        todo!("wasm_bridge: WasmBridgeExports::plan_strategic_fallback")
    }

    /// Hands over the outcome of `BridgeCore::plan_theater_fallback`.
    pub fn plan_theater_fallback(&mut self, request_json: &str) -> CallOutcome {
        let _ = request_json;
        todo!("wasm_bridge: WasmBridgeExports::plan_theater_fallback")
    }

    /// Hands over the outcome of `BridgeCore::save_match`.
    pub fn save_match(&mut self) -> CallOutcome {
        todo!("wasm_bridge: WasmBridgeExports::save_match")
    }

    /// Hands over the outcome of `BridgeCore::inspect_save`.
    pub fn inspect_save(&mut self, save: &[u8]) -> CallOutcome {
        let _ = save;
        todo!("wasm_bridge: WasmBridgeExports::inspect_save")
    }

    /// Hands over the outcome of `BridgeCore::load_match`.
    pub fn load_match(&mut self, save: &[u8], request_json: &str) -> CallOutcome {
        let _ = (save, request_json);
        todo!("wasm_bridge: WasmBridgeExports::load_match")
    }

    /// Hands over the outcome of `BridgeCore::export_turn_bundle`.
    pub fn export_turn_bundle(&mut self, turn_seq: u32) -> CallOutcome {
        let _ = turn_seq;
        todo!("wasm_bridge: WasmBridgeExports::export_turn_bundle")
    }

    /// Hands over the outcome of `BridgeCore::import_turn_bundle`.
    pub fn import_turn_bundle(&mut self, bundle_json: &str) -> CallOutcome {
        let _ = bundle_json;
        todo!("wasm_bridge: WasmBridgeExports::import_turn_bundle")
    }

    /// Hands over the outcome of `BridgeCore::open_replay_from_match`.
    pub fn open_replay_from_match(&mut self) -> CallOutcome {
        todo!("wasm_bridge: WasmBridgeExports::open_replay_from_match")
    }

    /// Hands over the outcome of `BridgeCore::open_replay_from_save`.
    pub fn open_replay_from_save(&mut self, save: &[u8]) -> CallOutcome {
        let _ = save;
        todo!("wasm_bridge: WasmBridgeExports::open_replay_from_save")
    }

    /// Hands over the outcome of `BridgeCore::move_replay`.
    pub fn move_replay(&mut self, request_json: &str) -> CallOutcome {
        let _ = request_json;
        todo!("wasm_bridge: WasmBridgeExports::move_replay")
    }

    /// Hands over the outcome of `BridgeCore::get_replay_status`.
    pub fn get_replay_status(&mut self) -> CallOutcome {
        todo!("wasm_bridge: WasmBridgeExports::get_replay_status")
    }

    /// Hands over the outcome of `BridgeCore::close_replay`.
    pub fn close_replay(&mut self) -> CallOutcome {
        todo!("wasm_bridge: WasmBridgeExports::close_replay")
    }

    /// Hands over the outcome of `BridgeCore::record_staff_dispatch`.
    pub fn record_staff_dispatch(&mut self, request_json: &str) -> CallOutcome {
        let _ = request_json;
        todo!("wasm_bridge: WasmBridgeExports::record_staff_dispatch")
    }

    /// Hands over the outcome of `BridgeCore::set_memory_envelope`.
    pub fn set_memory_envelope(&mut self, side_id: &str, memory_bank_json: &str) -> CallOutcome {
        let _ = (side_id, memory_bank_json);
        todo!("wasm_bridge: WasmBridgeExports::set_memory_envelope")
    }

    /// Hands over the outcome of `BridgeCore::get_staff_records`.
    pub fn get_staff_records(&mut self, request_json: &str) -> CallOutcome {
        let _ = request_json;
        todo!("wasm_bridge: WasmBridgeExports::get_staff_records")
    }
}
