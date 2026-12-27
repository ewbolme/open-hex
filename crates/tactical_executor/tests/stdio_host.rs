//! End-to-end CLI and JSON-lines stdio transport tests for the feature-gated
//! `open-hex-stdio-host` binary and `run_stdio_host` (`G-6`, `INV-2`, `RSK-124`).

#![cfg(feature = "stdio-host")]

mod common;

use std::io::{self, BufRead, BufReader, Cursor, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use common::{
    bundle_to_pack_files,
    native_fs::{TempTestDir, write_pack_files_to_dir},
    sandbox_bundle, sandbox_openhex_base64, slug, uk_west_request,
};
use sim_core::{CommandableEntityRef, GroundAction, HexCoord, TurnAction};
use tactical_executor::{
    EngineTransportErrorCode, EngineTransportRequest, EngineTransportResponse, FallbackPolicyMode,
    MAX_STDIO_LINE_BYTES, MatchSeedHex, PROTOCOL_ABI_VERSION, ScenarioLoadSource, run_stdio_host,
};

/// Resolves the compiled `open-hex-stdio-host` test binary path.
fn stdio_host_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_open-hex-stdio-host"))
}

/// Spawns `open-hex-stdio-host` with piped stdin, stdout, and stderr for interactive tests.
fn spawn_stdio_host() -> (Child, ChildStdin, BufReader<ChildStdout>) {
    let mut child = Command::new(stdio_host_bin())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn open-hex-stdio-host");
    let stdin = child.stdin.take().expect("piped stdin");
    let stdout = BufReader::new(child.stdout.take().expect("piped stdout"));
    (child, stdin, stdout)
}

/// Reader that always fails with `BrokenPipe` to test fatal stdin I/O propagation.
struct FailingReader;

impl Read for FailingReader {
    fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::new(
            io::ErrorKind::BrokenPipe,
            "synthetic stdin read failure",
        ))
    }
}

/// Writer that always fails with `BrokenPipe` to test fatal stdout I/O propagation.
struct FailingWriter;

impl Write for FailingWriter {
    fn write(&mut self, _buffer: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(
            io::ErrorKind::BrokenPipe,
            "synthetic stdout write failure",
        ))
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::BrokenPipe,
            "synthetic stdout flush failure",
        ))
    }
}

/// Sends one serialized [`EngineTransportRequest`] line with `line_ending` and reads one response line.
fn send_request_line(
    stdin: &mut impl Write,
    stdout: &mut impl BufRead,
    request: &EngineTransportRequest,
    line_ending: &str,
) -> EngineTransportResponse {
    let payload = serde_json::to_string(request).expect("serialize request");
    write!(stdin, "{payload}{line_ending}").expect("write request line");
    stdin.flush().expect("flush request line");
    read_response_line(stdout)
}

/// Reads and deserializes one JSON-line [`EngineTransportResponse`] from `stdout`.
fn read_response_line(stdout: &mut impl BufRead) -> EngineTransportResponse {
    let mut line = String::new();
    let bytes_read = stdout.read_line(&mut line).expect("read response line");
    assert!(bytes_read > 0, "expected JSON response line before EOF");
    assert!(line.ends_with('\n'), "response line must terminate with LF");
    serde_json::from_str(line.trim_end_matches('\n')).expect("valid EngineTransportResponse JSON")
}

/// Verifies `--abi-version` prints exact `<64-hex>\n` and exits `0`, invalid or extra CLI
/// arguments exit `2` with usage stderr, and fatal stdin/stdout I/O errors fail cleanly with exit `1` (`G-6`).
#[test]
fn stdio_host_cli_handles_abi_version_invalid_args_and_fatal_io_exit_codes() {
    let abi_output = Command::new(stdio_host_bin())
        .arg("--abi-version")
        .output()
        .expect("run --abi-version");
    assert_eq!(abi_output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(abi_output.stdout).expect("UTF-8 stdout"),
        format!("{PROTOCOL_ABI_VERSION}\n")
    );
    assert!(abi_output.stderr.is_empty());

    for invalid_args in [
        &["--not-a-valid-flag"][..],
        &["--abi-version", "--extra"][..],
    ] {
        let invalid_output = Command::new(stdio_host_bin())
            .args(invalid_args)
            .output()
            .expect("run invalid CLI args");
        assert_eq!(invalid_output.status.code(), Some(2));
        assert!(invalid_output.stdout.is_empty());
        let usage_stderr = String::from_utf8_lossy(&invalid_output.stderr);
        assert!(usage_stderr.contains("--abi-version"));
    }

    assert!(run_stdio_host(BufReader::new(FailingReader), Vec::<u8>::new()).is_err());
    let valid_input = Cursor::new(b"{\"op\":\"abi_version\"}\n".to_vec());
    assert!(run_stdio_host(valid_input, FailingWriter).is_err());

    let mut child = Command::new(stdio_host_bin())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn stdio host");
    drop(child.stdout.take());
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(b"{\"op\":\"abi_version\"}\n");
        let _ = stdin.flush();
    }
    let output = child.wait_with_output().expect("wait for fatal I/O child");
    assert_eq!(output.status.code(), Some(1));
    assert!(!output.stderr.is_empty());
}

/// Verifies `run_stdio_host` accepts an exact `MAX_STDIO_LINE_BYTES` space-padded valid request,
/// rejects `MAX_STDIO_LINE_BYTES + 1` with `FramingLimitExceeded`, and emits `FramingLimitExceeded`
/// when EOF terminates an oversized line mid-drain (`G-6`).
#[test]
fn run_stdio_host_enforces_exact_max_line_bytes_and_eof_mid_drain_framing_limit() {
    let base_request = br#"{"op":"abi_version"}"#;
    let mut exact_limit_line = base_request.to_vec();
    exact_limit_line.resize(MAX_STDIO_LINE_BYTES, b' ');
    let mut exact_output = Vec::new();
    run_stdio_host(Cursor::new(exact_limit_line), &mut exact_output)
        .expect("exact MAX_STDIO_LINE_BYTES line must succeed");
    let exact_text = String::from_utf8(exact_output).expect("UTF-8");
    let exact_lines: Vec<&str> = exact_text.lines().collect();
    assert_eq!(exact_lines.len(), 1);
    assert_eq!(
        serde_json::from_str::<EngineTransportResponse>(exact_lines[0]).expect("JSON"),
        EngineTransportResponse::AbiVersion {
            abi_version: PROTOCOL_ABI_VERSION.to_owned(),
        }
    );

    // One byte over cap (`MAX_STDIO_LINE_BYTES + 1`) followed by LF and valid recovery line.
    let mut over_by_one_stream = base_request.to_vec();
    over_by_one_stream.resize(MAX_STDIO_LINE_BYTES + 1, b' ');
    over_by_one_stream.push(b'\n');
    over_by_one_stream.extend_from_slice(br#"{"op":"abi_version"}"#);
    over_by_one_stream.push(b'\n');
    let mut over_output = Vec::new();
    run_stdio_host(Cursor::new(over_by_one_stream), &mut over_output)
        .expect("over-by-one line recovers cleanly");
    let over_text = String::from_utf8(over_output).expect("UTF-8");
    let over_lines: Vec<&str> = over_text.lines().collect();
    assert_eq!(over_lines.len(), 2);
    match serde_json::from_str::<EngineTransportResponse>(over_lines[0]).expect("JSON") {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::FramingLimitExceeded);
        }
        other => panic!("expected FramingLimitExceeded for MAX+1 line, got {other:?}"),
    }
    assert_eq!(
        serde_json::from_str::<EngineTransportResponse>(over_lines[1]).expect("JSON"),
        EngineTransportResponse::AbiVersion {
            abi_version: PROTOCOL_ABI_VERSION.to_owned(),
        }
    );

    // Oversized line ending at EOF mid-drain without trailing LF still emits FramingLimitExceeded.
    let oversized_without_newline = vec![b'x'; MAX_STDIO_LINE_BYTES + 32];
    let mut eof_output = Vec::new();
    run_stdio_host(Cursor::new(oversized_without_newline), &mut eof_output)
        .expect("oversized line ending at EOF must exit cleanly");
    let eof_text = String::from_utf8(eof_output).expect("UTF-8");
    let eof_lines: Vec<&str> = eof_text.lines().collect();
    assert_eq!(eof_lines.len(), 1);
    match serde_json::from_str::<EngineTransportResponse>(eof_lines[0]).expect("JSON") {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::FramingLimitExceeded);
        }
        other => panic!("expected FramingLimitExceeded on EOF mid-drain, got {other:?}"),
    }
}

/// Verifies `run_stdio_host` exits cleanly on empty EOF, responds to a trailing valid JSON line
/// without `\n`, and stops immediately after `Shutdown` without processing trailing unread lines (`G-6`).
#[test]
fn run_stdio_host_handles_eof_without_shutdown_and_stops_immediately_after_shutdown() {
    // 1. Empty stdin -> exit cleanly with zero output.
    let mut empty_output = Vec::new();
    run_stdio_host(Cursor::new(Vec::<u8>::new()), &mut empty_output)
        .expect("empty stdin exits cleanly");
    assert!(empty_output.is_empty());

    // 2. Valid JSON line terminated by EOF without trailing LF -> responds and exits cleanly.
    let mut no_lf_output = Vec::new();
    run_stdio_host(
        Cursor::new(br#"{"op":"abi_version"}"#.to_vec()),
        &mut no_lf_output,
    )
    .expect("EOF-terminated JSON line exits cleanly");
    let no_lf_text = String::from_utf8(no_lf_output).expect("UTF-8");
    assert_eq!(no_lf_text.lines().count(), 1);
    assert_eq!(
        serde_json::from_str::<EngineTransportResponse>(no_lf_text.trim_end()).expect("JSON"),
        EngineTransportResponse::AbiVersion {
            abi_version: PROTOCOL_ABI_VERSION.to_owned(),
        }
    );

    // 3. Trailing request after `Shutdown` must NOT be executed.
    let trailing_stream = b"{\"op\":\"shutdown\"}\n{\"op\":\"abi_version\"}\n".to_vec();
    let mut shutdown_output = Vec::new();
    run_stdio_host(Cursor::new(trailing_stream), &mut shutdown_output)
        .expect("Shutdown exits cleanly");
    let shutdown_text = String::from_utf8(shutdown_output).expect("UTF-8");
    let shutdown_lines: Vec<&str> = shutdown_text.lines().collect();
    assert_eq!(shutdown_lines.len(), 1);
    assert_eq!(
        serde_json::from_str::<EngineTransportResponse>(shutdown_lines[0]).expect("JSON"),
        EngineTransportResponse::ShutdownAck
    );
}

/// Verifies spawned `open-hex-stdio-host` recovers from blank lines, CRLF endings, invalid UTF-8,
/// malformed JSON (zero raw-input reflection), and oversized lines (`G-6`, `INV-2`).
#[test]
fn stdio_host_binary_recovers_from_framing_malformed_json_and_invalid_utf8_without_reflection() {
    let (mut child, mut stdin, mut stdout) = spawn_stdio_host();

    // Blank line -> InvalidRequest.
    stdin.write_all(b"\r\n").expect("write blank CRLF line");
    stdin.flush().expect("flush blank line");
    match read_response_line(&mut stdout) {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::InvalidRequest);
        }
        other => panic!("blank line must return InvalidRequest, got {other:?}"),
    }

    // Invalid UTF-8 -> InvalidRequest.
    stdin
        .write_all(b"\xff\xfe\xfd\n")
        .expect("write invalid UTF-8");
    stdin.flush().expect("flush invalid UTF-8");
    match read_response_line(&mut stdout) {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::InvalidRequest);
        }
        other => panic!("invalid UTF-8 must return InvalidRequest, got {other:?}"),
    }

    // Malformed JSON carrying a secret sentinel -> InvalidRequest with ZERO sentinel reflection.
    let secret_sentinel = "SECRET_JSON_CANARY_424242";
    writeln!(stdin, "{{invalid_json_token_{secret_sentinel}").expect("write malformed JSON");
    stdin.flush().expect("flush malformed JSON");
    match read_response_line(&mut stdout) {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::InvalidRequest);
            assert!(
                !error.message.contains(secret_sentinel),
                "malformed JSON error must not reflect raw input: {}",
                error.message
            );
        }
        other => panic!("malformed JSON must return InvalidRequest, got {other:?}"),
    }

    // Oversized line (> 32 MiB) -> FramingLimitExceeded followed by full CRLF recovery.
    let oversized_chunk = vec![b' '; 64 * 1024];
    let mut written = 0_usize;
    while written <= MAX_STDIO_LINE_BYTES {
        stdin
            .write_all(&oversized_chunk)
            .expect("write oversized chunk");
        written += oversized_chunk.len();
    }
    stdin.write_all(b"\n").expect("terminate oversized line");
    stdin.flush().expect("flush oversized line");
    match read_response_line(&mut stdout) {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::FramingLimitExceeded);
        }
        other => panic!("oversized line must return FramingLimitExceeded, got {other:?}"),
    }

    assert_eq!(
        send_request_line(
            &mut stdin,
            &mut stdout,
            &EngineTransportRequest::AbiVersion,
            "\r\n"
        ),
        EngineTransportResponse::AbiVersion {
            abi_version: PROTOCOL_ABI_VERSION.to_owned(),
        }
    );
    assert_eq!(
        send_request_line(
            &mut stdin,
            &mut stdout,
            &EngineTransportRequest::Shutdown,
            "\n"
        ),
        EngineTransportResponse::ShutdownAck
    );
    drop(stdin);
    let exit_status = child.wait().expect("wait for stdio host exit");
    assert_eq!(exit_status.code(), Some(0));
}

/// Verifies spawned `open-hex-stdio-host` handshake, `AbiMismatch`, and byte-identical
/// `InitMatch` parity between `DirectoryPath` (CRLF) and `OpenHexArchiveBase64` (`G-6`).
#[test]
fn stdio_host_binary_matches_directory_path_and_openhex_base64_init_match_parity() {
    let temporary_directory = TempTestDir::new("stdio-init-parity");
    let pack_files = bundle_to_pack_files(&sandbox_bundle());
    write_pack_files_to_dir(temporary_directory.path(), &pack_files);

    let (mut child, mut stdin, mut stdout) = spawn_stdio_host();
    assert_eq!(
        send_request_line(
            &mut stdin,
            &mut stdout,
            &EngineTransportRequest::AbiVersion,
            "\n"
        ),
        EngineTransportResponse::AbiVersion {
            abi_version: PROTOCOL_ABI_VERSION.to_owned(),
        }
    );

    match send_request_line(
        &mut stdin,
        &mut stdout,
        &EngineTransportRequest::InitMatch {
            abi_version: "0".repeat(64),
            source: ScenarioLoadSource::DirectoryPath {
                path: temporary_directory.path().to_string_lossy().into_owned(),
            },
            match_seed: MatchSeedHex::from_u64(5150),
        },
        "\n",
    ) {
        EngineTransportResponse::Error { error } => {
            assert_eq!(error.code, EngineTransportErrorCode::AbiMismatch);
        }
        other => panic!("mismatched ABI must return AbiMismatch, got {other:?}"),
    }

    let directory_summary = match send_request_line(
        &mut stdin,
        &mut stdout,
        &EngineTransportRequest::InitMatch {
            abi_version: PROTOCOL_ABI_VERSION.to_owned(),
            source: ScenarioLoadSource::DirectoryPath {
                path: temporary_directory.path().to_string_lossy().into_owned(),
            },
            match_seed: MatchSeedHex::from_u64(5150),
        },
        "\r\n",
    ) {
        EngineTransportResponse::StateSummary { summary } => summary,
        other => panic!("DirectoryPath InitMatch must succeed, got {other:?}"),
    };

    let base64_summary = match send_request_line(
        &mut stdin,
        &mut stdout,
        &EngineTransportRequest::InitMatch {
            abi_version: PROTOCOL_ABI_VERSION.to_owned(),
            source: ScenarioLoadSource::OpenHexArchiveBase64 {
                openhex_base64: sandbox_openhex_base64(),
            },
            match_seed: MatchSeedHex::from_u64(5150),
        },
        "\n",
    ) {
        EngineTransportResponse::StateSummary { summary } => summary,
        other => panic!("OpenHexArchiveBase64 InitMatch must succeed, got {other:?}"),
    };
    assert_eq!(base64_summary, directory_summary);

    // Close stdin cleanly without Shutdown -> binary must still exit 0 on EOF.
    drop(stdin);
    let exit_status = child.wait().expect("wait for EOF exit");
    assert_eq!(exit_status.code(), Some(0));
}

/// Verifies spawned `open-hex-stdio-host` executes a complete Stage 2 -> live `ValidateAction` /
/// `ApplyAction` -> `ExecuteTheaterPlan` -> `EndTurn` -> `Shutdown` session (`G-6`).
#[test]
fn stdio_host_binary_executes_stage2_stage3_end_turn_and_shutdown_lifecycle() {
    let (mut child, mut stdin, mut stdout) = spawn_stdio_host();
    let match_seed = 6260;

    assert!(matches!(
        send_request_line(
            &mut stdin,
            &mut stdout,
            &EngineTransportRequest::InitMatch {
                abi_version: PROTOCOL_ABI_VERSION.to_owned(),
                source: ScenarioLoadSource::OpenHexArchiveBase64 {
                    openhex_base64: sandbox_openhex_base64(),
                },
                match_seed: MatchSeedHex::from_u64(match_seed),
            },
            "\n",
        ),
        EngineTransportResponse::StateSummary { .. }
    ));
    assert!(matches!(
        send_request_line(
            &mut stdin,
            &mut stdout,
            &EngineTransportRequest::BeginStage2,
            "\n"
        ),
        EngineTransportResponse::Stage2Started { .. }
    ));
    assert!(matches!(
        send_request_line(
            &mut stdin,
            &mut stdout,
            &EngineTransportRequest::ApplyAction {
                action: TurnAction::Ground {
                    action: GroundAction::ReassignCommand {
                        target: CommandableEntityRef::GroundUnit {
                            id: slug("uk_armor_1"),
                        },
                        new_command_node_id: slug("uk_hq_west"),
                    },
                },
            },
            "\n",
        ),
        EngineTransportResponse::ActionApplied { .. }
    ));
    match send_request_line(
        &mut stdin,
        &mut stdout,
        &EngineTransportRequest::GetStage2DeltaSummary,
        "\n",
    ) {
        EngineTransportResponse::Stage2Delta { delta } => {
            assert_eq!(delta.committed_action_count, 1);
        }
        other => panic!("expected Stage2Delta, got {other:?}"),
    }
    assert!(matches!(
        send_request_line(
            &mut stdin,
            &mut stdout,
            &EngineTransportRequest::FinishStage2,
            "\n"
        ),
        EngineTransportResponse::Stage2Finished { .. }
    ));
    assert_eq!(
        send_request_line(
            &mut stdin,
            &mut stdout,
            &EngineTransportRequest::ValidateAction {
                action: TurnAction::Ground {
                    action: GroundAction::MoveUnit {
                        unit_id: slug("uk_infantry_1"),
                        path: vec![HexCoord::new(3, 1)],
                    },
                },
            },
            "\n",
        ),
        EngineTransportResponse::ValidationOk
    );
    assert!(matches!(
        send_request_line(
            &mut stdin,
            &mut stdout,
            &EngineTransportRequest::ExecuteTheaterPlan {
                request: uk_west_request(match_seed, None, FallbackPolicyMode::Hold, None),
            },
            "\n",
        ),
        EngineTransportResponse::TheaterPlanExecuted { .. }
    ));
    match send_request_line(
        &mut stdin,
        &mut stdout,
        &EngineTransportRequest::EndTurn,
        "\n",
    ) {
        EngineTransportResponse::TurnEnded { result } => {
            assert_eq!(result.completed_power, slug("uk"));
            assert_eq!(result.next_active_power, slug("usa"));
        }
        other => panic!("expected TurnEnded, got {other:?}"),
    }
    assert_eq!(
        send_request_line(
            &mut stdin,
            &mut stdout,
            &EngineTransportRequest::Shutdown,
            "\n"
        ),
        EngineTransportResponse::ShutdownAck
    );
    drop(stdin);
    let exit_status = child.wait().expect("wait for stdio host shutdown");
    assert_eq!(exit_status.code(), Some(0));
}
