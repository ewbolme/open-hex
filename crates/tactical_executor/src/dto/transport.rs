//! Shared `EngineTransport` wire request, response, summary, and error envelopes
//! (`design.md` §2.2.2, enforcing `serde-rs/serde#2294` empty-object unknown-field rejection).

use fog_of_war::{
    CombatReport, CombatReportLog, FilteredDomainEvent, FowErrorCode, FowView, TheaterFowSlice,
    TurnEventLog, TurnExecutionStage, ValidationError,
};
use serde::{Deserialize, Deserializer, Serialize};
use sim_core::{
    CommandNodeId, DigestHex, MajorPowerId, PlayableSide, RoleTopology, SideId, TurnAction,
};

use super::execution::{Stage2aDeltaSummary, TacticalExecuteRequest, TacticalExecuteResponse};
use super::seed::MatchSeedHex;

/// Strict empty-object marker enforcing `deny_unknown_fields` on parameterless tagged variants
/// (`serde-rs/serde#2294`).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyObject {}

/// Source specification for loading a scenario into [`crate::EngineTransportHost`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ScenarioLoadSource {
    /// Unpacked scenario directory path (native-only; rejected with `UnsupportedOperation` on `wasm32`).
    DirectoryPath {
        /// Local filesystem path to the unpacked scenario directory.
        path: String,
    },
    /// Target-agnostic RFC 4648 base64-encoded `.openhex` ZIP archive (`<= 23 MiB` decoded).
    OpenHexArchiveBase64 {
        /// Strict standard base64 payload of the `.openhex` archive bytes.
        openhex_base64: String,
    },
}

/// Compact summary of the active engine session returned over `EngineTransport`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct EngineStateSummary {
    /// Current 1-based campaign turn number.
    pub turn: u32,
    /// Currently active playable side.
    pub active_side: PlayableSide,
    /// Currently active playable side identifier.
    pub active_side_id: SideId,
    /// Currently active major power identifier.
    pub active_power: MajorPowerId,
    /// Permanent campaign victor once declared.
    pub victor: Option<PlayableSide>,
    /// Current monotonic turn execution stage.
    pub stage: TurnExecutionStage,
    /// Canonical SHA-256 digest of the loaded `ScenarioBundle`.
    pub scenario_bundle_hash: DigestHex,
    /// Canonical SHA-256 digest of the current `WorldState`.
    pub state_hash: DigestHex,
    /// Coordinate-free command-staff `RoleTopology`.
    pub role_topology: RoleTopology,
}

/// Wire projection of a single committed action's active-side outputs and new state hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ApplyActionWireResult {
    /// Filtered domain events visible to the active side.
    pub events: Vec<FilteredDomainEvent>,
    /// Filtered combat reports visible to the active side.
    pub combat_reports: Vec<CombatReport>,
    /// `true` iff live execution expanded active-side visibility.
    pub visibility_expanded: bool,
    /// Canonical `WorldStateHash` immediately following the committed action.
    pub state_hash: DigestHex,
}

/// Wire projection of `SimulationEngine::end_turn` outputs and resulting state hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct EndTurnWireResult {
    /// 1-based turn number of the completed turn.
    pub completed_turn: u32,
    /// Major power whose turn completed.
    pub completed_power: MajorPowerId,
    /// Playable side identifier of `completed_power`.
    pub completed_side_id: SideId,
    /// `true` iff end-of-side-half transient reveal clearing occurred.
    pub transient_reveals_cleared: bool,
    /// Filtered turn event log snapshot for `completed_side_id`.
    pub turn_event_log: TurnEventLog,
    /// Filtered combat report log snapshot for `completed_side_id`.
    pub combat_reports: CombatReportLog,
    /// Next 1-based campaign turn number.
    pub next_turn: u32,
    /// Next active playable side.
    pub next_active_side: PlayableSide,
    /// Next active major power identifier.
    pub next_active_power: MajorPowerId,
    /// Canonical `WorldStateHash` immediately after turn advancement.
    pub state_hash: DigestHex,
}

/// Closed machine-readable error codes returned over `EngineTransport`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EngineTransportErrorCode {
    /// Client `abi_version` did not match `PROTOCOL_ABI_VERSION`.
    AbiMismatch,
    /// Match-scoped request was issued before `InitMatch` succeeded.
    MatchNotInitialized,
    /// Malformed request framing, invalid UTF-8, blank line, bad path, or mismatched seed.
    InvalidRequest,
    /// Request line or base64 `.openhex` payload exceeded configured byte ceilings.
    FramingLimitExceeded,
    /// Scenario directory/archive loading, base64 decoding, or engine initialization failed.
    ScenarioLoadFailed,
    /// Operation is unsupported on this target or host factory (`DirectoryPath` on `wasm32`, `NoEngineFactory`).
    UnsupportedOperation,
    /// `ValidateAction` or `ApplyAction` rejected an illegal `TurnAction`.
    ValidationFailed,
    /// Underlying `SimulationEngine` returned a `FowError`.
    EngineError,
    /// `TacticalExecutor` returned a zero-mutation pre-validation `TacticalError`.
    TacticalError,
}

/// Strictly non-reflecting wire error returned by [`crate::EngineTransportHost`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct EngineTransportError {
    /// Machine-readable transport error code.
    pub code: EngineTransportErrorCode,
    /// Structured action validation error when `code == ValidationFailed`.
    pub validation_error: Option<ValidationError>,
    /// Underlying Fog-of-War error code when applicable.
    pub fow_error_code: Option<FowErrorCode>,
    /// Static non-reflecting diagnostic message.
    pub message: String,
}

/// Tagged request envelope shared by `open-hex-stdio-host` and Cut 14 `wasm_bridge`.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[cfg_attr(feature = "codegen", schemars(deny_unknown_fields))]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum EngineTransportRequest {
    /// Queries the server's compiled `PROTOCOL_ABI_VERSION`.
    AbiVersion,
    /// Atomically loads a scenario and initializes a new match session.
    InitMatch {
        /// Client protocol ABI version that must match `PROTOCOL_ABI_VERSION`.
        abi_version: String,
        /// Scenario directory path or base64-encoded `.openhex` archive.
        source: ScenarioLoadSource,
        /// Canonical 16-char hex 64-bit match seed.
        match_seed: MatchSeedHex,
    },
    /// Queries the current match state summary.
    GetStateSummary,
    /// Queries a side-scoped full `FowView` (defaulting `side_id: None` to `active_side_id`).
    GetFowView {
        /// Optional viewing side identifier (`None` defaults to `active_side_id`).
        side_id: Option<SideId>,
    },
    /// Queries a dynamically AO-bounded `TheaterFowSlice`.
    GetTheaterFowSlice {
        /// Optional viewing side identifier (`None` defaults to `active_side_id`).
        side_id: Option<SideId>,
        /// Target major power owning `theater_command_id`.
        major_power_id: MajorPowerId,
        /// Target `TheaterBranchCommand` identifier.
        theater_command_id: CommandNodeId,
        /// Optional AO margin override in hexes (`None` uses engine default).
        ao_margin_hexes: Option<u8>,
    },
    /// Queries filtered turn event and combat report logs for a side.
    GetTurnLogs {
        /// Optional viewing side identifier (`None` defaults to `active_side_id`).
        side_id: Option<SideId>,
    },
    /// Enters `TurnExecutionStage::Stage2Strategic`.
    BeginStage2,
    /// Computes the live own-side `Stage2aDeltaSummary` during Stage 2.
    GetStage2DeltaSummary,
    /// Exits Stage 2 into `LiveExecution`, returning the refreshed `FowView` and final delta summary.
    FinishStage2,
    /// Validates a `TurnAction` read-only with zero world mutation.
    ValidateAction {
        /// Candidate turn action to validate.
        action: TurnAction,
    },
    /// Validates and commits a `TurnAction`.
    ApplyAction {
        /// Turn action to apply.
        action: TurnAction,
    },
    /// Executes a Stage 3 theater plan through the configured `TacticalExecutor`.
    ExecuteTheaterPlan {
        /// Theater execution request payload.
        request: TacticalExecuteRequest,
    },
    /// Completes the active major power's turn and advances turn order.
    EndTurn,
    /// Requests clean host shutdown.
    Shutdown,
}

/// Private wire deserialization helper enforcing `deny_unknown_fields` on all parameterless
/// [`EngineTransportRequest`] variants (`serde-rs/serde#2294`).
#[allow(clippy::large_enum_variant)]
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum EngineTransportRequestWire {
    /// Wire form of `AbiVersion`.
    AbiVersion(EmptyObject),
    /// Wire form of `InitMatch`.
    InitMatch {
        abi_version: String,
        source: ScenarioLoadSource,
        match_seed: MatchSeedHex,
    },
    /// Wire form of `GetStateSummary`.
    GetStateSummary(EmptyObject),
    /// Wire form of `GetFowView`.
    GetFowView { side_id: Option<SideId> },
    /// Wire form of `GetTheaterFowSlice`.
    GetTheaterFowSlice {
        side_id: Option<SideId>,
        major_power_id: MajorPowerId,
        theater_command_id: CommandNodeId,
        ao_margin_hexes: Option<u8>,
    },
    /// Wire form of `GetTurnLogs`.
    GetTurnLogs { side_id: Option<SideId> },
    /// Wire form of `BeginStage2`.
    BeginStage2(EmptyObject),
    /// Wire form of `GetStage2DeltaSummary`.
    GetStage2DeltaSummary(EmptyObject),
    /// Wire form of `FinishStage2`.
    FinishStage2(EmptyObject),
    /// Wire form of `ValidateAction`.
    ValidateAction { action: TurnAction },
    /// Wire form of `ApplyAction`.
    ApplyAction { action: TurnAction },
    /// Wire form of `ExecuteTheaterPlan`.
    ExecuteTheaterPlan { request: TacticalExecuteRequest },
    /// Wire form of `EndTurn`.
    EndTurn(EmptyObject),
    /// Wire form of `Shutdown`.
    Shutdown(EmptyObject),
}

impl From<EngineTransportRequestWire> for EngineTransportRequest {
    fn from(wire: EngineTransportRequestWire) -> Self {
        match wire {
            EngineTransportRequestWire::AbiVersion(EmptyObject {}) => Self::AbiVersion,
            EngineTransportRequestWire::InitMatch {
                abi_version,
                source,
                match_seed,
            } => Self::InitMatch {
                abi_version,
                source,
                match_seed,
            },
            EngineTransportRequestWire::GetStateSummary(EmptyObject {}) => Self::GetStateSummary,
            EngineTransportRequestWire::GetFowView { side_id } => Self::GetFowView { side_id },
            EngineTransportRequestWire::GetTheaterFowSlice {
                side_id,
                major_power_id,
                theater_command_id,
                ao_margin_hexes,
            } => Self::GetTheaterFowSlice {
                side_id,
                major_power_id,
                theater_command_id,
                ao_margin_hexes,
            },
            EngineTransportRequestWire::GetTurnLogs { side_id } => Self::GetTurnLogs { side_id },
            EngineTransportRequestWire::BeginStage2(EmptyObject {}) => Self::BeginStage2,
            EngineTransportRequestWire::GetStage2DeltaSummary(EmptyObject {}) => {
                Self::GetStage2DeltaSummary
            }
            EngineTransportRequestWire::FinishStage2(EmptyObject {}) => Self::FinishStage2,
            EngineTransportRequestWire::ValidateAction { action } => {
                Self::ValidateAction { action }
            }
            EngineTransportRequestWire::ApplyAction { action } => Self::ApplyAction { action },
            EngineTransportRequestWire::ExecuteTheaterPlan { request } => {
                Self::ExecuteTheaterPlan { request }
            }
            EngineTransportRequestWire::EndTurn(EmptyObject {}) => Self::EndTurn,
            EngineTransportRequestWire::Shutdown(EmptyObject {}) => Self::Shutdown,
        }
    }
}

impl<'de> Deserialize<'de> for EngineTransportRequest {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        EngineTransportRequestWire::deserialize(deserializer).map(Self::from)
    }
}

/// Tagged response envelope returned by [`crate::EngineTransportHost`].
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[cfg_attr(feature = "codegen", schemars(deny_unknown_fields))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EngineTransportResponse {
    /// Response to `AbiVersion`.
    AbiVersion {
        /// Compiled 64-character lowercase hex `PROTOCOL_ABI_VERSION`.
        abi_version: String,
    },
    /// Response to `InitMatch` and `GetStateSummary`.
    StateSummary {
        /// Current engine session summary.
        summary: EngineStateSummary,
    },
    /// Response to `GetFowView`.
    FowView {
        /// Projected side-scoped `FowView`.
        view: FowView,
    },
    /// Response to `GetTheaterFowSlice`.
    TheaterFowSlice {
        /// Projected dynamically AO-bounded `TheaterFowSlice`.
        slice: TheaterFowSlice,
    },
    /// Response to `GetTurnLogs`.
    TurnLogs {
        /// Filtered turn event log snapshot.
        turn_event_log: TurnEventLog,
        /// Filtered combat report log snapshot.
        combat_reports: CombatReportLog,
    },
    /// Response to `BeginStage2`.
    Stage2Started {
        /// Updated engine session summary in `Stage2Strategic`.
        summary: EngineStateSummary,
    },
    /// Response to `GetStage2DeltaSummary`.
    Stage2Delta {
        /// Own-side Stage 2a delta summary.
        delta: Stage2aDeltaSummary,
    },
    /// Response to `FinishStage2`.
    Stage2Finished {
        /// Post-Stage-2 refreshed active-side `FowView`.
        view: FowView,
        /// Final own-side Stage 2a delta summary.
        delta: Stage2aDeltaSummary,
    },
    /// Response to a succeeding `ValidateAction`.
    ValidationOk,
    /// Response to a succeeding `ApplyAction`.
    ActionApplied {
        /// Committed action outputs and updated state hash.
        result: ApplyActionWireResult,
    },
    /// Response to `ExecuteTheaterPlan` (including partial-commit `halted_error` completions).
    TheaterPlanExecuted {
        /// Theater execution response payload.
        result: TacticalExecuteResponse,
    },
    /// Response to `EndTurn`.
    TurnEnded {
        /// Completed-turn snapshots and next-turn cursor.
        result: EndTurnWireResult,
    },
    /// Response to `Shutdown`.
    ShutdownAck,
    /// Non-reflecting error response.
    Error {
        /// Structured transport error payload.
        error: EngineTransportError,
    },
}

/// Private wire deserialization helper enforcing `deny_unknown_fields` on all parameterless
/// [`EngineTransportResponse`] variants (`serde-rs/serde#2294`).
#[allow(clippy::large_enum_variant)]
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum EngineTransportResponseWire {
    /// Wire form of `AbiVersion`.
    AbiVersion { abi_version: String },
    /// Wire form of `StateSummary`.
    StateSummary { summary: EngineStateSummary },
    /// Wire form of `FowView`.
    FowView { view: FowView },
    /// Wire form of `TheaterFowSlice`.
    TheaterFowSlice { slice: TheaterFowSlice },
    /// Wire form of `TurnLogs`.
    TurnLogs {
        turn_event_log: TurnEventLog,
        combat_reports: CombatReportLog,
    },
    /// Wire form of `Stage2Started`.
    Stage2Started { summary: EngineStateSummary },
    /// Wire form of `Stage2Delta`.
    Stage2Delta { delta: Stage2aDeltaSummary },
    /// Wire form of `Stage2Finished`.
    Stage2Finished {
        view: FowView,
        delta: Stage2aDeltaSummary,
    },
    /// Wire form of `ValidationOk`.
    ValidationOk(EmptyObject),
    /// Wire form of `ActionApplied`.
    ActionApplied { result: ApplyActionWireResult },
    /// Wire form of `TheaterPlanExecuted`.
    TheaterPlanExecuted { result: TacticalExecuteResponse },
    /// Wire form of `TurnEnded`.
    TurnEnded { result: EndTurnWireResult },
    /// Wire form of `ShutdownAck`.
    ShutdownAck(EmptyObject),
    /// Wire form of `Error`.
    Error { error: EngineTransportError },
}

impl From<EngineTransportResponseWire> for EngineTransportResponse {
    fn from(wire: EngineTransportResponseWire) -> Self {
        match wire {
            EngineTransportResponseWire::AbiVersion { abi_version } => {
                Self::AbiVersion { abi_version }
            }
            EngineTransportResponseWire::StateSummary { summary } => Self::StateSummary { summary },
            EngineTransportResponseWire::FowView { view } => Self::FowView { view },
            EngineTransportResponseWire::TheaterFowSlice { slice } => {
                Self::TheaterFowSlice { slice }
            }
            EngineTransportResponseWire::TurnLogs {
                turn_event_log,
                combat_reports,
            } => Self::TurnLogs {
                turn_event_log,
                combat_reports,
            },
            EngineTransportResponseWire::Stage2Started { summary } => {
                Self::Stage2Started { summary }
            }
            EngineTransportResponseWire::Stage2Delta { delta } => Self::Stage2Delta { delta },
            EngineTransportResponseWire::Stage2Finished { view, delta } => {
                Self::Stage2Finished { view, delta }
            }
            EngineTransportResponseWire::ValidationOk(EmptyObject {}) => Self::ValidationOk,
            EngineTransportResponseWire::ActionApplied { result } => Self::ActionApplied { result },
            EngineTransportResponseWire::TheaterPlanExecuted { result } => {
                Self::TheaterPlanExecuted { result }
            }
            EngineTransportResponseWire::TurnEnded { result } => Self::TurnEnded { result },
            EngineTransportResponseWire::ShutdownAck(EmptyObject {}) => Self::ShutdownAck,
            EngineTransportResponseWire::Error { error } => Self::Error { error },
        }
    }
}

impl<'de> Deserialize<'de> for EngineTransportResponse {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        EngineTransportResponseWire::deserialize(deserializer).map(Self::from)
    }
}
