---
sdd_report_id: CCR-standard_ai
sdd_subsystem_id: standard_ai
sdd_status: OK
review_dispatch: "batch; peak 4/4; eligible 5; delivery"
sdd_code_verdict: APPROVED
active_agents: [sdd-egm-code-auditor-authenticity, sdd-egm-code-auditor-runtime-resilience, sdd-egm-code-auditor-general, sdd-egm-code-auditor-security, sdd-egm-code-auditor-contract-readability]
dropped_agents: []
compacted_agents: [sdd-egm-code-auditor-general]
unknown_compaction_agents: []
clean_full_audited_files: []
iteration: 1
---

# Code Critic Report: `standard_ai`, Iteration 1

## 1. Executive Summary

**Verdict: APPROVED.** There are 0 Blockers, 9 Majors and 14 Nits.

The round covered the whole cut at revision `c0f0023`: 84 production files, all read in full, and 38 test files (authenticity lens). It was static reading only. Nothing was built or run, so the proposed fixes and tests are unexecuted.

The 9 Majors are of three kinds:

* **One behaviour defect** (CODE-001): a far unit can be ordered at a capture target that the executor cannot guide it to. It was found by tracing the code, not by a run.
* **Six test gaps** (CODE-002 to CODE-007): documented promises that no test exercises. The authenticity reviewer showed no wrong result from them.
* **Two doc comment omissions** (CODE-008 and CODE-009).

| Lens | Blocker | Major | Nit | Compacted |
| :--- | :-: | :-: | :-: | :-: |
| `authenticity` | 0 | 6 | 3 | false |
| `runtime_resilience` | 0 | 0 | 2 | false |
| `general` | 0 | 1 | 0 | true |
| `security` | 0 | 0 | 1 | false |
| `contract_readability` | 0 | 2 | 9 | false |

One Nit (CODE-015) was raised by two lenses and is counted once above for each of them and once in the total.

* **Pruned lenses.** `agentic_security` and `prompt_governance` were not dispatched, because the design declares `Eval Scope: None` and the targets hold no prompt or agent file. `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected`.
* **Origin of findings.** This is the first round, so all 9 active Majors come from its full read. There are 0 `[EARLIER-ROUND MISS]` findings and no `[PRE-EXISTING]` observations.
* **CompactedAgents:** `sdd-egm-code-auditor-general`. It reported that it re-read the code behind its finding after the compaction, and wrote its other checklist lines from its summary of the first pass.
* **UnknownCompactionAgents:** none.
* **CleanFullAuditedFiles:** none, because the compacted reviewer covered all 84 files.

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| CODE-001 | 🟡 Major | `general` | `theater/ground_orders/capture.rs` | Far units can stall when sent straight at a capture target |
| CODE-002 | 🟡 Major | `authenticity` | `turn_player/engine_session.rs` | No test would catch an `apply_action` refusal (G-1) |
| CODE-003 | 🟡 Major | `authenticity` | `match_runner/game_loop.rs` | Mid-game failure handling has no test |
| CODE-004 | 🟡 Major | `authenticity` | `replay_check.rs`, `worker_pool.rs` | `ReplayMismatch` and `WorkerFailed` have no test |
| CODE-005 | 🟡 Major | `authenticity` | `cli.rs` | Exit code 1 for unwritable output is untested |
| CODE-006 | 🟡 Major | `authenticity` | `strategic/spending.rs`, `situation/planner_errors.rs` | Planner `EngineFault` cases are untested |
| CODE-007 | 🟡 Major | `authenticity` | `ground_orders.rs`, `task_force_order.rs` | Garrison entrench and convoy arrival conditions are untested |
| CODE-008 | 🟡 Major | `contract_readability` | `directives.rs` | `plan_theater_directives` doc omits an error it returns |
| CODE-009 | 🟡 Major | `contract_readability` | `theater.rs` | `plan_theater` doc omits an error it returns |
| CODE-010 | 🟢 Nit | `security` | `cli/scenario_source.rs` | A named pipe as `--scenario` blocks the tool |
| CODE-011 | 🟢 Nit | `contract_readability` | `cli/scenario_source.rs` | Load advice is wrong for a faulty pack |
| CODE-012 | 🟢 Nit | `runtime_resilience` | `situation/war_status.rs` | Diplomacy lookup errors read as peace |
| CODE-013 | 🟢 Nit | `runtime_resilience` | `strategic/force_shares.rs` | Unknown queued unit type is skipped silently |
| CODE-014 | 🟢 Nit | `authenticity` | `match_summary.rs` | `failed_before_start` is never tested |
| CODE-015 | 🟢 Nit | `authenticity` / `contract_readability` | `theater/naval_orders.rs` | Unused parameters and a `Result` that never fails |
| CODE-016 | 🟢 Nit | `authenticity` | `ground_orders/defence.rs` | Only threatened victory hexes are held first |
| CODE-017 | 🟢 Nit | `contract_readability` | `error.rs` | `EngineFault` doc omits the planner case |
| CODE-018 | 🟢 Nit | `contract_readability` | `strategic/industry.rs` | Two local names misstate what they hold |
| CODE-019 | 🟢 Nit | `contract_readability` | `summary.rs`, `ground_orders.rs` | Ground task choice is written twice |
| CODE-020 | 🟢 Nit | `contract_readability` | `theater.rs` | One public doc line is unwrapped |
| CODE-021 | 🟢 Nit | `contract_readability` | `cli/text_report.rs` | `nation_name` copies an existing helper |
| CODE-022 | 🟢 Nit | `contract_readability` | `crates/standard_ai/Cargo.toml` | One dev-dependency is redundant |
| CODE-023 | 🟢 Nit | `contract_readability` | `recorded.rs` | Hash doc hardcodes the AI version |

### [🟡 Major] CODE-001: Far units can stall when sent straight at a capture target

* **Location**: `crates/standard_ai/src/theater/ground_orders/capture.rs:43-51` (`capture_targets`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```rust
              .map_or(GroundTask::Hold { hex: coord }, |(rank, chosen)| {
                  GroundTask::Capture {
                      target: situation.map.coord(chosen.target.hex),
                      rank: u8::try_from(rank).unwrap_or(u8::MAX),
                  }
  ```
* **What's Wrong**:
  1. Routes are searched with `ANY_LENGTH`, so any free unit with a land route gets `CaptureHex` on the final target, however long the route is.
  2. The executor's backward search (`compute_land_backward_dijkstra`, `crates/tactical_executor/src/pathfinding/land.rs:217-276`) stops 16 hexes from the goal and at 512 expanded nodes. A unit farther out has no strategic distance, and `select_best_land_frontier_terminal` (lines 288-314) then accepts only hexes that are closer in a straight line.
  3. Where a coast or closed territory forces a detour (for example a unit 30 hexes from the target across a bay), no such hex exists. The executor records `UnreachableTarget`, the unit does not march, and the same happens each turn while it keeps the target. `advance.rs` already avoids this with a point at most 12 hexes ahead.
  4. Limits: this was traced, not run, and no such place was identified on the shipped map. Design §2.3.2 requires the intermediate point only for the advance rule, so this breaks the intent of the capture rule ("Free units are split among the targets") rather than an explicit sentence.
* **How to Fix**:
  1. In `capture_targets`, when `chosen.routes.steps_from(unit.hex)` exceeds `ADVANCE_STEP_DISTANCE`, assign `GroundTask::March` to `chosen.routes.point_ahead(unit.hex, ADVANCE_STEP_DISTANCE)`; otherwise keep `GroundTask::Capture`. The route field is already computed.
  2. Add one sentence to design §2.3.2 for the capture rows.
* **Tests to Add**: One theatre with a unit in contact and a second unit behind a bay more than 16 hexes from the target. The second unit's objective is a point on its own land route.

### [🟡 Major] CODE-002: No test would catch an `apply_action` refusal (G-1)

* **Location**: `crates/standard_ai/src/turn_player/engine_session.rs:136-140` (`apply_if_valid`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  // A refusal changes nothing, whichever of the two calls makes it.
  Err(ApplyActionError::Validation(_)) => {
      self.refused_actions = self.refused_actions.saturating_add(1);
      Ok(())
  }
  ```
* **What's Wrong**:
  1. G-1 requires that `apply_action` never returns a validation error for an AI action. For the turn player's own actions, such an error only raises `dropped_candidates`, the same counter as a normal `validate_action` refusal. No test reads the difference, so a breach would pass unseen.
  2. The branch is never run, because `WatchedEngine::refuses` makes `validate_action` refuse first. The executor's actions are covered, because it halts in this case.
* **How to Fix**: Let `WatchedEngine::apply_action` record validation errors returned by the real engine. The production code can stay as it is.
* **Tests to Add**: Assert that the recorded list is empty in `every_action_is_validated_before_it_is_applied`.

### [🟡 Major] CODE-003: Mid-game failure handling has no test

* **Location**: `crates/standard_ai/src/match_runner/game_loop.rs:184-209` (`Game::fail`); the stated reason is at `crates/standard_ai/tests/batch.rs:4-6`
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  let is_poisoned = self.engine.is_poisoned();
  let (code, message) = if is_poisoned {
      let message = format!("the session is poisoned after: {}", error.message);
      (StandardAiErrorCode::EngineFault, message)
  ```
* **What's Wrong**:
  1. No test reaches `Game::fail`, which holds several promises of §2.2.5: counters up to the failure, the round and power of the failure, the poisoned code and absent final values.
  2. The test header says the public interface cannot reach a mid-game failure. The reviewer's reading of the engine suggests it can: `TurnEngine::end_turn` starts the next power's economy inside the closure that poisons the session on error (`crates/turn_engine/src/engine.rs:458-470`, `lifecycle.rs:295`), and `unplayable_scenario` already overflows that step for Britain, the first power.
* **How to Fix**: Correct the header comment and add the test below.
* **Tests to Add**: One test with the same overflow given to Germany (its tier unlocked and enough German hexes with `u16::MAX` factories), so that Britain's turn succeeds and its `end_turn` fails. Assert `Failed` with `EngineFault`, `turn: Some(1)`, power `uk`, `power_turns == 1` and no final values.

### [🟡 Major] CODE-004: `ReplayMismatch` and `WorkerFailed` have no test

* **Location**: `crates/standard_ai/src/match_runner/replay_check.rs:14-29` (`confirm_replay`); `crates/standard_ai/src/batch/worker_pool.rs:72-76` (`join_worker`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  if replayed_hash == expected_hash {
      Ok(())
  } else {
      Err(format!(
  ```
* **What's Wrong**:
  1. Every replay test expects `Some(true)`. A `confirm_replay` that always returned `Ok` would pass the whole suite, including the G-3 and INV-2 checks that rely on `replay_verified`.
  2. The promise that a panicking worker gives an error, and not a panic of the scope, is also unchecked. `tests/batch.rs` says the public interface cannot reach these, but both can be called from an in-module test.
* **How to Fix**: Add the two small `#[cfg(test)]` tests below. `GameDidNotEnd` can stay untested, because the design calls it unreachable.
* **Tests to Add**:
  1. Call `confirm_replay` with a wrong expected hash and expect `Err`.
  2. Call `play_on_workers` with a closure that panics and expect `WorkerFailed`.

### [🟡 Major] CODE-005: Exit code 1 for unwritable output is untested

* **Location**: `crates/standard_ai/src/cli.rs:86-98` (`run`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  Err(error) => ToolFailure {
      exit_code: GAME_FAILED,
      message: format!("the results cannot be written: {error}"),
  },
  ```
* **What's Wrong**: §2.2.6 promises exit code 1 when the results cannot be written to standard output. `run` accepts any `impl Write`, but every test passes a `Vec<u8>`, which never fails.
* **How to Fix**: Add the test below.
* **Tests to Add**: Call `run` for a one-round game with a fixed-size output such as `&mut [0u8; 0][..]`. Assert exit code 1 and a message on standard error.

### [🟡 Major] CODE-006: Planner `EngineFault` cases are untested

* **Location**: `crates/standard_ai/src/strategic/spending.rs:39-44` (`Spending::read`); `crates/standard_ai/src/situation/planner_errors.rs:36-41` (`unknown_unit_type`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  let stockpile = input.view.economy.stockpiles.get(power).ok_or_else(|| {
      failure(
          StandardAiErrorCode::EngineFault,
          format!("the view shows no economy of its active power {power}"),
  ```
* **What's Wrong**: §2.5 names both cases: a view without the active power's economy, and a unit whose type the scenario lacks. `tests/planner_errors.rs` covers only `NotActivePower` and `UnknownTheater`. §2.2.8 tells `wasm_bridge` to handle these errors, so the code it receives matters.
* **How to Fix**: Add the test below.
* **Tests to Add**: One two-row test in `planner_errors.rs`. Clone the view, remove `stockpiles["uk"]` in one row and rename a unit's `unit_type_id` in the other, then assert `EngineFault` from `plan_strategic_turn`.

### [🟡 Major] CODE-007: Garrison entrench and convoy arrival conditions are untested

* **Location**: `crates/standard_ai/src/theater/ground_orders.rs:33-43` (`entrench_garrisons`); `crates/standard_ai/src/theater/naval_orders/task_force_order.rs:41-49` (`order_to_duty`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  .filter(|garrison| garrison.can_entrench())
  ```
  ```rust
  let arrives_this_turn = steps <= movement.min(LONGEST_APPROACH_DISTANCE)
      && is_beside_route(scenario, sea_hex, duty.route_id);
  if is_on_route || arrives_this_turn {
  ```
* **What's Wrong**:
  1. §2.2.3 gives an action only to a garrison that can still entrench. No test has a garrison that has acted or is fully entrenched, so removing the filter would break nothing.
  2. §2.3.2 gives the convoy mission in the first turn in which the task force is in range. Tests cover a fleet on the route and one about two seas away, never one in the adjacent zone, so `arrives_this_turn` could always be false unnoticed.
* **How to Fix**: Add the two checks below.
* **Tests to Add**:
  1. In `garrison_orders.rs`, set `entrenchment` of `unit_0` to `MAX_ENTRENCHMENT` in a cloned view. Assert no garrison action and no objective for the unit.
  2. In `task_forces_on_station_get_the_duty_of_their_class`, add a row with a destroyer at `(8, 5)`, in the adjacent middle sea and one hex from the route. Expect the escort mission.

### [🟡 Major] CODE-008: `plan_theater_directives` doc omits an error it returns

* **Location**: `crates/standard_ai/src/directives.rs:58-61` (`plan_theater_directives`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  /// # Errors
  ///
  /// Returns [`StandardAiError`] when the power is not the view's active power or a calculation
  /// overflows.
  ```
* **What's Wrong**: The function can also return `EngineFault`: `PowerSituation::read` reaches `unknown_unit_type` through the posture strength calculation, and can fail in `commander_role`. A caller such as the `wasm_bridge` fallback seam cannot learn from the doc that a view that does not fit the scenario is an error (§2.5).
* **How to Fix**: Add "when the view does not fit the scenario" to the sentence, as `plan_strategic_turn` already does.

### [🟡 Major] CODE-009: `plan_theater` doc omits an error it returns

* **Location**: `crates/standard_ai/src/theater.rs:47-50` (`plan_theater`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  /// # Errors
  ///
  /// Returns [`StandardAiError`] when the power is not the view's active power, `directive` names no
  /// theatre of the power or a calculation overflows.
  ```
* **What's Wrong**: `EngineFault` is also returned, from `PowerSituation::read` and from `plan_air_orders` (a wing whose type or refit tier the scenario lacks, which that function's own doc states).
* **How to Fix**: Add "the view does not fit the scenario" to the listed conditions.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| CODE-010 | `crates/standard_ai/src/cli/scenario_source.rs:58-62, 76-78` (`read_scenario`, `load_archive`) | Any non-directory path is opened as an archive, so a named pipe with no writer blocks the tool without a message. §2.8 lists the path as untrusted. | Before `File::open`, check `std::fs::metadata(path)?.is_file()` and otherwise return the existing `Read` error. |
| CODE-011 | `crates/standard_ai/src/cli/scenario_source.rs:47-51` (`load_scenario`) | The advice to name a directory or archive also follows content errors from a correctly named pack. | Give path advice for the `Read` variant only; otherwise say to correct the pack. |
| CODE-012 | `crates/standard_ai/src/situation/war_status.rs:28, 56` (`WarStatus::read`, `is_friendly`) | `unwrap_or(false)` reads `UnknownEntity` as not at war or not friendly. No way to reach it through the engine was found. | Add a one-line comment on each saying why the error cannot occur; return `Result` only if strict §2.5 behaviour is wanted. |
| CODE-013 | `crates/standard_ai/src/strategic/force_shares.rs:46-50` (`ForceCounts::read`) | A queued item of unknown unit type drops out of the counts silently, unlike other paths. The engine should never queue one. | Return `Result` and use `ok_or_else` with `unknown_unit_type`; `fill_queue` already returns `Result`. |
| CODE-014 | `crates/standard_ai/src/match_summary.rs:130-160` (`failed_before_start`) | No test calls it; no test reaches its one caller in the harness. | Add one direct call in `match_records.rs` checking code, message, a zero counter and an absent hash. |
| CODE-015 | `crates/standard_ai/src/theater/naval_orders.rs:31-37` (`plan_naval_orders`) | `_directive` and `_national_focus` are never read, and the `Result` is never `Err`. | Remove both parameters, return `NavalOrders` and adjust the call at `theater.rs:72`. |
| CODE-016 | `crates/standard_ai/src/theater/ground_orders/defence.rs:58-65` (`hexes_to_hold`) | Only threatened victory hexes rank first, while §2.3.2 says "victory hexes first". The sentence can be read either way. | Add "threatened" to the design sentence. Changing the code instead changes a version 1 decision and may move the recorded hash. |
| CODE-017 | `crates/standard_ai/src/error.rs:20-21` (`StandardAiErrorCode::EngineFault`) | The variant doc omits the planner case that §2.5 lists. | Append "or a planner found the view or the scenario without something it must hold". |
| CODE-018 | `crates/standard_ai/src/strategic/industry.rs:46, 50` (`conversion_site`) | `required_mobilization` holds all economy rules, and `own_hexes` holds every hex before the filter. | Rename to `economy_rules` and `seen_hexes`. |
| CODE-019 | `crates/standard_ai/src/standing_orders/summary.rs:72-84` (`theater_task`); `theater/ground_orders.rs:58-70` (`plan_ground_orders`) | Both decide the ground task with separate branches; they agree today but can drift apart. | Have `TheaterSituation` return the task for a posture and let both match on it. |
| CODE-020 | `crates/standard_ai/src/theater.rs:28` (`TheaterOrders::garrison_actions`) | The public field doc line runs far past 100 columns. | Rewrap the two lines. |
| CODE-021 | `crates/standard_ai/src/cli/text_report.rs:118-124` (`nation_name`) | Same body as `nation_identifier` in the harness. Borderline: the shared home is a rule crate that INV-10 forbids changing. | No change in this cut; move it to the crate that defines `NationId` when that crate is next open. |
| CODE-022 | `crates/standard_ai/Cargo.toml:31-32` (`[dev-dependencies]`) | `economy_and_production` is already a normal dependency (line 18). | Delete line 32. |
| CODE-023 | `crates/europe_atlantic_harness/src/recorded.rs:29` (`AI_THREE_ROUND_STATE_HASH`) | The doc hardcodes "AI version 1", which a constant already holds. | Refer to `AI_VERSION_OF_THREE_ROUND_GAME` instead. |

## 3. Recommended Action Plan

No finding blocks approval. In order of value:

1. **Fix CODE-001**, add its one check and the design sentence. If the recorded 3-round hash moves, record it again. Design §2.2.9 lets version 1 change until the cut is finalized, so `AI_VERSION` stays 1.
2. **Close the test gaps** CODE-002 to CODE-007 with the single smallest check named in each. CODE-003 rests on a reading of the engine, so confirm that the scenario does fail mid-game.
3. **Correct the error docs** in CODE-008 and CODE-009, together with CODE-017.
4. **Take the small cleanups** CODE-010 to CODE-023 as convenient. CODE-021 needs no change in this cut.
