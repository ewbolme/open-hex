---
sdd_report_id: TAR-llm_orchestrator
sdd_subsystem_id: llm_orchestrator
test_audit_verdict: APPROVED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: []
---

# Test Audit Report — `llm_orchestrator` (Iteration 6, Pre-Green)

## Audit Summary

- **Verdict**: `APPROVED` (0 `🔴 Blocker`, no spec conflict; 3 active non-blocking `🟡 Major` `[EARLIER-ROUND MISS]` items recorded below)
- **Counts**: **0** `🔴 Blocker`, **3** `🟡 Major`, **1** `🟢 Nit`
- **Finding Attribution**: Out of **3** active Blocker/Major findings, **0** are **in-delta / called-helper** (all 6 Iteration 5 findings `TEST-001`–`TEST-006` are `RESOLVED`), **3** are **`[EARLIER-ROUND MISS]`** (`TEST-001` in `new_in_cut` `wasm_engine_transport.test.js` and `TEST-002`–`TEST-003` in `new_in_cut` `coordinator_guards_and_match_loop.test.js`), and **0** are **`[PRE-EXISTING]`** (all 20 cut test/helper files are `new_in_cut`).
- **Dispatched Auditors**:
  - `sdd_egm_code_auditor_test_rigor` (`compacted: false`) — 0 `🔴 Blocker`, 3 `🟡 Major` `[EARLIER-ROUND MISS]`
  - `sdd_egm_code_auditor_test_fidelity` (`compacted: false`) — `🟢 PASS` (all 6 Iteration 5 findings resolved; seams, doubles, and isolation verified)
  - `sdd_egm_code_auditor_test_maintainability` (`compacted: false`) — 0 `🔴 Blocker`, 0 `🟡 Major`, 1 `🟢 Nit` (`TEST-004`)
- **Pruned Tiers**:
  - `sdd_egm_code_auditor_eval_rigor`: `🟢 FAST_PASS: No eval files to audit` (`DesignFile` §4.1 and §4.3.2 declare no `eval`-tier deliverables; `TargetTestFiles` contains no files under `tests/eval/`).
- **Carried-Forward Unchanged Files**: 16 untouched `new_in_cut` files outside the Iteration 6 delta carry forward from earlier passes (`runtime_config.test.js`, `transport_security.test.js`, `provider_adapters.test.js`, `launcher_server.test.js`, `launcher_proxy.test.js`, `scenario_zip_packer.test.js`, `stdio_engine_transport.test.js`, `node_fs_storage_adapter.test.js`, `cli_inspect_and_step.test.js`, `cli_run_and_replay.test.js`, `cli_serve_and_flags.test.js`, `browser_hygiene_lint.test.js`, plus shared helpers `test_env_helpers.js`, `scenario_fixtures.js`, `config_fixtures.js`, and `coordinator_fixtures.js`, which were read only as dependency context).
- **Compaction & Clean Full-Audit Rollup**: `CompactedAgents: []`, `UnknownCompactionAgents: []`, `CleanFullAuditedFiles: []` (all 4 active modified files were dispatched with `ReadMode: "delta"` and exact filtered diffs attached).
- **Severity Ceilings Applied**: `sdd_egm_code_auditor_test_maintainability` reported 0 Blockers and 0 Majors; its repeated-literal observation is recorded as `🟢 Nit` (`TEST-004`). No maintainability or stylistic findings were escalated.

### Prior-Finding Closure

| Prior ID | Status | Evidence |
| :--- | :--- | :--- |
| TEST-001 | RESOLVED | `coordinator_resilience_and_budgets.test.js:761-764,776,795,806-822` adds `backoffStarted` resolved in `sleepFn` immediately after `inBackoffSleep = true`, converts `onRequest` to `async` (awaited by `coordinator_fixtures.js:741`), and awaits `Promise.race([backoffStarted, waitTimer])` with `clearTimeout(waitTimer)` in `finally` before checking `inBackoffSleep && failedRoleCalls === 1` and releasing `backoffGate`. Verified by all three auditors. |
| TEST-002 | RESOLVED | Per-turn `fallbackSummary.fallbackRoleSeats === 0` is now asserted at `coordinator_guards_and_match_loop.test.js:419`, `coordinator_guards_and_match_loop.test.js:450`, and `coordinator_turn_lifecycle.test.js:257` across all four topology matrix cases. Verified by all three auditors. |
| TEST-003 | RESOLVED | `wasm_engine_transport.test.js:19-22,68-92,123-133` adds `isPlainObject`, validates `action`/`request` plain-object envelopes for `validate_action`, `apply_action`, and `execute_theater_plan`, and replaces the unknown-op `shutdown_ack` fallback with a Cut-5-compliant `INVALID_REQUEST` wire error. Verified by all three auditors. |
| TEST-004 | RESOLVED | `wasm_engine_transport.test.js:400-414` tracks `shutdownSettled === false` after a `setImmediate` flush while `restoreSession` is blocked, releases `restoreGate`, awaits `shutdownPromise` first asserting `ok === true`, `createdInstances[0].freeCount === 0`, and `createdInstances[1].freeCount === 1`, then asserts `(await trapPromise).ok === false`. Verified by all three auditors. |
| TEST-005 | RESOLVED | `wasm_engine_transport.test.js:354-365` calls post-poison `getStateSummary()` asserting `WASM_RUNTIME_RECOVERY_FAILED` with unchanged `mock.initCalls.length`, and asserts idempotent `shutdown()` returns `{ ok: true }` with unchanged `.free()` counts. Verified by all three auditors. |
| TEST-006 | RESOLVED | `coordinator_resilience_and_budgets.test.js:855-856` splits the compound `stage1CallOrder` check into `assert.notEqual(stage1CallOrder[1], failedRoleId)` and `assert.equal(stage1CallOrder[2], failedRoleId)`. Verified by all three auditors. |
| Iter2:TEST-017 | HONORED (REJECTED/DEFERRED) | Untouched clean sibling `provider_adapters.test.js` deferred per `PriorAuditContext` and SDD-EGM Step 3.2. |
| Iter2:TEST-018 | HONORED (REJECTED/DEFERRED) | Untouched clean sibling `cli_serve_and_flags.test.js` deferred per `PriorAuditContext` and SDD-EGM Step 3.2. |
| Iter2:TEST-022 (part 2) | HONORED (REJECTED/DEFERRED) | Untouched clean sibling `provider_adapters.test.js` deferred per `PriorAuditContext` and SDD-EGM Step 3.2. |
| Iter2:TEST-023 | HONORED (REJECTED/DEFERRED) | Untouched clean sibling helper `coordinator_fixtures.js` deferred per `PriorAuditContext` and SDD-EGM Step 3.2. |

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-001 | 🟡 Major | `test_rigor` | `wasm_engine_transport.test.js:93-133,211-235` | [EARLIER-ROUND MISS] WasmEngineTransport omits RPCs, VALIDATION_FAILED, poison, and .value checks |
| TEST-002 | 🟡 Major | `test_rigor` | `coordinator_guards_and_match_loop.test.js:28-61` | [EARLIER-ROUND MISS] Stage 2 victory test omits delta, seat, Stage 3 guards |
| TEST-003 | 🟡 Major | `test_rigor` | `coordinator_guards_and_match_loop.test.js:173-209` | [EARLIER-ROUND MISS] Case 3a abort test omits Stage 2 and memory checks |
| TEST-004 | 🟢 Nit | `test_maintainability` | `wasm_engine_transport.test.js:68-92,123-133` | Repeated INVALID_REQUEST error literals inside createMockWasmBridgeModule |

---

## Major Findings

### [🟡 Major] TEST-001: `[EARLIER-ROUND MISS]` Untested `WasmEngineTransport` RPC Methods, `VALIDATION_FAILED` Mapping, `poison()`, and `.ok`-Only Stage RPC Assertions
* **Location**: `packages/llm-orchestrator/tests/wasm_engine_transport.test.js:93-133, 211-235` (`createMockWasmBridgeModule`, `supports directory_path with packScenarioDir, rejects without it, executes stage RPCs, and frees on shutdown`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```js
      assert.equal((await transport.beginStage2()).ok, true);
      assert.equal((await transport.getStage2DeltaSummary()).ok, true);
      assert.equal((await transport.finishStage2()).ok, true);
      assert.equal((await transport.validateAction({ domain: "ground", action: { kind: "entrench_unit", unit_id: "uk_inf_1" } })).ok, true);
      assert.equal((await transport.applyAction({ domain: "ground", action: { kind: "entrench_unit", unit_id: "uk_inf_1" } })).ok, true);
  ```
* **Coverage Gap**:
  1. Five public `EngineTransport` methods on `createWasmEngineTransport` (`abiVersion()`, `getFowView(sideId)`, `getTheaterFowSlice(majorPowerId, theaterCommandId, sideId, aoMarginHexes)`, `getTurnLogs(sideId)`, and `poison(reason)`) are never exercised anywhere in `wasm_engine_transport.test.js`, and `createMockWasmBridgeModule` omits `get_fow_view`, `get_theater_fow_slice`, and `get_turn_logs` (returning `INVALID_REQUEST` for them).
  2. `validateAction` never tests wire `VALIDATION_FAILED` (`{ kind: "error", error: { code: "VALIDATION_FAILED", validation_error } }`) mapping to `{ ok: true, value: { valid: false, validationError } }`, and lines 211–235 assert only `.ok === true` on all 8 stage RPCs without inspecting `.value`.
  3. A defective `WasmEngineTransport` that leaves `getFowView`/`getTheaterFowSlice`/`getTurnLogs`/`abiVersion` throwing `NOT_IMPLEMENTED`, implements `poison()` as a no-op, maps `VALIDATION_FAILED` to `{ ok: false }`, or returns `{ ok: true, value: undefined }` for every stage RPC passes the suite green.
* **Recommended Tests**:
  1. Extend `createMockWasmBridgeModule` to support and envelope-validate `get_fow_view`, `get_theater_fow_slice`, and `get_turn_logs`.
  2. Assert concrete unwrapped `.value` fields on `abiVersion`, `initMatch`, `getFowView`, `getTheaterFowSlice`, `getTurnLogs`, `beginStage2`, `getStage2DeltaSummary`, `finishStage2`, `validateAction` (`{ valid: true }`), `applyAction`, `executeTheaterPlan`, and `endTurn`.
  3. Test that a wire `VALIDATION_FAILED` error carrying `validation_error` maps from `validateAction` to `{ ok: true, value: { valid: false, validationError } }`.
  4. Test that `transport.poison(reason)` sets `transport.isPoisoned === true`, causes subsequent RPCs to return `{ ok: false, error: reason }`, and keeps `shutdown()` returning `{ ok: true }`.

### [🟡 Major] TEST-002: `[EARLIER-ROUND MISS]` Stage 2 Mid-Turn Victory Test Allows Continued Stage 2 Delta/Seat Execution and Stage 3 Dispatch
* **Location**: `packages/llm-orchestrator/tests/coordinator_guards_and_match_loop.test.js:28-61` (`halts immediately on Stage 2 applyAction victory_triggered skipping finishStage2 and endTurn`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```js
    assert.equal(outcome.value.endTurnResult, null);
    assert.equal(outcome.value.finalStateHash, VICTORY_STATE_HASH);
    assert.equal(transport.calls.some((entry) => entry.method === "finishStage2"), false);
    assert.equal(transport.calls.some((entry) => entry.method === "endTurn"), false);
  ```
* **Coverage Gap**:
  1. `design.md` §2.3.1 mandates that when `applyAction` emits `victory_triggered`, the coordinator halts remaining stages and actions immediately and skips `getStage2DeltaSummary`, `finishStage2`, Stage 3, and `endTurn`.
  2. Here `uk_civilian` (the first of two serialized `stage_2b_command` seats) triggers `victory_triggered` and sets `currentStateHash` to `VICTORY_STATE_HASH`. Because assertions check only `matchEnded`, `endTurnResult === null`, `finalStateHash`, and absence of `finishStage2`/`endTurn`, a broken coordinator that ignores `victory_triggered` after `uk_civilian`, calls `getStage2DeltaSummary()`, dispatches `uk_hc` LLM plus a second `applyAction`, or runs Stage 3 `executeTheaterPlan` (whose mock keeps `currentStateHash === VICTORY_STATE_HASH`) before skipping `finishStage2`/`endTurn` passes green.
* **How to Fix**:
  1. Assert that `transport.calls` contains exactly one `applyAction` call and zero `getStage2DeltaSummary`, `finishStage2`, `executeTheaterPlan`, and `endTurn` calls.
  2. Assert via `seenRequests` that neither `uk_hc` nor any `stage_3_ops` seat is dispatched after the winning `applyAction`.

### [🟡 Major] TEST-003: `[EARLIER-ROUND MISS]` Case 3a Mid-Stage-2 Cancellation Test Allows Post-Abort Stage 2 LLM Dispatch and Retains Uncommitted Deltas
* **Location**: `packages/llm-orchestrator/tests/coordinator_guards_and_match_loop.test.js:173-209` (`completes mid-Stage-2 post-mutation cancellation deterministically with zero Stage 3 LLM calls (Case 3a)`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```js
      onRequest(request) {
        if (request.correlation.stage_id === "stage_3_ops") {
          stage3LlmDispatches += 1;
        }
        return undefined;
  ```
* **Coverage Gap**:
  1. `design.md` §2.3.1 External Cancellation Case 3 requires that after `>= 1` Stage 2 forward-only mutation (pre-`finishStage2()`), external cancellation performs zero further LLM calls, discards uncommitted `intelBank.analytical` and `strategicBank` deltas, invokes `fallbackPolicy.resolveStrategicFallback(..., cause: "aborted")`, calls `finishStage2()` once, and runs Stage 3 via fallback.
  2. Because `onRequest` counts only `stage_3_ops` requests and assertions omit post-abort Stage 2 seat/action and memory-discard checks, a defective coordinator that ignores `input.signal` throughout Stage 2—dispatching `uk_hc`, committing `uk_hc`'s action and uncommitted `uk_intel`/`uk_civilian` deltas after `abortController.abort()` fired, and checking `input.signal.aborted` only upon entering Stage 3—passes green.
* **How to Fix**:
  1. Track every LLM request dispatched while `abortController.signal.aborted === true` and assert `postAbortLlmDispatches === 0`.
  2. Assert `applyAction` is called exactly once (default `hold` policy emits zero `additionalStage2Actions`).
  3. Unseal `outcome.value.updatedMemory.intelEnvelope` and `strategicEnvelope` to assert uncommitted `strategic_intel_summary` and `armor_research` deltas were discarded while preserving sightings.

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-004 | `wasm_engine_transport.test.js:68-92,123-133` | Three newly added 7-line `INVALID_REQUEST` wire-error literals repeat the `UNSUPPORTED_OPERATION` envelope literal at lines 57–65, stretching `createMockWasmBridgeModule` to 121 lines. | Extract a small `wireErrorResponse(code, message)` helper and reuse it at lines 57–65, 72–80, 83–91, and 124–132. |

### Pre-Existing (Untouched, Non-Blocking)

None — all 20 cut test/helper files are `new_in_cut`.
