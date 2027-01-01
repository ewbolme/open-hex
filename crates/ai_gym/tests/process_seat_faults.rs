//! Faults that only a seat in another process can have (design §2.5; G-2, INV-3, INV-9).

#![cfg(all(unix, not(target_arch = "wasm32")))]

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ai_gym::{
    GameJob, GymErrorCode, ProcessSeat, Seat, SeatDiagnostics, SeatFault, SeatFaultKind, SeatSlot,
    play_game,
};
use common::games::{ALLIED_ENTRY, forfeit, idle_seats, job, plain_options};
use common::scenario::{MATCH_SEED, small_war};
use common::scratch::{ScratchDirectory, path_text};
use common::seat_programs::{
    ends_soon, print_command, ready_line, write_program, write_reacting_seat,
};
use turn_engine::ReplayStep;

/// Limit of an exchange that a seat is expected to answer.
const AMPLE: Duration = Duration::from_secs(60);
/// Limit of an exchange that a seat is expected to miss. Its greeting has to fit in as well.
const SHORT: Duration = Duration::from_secs(5);
/// Most time that may pass until a missed limit is noticed, with room for a busy machine. Every
/// silent seat below would be silent for far longer.
const MARGIN: Duration = Duration::from_secs(15);

/// Programs of one test and the game they are seats of.
struct Bench {
    directory: ScratchDirectory,
    job: GameJob,
}

impl Bench {
    /// Prepares the small war.
    fn new() -> Self {
        Self {
            directory: ScratchDirectory::new(),
            job: job(small_war()),
        }
    }

    /// Returns a file in the scratch directory.
    fn file(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }

    /// Starts `program` as the Allied seat. The programs read no scenario.
    fn spawn(
        &self,
        program: &Path,
        turn_timeout: Duration,
    ) -> Result<ProcessSeat, ai_gym::GymError> {
        ProcessSeat::spawn(
            ALLIED_ENTRY,
            program,
            None,
            self.directory.path(),
            MATCH_SEED,
            turn_timeout,
        )
    }

    /// Starts a seat that greets properly and answers the next request with the shell commands
    /// `reaction`.
    fn reacting_seat(&self, reaction: &str, turn_timeout: Duration) -> ProcessSeat {
        let program = write_reacting_seat(&self.directory, "seat", &self.job, reaction);
        self.spawn(&program, turn_timeout).expect("the seat greets")
    }

    /// Asks a seat with `reaction` for a turn and returns its fault.
    fn play_fault(&self, reaction: &str, turn_timeout: Duration) -> SeatFault {
        let turn = self.reacting_seat(reaction, turn_timeout).play_power_turn();
        turn.expect_err(reaction)
    }
}

/// A line that is not one object of an expected type is a fault of the protocol.
#[test]
fn malformed_answer_is_a_protocol_fault() {
    let hash = "0".repeat(64);
    let played = quiet_answer();
    let cases = [
        ("no JSON", print_command("good evening")),
        ("an empty line", print_command("")),
        ("an array", print_command("[]")),
        ("two objects", print_command(&format!("{played} {played}"))),
        ("an unknown type", print_command(r#"{"type":"pondering"}"#)),
        ("no type", print_command("{}")),
        (
            "the answer to another request",
            print_command(&format!(r#"{{"type":"observed","state_hash":"{hash}"}}"#)),
        ),
        (
            "an unknown step",
            print_command(&played.replace("[]", r#"[{"kind":"surrender"}]"#)),
        ),
        (
            "a line of more than 64 MiB",
            "head -c 67108865 /dev/zero | tr '\\0' ' '\nsleep 300".to_owned(),
        ),
    ];
    for (case, reaction) in cases {
        let fault = Bench::new().play_fault(&reaction, AMPLE);
        assert_eq!(fault.kind, SeatFaultKind::Protocol, "{case}: {fault:?}");
    }
}

/// A seat that never answers is given up at the time limit, and the game forfeits.
#[test]
fn silent_seat_forfeits_at_the_time_limit() {
    let bench = Bench::new();
    let mut allies = bench.reacting_seat("sleep 300", SHORT);
    let (_, mut axis) = idle_seats(&bench.job);
    let start = Instant::now();
    let record = play_game(
        &bench.job,
        SeatSlot::Ready(&mut allies),
        SeatSlot::Ready(&mut axis),
        &plain_options(),
    );
    assert!(start.elapsed() < SHORT + MARGIN, "{:?}", start.elapsed());
    assert_eq!(
        forfeit(&record),
        (sim_core::PlayableSide::Allies, SeatFaultKind::Timeout)
    );
    assert!(!record.repeatable);
}

/// A seat that sends its answer one byte at a time is given up at the time limit of the whole
/// exchange.
#[test]
fn trickling_seat_is_given_up_at_the_time_limit() {
    let bench = Bench::new();
    let mut seat = bench.reacting_seat("while printf ' '; do sleep 1; done", SHORT);
    let start = Instant::now();
    let fault = seat.play_power_turn().expect_err("the answer never ends");
    assert!(start.elapsed() < SHORT + MARGIN, "{:?}", start.elapsed());
    assert_eq!(fault.kind, SeatFaultKind::Timeout);
}

/// Builds the answer of a turn without steps.
fn quiet_answer() -> String {
    format!(
        r#"{{"type":"played","steps":[],"diagnostics":{{}},"state_hash":"{}"}}"#,
        "0".repeat(64)
    )
}

/// A seat that fills its standard error beyond what a pipe holds still gets its answer through.
#[test]
fn flood_on_standard_error_does_not_block_the_answer() {
    let reaction = format!(
        "head -c 500000 /dev/zero | tr '\\0' 'x' >&2\n{}",
        print_command(&quiet_answer())
    );
    let turn = Bench::new()
        .reacting_seat(&reaction, AMPLE)
        .play_power_turn();
    assert_eq!(turn.expect("the answer is sound").steps, []);
}

/// An answer of exactly the longest permitted line, 64 MiB with its end, is read.
#[test]
fn answer_of_the_longest_permitted_line_is_read() {
    let answer = quiet_answer();
    let padding = 64 * 1024 * 1024 - answer.len() - 1;
    let reaction =
        format!("printf '%s' '{answer}'\nhead -c {padding} /dev/zero | tr '\\0' ' '\nprintf '\\n'");
    let turn = Bench::new()
        .reacting_seat(&reaction, AMPLE)
        .play_power_turn();
    assert_eq!(turn.expect("the answer is sound").steps, []);
}

/// A child of the seat that holds the pipes open does not delay the end, and it is ended too.
#[test]
fn child_that_holds_the_pipes_is_ended_at_the_time_limit() {
    let bench = Bench::new();
    let child_file = bench.file("child");
    let reaction = format!("sleep 300 &\necho $! > '{}'\nwait", path_text(&child_file));
    let start = Instant::now();
    let fault = bench.play_fault(&reaction, SHORT);
    assert!(start.elapsed() < SHORT + MARGIN, "{:?}", start.elapsed());
    assert_eq!(fault.kind, SeatFaultKind::Timeout);
    assert!(ends_soon(&child_file), "the child still runs");
}

/// A child that outlives its seat still holds the seat's output open. That is no answer either.
#[test]
fn orphan_that_holds_the_pipes_does_not_delay_the_fault() {
    let bench = Bench::new();
    let start = Instant::now();
    let fault = bench.play_fault("sleep 300 &\nexit 0", SHORT);
    assert!(start.elapsed() < SHORT + MARGIN, "{:?}", start.elapsed());
    assert!(
        matches!(fault.kind, SeatFaultKind::Timeout | SeatFaultKind::Exited),
        "{fault:?}"
    );
}

/// A seat that does not read its requests cannot block the referee beyond the time limit.
#[test]
fn seat_that_does_not_read_is_given_up_at_the_time_limit() {
    let bench = Bench::new();
    let script = format!(
        "IFS= read -r request\n{}\nsleep 300",
        print_command(&ready_line(&bench.job))
    );
    let program = write_program(&bench.directory, "deaf-seat", &script);
    let mut seat = bench.spawn(&program, SHORT).expect("the seat greets");
    let more_than_a_pipe_holds = vec![ReplayStep::EndTurn; 100_000];
    let start = Instant::now();
    let fault = seat
        .observe(&more_than_a_pipe_holds)
        .expect_err("nobody reads the steps");
    assert!(start.elapsed() < SHORT + MARGIN, "{:?}", start.elapsed());
    assert_eq!(fault.kind, SeatFaultKind::Timeout);
}

/// A seat whose process ends instead of answering has exited.
#[test]
fn seat_that_ends_has_exited() {
    assert_eq!(
        Bench::new().play_fault("exit 0", AMPLE).kind,
        SeatFaultKind::Exited
    );
}

/// A failed turn keeps a well-formed code. Any other code becomes `Other`, and the message keeps
/// the original text. Two codes are fault kinds of their own.
#[test]
fn code_of_a_failed_turn_decides_the_fault() {
    let longest_code = "a".repeat(64);
    let too_long_code = "a".repeat(65);
    let cases = [
        ("ENGINE_FAULT", SeatFaultKind::AiError, Some("ENGINE_FAULT")),
        (&longest_code, SeatFaultKind::AiError, Some(&*longest_code)),
        (&too_long_code, SeatFaultKind::AiError, Some("Other")),
        ("no such luck", SeatFaultKind::AiError, Some("Other")),
        ("ForbiddenQuery", SeatFaultKind::ForbiddenQuery, None),
        ("ForeignStep", SeatFaultKind::ForeignStep, None),
    ];
    for (code, kind, recorded_code) in cases {
        let answer =
            format!(r#"{{"type":"failed","code":"{code}","message":"out of ideas","steps":[]}}"#);
        let fault = Bench::new().play_fault(&print_command(&answer), AMPLE);
        assert_eq!(fault.kind, kind, "{code}");
        assert!(fault.message.contains("out of ideas"), "{fault:?}");
        if recorded_code.is_some() {
            assert_eq!(fault.code.as_deref(), recorded_code, "{code}");
        }
        if recorded_code == Some("Other") {
            assert!(fault.message.contains(code), "{fault:?}");
        }
    }
}

/// A failed turn keeps the steps it reports.
#[test]
fn failed_turn_keeps_its_steps() {
    let answer = r#"{"type":"failed","code":"STUCK","message":"m","steps":[{"kind":"begin_stage2"},{"kind":"finish_stage2"}]}"#;
    let fault = Bench::new().play_fault(&print_command(answer), AMPLE);
    assert_eq!(
        fault.steps,
        [ReplayStep::BeginStage2, ReplayStep::FinishStage2]
    );
}

/// A seat that cannot apply an observed step has diverged.
#[test]
fn failed_observation_is_a_divergence() {
    let answer = r#"{"type":"failed","code":"REFUSED","message":"m","steps":[]}"#;
    let reaction = format!("{}\nexit 1", print_command(answer));
    let fault = Bench::new()
        .reacting_seat(&reaction, AMPLE)
        .observe(&[ReplayStep::EndTurn])
        .expect_err("the seat failed");
    assert_eq!(fault.kind, SeatFaultKind::Diverged);
}

/// A missing field of the diagnostics is absent, and an unknown one is ignored.
#[test]
fn diagnostics_may_miss_fields_and_hold_unknown_ones() {
    let answer = format!(
        r#"{{"type":"played","steps":[],"diagnostics":{{"dropped_candidates":4,"mood":"fine"}},"state_hash":"{}"}}"#,
        "0".repeat(64)
    );
    let turn = Bench::new()
        .reacting_seat(&print_command(&answer), AMPLE)
        .play_power_turn()
        .expect("the answer is sound");
    let expected = SeatDiagnostics {
        dropped_candidates: Some(4),
        ..SeatDiagnostics::default()
    };
    assert_eq!(turn.diagnostics, expected);
}

/// A seat that does not complete the first exchange could not be started.
#[test]
fn seat_that_does_not_greet_cannot_be_started() {
    let cases = [
        ("it ends at once", "exit 3".to_owned()),
        (
            "it greets with nonsense",
            format!("read -r request\n{}", print_command("hello yourself")),
        ),
        ("it says nothing", "sleep 300".to_owned()),
        (
            "it cannot play",
            format!(
                "read -r request\n{}",
                print_command(r#"{"type":"failed","code":"SICK","message":"m","steps":[]}"#)
            ),
        ),
    ];
    for (case, script) in cases {
        let bench = Bench::new();
        let program = write_program(&bench.directory, "seat", &script);
        let error = bench.spawn(&program, SHORT).err().expect(case);
        assert_eq!(error.code, GymErrorCode::SeatStart, "{case}");
    }
}

/// A program that does not exist cannot be started.
#[test]
fn missing_program_cannot_be_started() {
    let bench = Bench::new();
    let error = bench.spawn(&bench.file("nothing"), AMPLE).err();
    assert_eq!(error.map(|error| error.code), Some(GymErrorCode::SeatStart));
}

/// A seat of another protocol starts, so that the referee can name both numbers.
#[test]
fn seat_of_another_protocol_is_described_with_its_number() {
    let bench = Bench::new();
    let ready = ready_line(&bench.job).replace(r#""protocol":1"#, r#""protocol":2"#);
    let script = format!(
        "read -r request\n{}\nread -r request",
        print_command(&ready)
    );
    let program = write_program(&bench.directory, "seat", &script);
    let seat = bench.spawn(&program, AMPLE).expect("the seat greets");
    assert_eq!(seat.describe().protocol, 2);
}

/// `stop` tells the seat to end, and the process is gone afterwards.
#[test]
fn stopped_seat_is_told_and_ends() {
    let bench = Bench::new();
    let (process_file, request_file) = (bench.file("process"), bench.file("request"));
    let script = format!(
        "echo $$ > '{}'\nread -r request\n{}\nIFS= read -r request\nprintf '%s' \"$request\" > '{}'",
        path_text(&process_file),
        print_command(&ready_line(&bench.job)),
        path_text(&request_file)
    );
    let program = write_program(&bench.directory, "seat", &script);
    let mut seat = bench.spawn(&program, AMPLE).expect("the seat greets");
    seat.stop();
    assert!(ends_soon(&process_file), "the seat still runs");
    let request = std::fs::read_to_string(&request_file).expect("the seat noted its request");
    let request: serde_json::Value = serde_json::from_str(&request).expect("a JSON request");
    assert_eq!(request, serde_json::json!({ "type": "stop" }));
}

/// Dropping a seat ends it and its children without waiting for them.
#[test]
fn dropped_seat_is_ended_with_its_children() {
    let bench = Bench::new();
    let (process_file, child_file) = (bench.file("process"), bench.file("child"));
    let script = format!(
        "echo $$ > '{}'\nsleep 300 &\necho $! > '{}'\nread -r request\n{}\nwait",
        path_text(&process_file),
        path_text(&child_file),
        print_command(&ready_line(&bench.job))
    );
    let program = write_program(&bench.directory, "seat", &script);
    let seat = bench.spawn(&program, AMPLE).expect("the seat greets");
    let start = Instant::now();
    drop(seat);
    assert!(start.elapsed() < MARGIN, "{:?}", start.elapsed());
    assert!(ends_soon(&process_file), "the seat still runs");
    assert!(ends_soon(&child_file), "the child still runs");
}
