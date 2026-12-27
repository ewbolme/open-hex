//! Bounded byte-level JSON-lines stdio transport loop for `open-hex-stdio-host`
//! (`design.md` §2.3.4 #3).

use std::io::{self, BufRead, Write};

use crate::MAX_STDIO_LINE_BYTES;
use crate::dto::{
    EngineTransportError, EngineTransportErrorCode, EngineTransportRequest, EngineTransportResponse,
};

use super::EngineTransportHost;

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

/// Constructs a static non-reflecting transport error response.
fn static_error_response(
    code: EngineTransportErrorCode,
    message: &'static str,
) -> EngineTransportResponse {
    EngineTransportResponse::Error {
        error: EngineTransportError {
            code,
            validation_error: None,
            fow_error_code: None,
            message: message.to_owned(),
        },
    }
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
        let (segment, consume_len, found_newline) = match newline_position {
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

        reader.consume(consume_len);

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

/// Serializes one [`EngineTransportResponse`] as compact single-line JSON + `\n` and flushes `writer`.
fn write_response_line<W: Write>(
    writer: &mut W,
    response: &EngineTransportResponse,
) -> io::Result<()> {
    let serialized = serde_json::to_string(response)
        .map_err(|_| io::Error::other("fatal stdio I/O failure while writing stdout"))?;
    writer
        .write_all(serialized.as_bytes())
        .map_err(|error| stdout_io_error(&error))?;
    writer
        .write_all(b"\n")
        .map_err(|error| stdout_io_error(&error))?;
    writer.flush().map_err(|error| stdout_io_error(&error))
}

/// Runs the bounded JSON-lines stdio transport loop over `reader` and `writer` until `Shutdown`
/// or EOF (`design.md` §2.3.4 #3).
///
/// # Errors
///
/// Returns `std::io::Error` identifying the failing stream (`stdin`/`stdout`) on fatal stream
/// read, write, or flush I/O failures.
pub fn run_stdio_host<R: BufRead, W: Write>(mut reader: R, mut writer: W) -> io::Result<()> {
    let mut host = EngineTransportHost::for_ground_slice();

    loop {
        let frame = read_bounded_line(&mut reader)?;
        let (response, should_exit) = match frame {
            FramedLine::Eof => break,
            FramedLine::Oversized => (
                static_error_response(
                    EngineTransportErrorCode::FramingLimitExceeded,
                    "request line exceeded MAX_STDIO_LINE_BYTES framing limit",
                ),
                false,
            ),
            FramedLine::Bytes(raw_bytes) => match std::str::from_utf8(&raw_bytes) {
                Err(_) => (
                    static_error_response(
                        EngineTransportErrorCode::InvalidRequest,
                        "request line is not valid UTF-8",
                    ),
                    false,
                ),
                Ok(line_text) => {
                    if line_text.trim().is_empty() {
                        (
                            static_error_response(
                                EngineTransportErrorCode::InvalidRequest,
                                "request line must not be blank",
                            ),
                            false,
                        )
                    } else {
                        match serde_json::from_str::<EngineTransportRequest>(line_text) {
                            Ok(request) => {
                                let is_shutdown =
                                    matches!(request, EngineTransportRequest::Shutdown);
                                (host.handle_request(request), is_shutdown)
                            }
                            Err(_) => (
                                static_error_response(
                                    EngineTransportErrorCode::InvalidRequest,
                                    "malformed EngineTransportRequest JSON",
                                ),
                                false,
                            ),
                        }
                    }
                }
            },
        };

        write_response_line(&mut writer, &response)?;
        if should_exit {
            break;
        }
    }

    Ok(())
}
