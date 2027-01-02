//! What a setup screen shows of a loaded scenario.

use scenario_schema::{MajorPowerId, PlayableSide, SideId};
use serde::Serialize;
use sim_core::DigestHex;

/// The campaign calendar of a scenario, as in `scenario_schema::CalendarSpec`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct CalendarDto {
    /// Year of the first round.
    pub start_year: i32,
    /// Month of the first round, from 1.
    pub start_month: u8,
    /// Day of the first round, from 1.
    pub start_day: u8,
    /// Calendar days that pass in one round.
    pub days_per_round: u16,
    /// Number of rounds after which the campaign ends.
    pub max_rounds: u32,
}

/// One side of a scenario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct ScenarioSideDto {
    /// Identifier of the side.
    pub side_id: SideId,
    /// Which of the two playable sides it is; `null` for a neutral side.
    pub playable_side: Option<PlayableSide>,
}

/// One major power of a scenario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct ScenarioMajorPowerDto {
    /// Identifier of the power.
    pub major_power_id: MajorPowerId,
    /// The side it belongs to.
    pub side_id: SideId,
    /// Whether it is at war when the scenario starts.
    pub initial_belligerent: bool,
}

/// The part of the asset manifest in which a warning was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
#[allow(missing_docs)]
pub enum AssetOverrideSectionDto {
    TerrainOverrides,
    UnitOverrides,
    StampOverrides,
}

impl From<scenario_schema::AssetOverrideSection> for AssetOverrideSectionDto {
    fn from(section: scenario_schema::AssetOverrideSection) -> Self {
        use scenario_schema::AssetOverrideSection as Upstream;
        match section {
            Upstream::TerrainOverrides => Self::TerrainOverrides,
            Upstream::UnitOverrides => Self::UnitOverrides,
            Upstream::StampOverrides => Self::StampOverrides,
        }
    }
}

/// A fault of a pack that did not stop it from loading.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScenarioWarningDto {
    /// An override of the asset manifest names a sprite key the scenario does not have.
    UnknownSpriteKey {
        /// The part of the manifest.
        section: AssetOverrideSectionDto,
        /// Position of the override in that part, from 0.
        index: u32,
    },
}

/// `ScenarioSummaryDto` of design §2.7.1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct ScenarioSummaryDto {
    /// Identifier of the scenario.
    pub scenario_id: String,
    /// Name to show to a player.
    pub display_name: String,
    /// SHA-256 digest of the gameplay data of the pack.
    pub bundle_hash: DigestHex,
    /// Version of the pack format.
    pub schema_version: String,
    /// Version of the rules the pack was written for.
    pub ruleset_version: String,
    /// License text of the pack, when it names one.
    pub license: Option<String>,
    /// Attribution text of the pack, when it names one.
    pub attribution: Option<String>,
    /// Width of the map in hexes.
    pub map_width: u16,
    /// Height of the map in hexes.
    pub map_height: u16,
    /// The campaign calendar.
    pub calendar: CalendarDto,
    /// Every side, in identifier order.
    pub sides: Vec<ScenarioSideDto>,
    /// Every major power, in identifier order.
    pub major_powers: Vec<ScenarioMajorPowerDto>,
    /// Whether the pack has art of its own.
    pub has_assets: bool,
    /// Faults that did not stop the pack from loading.
    pub warnings: Vec<ScenarioWarningDto>,
}
