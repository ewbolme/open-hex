//! The seat protocol as the real `ai-gym seat` speaks it, and the refusal of seats that do not
//! fit the run (design §2.2.5, §2.5; G-3, INV-5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::Duration;

use ai_gym::{ProcessSeat, SeatFaultKind, SeatSlot, play_game};
use common::games::{ALLIED_ENTRY, AXIS_ENTRY, forfeit, job, plain_options};
use common::pack::write_pack;
use common::scenario::{MATCH_SEED, border_bundle, small_war, static_scenario};
use common::scratch::{ScratchDirectory, path_text};
use common::scripted_seat::{ScriptedSeat, script};
use common::tool::{assert_refused, run_tool};
use serde_json::{Value, json};
use sim_core::PlayableSide;
use turn_engine::{ReplayStep, replay_from_static_scenario};

/// The program of this build.
const PROGRAM: &str = env!("CARGO_BIN_EXE_ai-gym");

/// A running seat of the small war that the test talks to line by line.
struct RawSeat {
    process: Child,
    requests: Option<ChildStdin>,
    answers: BufReader<ChildStdout>,
    _directory: ScratchDirectory,
}

impl RawSeat {
    /// Starts the seat.
    fn start() -> Self {
        let directory = ScratchDirectory::new();
        let scenario = write_pack(&directory, "pack", &small_war());
        let mut process = Command::new(PROGRAM)
            .args(["seat", "--scenario", path_text(&scenario)])
            .args(["--seed", &MATCH_SEED.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("the program starts");
        Self {
            requests: process.stdin.take(),
            answers: BufReader::new(process.stdout.take().expect("fixture: a piped output")),
            process,
            _directory: directory,
        }
    }

    /// Sends one request.
    fn send(&mut self, request: &Value) {
        let requests = self.requests.as_mut().expect("fixture: an open input");
        writeln!(requests, "{request}").expect("the seat reads its requests");
    }

    /// Sends one request and reads the answer.
    fn ask(&mut self, request: &Value) -> Value {
        self.send(request);
        let mut answer = String::new();
        self.answers
            .read_line(&mut answer)
            .expect("the seat answers with text");
        serde_json::from_str(&answer).expect("the seat answers with one JSON value")
    }

    /// Returns what the seat still writes, and its exit code.
    fn finish(mut self) -> (String, Option<i32>) {
        let rest = self.answers.lines().map_while(Result::ok).collect();
        let status = self.process.wait().expect("the seat ends");
        (rest, status.code())
    }
}

/// Returns the state hash of the small war after `steps`.
fn hash_after(steps: &[ReplayStep]) -> String {
    let (_, replay) = replay_from_static_scenario(static_scenario(small_war()), MATCH_SEED, steps)
        .expect("fixture: the steps are legal");
    replay.final_state_hash.to_hex()
}

/// The greeting tells protocol, AI version, scenario and starting state.
#[test]
fn seat_greets_with_its_protocol_version_and_state() {
    let ready = RawSeat::start().ask(&json!({ "type": "hello", "protocol": 1 }));
    assert_eq!(
        ready,
        json!({
            "type": "ready",
            "protocol": 1,
            "ai_version": standard_ai::AI_VERSION,
            "scenario_bundle_hash": static_scenario(small_war()).bundle_hash().to_hex(),
            "state_hash": hash_after(&[]),
        })
    );
}

/// The seat applies observed steps to its own engine and answers with the new state.
#[test]
fn seat_answers_observed_steps_with_its_new_state() {
    let mut seat = RawSeat::start();
    seat.ask(&json!({ "type": "hello", "protocol": 1 }));
    let entrench = json!({
        "domain": "ground",
        "action": { "kind": "entrench_unit", "unit_id": "uk_rear" }
    });
    let steps = json!([
        { "kind": "begin_stage2" },
        { "kind": "finish_stage2" },
        { "kind": "action", "action": entrench },
        { "kind": "end_turn" }
    ]);
    let answer = seat.ask(&json!({ "type": "observe", "steps": steps }));
    let hash = hash_after(&[
        ReplayStep::BeginStage2,
        ReplayStep::FinishStage2,
        common::orders::entrench("uk_rear"),
        ReplayStep::EndTurn,
    ]);
    assert_eq!(answer, json!({ "type": "observed", "state_hash": hash }));
}

/// The seat answers `play` with the steps of a turn, its diagnostics and the state after it.
#[test]
fn seat_plays_a_turn() {
    let mut seat = RawSeat::start();
    seat.ask(&json!({ "type": "hello", "protocol": 1 }));
    let answer = seat.ask(&json!({ "type": "play" }));
    assert_eq!(answer["type"], "played");
    assert!(answer["steps"].as_array().is_some_and(|steps| {
        !steps.is_empty() && steps.iter().all(|step| step["kind"] != "end_turn")
    }));
    assert!(answer["diagnostics"]["land_contact"].is_boolean());
    let after_turn = seat.ask(&json!({ "type": "observe", "steps": [] }));
    assert_eq!(after_turn["state_hash"], answer["state_hash"]);
}

/// After `stop` the seat writes nothing and exits with code 0.
#[test]
fn stopped_seat_exits_in_silence() {
    let mut seat = RawSeat::start();
    seat.ask(&json!({ "type": "hello", "protocol": 1 }));
    seat.send(&json!({ "type": "stop" }));
    assert_eq!(seat.finish(), (String::new(), Some(0)));
}

/// A seat whose input ends, as when the run was interrupted, exits with code 0.
#[test]
fn seat_exits_when_its_input_ends() {
    let mut seat = RawSeat::start();
    seat.ask(&json!({ "type": "hello", "protocol": 1 }));
    seat.requests = None;
    assert_eq!(seat.finish(), (String::new(), Some(0)));
}

/// A seat that cannot apply a step reports the failure and exits with code 1.
#[test]
fn seat_exits_after_a_step_it_cannot_apply() {
    let mut seat = RawSeat::start();
    seat.ask(&json!({ "type": "hello", "protocol": 1 }));
    let illegal = json!([{ "kind": "finish_stage2" }]);
    let answer = seat.ask(&json!({ "type": "observe", "steps": illegal }));
    assert_eq!(answer["type"], "failed");
    assert_eq!(seat.finish(), (String::new(), Some(1)));
}

/// A seat without a readable scenario, or without a seed, is refused.
#[test]
fn seat_without_scenario_or_seed_is_refused() {
    let directory = ScratchDirectory::new();
    let missing = directory.path().join("nothing");
    let run = run_tool(&["seat", "--scenario", path_text(&missing), "--seed", "1"]);
    assert_refused(&run, "a scenario that does not exist");
    let scenario = write_pack(&directory, "pack", &small_war());
    let run = run_tool(&["seat", "--scenario", path_text(&scenario)]);
    assert_refused(&run, "no seed");
}

/// A seat that was started on another scenario or with another seed is refused before its first
/// turn.
#[test]
fn seat_of_another_game_is_refused() {
    let directory = ScratchDirectory::new();
    let other_scenario = write_pack(&directory, "other", &border_bundle());
    let same_scenario = write_pack(&directory, "same", &small_war());
    let start = |scenario: &Path, seed| {
        ProcessSeat::spawn(
            AXIS_ENTRY,
            Path::new(PROGRAM),
            None,
            scenario,
            seed,
            Duration::from_secs(60),
        )
        .expect("the seat starts")
    };
    let job = job(small_war());
    for mut axis in [
        start(&other_scenario, MATCH_SEED),
        start(&same_scenario, MATCH_SEED + 1),
    ] {
        let mut allies = ScriptedSeat::new(ALLIED_ENTRY, &job, script(Vec::new()));
        let record = play_game(
            &job,
            SeatSlot::Ready(&mut allies),
            SeatSlot::Ready(&mut axis),
            &plain_options(),
        );
        assert_eq!(
            forfeit(&record),
            (PlayableSide::Axis, SeatFaultKind::Mismatch)
        );
        assert_eq!(record.final_round, 0);
    }
}
