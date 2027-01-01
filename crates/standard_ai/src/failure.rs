//! Construction of the errors that the turn player, the match runner and the batch report.

use std::fmt::Display;

use crate::error::{StandardAiError, StandardAiErrorCode};

/// Builds an error that lists no applied step and no stage; the turn player adds both when it
/// returns the error to its caller.
pub(crate) fn failure(code: StandardAiErrorCode, message: impl Into<String>) -> StandardAiError {
    StandardAiError {
        code,
        message: message.into(),
        steps_applied: Vec::new(),
        stage_on_return: None,
    }
}

/// Reports an `error` of the engine that is not a validation refusal; it is final for the call.
pub(crate) fn engine_fault(error: impl Display) -> StandardAiError {
    failure(
        StandardAiErrorCode::EngineFault,
        format!("the engine failed: {error}"),
    )
}
