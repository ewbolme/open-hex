//! The scenario slot: one loaded pack with what the bridge answers from it.

use std::sync::Arc;

use scenario_schema::{
    AssetManifest, LoadedScenario, MajorPowerId, PlayableSide, ScenarioWarning, SideDef, SideId,
    ValidatedAssets,
};
use sim_core::{DigestHex, StaticScenario};

use crate::BridgeError;
use crate::dto::error::BridgeErrorCode;
use crate::dto::scenario::{
    CalendarDto, ScenarioMajorPowerDto, ScenarioSideDto, ScenarioSummaryDto, ScenarioWarningDto,
};
use crate::dto::scenario_reference::ScenarioReferenceDto;
use crate::reference_data::build_scenario_reference;

/// A loaded scenario: the engine's form of it and the answers that never change.
#[derive(Debug)]
pub(crate) struct ScenarioSlot {
    /// The form the engine plays on.
    static_scenario: Arc<StaticScenario>,
    /// What a setup screen shows.
    summary: ScenarioSummaryDto,
    /// The constant public data.
    reference: ScenarioReferenceDto,
    /// The art of the pack, when it has any.
    assets: Option<ValidatedAssets>,
}

impl ScenarioSlot {
    /// Loads a scenario from the bytes of an `.openhex` archive.
    ///
    /// # Errors
    ///
    /// `SCENARIO_LOAD_FAILED`, with the loader's details when the loader refused the archive.
    pub(crate) fn from_archive(archive: &[u8]) -> Result<Self, BridgeError> {
        let loaded = scenario_schema::load_from_zip_bytes(archive)
            .map_err(|error| BridgeError::scenario_load_failed(&error))?;
        Self::from_loaded(loaded)
    }

    /// Takes a pack that the loader accepted.
    ///
    /// # Errors
    ///
    /// `SCENARIO_LOAD_FAILED` when a figure of the pack is too large for JavaScript, or when the
    /// engine cannot use the pack.
    pub(crate) fn from_loaded(loaded: LoadedScenario) -> Result<Self, BridgeError> {
        let summary = summarize(&loaded);
        let reference = build_scenario_reference(&loaded.bundle)?;
        let static_scenario = StaticScenario::from_bundle(loaded.bundle)
            .map_err(|_| BridgeError::new(BridgeErrorCode::ScenarioLoadFailed))?;
        Ok(Self {
            static_scenario,
            summary,
            reference,
            assets: loaded.assets,
        })
    }

    /// Returns the form of the scenario that the engine plays on.
    pub(crate) fn static_scenario(&self) -> &Arc<StaticScenario> {
        &self.static_scenario
    }

    /// Returns what a setup screen shows.
    pub(crate) fn summary(&self) -> &ScenarioSummaryDto {
        &self.summary
    }

    /// Returns the constant public data.
    pub(crate) fn reference(&self) -> &ScenarioReferenceDto {
        &self.reference
    }

    /// Returns the asset manifest of the pack, when it has art.
    pub(crate) fn asset_manifest(&self) -> Option<&AssetManifest> {
        self.assets.as_ref().map(|assets| &assets.manifest)
    }

    /// Returns the PNG file of one atlas.
    ///
    /// # Errors
    ///
    /// `ASSET_NOT_FOUND` when the pack has no art or no atlas of that name.
    pub(crate) fn asset_png(&self, atlas_id: &str) -> Result<Vec<u8>, BridgeError> {
        let png_file = self.assets.as_ref().and_then(|assets| {
            let atlas = assets.manifest.atlases.get(atlas_id)?;
            assets.png_blobs.get(&atlas.path)
        });
        png_file
            .cloned()
            .ok_or_else(|| BridgeError::new(BridgeErrorCode::AssetNotFound))
    }

    /// Lists the playable sides, in identifier order.
    pub(crate) fn playable_sides(&self) -> Vec<SideId> {
        let sides = self.summary.sides.iter();
        sides
            .filter(|side| side.playable_side.is_some())
            .map(|side| side.side_id.clone())
            .collect()
    }

    /// Returns the identifier of the side that plays as `playable_side`.
    pub(crate) fn side_playing_as(&self, playable_side: PlayableSide) -> Option<&SideId> {
        let mut sides = self.summary.sides.iter();
        sides
            .find(|side| side.playable_side == Some(playable_side))
            .map(|side| &side.side_id)
    }

    /// Lists the major powers of one side, in identifier order.
    pub(crate) fn major_powers_of<'slot>(
        &'slot self,
        side_id: &'slot SideId,
    ) -> impl Iterator<Item = &'slot MajorPowerId> {
        let major_powers = self.summary.major_powers.iter();
        major_powers
            .filter(move |power| &power.side_id == side_id)
            .map(|power| &power.major_power_id)
    }
}

/// Builds what a setup screen shows of a loaded pack.
fn summarize(loaded: &LoadedScenario) -> ScenarioSummaryDto {
    let bundle = &loaded.bundle;
    let calendar = bundle.meta.calendar;
    let sides = bundle.factions.sides.iter().map(|(side_id, definition)| {
        let playable_side = match definition {
            SideDef::Playable { side } => Some(*side),
            SideDef::Neutral => None,
        };
        ScenarioSideDto {
            side_id: side_id.clone(),
            playable_side,
        }
    });
    let major_powers = bundle.factions.major_powers.iter();
    let warnings = loaded.warnings.iter().map(|warning| match warning {
        ScenarioWarning::UnknownSpriteKey { section, index } => {
            ScenarioWarningDto::UnknownSpriteKey {
                section: (*section).into(),
                index: *index,
            }
        }
    });
    ScenarioSummaryDto {
        scenario_id: bundle.meta.scenario_id.clone(),
        display_name: loaded.metadata.display_name.clone(),
        bundle_hash: DigestHex(loaded.bundle_hash.0),
        schema_version: bundle.meta.schema_version.clone(),
        ruleset_version: bundle.meta.ruleset_version.clone(),
        license: loaded.metadata.license.clone(),
        attribution: loaded.metadata.attribution.clone(),
        map_width: bundle.map.width,
        map_height: bundle.map.height,
        calendar: CalendarDto {
            start_year: calendar.start_year,
            start_month: calendar.start_month,
            start_day: calendar.start_day,
            days_per_round: calendar.days_per_round,
            max_rounds: calendar.max_rounds,
        },
        sides: sides.collect(),
        major_powers: major_powers
            .map(|(major_power_id, definition)| ScenarioMajorPowerDto {
                major_power_id: major_power_id.clone(),
                side_id: definition.side_id.clone(),
                initial_belligerent: definition.initial_belligerent,
            })
            .collect(),
        has_assets: loaded.assets.is_some(),
        warnings: warnings.collect(),
    }
}
