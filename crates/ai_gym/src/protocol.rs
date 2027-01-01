//! The line protocol between the referee and a seat program (design §2.5): its messages and the
//! reading and writing of its lines.

use std::io::{self, BufRead, Read, Write};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use turn_engine::ReplayStep;

use crate::seat::SeatDiagnostics;

/// Number of the protocol that the gym speaks.
pub(crate) const PROTOCOL_VERSION: u32 = 1;

/// Longest permitted line in bytes, its end included.
const MAX_LINE_BYTES: u64 = 64 * 1024 * 1024;

/// What the referee sends.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum Request {
    /// Opens the conversation.
    Hello {
        /// Protocol number of the gym.
        protocol: u32,
    },
    /// Tells steps that others caused.
    Observe {
        /// The steps in order.
        #[serde(with = "crate::step_form::steps")]
        steps: Vec<ReplayStep>,
    },
    /// Asks for the active power's turn.
    Play,
    /// Ends the conversation; it has no answer.
    Stop,
}

/// What a seat answers.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum Answer {
    /// Answers `hello`.
    Ready {
        /// Protocol number of the seat.
        protocol: u32,
        /// Version of its AI.
        ai_version: u32,
        /// Bundle hash of its scenario.
        scenario_bundle_hash: String,
        /// State hash of its engine.
        state_hash: String,
    },
    /// Answers `observe`.
    Observed {
        /// State hash after the steps.
        state_hash: String,
    },
    /// Answers `play`.
    Played {
        /// The steps of the turn.
        #[serde(with = "crate::step_form::steps")]
        steps: Vec<ReplayStep>,
        /// What the AI reports about the turn.
        diagnostics: DiagnosticsForm,
        /// State hash after the steps.
        state_hash: String,
    },
    /// Reports that a request could not be carried out.
    Failed {
        /// Short identifier of the failure.
        code: String,
        /// Explanation for a reader.
        message: String,
        /// Steps that were applied before the failure.
        #[serde(with = "crate::step_form::steps")]
        steps: Vec<ReplayStep>,
    },
}

/// Diagnostics on the wire. Unlike [`SeatDiagnostics`] in a record it accepts unknown fields, so
/// that a seat of another build can report more.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct DiagnosticsForm {
    /// Candidates the engine refused.
    dropped_candidates: Option<u32>,
    /// Objectives the executor degraded.
    degraded_objectives: Option<u32>,
    /// Units that got no order.
    units_without_orders: Option<u32>,
    /// Whether the AI saw a hostile hex in reach.
    land_contact: Option<bool>,
}

impl From<SeatDiagnostics> for DiagnosticsForm {
    fn from(diagnostics: SeatDiagnostics) -> Self {
        Self {
            dropped_candidates: diagnostics.dropped_candidates,
            degraded_objectives: diagnostics.degraded_objectives,
            units_without_orders: diagnostics.units_without_orders,
            land_contact: diagnostics.land_contact,
        }
    }
}

impl From<DiagnosticsForm> for SeatDiagnostics {
    fn from(form: DiagnosticsForm) -> Self {
        Self {
            dropped_candidates: form.dropped_candidates,
            degraded_objectives: form.degraded_objectives,
            units_without_orders: form.units_without_orders,
            land_contact: form.land_contact,
        }
    }
}

/// What reading one line gave.
#[derive(Debug)]
pub(crate) enum Line {
    /// A whole line without its end.
    Complete(Vec<u8>),
    /// A line that is longer than permitted.
    TooLong,
    /// The stream ended before the end of a line.
    End,
}

/// Reads the next line of `stream`, never more of it than is permitted.
///
/// # Errors
///
/// Returns the error of the stream.
pub(crate) fn read_line(stream: &mut impl BufRead) -> io::Result<Line> {
    let mut line = Vec::new();
    stream
        .by_ref()
        .take(MAX_LINE_BYTES)
        .read_until(b'\n', &mut line)?;
    Ok(if line.pop_if(|last| *last == b'\n').is_some() {
        Line::Complete(line)
    } else if u64::try_from(line.len()).is_ok_and(|length| length < MAX_LINE_BYTES) {
        Line::End
    } else {
        Line::TooLong
    })
}

/// Parses a line as one message. The error says what is wrong with it.
pub(crate) fn parse_message<Message: DeserializeOwned>(line: &[u8]) -> Result<Message, String> {
    // Serde would also read a message from an array of its values.
    if line.trim_ascii_start().first() != Some(&b'{') {
        return Err("the line is not a JSON object".to_owned());
    }
    serde_json::from_slice(line).map_err(|error| format!("the line is no message: {error}"))
}

/// Writes `message` as one line.
///
/// # Errors
///
/// Returns the error of the stream.
pub(crate) fn write_message(stream: &mut impl Write, message: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    stream.write_all(&line)?;
    stream.flush()
}
