//! The error type of the dispatch core and its fixed messages.

use fog_of_war::{FowError, FowErrorCode};
use match_protocol::MatchProtocolError;
use scenario_schema::ScenarioError;
use standard_ai::StandardAiErrorCode;

use crate::dto::error::{BridgeErrorCode, BridgeErrorDto, ScenarioErrorDto};

/// Message of an error after which the open turn is gone.
pub(crate) const TURN_DISCARDED_MESSAGE: &str =
    "the engine failed and the open turn was discarded; the match is at its last clean boundary";
/// Message of an error after which the match is closed.
pub(crate) const MATCH_CLOSED_MESSAGE: &str =
    "the engine failed and the match could not be restored; it was closed, load the last save";

/// A failed call of a typed method: a code of design §2.7.2 with fixed text that repeats no input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeError {
    /// What crosses to the caller as `BridgeErrorDto`; boxed so that a result stays small.
    details: Box<BridgeErrorDto>,
}

impl BridgeError {
    /// Creates an error of `code` with the standard message of that code.
    pub(crate) fn new(code: BridgeErrorCode) -> Self {
        Self::with_message(code, standard_message(code))
    }

    /// Creates an error of `code` with a fixed `message` that says more than the standard one.
    pub(crate) fn with_message(code: BridgeErrorCode, message: &'static str) -> Self {
        Self {
            details: Box::new(BridgeErrorDto {
                code,
                message: message.to_owned(),
                scenario_error: None,
                fow_error_code: None,
                match_protocol_error_code: None,
                standard_ai_error_code: None,
                turn_discarded: false,
                match_closed: false,
                module_abi_version: None,
                types_abi_version: None,
            }),
        }
    }

    /// Creates `INVALID_REQUEST` with a fixed `message` that names the broken rule.
    pub(crate) fn invalid_request(message: &'static str) -> Self {
        Self::with_message(BridgeErrorCode::InvalidRequest, message)
    }

    /// Creates `SCENARIO_LOAD_FAILED` from the loader's refusal.
    pub(crate) fn scenario_load_failed(error: &ScenarioError) -> Self {
        let mut bridge_error = Self::new(BridgeErrorCode::ScenarioLoadFailed);
        bridge_error.details.scenario_error = Some(ScenarioErrorDto {
            code: error.code.into(),
            file: error.file.clone(),
            line: error.line,
            column: error.column,
            field_path: error.field_path.clone(),
        });
        bridge_error
    }

    /// Creates `FOW_ERROR` with the code of a refused view.
    pub(crate) fn fow(error: &FowError) -> Self {
        Self::fow_code(error.code)
    }

    /// Creates `FOW_ERROR` with `code`.
    pub(crate) fn fow_code(code: FowErrorCode) -> Self {
        let mut bridge_error = Self::new(BridgeErrorCode::FowError);
        bridge_error.details.fow_error_code = Some(code);
        bridge_error
    }

    /// Creates `ENGINE_ERROR`, with the engine's code when it named one.
    pub(crate) fn engine(code: Option<FowErrorCode>) -> Self {
        let mut bridge_error = Self::new(BridgeErrorCode::EngineError);
        bridge_error.details.fow_error_code = code;
        bridge_error
    }

    /// Creates `MATCH_PROTOCOL_ERROR` with the code of `match_protocol`'s refusal.
    pub(crate) fn match_protocol(error: &MatchProtocolError) -> Self {
        let mut bridge_error = Self::new(BridgeErrorCode::MatchProtocolError);
        bridge_error.details.match_protocol_error_code = Some(error.code.into());
        bridge_error
    }

    /// Creates `STANDARD_AI_ERROR` with the AI's code.
    pub(crate) fn standard_ai(code: StandardAiErrorCode) -> Self {
        let mut bridge_error = Self::new(BridgeErrorCode::StandardAiError);
        bridge_error.details.standard_ai_error_code = Some(code.into());
        bridge_error
    }

    /// Marks the error as one after which the open turn is gone, and says so in its message.
    #[must_use]
    pub(crate) fn turn_discarded(mut self) -> Self {
        self.details.turn_discarded = true;
        TURN_DISCARDED_MESSAGE.clone_into(&mut self.details.message);
        self
    }

    /// Marks the error as one after which the match is closed, and says so in its message.
    #[must_use]
    pub(crate) fn match_closed(mut self) -> Self {
        self.details.match_closed = true;
        MATCH_CLOSED_MESSAGE.clone_into(&mut self.details.message);
        self
    }

    /// Returns the bridge error code as it is written on the wire, for example `MATCH_NOT_OPEN`.
    #[must_use]
    pub fn code(&self) -> &str {
        self.details.code.as_str()
    }

    /// Returns the `BridgeErrorDto` of this error as JSON text.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(&self.details).unwrap_or_else(|_| {
            // The type holds only text, numbers and flags, so this branch is never taken; the
            // fixed text keeps the promise that a failure is always a value.
            r#"{"code":"INTERNAL_ERROR","message":"an error could not be written as JSON","scenario_error":null,"fow_error_code":null,"match_protocol_error_code":null,"standard_ai_error_code":null,"turn_discarded":false,"match_closed":false,"module_abi_version":null,"types_abi_version":null}"#.to_owned()
        })
    }
}

/// Returns the fixed message of a code: what was refused and what the caller does next.
const fn standard_message(code: BridgeErrorCode) -> &'static str {
    match code {
        BridgeErrorCode::ModuleLoadFailed => "the module could not be loaded",
        BridgeErrorCode::AbiMismatch => "the module and the types come from different builds",
        BridgeErrorCode::InstanceDead => {
            "the instance is dead; make a fresh instance and load the last save"
        }
        BridgeErrorCode::InstanceFreed => {
            "the instance was freed; ask initWasm for the current one"
        }
        BridgeErrorCode::InvalidRequest => "the request is malformed or breaks a rule of its type",
        BridgeErrorCode::ScenarioNotLoaded => "no scenario is loaded; call loadScenario first",
        BridgeErrorCode::MatchNotOpen => "no match is open; start or load one first",
        BridgeErrorCode::ReplayNotOpen => "no replay is open; open one first",
        BridgeErrorCode::ScenarioLoadFailed => "the scenario archive was refused",
        BridgeErrorCode::AssetNotFound => "the asset manifest has no atlas of that name",
        BridgeErrorCode::SideNotLocal => "that side is not played on this host",
        BridgeErrorCode::NotActiveTurn => {
            "the side, power or turn of the request is not the active one; read the match status"
        }
        BridgeErrorCode::MatchEnded => "the match has ended and takes no more orders",
        BridgeErrorCode::ReplayNotFinished => "a replay needs a match that has ended",
        BridgeErrorCode::SaveFormatInvalid => {
            "the file is not a save, or its open-turn draft cannot be used; load with discard_draft to start at the clean boundary"
        }
        BridgeErrorCode::SaveTooLarge => "the save file is over the size limit of 16 MiB",
        BridgeErrorCode::FowError => "the view was refused",
        BridgeErrorCode::MatchProtocolError => "the match protocol refused the call",
        BridgeErrorCode::StandardAiError => {
            "the Standard AI failed and its turn could not be closed"
        }
        BridgeErrorCode::EngineError => "the engine refused the call",
        BridgeErrorCode::InternalError => "a result could not be written as JSON",
    }
}
