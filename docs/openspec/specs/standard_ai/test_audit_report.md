---
sdd_report_id: TAR-standard_ai
sdd_subsystem_id: standard_ai
review_dispatch: "batch; peak 4/4; eligible 4; delivery (results returned grouped, no peak shortfall)"
test_audit_verdict: APPROVED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - crates/standard_ai/tests/planner_errors.rs
---

# Test Audit Report: `standard_ai`, iteration 5 (delta audit after a code review of the finished cut)

## Audit Summary

**Verdict: APPROVED.** 0 Blocker, 2 Major, 3 Nit.

* **Open Majors:** TEST-048 and TEST-049. Both are coverage gaps that a wrong implementation would pass. The verdict does not depend on them.
* **Where the active findings are:** TEST-048 is in a test added this round. TEST-049 is tagged `[EARLIER-ROUND MISS]`: its test did not change, and this round's fixture makes the missing case testable. All three Nits are in changed code.
* **Prior findings:** TEST-045 and TEST-046 are resolved. The rejected TEST-047 was not raised again.
* **Audit integrity:** compacted agents: none. Unknown compaction status: none. `planner_errors.rs` was cleanly audited in full mode this round. The other ten changed files were audited in delta mode.
* **Not audited:** the test-only blocks inside the crate (`src/match_runner/replay_check.rs`, `src/batch/worker_pool.rs`) and `src/pack_job.rs` are outside the listed test files. The rigor and fidelity auditors only checked them against what the header of `batch.rs` claims.
* **Basis:** static reading only. Nothing was compiled or run.

Tier notes:

* `sdd-egm-code-auditor-test-rigor`: 2 Major, 1 Nit.
* `sdd-egm-code-auditor-test-fidelity`: 1 Nit.
* `sdd-egm-code-auditor-test-maintainability`: 1 Nit.
* `sdd-egm-code-auditor-practical-verification`: 🟢 PASS, no findings. Run again because the build plan text changed (its account of this round).
* `sdd-egm-code-auditor-eval-rigor`: 🟢 FAST_PASS: No eval files to audit.
* 🟢 FAST_PASS (Carryover): the other 27 test files are unchanged and are carried forward.

## Code-Review Gaps Addressed This Round

| Gap | Result |
|---|---|
| A late refusal by `apply_action` (G-1) | Closed |
| A failure in the middle of a game (§2.2.5) | Closed at the library level. The tool's text line for it is open (TEST-049). |
| Exit code 1 for results that cannot be written (§2.2.6) | Closed |
| The two `EngineFault` cases of a planner (§2.5) | Closed |
| A garrison that cannot entrench (§2.2.3) | Closed |
| Convoy duty in the first turn in range (§2.3.2) | Closed |
| `MatchSummary::failed_before_start` (§2.2.5) | Partly closed (TEST-048) |
| `ReplayMismatch` and `WorkerFailed` | Not audited here (tests are inside the crate) |

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
|---|---|---|---|---|
| TEST-048 | 🟡 Major | test-rigor | `match_records.rs:305-325` | Never-started game record test checks only three of its values |
| TEST-049 | 🟡 Major | test-rigor | `tool_output.rs:301-324` | [EARLIER-ROUND MISS] Failed text line's round and power are untested |
| TEST-050 | 🟢 Nit | test-rigor | `match_runner.rs:131-155` | Mid-game failure test never checks that replay result stays absent |
| TEST-051 | 🟢 Nit | test-maintainability | `match_runner.rs:151-154`, `batch.rs:115-118` | Four no-final-values assertions are written in two tests |
| TEST-052 | 🟢 Nit | test-fidelity | `common/scenario.rs:270-286` | Overflow fixture comment omits the other power's maximum capacity |

## Major: coverage gaps

### [🟡 Major] TEST-048: The record of a game that never started is mostly unchecked
* **Location**: `crates/standard_ai/tests/match_records.rs:305-325` (`a_game_that_never_started_is_recorded_as_failed`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  assert_eq!(summary.power_turns, 0);
  assert_eq!(summary.final_state_hash, None);
  ```
* **Coverage Gap**:
  1. §2.2.5 says that every counter is zero and every optional value is absent, and the function carries `scenario_id` and `seed` into the record. The test checks the outcome, one counter and one optional value.
  2. A constructor that hard-codes `seed: 0`, drops the `scenario_id`, returns `final_turn: Some(0)` or `allied_victory_points: Some(0)`, sets `replay_verified: Some(false)`, or starts another counter above zero would pass. The doc comment ("counts nothing and has no final state") claims more than is checked.
* **Recommended Tests**:
  1. `MatchSummary` derives `PartialEq`, so compare the whole value with one `assert_eq!` in place of the three assertions.
  2. The expected value has the given `scenario_id`, `seed` and `Failed` outcome, zero for all five counters, empty `capitulations` and `power_activity`, and `None` for every optional field.

### [🟡 Major] TEST-049: [EARLIER-ROUND MISS] No test checks that a failed game's text line names its round and power
* **Location**: `crates/standard_ai/tests/tool_output.rs:301-324` (`a_failed_game_is_printed_with_code_and_message`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  for token in [SCENARIO_ID, "4100417", "failed", &message, "no result"] {
      assert!(game_lines[0].contains(token), "{token}: {}", run.output);
  }
  ```
* **Coverage Gap**:
  1. §2.2.6 requires a failed line to show the error code, its message and, when known, the round and power. Every failed game in the tool tests uses `unplayable_scenario()`, where `turn` and `major_power_id` are both `None`.
  2. Deleting the round and power parts of `outcome_text` in `crates/standard_ai/src/cli/text_report.rs:55-63` would leave every test green.
  3. This does not reopen TEST-007. That decision rested on a mid-game fault being unreachable, and `overflowing_economy("germany")` now reaches one without a seam. TEST-018 excluded only the `replay MISMATCH` line.
* **Recommended Tests**:
  1. Add one test that writes `overflowing_economy("germany")` with `write_pack` and runs the tool on one seed of several digits.
  2. Take the expected message from `run_match`, as the present test does, and remove it from the line so that it cannot supply the tokens by accident.
  3. Assert exit code 1, that the rest of the line contains `uk`, and that `assert_shows_numbers` finds both the seed and round `1`. Do not pin the sentence.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
|---|---|---|---|
| TEST-050 | `crates/standard_ai/tests/match_runner.rs:131-155` (`a_failure_in_the_middle_of_a_game_keeps_what_was_counted`) | No test asks for a replay of a failed game. §2.2.5 says its `replay_verified` stays absent. `Some(false)` would pass, and the tool would print `replay MISMATCH` for a game never replayed. | Run this game with `verify_replay: true` and assert `summary.replay_verified` is `None`. |
| TEST-051 | `crates/standard_ai/tests/match_runner.rs:151-154` and `crates/standard_ai/tests/batch.rs:115-118` | The four "no final values" assertions are written twice (`AGENTS.md`: do not repeat a block of logic). Borderline: four flat assertions, two copies. | Add one helper with a doc comment under `tests/common/`, for example `assert_no_final_values`, and call it from both tests. |
| TEST-052 | `crates/standard_ai/tests/common/scenario.rs:270-286` (`overflowing_economy`) | `ic_per_military_factory = i64::MAX` also puts the other power at the engine's maximum capacity, and the doc comment does not say so. A later change in the planner's arithmetic could fail the mid-game test for an unexplained reason. Current code and result are correct. | Add one sentence to the doc comment: "The other power has the highest capacity that the engine allows." |

## Prior-Finding Closure

| Prior ID | Status | Evidence |
|---|---|---|
| TEST-045 | RESOLVED | `tool_output.rs` checks the closing line's victories by side. |
| TEST-046 | RESOLVED | `tool_output.rs` compares the labelled figures by side. |
| TEST-047 | HONORED (REJECTED/DEFERRED) | No test change, as decided. Not raised again. |
| TEST-007 | HONORED (REJECTED/DEFERRED) | No test of `GameDidNotEnd`, `IntegerOverflow` or a `ReplayMismatch` record was asked for. The mid-game fault is now reached by a fixture (see TEST-049). |

The other findings from TEST-001 to TEST-044 were closed or honored in earlier iterations and were not reopened.

## Notes (Not Counted)

1. For G-8, §4.3.3 asks for the wall time of the eight-seed batch with 1 and with 4 workers, and for equal output. `--timings` reports per-game times only, so time the whole command.
2. Carried from iteration 3, not re-examined: `match_report_totals.rs` expects an entry for Germany on the hand-played side, and needs the British units to attack at least once within two rounds. Either failure would show as a loud test failure, not as a false pass.
