//! The loop of the native program `open-hex-match-host`: the envelope of the bridge over JSON
//! lines, with the line reader of `open-hex-stdio-host` (design §2.3.5).

use std::io::{self, BufRead, Write};

use tactical_executor::{JsonLineAnswer, run_json_lines_loop};

use crate::BridgeCore;

/// The one line that tells a client without typed methods that a turn was discarded.
const DISCARDED_TURN_NOTICE: &str = "open-hex-match-host: an engine fault discarded the open turn; the match is at its last clean boundary";

/// Serves the envelope of one bridge over `reader` and `writer`, one request and one answer a
/// line, until the answer to `shutdown` or the end of the input. A source of the kind
/// `directory_path` is accepted. Each time a turn had to be discarded, one line goes to
/// `notices`, the program's standard error.
///
/// # Errors
///
/// Returns `std::io::Error` naming the failing stream when reading the input or writing an
/// answer fails. A notice that cannot be written does not end the loop.
pub fn run_match_host<R: BufRead, W: Write, N: Write>(
    reader: R,
    writer: W,
    mut notices: N,
) -> io::Result<()> {
    let mut bridge = BridgeCore::new();
    bridge.accepts_directory_sources = true;
    run_json_lines_loop(reader, writer, |request_line| {
        let discarded_before = bridge.discarded_turn_count();
        let (response_json, ends_session) = bridge.answer_host_line(request_line);
        if bridge.discarded_turn_count() > discarded_before {
            // The answer already carries the error; a lost notice must not stop the match.
            let _notice_result = writeln!(notices, "{DISCARDED_TURN_NOTICE}");
        }
        Ok(JsonLineAnswer {
            response_json,
            ends_session,
        })
    })
}
