//! Requests and reports of the live match slot: start, status, save and turn bundles.

use fog_of_war::TurnExecutionStage;
use scenario_schema::{MajorPowerId, PlayableSide, SideId};
use serde::{Deserialize, Deserializer, Serialize};
use sim_core::{DigestHex, SafeI64};
use tactical_executor::MatchSeedHex;

/// `StartMatchRequestDto` of design §2.7.1.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct StartMatchRequestDto {
    /// Seed of the match.
    pub match_seed: MatchSeedHex,
    /// The sides played on this host: at least one, each playable, none twice.
    pub local_sides: Vec<SideId>,
    /// Identifier of the match; required when not every playable side is local.
    #[serde(default)]
    #[cfg_attr(feature = "codegen", ts(optional))]
    pub match_id: Option<String>,
}

/// The victory points of both playable sides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct VictoryPointsDto {
    /// Points of the Allies.
    pub allies: SafeI64,
    /// Points of the Axis.
    pub axis: SafeI64,
}

/// `MatchStatusDto` of design §2.7.1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct MatchStatusDto {
    /// Identifier of the match.
    pub match_id: String,
    /// Seed of the match.
    pub match_seed: MatchSeedHex,
    /// The sides played on this host.
    pub local_sides: Vec<SideId>,
    /// Number of closed power turns.
    pub turn_seq: u32,
    /// The round being played.
    pub turn: u32,
    /// The side whose power is active.
    pub active_side_id: SideId,
    /// The power whose turn it is.
    pub active_power: MajorPowerId,
    /// The stage of the open turn.
    pub stage: TurnExecutionStage,
    /// Recorded steps of the open turn.
    pub open_turn_steps: u32,
    /// The match has ended and its last turn is closed.
    pub sealed: bool,
    /// The side that won, when the match has ended.
    pub victor: Option<PlayableSide>,
    /// Victory points; `null` during the strategic stage, when the engine gives none.
    pub victory_points: Option<VictoryPointsDto>,
    /// The view epoch of the live match (design §2.4.1).
    pub view_epoch: u32,
}

/// `LoadMatchRequestDto` of design §2.7.1.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct LoadMatchRequestDto {
    /// The sides played on this host.
    pub local_sides: Vec<SideId>,
    /// Start at the clean boundary and drop the orders of the open turn.
    // The doc comment above is part of the generated schema, so it says nothing of `null`.
    #[serde(default, deserialize_with = "absent_or_null_as_false")]
    #[cfg_attr(feature = "codegen", ts(optional, as = "Option<bool>"))]
    pub discard_draft: bool,
}

/// Reads an optional flag: absent, `null` and `false` mean the same (design §2.2.2).
fn absent_or_null_as_false<'de, Source: Deserializer<'de>>(
    source: Source,
) -> Result<bool, Source::Error> {
    Ok(Option::<bool>::deserialize(source)?.unwrap_or(false))
}

/// `LoadMatchReportDto` of design §2.7.1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct LoadMatchReportDto {
    /// Steps of the draft that were applied again.
    pub draft_steps_applied: u32,
    /// Steps of the draft that the engine refused.
    pub draft_steps_dropped: u32,
    /// Staff dispatches of the draft that could not be stored.
    pub draft_records_dropped: u32,
    /// The file had a draft and the request dropped it.
    pub draft_discarded: bool,
    /// Hash of the state after loading.
    pub state_hash: DigestHex,
    /// Whether that hash is the one the draft was saved with.
    pub state_hash_matches: bool,
    /// The match after loading.
    pub status: MatchStatusDto,
}

/// `SaveSummaryDto` of design §2.7.1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct SaveSummaryDto {
    /// The file holds the orders of an open turn.
    pub has_draft: bool,
    /// Version of the save format of `match_protocol`.
    pub protocol_version: String,
    /// Version of the rules the match is played with.
    pub ruleset_version: String,
    /// Digest of the scenario the match needs.
    pub scenario_bundle_hash: DigestHex,
    /// Identifier of the match.
    pub match_id: String,
    /// Seed of the match.
    pub match_seed: MatchSeedHex,
    /// Number of closed power turns.
    pub turn_seq: u32,
    /// The side that won, when the match has ended.
    pub victor: Option<PlayableSide>,
}

/// What importing a turn bundle did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ImportOutcomeDto {
    /// The turn was applied.
    Applied,
    /// The match already had this turn.
    AlreadyApplied,
}

/// `ImportTurnBundleReportDto` of design §2.7.1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct ImportTurnBundleReportDto {
    /// What the import did.
    pub outcome: ImportOutcomeDto,
    /// The match afterward.
    pub status: MatchStatusDto,
}

/// `MemoryStatisticsDto` of design §2.7.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct MemoryStatisticsDto {
    /// Size of the module's linear memory in pages of 65,536 bytes; 0 outside WebAssembly.
    pub linear_memory_pages: u32,
}
