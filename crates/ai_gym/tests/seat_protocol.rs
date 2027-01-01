//! The seat protocol as the real `ai-gym seat` speaks it (design §2.2.5, §2.5; G-3).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

use common::pack::write_pack;
use common::scenario::{MATCH_SEED, small_war, static_scenario};
use common::scratch::{ScratchDirectory, path_text};
use common::tool::{PROGRAM, assert_refused, run_tool};
use serde_json::{Value, json};
use turn_engine::{ReplayStep, replay_from_static_scenario};

/// Longest wait for a line of a seat, far beyond the work of any test here.
const PATIENCE: Duration = Duration::from_secs(120);

/// A running seat of the small war that the test talks to line by line.
struct RawSeat {
    process: Child,
    requests: Option<ChildStdin>,
    answers: Receiver<String>,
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
        let output = BufReader::new(process.stdout.take().expect("fixture: a piped output"));
        let (sender, answers) = channel();
        std::thread::spawn(move || {
            let lines = output.lines().map_while(Result::ok);
            lines.for_each(|line| sender.send(line).unwrap_or_default());
        });
        Self {
            requests: process.stdin.take(),
            answers,
            process,
            _directory: directory,
        }
    }

    /// Starts the seat and completes the first exchange.
    fn greeted() -> Self {
        let mut seat = Self::start();
        seat.ask(&json!({ "type": "hello", "protocol": 1 }));
        seat
    }

    /// Sends one request.
    fn send(&mut self, request: &Value) {
        let requests = self.requests.as_mut().expect("fixture: an open input");
        writeln!(requests, "{request}").expect("the seat reads its requests");
    }

    /// Sends one request and reads the answer.
    fn ask(&mut self, request: &Value) -> Value {
        self.send(request);
        let answer = self.next_line().expect("the seat answers");
        serde_json::from_str(&answer).expect("the seat answers with one JSON value")
    }

    /// Returns the next line of the seat, or nothing at the end of its output. A silent seat is
    /// killed, so that it cannot hang the test.
    fn next_line(&mut self) -> Option<String> {
        match self.answers.recv_timeout(PATIENCE) {
            Ok(line) => Some(line),
            Err(RecvTimeoutError::Disconnected) => None,
            Err(RecvTimeoutError::Timeout) => {
                let _ = self.process.kill();
                panic!("the seat says nothing");
            }
        }
    }

    /// Returns what the seat still writes, and its exit code.
    fn finish(mut self) -> (String, Option<i32>) {
        let rest = std::iter::from_fn(|| self.next_line()).collect();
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
    let mut seat = RawSeat::greeted();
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
    let mut seat = RawSeat::greeted();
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
    let mut seat = RawSeat::greeted();
    seat.send(&json!({ "type": "stop" }));
    assert_eq!(seat.finish(), (String::new(), Some(0)));
}

/// A seat whose input ends, as when the run was interrupted, exits with code 0.
#[test]
fn seat_exits_when_its_input_ends() {
    let mut seat = RawSeat::greeted();
    seat.requests = None;
    assert_eq!(seat.finish(), (String::new(), Some(0)));
}

/// A seat that cannot apply a step reports the failure and exits with code 1.
#[test]
fn seat_exits_after_a_step_it_cannot_apply() {
    let mut seat = RawSeat::greeted();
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
