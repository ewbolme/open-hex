//! The typed methods of the scenario slot (design §2.2.4).

use crate::BridgeCore;
use crate::BridgeError;
use crate::request_json::to_json;
use crate::scenario_slot::ScenarioSlot;

impl BridgeCore {
    /// Loads a scenario from the bytes of an `.openhex` archive and returns its
    /// `ScenarioSummaryDto`. The live match and the replay are closed.
    ///
    /// # Errors
    ///
    /// `SCENARIO_LOAD_FAILED` when the archive is refused; the slots then stay as they were.
    pub fn load_scenario(&mut self, archive: &[u8]) -> Result<String, BridgeError> {
        let scenario = ScenarioSlot::from_archive(archive)?;
        let summary_json = to_json(scenario.summary())?;
        self.replace_scenario(scenario);
        Ok(summary_json)
    }

    /// Puts a scenario into the slot and closes the match and the replay that used the old one.
    pub(crate) fn replace_scenario(&mut self, scenario: ScenarioSlot) {
        self.scenario = Some(scenario);
        self.live_match = None;
        self.replay = None;
    }

    /// Returns the `ScenarioSummaryDto` of the loaded scenario.
    ///
    /// # Errors
    ///
    /// `SCENARIO_NOT_LOADED` when no scenario is loaded.
    pub fn get_scenario_summary(&mut self) -> Result<String, BridgeError> {
        to_json(self.scenario()?.summary())
    }

    /// Returns the `ScenarioReferenceDto` of the loaded scenario.
    ///
    /// # Errors
    ///
    /// `SCENARIO_NOT_LOADED` when no scenario is loaded.
    pub fn get_scenario_reference(&mut self) -> Result<String, BridgeError> {
        to_json(self.scenario()?.reference())
    }

    /// Returns the `AssetManifest` of the loaded pack, or the JSON text `null` for a pack without
    /// art.
    ///
    /// # Errors
    ///
    /// `SCENARIO_NOT_LOADED` when no scenario is loaded.
    pub fn get_asset_manifest(&mut self) -> Result<String, BridgeError> {
        to_json(&self.scenario()?.asset_manifest())
    }

    /// Returns the PNG file of one atlas of the loaded pack.
    ///
    /// # Errors
    ///
    /// `SCENARIO_NOT_LOADED` when no scenario is loaded, `ASSET_NOT_FOUND` when the manifest has
    /// no atlas of that name.
    pub fn get_asset_png(&mut self, atlas_id: &str) -> Result<Vec<u8>, BridgeError> {
        self.scenario()?.asset_png(atlas_id)
    }
}
