//! The error that every typed method of the bridge reports, with the codes of the crates below it.

use fog_of_war::FowErrorCode;
use serde::Serialize;

/// Declares a wire enum that mirrors the codes of an upstream error type which has no generated
/// form, with a conversion that stops compiling when the upstream type gains a code.
macro_rules! mirrored_code_enum {
    (
        $(#[$meta:meta])*
        $name:ident mirrors $upstream:path { $($variant:ident),+ $(,)? }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
        #[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
        #[serde(rename_all = "SCREAMING_SNAKE_CASE")]
        #[allow(missing_docs)]
        pub enum $name {
            $($variant),+
        }

        impl From<$upstream> for $name {
            fn from(code: $upstream) -> Self {
                use $upstream as Upstream;
                match code {
                    $(Upstream::$variant => Self::$variant),+
                }
            }
        }
    };
}

mirrored_code_enum!(
    /// The codes of `scenario_schema::ErrorCode`.
    ScenarioErrorCode mirrors scenario_schema::ErrorCode {
        MissingManifest, AmbiguousManifest, VersionMismatch, UnsupportedFormat, PathInvalid,
        SymlinkRejected, CaseCollision, DuplicateEntry, StrayFile, SizeLimitExceeded,
        EntryLimitExceeded, DuplicateKey, UnknownField, ParseError, InvalidAsset,
        ValidationFailed, IoError, UsageError,
    }
);

mirrored_code_enum!(
    /// The codes of `match_protocol::MatchProtocolErrorCode`.
    MatchProtocolCode mirrors match_protocol::MatchProtocolErrorCode {
        InvalidFormat, IncompatibleVersion, ScenarioMismatch, MatchMismatch, HashChainCorrupted,
        StateHashMismatch, MemoryDigestMismatch, CredentialRejected, UnknownTurn,
        ReplayTurnOutOfRange, IdempotencyConflict, InvalidBoundary, SessionPoisoned,
        SerializationError, CompressionError, EngineError, IntegerOverflow,
    }
);

mirrored_code_enum!(
    /// The codes of `standard_ai::StandardAiErrorCode`.
    StandardAiCode mirrors standard_ai::StandardAiErrorCode {
        MatchEnded, NotActivePower, UnknownTheater, EngineFault, TacticalFault, IntegerOverflow,
        DuplicateJob, GameDidNotEnd, ReplayMismatch, ScenarioLoad, WorkerFailed,
    }
);

/// Every code of a bridge error (design §2.7.2). The first four are used only by the TypeScript
/// wrapper; they are listed here so that one generated type holds the whole list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BridgeErrorCode {
    /// The `.wasm` file could not be fetched, compiled or instantiated.
    ModuleLoadFailed,
    /// Module and TypeScript types come from different builds.
    AbiMismatch,
    /// This call or an earlier one trapped.
    InstanceDead,
    /// The instance or the transport handle was freed or retired.
    InstanceFreed,
    /// The input is malformed, has an unknown field, or breaks a rule of its type.
    InvalidRequest,
    /// No scenario is loaded.
    ScenarioNotLoaded,
    /// No live match is open.
    MatchNotOpen,
    /// No replay is open.
    ReplayNotOpen,
    /// The archive was refused.
    ScenarioLoadFailed,
    /// The manifest has no such atlas.
    AssetNotFound,
    /// The side named, or the active side, is not played on this host.
    SideNotLocal,
    /// The side, power or turn of a planner request is not the active one.
    NotActiveTurn,
    /// The match has a victor and takes no more orders.
    MatchEnded,
    /// A replay was asked of a match that has not ended.
    ReplayNotFinished,
    /// The file is neither save form, or its draft cannot be used.
    SaveFormatInvalid,
    /// The file is over the size limit.
    SaveTooLarge,
    /// A view was refused.
    FowError,
    /// `match_protocol` refused.
    MatchProtocolError,
    /// The AI failed and its turn could not be closed.
    StandardAiError,
    /// The engine failed outside the other cases.
    EngineError,
    /// A result could not be written as JSON.
    InternalError,
}

impl BridgeErrorCode {
    /// Returns the code as it is written on the wire.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ModuleLoadFailed => "MODULE_LOAD_FAILED",
            Self::AbiMismatch => "ABI_MISMATCH",
            Self::InstanceDead => "INSTANCE_DEAD",
            Self::InstanceFreed => "INSTANCE_FREED",
            Self::InvalidRequest => "INVALID_REQUEST",
            Self::ScenarioNotLoaded => "SCENARIO_NOT_LOADED",
            Self::MatchNotOpen => "MATCH_NOT_OPEN",
            Self::ReplayNotOpen => "REPLAY_NOT_OPEN",
            Self::ScenarioLoadFailed => "SCENARIO_LOAD_FAILED",
            Self::AssetNotFound => "ASSET_NOT_FOUND",
            Self::SideNotLocal => "SIDE_NOT_LOCAL",
            Self::NotActiveTurn => "NOT_ACTIVE_TURN",
            Self::MatchEnded => "MATCH_ENDED",
            Self::ReplayNotFinished => "REPLAY_NOT_FINISHED",
            Self::SaveFormatInvalid => "SAVE_FORMAT_INVALID",
            Self::SaveTooLarge => "SAVE_TOO_LARGE",
            Self::FowError => "FOW_ERROR",
            Self::MatchProtocolError => "MATCH_PROTOCOL_ERROR",
            Self::StandardAiError => "STANDARD_AI_ERROR",
            Self::EngineError => "ENGINE_ERROR",
            Self::InternalError => "INTERNAL_ERROR",
        }
    }
}

/// Where in a pack `scenario_schema` found a fault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct ScenarioErrorDto {
    /// The loader's code.
    pub code: ScenarioErrorCode,
    /// Pack-relative file, when the fault is in one file.
    pub file: Option<String>,
    /// Line in that file, from 1.
    pub line: Option<u32>,
    /// Column in that line, from 1.
    pub column: Option<u32>,
    /// Path of the field inside the file.
    pub field_path: Option<String>,
}

/// The details of a failed call (design §2.7.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct BridgeErrorDto {
    /// What kind of failure this is.
    pub code: BridgeErrorCode,
    /// Fixed English text for a developer's log; it repeats no input.
    pub message: String,
    /// Filled for `SCENARIO_LOAD_FAILED` when the loader refused the archive.
    pub scenario_error: Option<ScenarioErrorDto>,
    /// Filled for `FOW_ERROR`, and for `ENGINE_ERROR` when the engine named a code.
    pub fow_error_code: Option<FowErrorCode>,
    /// Filled for `MATCH_PROTOCOL_ERROR`.
    pub match_protocol_error_code: Option<MatchProtocolCode>,
    /// Filled for `STANDARD_AI_ERROR`.
    pub standard_ai_error_code: Option<StandardAiCode>,
    /// The open turn was lost when the bridge restored the last clean boundary.
    pub turn_discarded: bool,
    /// The match was closed because it could not be restored.
    pub match_closed: bool,
    /// Filled for `ABI_MISMATCH`: the version compiled into the module.
    pub module_abi_version: Option<String>,
    /// Filled for `ABI_MISMATCH`: the version of the TypeScript types.
    pub types_abi_version: Option<String>,
}
