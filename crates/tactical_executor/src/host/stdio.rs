//! Bounded byte-level JSON-lines stdio transport loop for `open-hex-stdio-host`
//! (`design.md` §2.3.4 #3), and the same loop over any line handler for other hosts.

use std::io::{self, BufRead, Write};

use ground_and_supply::GroundSliceEngine;

use crate::MAX_STDIO_LINE_BYTES;
use crate::dto::{EngineTransportErrorCode, EngineTransportRequest, EngineTransportResponse};

use super::{EngineTransportHost, error_response};

/// Result of reading one newline- or EOF-delimited frame bounded by [`MAX_STDIO_LINE_BYTES`].
enum FramedLine {
    /// Stream reached clean EOF before reading any byte of a new line.
    Eof,
    /// Line payload bytes (excluding trailing `\r\n` or `\n`) within `MAX_STDIO_LINE_BYTES`.
    Bytes(Vec<u8>),
    /// Line exceeded `MAX_STDIO_LINE_BYTES` and was drained to the next `\n` or EOF.
    Oversized,
}

/// Wraps a stdin read I/O error with a static stream-identifying message.
fn stdin_io_error(error: &io::Error) -> io::Error {
    io::Error::new(error.kind(), "fatal stdio I/O failure while reading stdin")
}

/// Wraps a stdout write/flush I/O error with a static stream-identifying message.
fn stdout_io_error(error: &io::Error) -> io::Error {
    io::Error::new(error.kind(), "fatal stdio I/O failure while writing stdout")
}

/// Incrementally reads one byte-bounded line without allocating beyond `MAX_STDIO_LINE_BYTES + 1`,
/// draining oversized lines to `\n` or EOF (`design.md` §2.3.4 #3).
fn read_bounded_line<R: BufRead>(reader: &mut R) -> io::Result<FramedLine> {
    let max_with_optional_cr = MAX_STDIO_LINE_BYTES.saturating_add(1);
    let mut line_bytes = Vec::new();
    let mut oversized = false;
    let mut saw_any_byte = false;

    loop {
        let available = match reader.fill_buf() {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(stdin_io_error(&error)),
        };

        if available.is_empty() {
            if !saw_any_byte {
                return Ok(FramedLine::Eof);
            }
            if oversized || line_bytes.len() > MAX_STDIO_LINE_BYTES {
                return Ok(FramedLine::Oversized);
            }
            return Ok(FramedLine::Bytes(line_bytes));
        }

        saw_any_byte = true;
        let newline_position = available.iter().position(|&byte| byte == b'\n');
        let (segment, consume_length, found_newline) = match newline_position {
            Some(position) => (available.get(..position).unwrap_or(&[]), position + 1, true),
            None => (available, available.len(), false),
        };

        if !oversized {
            if line_bytes.len().saturating_add(segment.len()) > max_with_optional_cr {
                oversized = true;
                line_bytes.clear();
            } else {
                line_bytes.extend_from_slice(segment);
            }
        }

        reader.consume(consume_length);

        if found_newline {
            if oversized {
                return Ok(FramedLine::Oversized);
            }
            if line_bytes.last() == Some(&b'\r') {
                line_bytes.pop();
            }
            if line_bytes.len() > MAX_STDIO_LINE_BYTES {
                return Ok(FramedLine::Oversized);
            }
            return Ok(FramedLine::Bytes(line_bytes));
        }
    }
}

/// Answer of a line handler: the response to write and whether the host ends after writing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonLineAnswer {
    /// The response as compact single-line JSON.
    pub response_json: String,
    /// `true` when the host stops reading after this answer (the answer to `shutdown`).
    pub ends_session: bool,
}

/// Serializes `response` for a line, or reports the failure as a stdout error.
fn response_line(response: &EngineTransportResponse) -> io::Result<String> {
    serde_json::to_string(response)
        .map_err(|_| io::Error::other("fatal stdio I/O failure while writing stdout"))
}

/// Writes one response line followed by a line feed and flushes `writer`.
fn write_response_line<W: Write>(writer: &mut W, response_json: &str) -> io::Result<()> {
    writer
        .write_all(response_json.as_bytes())
        .map_err(|error| stdout_io_error(&error))?;
    writer
        .write_all(b"\n")
        .map_err(|error| stdout_io_error(&error))?;
    writer.flush().map_err(|error| stdout_io_error(&error))
}

/// Answers one framed line: the framing refusals here, every other line through `answer_line`.
fn answer_frame(
    raw_bytes: &[u8],
    answer_line: &mut impl FnMut(&str) -> io::Result<JsonLineAnswer>,
) -> io::Result<JsonLineAnswer> {
    let refusal = |code, message| {
        Ok(JsonLineAnswer {
            response_json: response_line(&error_response(code, message))?,
            ends_session: false,
        })
    };
    match std::str::from_utf8(raw_bytes) {
        Err(_) => refusal(
            EngineTransportErrorCode::InvalidRequest,
            "request line is not valid UTF-8",
        ),
        Ok(line_text) if line_text.trim().is_empty() => refusal(
            EngineTransportErrorCode::InvalidRequest,
            "request line must not be blank",
        ),
        Ok(line_text) => answer_line(line_text),
    }
}

/// Runs a bounded JSON-lines loop over `reader` and `writer`: one request a line, one answer a
/// line, until an answer ends the session or the input ends.
///
/// A blank line or one that is not UTF-8 is answered with `INVALID_REQUEST`, and one over
/// [`MAX_STDIO_LINE_BYTES`] with `FRAMING_LIMIT_EXCEEDED`; neither reaches `answer_line`. Every
/// other line is handed to `answer_line` as text.
///
/// # Errors
///
/// Returns `std::io::Error` identifying the failing stream (`stdin`/`stdout`) on a fatal read,
/// write or flush failure, and any error that `answer_line` returns.
pub fn run_json_lines_loop<R: BufRead, W: Write>(
    mut reader: R,
    mut writer: W,
    mut answer_line: impl FnMut(&str) -> io::Result<JsonLineAnswer>,
) -> io::Result<()> {
    loop {
        let answer = match read_bounded_line(&mut reader)? {
            FramedLine::Eof => break,
            FramedLine::Oversized => JsonLineAnswer {
                response_json: response_line(&error_response(
                    EngineTransportErrorCode::FramingLimitExceeded,
                    "request line exceeded MAX_STDIO_LINE_BYTES framing limit",
                ))?,
                ends_session: false,
            },
            FramedLine::Bytes(raw_bytes) => answer_frame(&raw_bytes, &mut answer_line)?,
        };
        write_response_line(&mut writer, &answer.response_json)?;
        if answer.ends_session {
            break;
        }
    }
    Ok(())
}

/// Answers one request line of `open-hex-stdio-host` with the ground-slice host.
fn answer_ground_slice_line(
    host: &mut EngineTransportHost<GroundSliceEngine>,
    line_text: &str,
) -> io::Result<JsonLineAnswer> {
    let (response, ends_session) = match serde_json::from_str::<EngineTransportRequest>(line_text) {
        Ok(request) => {
            let is_shutdown = matches!(request, EngineTransportRequest::Shutdown);
            (host.handle_request(request), is_shutdown)
        }
        Err(_) => (
            error_response(
                EngineTransportErrorCode::InvalidRequest,
                "malformed EngineTransportRequest JSON",
            ),
            false,
        ),
    };
    Ok(JsonLineAnswer {
        response_json: response_line(&response)?,
        ends_session,
    })
}

/// Runs the bounded JSON-lines stdio transport loop over `reader` and `writer` until `Shutdown`
/// or EOF (`design.md` §2.3.4 #3).
///
/// # Errors
///
/// Returns `std::io::Error` identifying the failing stream (`stdin`/`stdout`) on fatal stream
/// read, write, or flush I/O failures.
pub fn run_stdio_host<R: BufRead, W: Write>(reader: R, writer: W) -> io::Result<()> {
    let mut host = EngineTransportHost::for_ground_slice();
    run_json_lines_loop(reader, writer, |line_text| {
        answer_ground_slice_line(&mut host, line_text)
    })
}
