//! The export layer for `wasm32`: every call hands its result or its failure over as a value.

use wasm_bindgen::prelude::wasm_bindgen;

use crate::{BridgeCore, BridgeError};

/// Result of one call into the module: an error, or a text, or bytes, or nothing.
#[wasm_bindgen]
#[derive(Debug, Default)]
pub struct CallOutcome {
    /// The `BridgeErrorDto` of a failed call, as JSON text.
    error_json: Option<String>,
    /// The text of a successful call that gives text.
    text: Option<String>,
    /// The bytes of a successful call that gives bytes.
    bytes: Option<Vec<u8>>,
}

#[wasm_bindgen]
impl CallOutcome {
    /// Returns the `BridgeErrorDto` as JSON text when the call failed.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn error_json(&self) -> Option<String> {
        self.error_json.clone()
    }

    /// Returns the text of a call that gives text.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn text(&self) -> Option<String> {
        self.text.clone()
    }

    /// Returns a copy of the bytes of a call that gives bytes.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn bytes(&self) -> Option<Vec<u8>> {
        self.bytes.clone()
    }
}

impl CallOutcome {
    /// Wraps a text that a call always gives.
    fn of_text(text: String) -> Self {
        Self {
            text: Some(text),
            ..Self::default()
        }
    }

    /// Wraps the failure of a call.
    fn of_error(error: &BridgeError) -> Self {
        Self {
            error_json: Some(error.to_json()),
            ..Self::default()
        }
    }

    /// Wraps the outcome of a call that gives text.
    fn from_text(outcome: Result<String, BridgeError>) -> Self {
        outcome.map_or_else(|error| Self::of_error(&error), Self::of_text)
    }

    /// Wraps the outcome of a call that gives bytes.
    fn from_bytes(outcome: Result<Vec<u8>, BridgeError>) -> Self {
        let of_bytes = |bytes| Self {
            bytes: Some(bytes),
            ..Self::default()
        };
        outcome.map_or_else(|error| Self::of_error(&error), of_bytes)
    }

    /// Wraps the outcome of a call that gives nothing.
    fn from_nothing(outcome: Result<(), BridgeError>) -> Self {
        outcome.map_or_else(|error| Self::of_error(&error), |()| Self::default())
    }
}

/// The exported form of [`crate::BridgeCore`]; no method of it throws.
#[wasm_bindgen]
#[derive(Debug, Default)]
pub struct WasmBridgeExports {
    /// The dispatch core that every export calls.
    core: BridgeCore,
}

#[wasm_bindgen]
impl WasmBridgeExports {
    /// Creates a bridge with three empty slots.
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Hands over the outcome of `BridgeCore::abi_version`.
    pub fn abi_version(&mut self) -> CallOutcome {
        CallOutcome::of_text(self.core.abi_version().to_owned())
    }

    /// Hands over the outcome of `BridgeCore::handle_request`.
    pub fn handle_request(&mut self, request_json: &str) -> CallOutcome {
        CallOutcome::of_text(self.core.handle_request(request_json))
    }

    /// Hands over the outcome of `BridgeCore::handle_transport_request`.
    pub fn handle_transport_request(&mut self, request_json: &str) -> CallOutcome {
        CallOutcome::of_text(self.core.handle_transport_request(request_json))
    }

    /// Hands over the outcome of `BridgeCore::get_memory_statistics`.
    pub fn get_memory_statistics(&mut self) -> CallOutcome {
        CallOutcome::from_text(self.core.get_memory_statistics())
    }

    /// Hands over the outcome of `BridgeCore::load_scenario`.
    pub fn load_scenario(&mut self, archive: &[u8]) -> CallOutcome {
        CallOutcome::from_text(self.core.load_scenario(archive))
    }

    /// Hands over the outcome of `BridgeCore::get_scenario_summary`.
    pub fn get_scenario_summary(&mut self) -> CallOutcome {
        CallOutcome::from_text(self.core.get_scenario_summary())
    }

    /// Hands over the outcome of `BridgeCore::get_scenario_reference`.
    pub fn get_scenario_reference(&mut self) -> CallOutcome {
        CallOutcome::from_text(self.core.get_scenario_reference())
    }

    /// Hands over the outcome of `BridgeCore::get_asset_manifest`.
    pub fn get_asset_manifest(&mut self) -> CallOutcome {
        CallOutcome::from_text(self.core.get_asset_manifest())
    }

    /// Hands over the outcome of `BridgeCore::get_asset_png`.
    pub fn get_asset_png(&mut self, atlas_id: &str) -> CallOutcome {
        CallOutcome::from_bytes(self.core.get_asset_png(atlas_id))
    }

    /// Hands over the outcome of `BridgeCore::start_match`.
    pub fn start_match(&mut self, request_json: &str) -> CallOutcome {
        CallOutcome::from_text(self.core.start_match(request_json))
    }

    /// Hands over the outcome of `BridgeCore::get_match_status`.
    pub fn get_match_status(&mut self) -> CallOutcome {
        CallOutcome::from_text(self.core.get_match_status())
    }

    /// Hands over the outcome of `BridgeCore::close_match`.
    pub fn close_match(&mut self) -> CallOutcome {
        CallOutcome::from_nothing(self.core.close_match())
    }

    /// Hands over the outcome of `BridgeCore::get_render_data`.
    pub fn get_render_data(&mut self, request_json: &str) -> CallOutcome {
        CallOutcome::from_text(self.core.get_render_data(request_json))
    }

    /// Hands over the outcome of `BridgeCore::get_observer_view`.
    pub fn get_observer_view(&mut self, source: &str) -> CallOutcome {
        CallOutcome::from_text(self.core.get_observer_view(source))
    }

    /// Hands over the outcome of `BridgeCore::get_replay_fow_view`.
    pub fn get_replay_fow_view(&mut self, side_id: &str) -> CallOutcome {
        CallOutcome::from_text(self.core.get_replay_fow_view(side_id))
    }

    /// Hands over the outcome of `BridgeCore::play_standard_ai_turn`.
    pub fn play_standard_ai_turn(&mut self, request_json: &str) -> CallOutcome {
        CallOutcome::from_text(self.core.play_standard_ai_turn(request_json))
    }

    /// Hands over the outcome of `BridgeCore::plan_strategic_fallback`.
    pub fn plan_strategic_fallback(&mut self, request_json: &str) -> CallOutcome {
        CallOutcome::from_text(self.core.plan_strategic_fallback(request_json))
    }

    /// Hands over the outcome of `BridgeCore::plan_theater_fallback`.
    pub fn plan_theater_fallback(&mut self, request_json: &str) -> CallOutcome {
        CallOutcome::from_text(self.core.plan_theater_fallback(request_json))
    }

    /// Hands over the outcome of `BridgeCore::save_match`.
    pub fn save_match(&mut self) -> CallOutcome {
        CallOutcome::from_bytes(self.core.save_match())
    }

    /// Hands over the outcome of `BridgeCore::inspect_save`.
    pub fn inspect_save(&mut self, save: &[u8]) -> CallOutcome {
        CallOutcome::from_text(self.core.inspect_save(save))
    }

    /// Hands over the outcome of `BridgeCore::load_match`.
    pub fn load_match(&mut self, save: &[u8], request_json: &str) -> CallOutcome {
        CallOutcome::from_text(self.core.load_match(save, request_json))
    }

    /// Hands over the outcome of `BridgeCore::export_turn_bundle`.
    pub fn export_turn_bundle(&mut self, turn_seq: u32) -> CallOutcome {
        CallOutcome::from_text(self.core.export_turn_bundle(turn_seq))
    }

    /// Hands over the outcome of `BridgeCore::import_turn_bundle`.
    pub fn import_turn_bundle(&mut self, bundle_json: &str) -> CallOutcome {
        CallOutcome::from_text(self.core.import_turn_bundle(bundle_json))
    }

    /// Hands over the outcome of `BridgeCore::open_replay_from_match`.
    pub fn open_replay_from_match(&mut self) -> CallOutcome {
        CallOutcome::from_text(self.core.open_replay_from_match())
    }

    /// Hands over the outcome of `BridgeCore::open_replay_from_save`.
    pub fn open_replay_from_save(&mut self, save: &[u8]) -> CallOutcome {
        CallOutcome::from_text(self.core.open_replay_from_save(save))
    }

    /// Hands over the outcome of `BridgeCore::move_replay`.
    pub fn move_replay(&mut self, request_json: &str) -> CallOutcome {
        CallOutcome::from_text(self.core.move_replay(request_json))
    }

    /// Hands over the outcome of `BridgeCore::get_replay_status`.
    pub fn get_replay_status(&mut self) -> CallOutcome {
        CallOutcome::from_text(self.core.get_replay_status())
    }

    /// Hands over the outcome of `BridgeCore::close_replay`.
    pub fn close_replay(&mut self) -> CallOutcome {
        CallOutcome::from_nothing(self.core.close_replay())
    }

    /// Hands over the outcome of `BridgeCore::record_staff_dispatch`.
    pub fn record_staff_dispatch(&mut self, request_json: &str) -> CallOutcome {
        CallOutcome::from_nothing(self.core.record_staff_dispatch(request_json))
    }

    /// Hands over the outcome of `BridgeCore::set_memory_envelope`.
    pub fn set_memory_envelope(&mut self, side_id: &str, memory_bank_json: &str) -> CallOutcome {
        CallOutcome::from_nothing(self.core.set_memory_envelope(side_id, memory_bank_json))
    }

    /// Hands over the outcome of `BridgeCore::get_staff_records`.
    pub fn get_staff_records(&mut self, request_json: &str) -> CallOutcome {
        CallOutcome::from_text(self.core.get_staff_records(request_json))
    }
}
