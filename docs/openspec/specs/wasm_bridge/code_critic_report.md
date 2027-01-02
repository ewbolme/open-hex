---
sdd_report_id: CCR-wasm_bridge
sdd_subsystem_id: wasm_bridge
sdd_status: OK
review_dispatch: "batch; peak 4/4; eligible 10; delivery"
sdd_code_verdict: CHANGES_REQUESTED
active_agents: ["sdd-egm-code-auditor-authenticity", "sdd-egm-code-auditor-runtime-resilience", "sdd-egm-code-auditor-general", "sdd-egm-code-auditor-security", "sdd-egm-code-auditor-contract-readability"]
dropped_agents: []
compacted_agents: ["sdd-egm-code-auditor-authenticity#shard-2", "sdd-egm-code-auditor-general#shard-2"]
unknown_compaction_agents: []
clean_full_audited_files: [".gitignore", "Cargo.toml", "crates/tactical_executor/src/host/stdio.rs", "crates/wasm_bridge/Cargo.toml", "crates/wasm_bridge/src/bin/open_hex_match_host.rs", "crates/xtask/Cargo.toml", "packages/wasm-bridge/package.json", "packages/wasm-bridge/scripts/build.mjs", "packages/wasm-bridge/scripts/glue_factory.mjs", "packages/wasm-bridge/scripts/tool_versions.mjs", "packages/wasm-bridge/src/web/wasm_bridge_factory.d.ts", "packages/wasm-bridge/trials/browser/index.html", "packages/wasm-bridge/trials/browser/scratch_copy.mjs", "packages/wasm-bridge/trials/browser/serve.mjs", "packages/wasm-bridge/trials/browser/static_server.mjs", "packages/wasm-bridge/trials/browser/trial_page.js", "packages/wasm-bridge/trials/browser/trial_run.js", "packages/wasm-bridge/trials/browser/trial_worker.js", "packages/wasm-bridge/tsconfig.json"]
iteration: 1
---

# Code Critic Report: `wasm_bridge`, Iteration 1

## 1. Executive Summary

**Verdict: CHANGES_REQUESTED.** There are 3 Blockers, 13 Majors and 13 Nits. No reviewer dropped out.

* **Where the Blockers are.** All three are in developer tooling: the browser-trial server, the build script and its version check. None is in the shipped package code or the Rust crates. They are Blockers under the severity rule for uncaught crashes and for subprocesses without a timeout. Their practical effect is a dead trial run or a hung build. Each fix is a few lines.
* **What reaches a client.** One published TypeScript type is wrong (CODE-004). One request form that the design allows is refused (CODE-005).
* **One disputed finding.** CODE-006 is counted as a Major, but the code read during synthesis suggests that its main claim does not hold.
* **Round split.** All active findings come from this first full read. There are 0 `[EARLIER-ROUND MISS]` findings.
* **Pruned lenses.** `agentic_security` and `prompt_governance` were not dispatched: `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` (the design declares `Eval Scope: None` and no target is a prompt or skill blueprint).
* **Dispatch.** 10 tasks (5 lenses, 2 shards), 4 in flight at most, results delivered in batches. `authenticity`, `general` and `security` ran on `opus` at `medium` effort, as the caller's `HeavyRoute` asked.
* **Compaction.** `CompactedAgents`: `sdd-egm-code-auditor-authenticity#shard-2` and `sdd-egm-code-auditor-general#shard-2`. `UnknownCompactionAgents`: none.
* **Clean full audit.** `CleanFullAuditedFiles` holds the 19 files of shard 1 (listed in the front matter). None of the 71 files of shard 2 is marked clean, because both compacted tasks covered them.

**Limits of this audit.**

* Every reviewer read code only. Nothing was built, run or tested.
* `authenticity` on shard 2 did not read every target test file in full.
* No test diff was supplied, so test tampering was not judged.
* The dependency advisory check was partial and `cargo audit` was not run.
* Reviewers found no CI workflow files, so there is no CI evidence that the tests run.
* Not a finding, not checked: `index.html` declares no icon, so a browser may log a 404 for `favicon.ico`, while design §4.3.3 asks for zero console errors.

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| CODE-001 | 🔴 Blocker | runtime_resilience / general / authenticity / security / contract_readability | `trials/browser/static_server.mjs` | A malformed request path crashes the browser-trial server. |
| CODE-002 | 🔴 Blocker | runtime_resilience | `scripts/build.mjs` | Build tool subprocesses run with no time limit. |
| CODE-003 | 🔴 Blocker | runtime_resilience | `scripts/tool_versions.mjs` | The `wasm-bindgen` version probe has no time limit. |
| CODE-004 | 🟡 Major | general / contract_readability / authenticity | `src/bridge_types.ts`, `src/instance.ts` | `getAssetManifest` is typed non-null but returns null without art. |
| CODE-005 | 🟡 Major | general | `dto/live_match.rs` | `discard_draft: null` is refused although null should be accepted. |
| CODE-006 | 🟡 Major | runtime_resilience / authenticity | `standard_ai_turn.rs` | Failed-AI-turn close path may discard a won match (disputed). |
| CODE-007 | 🟡 Major | general / contract_readability / authenticity / runtime_resilience | `trials/browser/trial_page.js` | Trial page stays on "running" when the worker fails. |
| CODE-008 | 🟡 Major | authenticity / runtime_resilience | `bin/open_hex_match_host.rs` | Match host exit-code-1 path is untested and can panic. |
| CODE-009 | 🟡 Major | authenticity | `fallback_planners.rs` | No test makes a fallback planner fail in the core. |
| CODE-010 | 🟡 Major | authenticity | `bridge_core.rs`, `fallback_planners.rs` | Failed restore and garrison engine fault have no test. |
| CODE-011 | 🟡 Major | authenticity | `scripts/glue_factory.mjs`, `scripts/tool_versions.mjs` | Fail-closed branches of the build helpers have no test. |
| CODE-012 | 🟡 Major | contract_readability | `bin/open_hex_match_host.rs` | Match host copies the stdio host's `--abi-version` code. |
| CODE-013 | 🟡 Major | contract_readability | `src/bridge_types.ts` | Public interface docs omit errors, preconditions and side effects. |
| CODE-014 | 🟡 Major | contract_readability | `src/fallback_policy.ts` | Ready policy methods lack doc comments. |
| CODE-015 | 🟡 Major | contract_readability | `trials/browser/static_server.mjs` | `serveDirectory` doc omits its rejection; returned `close` is unused. |
| CODE-016 | 🟡 Major | contract_readability | `scripts/tool_versions.mjs` | Version-check doc comment omits the lock-file failure. |
| CODE-017 | 🟢 Nit | contract_readability | `host/stdio.rs` | The line loop builds the same refusal answer twice. |
| CODE-018 | 🟢 Nit | security | `trials/browser/serve.mjs` | Trial server serves whatever an existing scratch directory holds. |
| CODE-019 | 🟢 Nit | contract_readability | `trials/browser/scratch_copy.mjs` | `files` names a directory path. |
| CODE-020 | 🟢 Nit | contract_readability | `trials/browser/trial_run.js` | `FILES` names a directory address. |
| CODE-021 | 🟢 Nit | runtime_resilience | `src/instance_keeper.ts` | A stalled module load blocks every later `initWasm`. |
| CODE-022 | 🟢 Nit | runtime_resilience | `src/fallback_policy.ts` | Fallback policy discards thrown errors without a trace. |
| CODE-023 | 🟢 Nit | runtime_resilience | `staff_records.rs` | Memory bank text is parsed with no size cap. |
| CODE-024 | 🟢 Nit | runtime_resilience / authenticity | `staff_records.rs`, `match_slot.rs` | Two upstream errors silently become "no value". |
| CODE-025 | 🟢 Nit | security | `staff_records.rs` | Dispatch text is cut before the credential scan. |
| CODE-026 | 🟢 Nit | security | `dto/standard_ai.rs` | Standard AI messages pass pack identifiers through. |
| CODE-027 | 🟢 Nit | contract_readability | `envelope.rs` and others | Three small blocks are written twice across bridge modules. |
| CODE-028 | 🟢 Nit | contract_readability | `bridge_error.rs` | `BridgeError::engine` takes a code no caller supplies. |
| CODE-029 | 🟢 Nit | contract_readability | `dto/live_match.rs` | Live-match DTO file also holds the instance memory DTO. |

### [🔴 Blocker] CODE-001: A malformed request path crashes the browser-trial server
* **Location**: `packages/wasm-bridge/trials/browser/static_server.mjs:16-34,44` (`fileOfRequest`, `answer`, `serveDirectory`)
* **Contributing Lenses**: `runtime_resilience / general / authenticity / security / contract_readability`
* **Verbatim Evidence**:
  ```js
  async function answer(rootDirectory, request, response) {
    const filePath = fileOfRequest(rootDirectory, request.url);
    try {
      const body = await readFile(filePath ?? "");
  ```
* **What's Wrong**:
  1. `fileOfRequest` runs outside the `try`. `decodeURIComponent` throws on a bad percent escape such as `/%` or `/%zz`, and `new URL` is reported to throw on a target such as `//`.
  2. The `createServer` callback drops the promise of `answer`, so the throw is an unhandled rejection. Node 22 ends the process on that by default. This was found by reading, not by running.
  3. The doc comment promises "the file it names, or ... 404". The server listens on 127.0.0.1 only, so the effect is a dead trial run. No data is exposed.
* **How to Fix**: Move the `fileOfRequest` call inside the `try`, so that a bad path gets the 404.
* **Tests to Add**: Request `/%` and `//`; expect 404, then a normal answer to the next request.

### [🔴 Blocker] CODE-002: Build tool subprocesses have no timeout
* **Location**: `packages/wasm-bridge/scripts/build.mjs:27-36` (`runTool`)
* **Contributing Lenses**: `runtime_resilience`
* **Verbatim Evidence**:
  ```js
  const tool = spawnSync(program, programArguments, {
    cwd: fileURLToPath(PACKAGE_ROOT),
    stdio: "inherit"
  });
  ```
* **What's Wrong**: `wasm-pack` (twice) and `tsc` run synchronously with no time limit. If one stalls, `pnpm -r run build` never ends. One way is another cargo process holding the build directory lock. The output is inherited, so a person can see the wait and interrupt it.
* **How to Fix**: Pass a generous `timeout` for each tool, for example tens of minutes for a cold release build and a few minutes for `tsc`. The existing failure message then reports `tool.error`. Check that a killed `wasm-pack` leaves no cargo child running.

### [🔴 Blocker] CODE-003: The `wasm-bindgen --version` probe has no timeout
* **Location**: `packages/wasm-bridge/scripts/tool_versions.mjs:31-35` (`installedWasmBindgenVersion`)
* **Contributing Lenses**: `runtime_resilience`
* **Verbatim Evidence**:
  ```js
  const program = spawnSync("wasm-bindgen", ["--version"], { encoding: "utf8" });
  ```
* **What's Wrong**: The output is captured, not inherited. If the program on the path stalls (for example a shim that waits on a lock or a download), the build hangs before it prints anything. A real stall here is unlikely.
* **How to Fix**: Add a short `timeout`, for example 30 s, and report `ETIMEDOUT` as its own error. With a timeout alone the function would return `null` and the build would call the program "missing".

### [🟡 Major] CODE-004: `getAssetManifest` is typed as never null but returns `null` for a pack without art
* **Location**: `packages/wasm-bridge/src/bridge_types.ts:77-78` and `packages/wasm-bridge/src/instance.ts:103-106` (`getAssetManifest`)
* **Contributing Lenses**: `general / contract_readability / authenticity`
* **Verbatim Evidence**:
  ```ts
  /** Returns the asset manifest of the loaded scenario. */
  getAssetManifest(): AssetManifest;
  ```
* **What's Wrong**: Design §2.2.4 gives the result as `AssetManifest` or `null`. The Rust method (`crates/wasm_bridge/src/scenario_methods.rs:47-55`) answers JSON `null` for a pack without art. A strictly typed client compiles without a null check and throws a `TypeError` at run time. The package's only test of this method is plain JavaScript, so it cannot catch the type.
* **How to Fix**: Declare `AssetManifest | null` in both files and say in the doc comment when `null` is returned.
* **Tests to Add**: A pack without art gives `null` through the package, plus a compile-time type check if the package has a place for one.

### [🟡 Major] CODE-005: `discard_draft: null` is refused
* **Location**: `crates/wasm_bridge/src/dto/live_match.rs:81-84` (`discard_draft`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```rust
  #[serde(default)]
  #[cfg_attr(feature = "codegen", ts(optional, as = "Option<bool>"))]
  pub discard_draft: bool,
  ```
* **What's Wrong**: `#[serde(default)]` covers only an absent field. A load with `{ local_sides: [...], discard_draft: null }` fails with `INVALID_REQUEST`. Design §2.2.2 says an optional field may be absent or `null` in a request. The generated type is `discard_draft?: boolean`, so this affects plain JavaScript callers and clients that build the request from nullable data.
* **How to Fix**: Deserialize as `Option<bool>` and treat `None` as `false`.
* **Tests to Add**: A load with `discard_draft: null`.

### [🟡 Major] CODE-006: Failed-AI-turn close path (disputed claim, plus an unreachable branch)
* **Location**: `crates/wasm_bridge/src/standard_ai_turn.rs:157-179` (`close_failed_turn`), with `:80-87` (`abandon_open_turn`)
* **Contributing Lenses**: `runtime_resilience / authenticity`
* **Verbatim Evidence**:
  ```rust
  if session.stage() == TurnExecutionStage::Stage2Strategic && session.finish_stage2().is_err() {
      return Err(cannot_close());
  }
  let end_turn = close_turn(live_match).map_err(|_| cannot_close())?;
  ```
* **What's Wrong**:
  1. **As reported by `runtime_resilience`:** after a victory from a strategic action, the AI leaves the strategic stage open and can then fail while planning directives. `finish_stage2` is refused once there is a victor, so the won, unsealed match would be discarded, against design §2.5.1 point 4.
  2. **Dispute:** `general` traced the same path and judged it clean. Synthesis read `crates/fog_of_war/src/session.rs:410-426` (`finalize_stage2_action`): on a victory it drops the frozen state and sets the stage to `LiveExecution`. The condition above is then false and `close_turn` seals the turn. **The claim in point 1 therefore looks wrong.** The finding stays counted, because synthesis does not remove a reviewer's objection and no test was run.
  3. **Reported by `authenticity` (Nit), not disputed:** the `MatchEnded` arm at lines 162-164 cannot run today. If it did, `abandon_open_turn` would close a sound match, although the design says the call changes nothing.
* **How to Fix**:
  1. No change to the stage exit is needed if the test below passes. If it fails, skip `finish_stage2` when the match has ended.
  2. Remove the `MatchEnded` arm, or return that error without going through `abandon_open_turn`.
* **Tests to Add**: An AI error after a victory in the strategic stage; expect a sealed turn reported with `ai_error`.

### [🟡 Major] CODE-007: The trial page stays on "running" when the worker fails
* **Location**: `packages/wasm-bridge/trials/browser/trial_page.js:16-22,38` (`showVerdict`, `startWorker`)
* **Contributing Lenses**: `general / contract_readability / authenticity / runtime_resilience`
* **Verbatim Evidence**:
  ```js
  worker.addEventListener("error", (event) => notePageError(`worker: ${event.message}`));
  ```
* **What's Wrong**:
  1. The handler records the error but leaves `verdicts.worker` as `null`. The page keeps saying "worker running" and the title never reaches "done", so a person or script waiting on it gets no end state.
  2. A module load failure has no `message`, so the reader sees "worker: undefined".
  3. Page errors turn neither verdict into `FAILED`, although design §4.3.3 requires zero page errors.
* **How to Fix**:
  1. In the handler, set a `FAILED` worker verdict before calling `notePageError`.
  2. Use a fixed sentence when there is no message.
  3. Show an overall `FAILED` whenever there are page errors.

### [🟡 Major] CODE-008: Exit code 1 of `open-hex-match-host` is untested and its message can panic
* **Location**: `crates/wasm_bridge/src/bin/open_hex_match_host.rs:57,63-69` (`main`)
* **Contributing Lenses**: `authenticity / runtime_resilience`
* **Verbatim Evidence**:
  ```rust
  Err(error) => {
      eprintln!("open-hex-match-host: {error}");
      ExitCode::from(1)
  }
  ```
* **What's Wrong**:
  1. Design §2.3.5 requires exit code 1 when standard input or output fails. `match_host_program.rs` asserts only codes 0 and 2.
  2. (Nit on its own) `eprintln!` panics when stderr cannot be written, so a parent that closed both pipes would see a panic code instead of 1. The usage branch has the same pattern for code 2.
* **How to Fix**: Use `let _ = writeln!(io::stderr(), ...)` and keep the intended exit code.
* **Tests to Add**: Drop the program's piped standard output, send one request line, and expect exit code 1 with a non-empty standard error.

### [🟡 Major] CODE-009: No test makes a fallback planner fail in the Rust core
* **Location**: `crates/wasm_bridge/src/fallback_planners.rs:175-189,262,278-290` (`strategic_fallback`, `kept_or_planned`, `plan_kept_theater`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  Err(error) => {
      fallback
          .planner_error
          .get_or_insert_with(|| AiErrorDto::from(&error));
  }
  ```
* **What's Wrong**: Design §2.5.2 says a planner error is a result and defines what each failure returns. The Rust tests only assert `planner_error: null`. The test with overfilled industry fails earlier, with `FOW_ERROR`. The JavaScript policy tests use hand-written answers, so nothing checks that the core produces that shape.
* **How to Fix**: Add the tests below. If no scenario can provoke these failures, place a failed `directive_plan`, or one without the theater, in `TurnFallbackPlans` from a crate-internal test.
* **Tests to Add**: A failed strategic planner; a failed directive planner (strategic and theater calls); a theater without a directive; the first error winning when both fail; a kept failed result on a repeated call.

### [🟡 Major] CODE-010: Two documented recovery outcomes have no test
* **Location**: `crates/wasm_bridge/src/bridge_core.rs:125-128` (`recover_if_poisoned`) and `crates/wasm_bridge/src/fallback_planners.rs:115-118` (`plan_theater_fallback`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  if live_match.session.recover_last_clean_turn().is_err() {
      self.live_match = None;
      return Recovery::MatchClosed;
  }
  ```
* **What's Wrong**:
  1. **Failed restore:** `damaged_session.rs` covers only successful restores. The `match_closed` assertions elsewhere go through `abandon_open_turn` on a sound session. The matching envelope answer is untested too.
  2. **Garrison action that breaks the engine:** the documented `ENGINE_ERROR` with `turn_discarded` or `match_closed` is never reached by a test. A mistake here could hand the orchestrator plans for a turn that is gone.
  3. Both look hard to reach through public calls.
* **How to Fix**: Add crate-internal tests, as `match_protocol` does for missing and stale checkpoints.
* **Tests to Add**: The match slot is empty after a failed restore; the error carries the right flag; a poisoned session never yields a theater plan.

### [🟡 Major] CODE-011: Fail-closed branches of the build helpers have no test
* **Location**: `packages/wasm-bridge/scripts/glue_factory.mjs:46-78` (`nodeFactorySource`, `webFactorySource`) and `packages/wasm-bridge/scripts/tool_versions.mjs:20-22,33-34` (`lockedWasmBindgenVersion`, `installedWasmBindgenVersion`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```js
  assertGlue(NODE_FILE_READ.test(glueText), "it does not read the .wasm file beside it");
  const statements = glueText.replace(NODE_FILE_READ, "");
  assertGlue(!/\brequire\(|\b__dirname\b|\bmodule\.exports\b/.test(statements), "it needs CommonJS");
  ```
* **What's Wrong**: The module promises that any other glue shape stops the build. No test reaches any of the six `assertGlue` calls, so a guard that stopped matching would go unnoticed until a `wasm-bindgen` upgrade. The "missing" program result and a lock file without a `wasm-bindgen` entry are untested too.
* **How to Fix**: Add the tests below.
* **Tests to Add**: One table-driven test of small glue texts (no file read, leftover `require(`, missing final export, leftover `import`, missing class) asserting each message; a lock file without the package; a `wasm-bindgen` on the path that exits non-zero.

### [🟡 Major] CODE-012: The match host copies the stdio host's `--abi-version` handling
* **Location**: `crates/wasm_bridge/src/bin/open_hex_match_host.rs:24-45` (`ProgramMode`, `program_mode`, `write_abi_version`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  fn write_abi_version<W: Write>(mut writer: W) -> io::Result<()> {
      writeln!(writer, "{PROTOCOL_ABI_VERSION}")?;
      writer.flush()
  }
  ```
* **What's Wrong**: `write_abi_version` is identical to the one in `crates/tactical_executor/src/bin/open_hex_stdio_host.rs:47-51`, and `ProgramMode`/`program_mode` repeats `CliMode`/`parse_cli_mode` there. This breaks the rule "Never copy a helper".
* **How to Fix**: Move the mode parsing and the version writer into the `tactical_executor` library. Both entry points keep only their own name and messages.

### [🟡 Major] CODE-013: The package's public interface docs omit errors and side effects
* **Location**: `packages/wasm-bridge/src/bridge_types.ts:48-131` (`TransportHandle`, `WasmBridgeInstance`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  /** Returns the bundle of one closed turn as opaque JSON text. */
  exportTurnBundle(turnSeq: number): string;
  /** Applies the turn bundle of a side that is played on another host. */
  importTurnBundle(bundleJson: string): ImportTurnBundleReportDto;
  ```
* **What's Wrong**: Almost no method names its error codes or preconditions. The Rust methods document them, but a TypeScript caller sees only these comments. The main omissions:
  1. `exportTurnBundle` may seal a won turn first. `importTurnBundle` needs a clean boundary, refuses a local side's turn and can report "already applied".
  2. `playStandardAiTurn` can discard the turn or close the match. The two planners behave differently by stage, and a repeated theater call returns the kept result.
  3. `saveMatch` can fail with `SAVE_TOO_LARGE`. `loadMatch` may drop draft steps. Replay opening needs a finished match.
  4. `recordStaffDispatch` cuts a long summary. The slot reads and `getAssetPng` do not name their codes.
  5. `TransportHandle` methods do not say when they throw `InstanceDeadError` or `INSTANCE_FREED`.
* **How to Fix**: Add one or two lines to each method, following the design tables §2.2.3 to §2.2.11.

### [🟡 Major] CODE-014: The ready policy's methods have no doc comments
* **Location**: `packages/wasm-bridge/src/fallback_policy.ts:87-155` (`createStandardAiFallbackPolicy`, `resolveStrategicFallback`, `resolveTheaterFallbackPlan`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  async resolveStrategicFallback(input: StrategicInput): Promise<StrategicResolution> {
    return await resolveThroughPlanner(
  ```
* **What's Wrong**: Neither public method has a doc comment. The factory's `@returns` omits that `turn_discarded` or `match_closed` gives a failed, non-retryable result, and that a `null` plan or `match_ended` holds the theater.
* **How to Fix**: Document what each method returns in each case, and add the failed result to `@returns`.

### [🟡 Major] CODE-015: `serveDirectory` leaves out its failure and returns an unused function
* **Location**: `packages/wasm-bridge/trials/browser/static_server.mjs:36-51` (`serveDirectory`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```js
   * @returns {Promise<{ port: number, close: () => void }>} The port, and a function that stops
   *   the server.
   */
  export function serveDirectory(rootDirectory) {
  ```
* **What's Wrong**:
  1. The promise rejects when the server cannot listen, and the doc comment does not say so.
  2. (Nit on its own) The only caller, `serve.mjs`, uses `port` alone, so `close` is unused code.
* **How to Fix**:
  1. State the rejection in the doc comment.
  2. Resolve with the port only and update `@returns`.

### [🟡 Major] CODE-016: The version-check doc comment omits an error case
* **Location**: `packages/wasm-bridge/scripts/tool_versions.mjs:37-54` (`assertWasmBindgenMatchesLock`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```js
   * @throws {Error} When the versions differ or the program is missing; the message names both
   *   versions and the command that installs the right one.
   */
  export function assertWasmBindgenMatchesLock(lockFile) {
  ```
* **What's Wrong**: The function also fails when the lock file cannot be read or names no `wasm-bindgen`. That message names neither version nor the install command.
* **How to Fix**: Add the lock-file failure to `@throws` and limit the sentence about the message to the version mismatch.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| CODE-017 | `crates/tactical_executor/src/host/stdio.rs:122-127,160-166` (`answer_frame`, `run_json_lines_loop`) | The `refusal` closure and the `Oversized` arm build the same non-ending answer. | Make the closure a private function and use it in both places. |
| CODE-018 | `packages/wasm-bridge/trials/browser/serve.mjs:18-19`, `scratch_copy.mjs:41` (`makeScratchCopy`) | An existing, non-empty directory is accepted and served whole, and the `Host` header is not checked. A mistaken argument could expose unrelated files to local processes. | Refuse a non-empty directory; optionally reject a foreign `Host`. |
| CODE-019 | `packages/wasm-bridge/trials/browser/scratch_copy.mjs:40` (`makeScratchCopy`) | `files` holds a directory path but reads as a set of files. | Rename to `filesDirectory`. |
| CODE-020 | `packages/wasm-bridge/trials/browser/trial_run.js:15` (`FILES`) | `FILES` is a directory address, while the local `files` at line 48 holds fetched bytes. | Rename to `FILES_ADDRESS`. |
| CODE-021 | `packages/wasm-bridge/src/instance_keeper.ts:51-55` (`InstanceKeeper.obtain`) | The web loader has no deadline; a pending load queues all later calls, forced fresh instances included. | Reject with `MODULE_LOAD_FAILED` after a deadline, or document that the client supplies one. |
| CODE-022 | `packages/wasm-bridge/src/fallback_policy.ts:74-84` (`resolveThroughPlanner`) | A thrown programming error or repeated `INVALID_REQUEST` looks like a normal "hold". | Keep the results; report the caught value through an optional callback or a log. |
| CODE-023 | `crates/wasm_bridge/src/staff_records.rs:63-67` (`set_memory_envelope`) | The text is parsed before any size check, unlike `match_protocol`'s 16 MiB limit; a huge input could trap. | Check the length first, or delegate to `set_memory_envelope_json`. |
| CODE-024 | `crates/wasm_bridge/src/staff_records.rs:130-135` (`live_memory_banks`), `match_slot.rs:134-138` (`victory_points`) | An upstream error silently drops a memory bank or gives `victory_points: null`. No reachable path was found. | Pass the bank error on as `MATCH_PROTOCOL_ERROR`; surface or document the other `null`. |
| CODE-025 | `crates/wasm_bridge/src/staff_records.rs:36-48` (`record_staff_dispatch`) | The text is cut to 2,048 bytes before the credential scan. A cut just before the `@` of `user:password@host` would store the password. Needs exact alignment and a miss by the orchestrator's scrubbing. | Scan the full text before cutting; add a test with a credential across the limit. |
| CODE-026 | `crates/wasm_bridge/src/dto/standard_ai.rs:156-163` (`From<&StandardAiError> for AiErrorDto`) | `ai_error` and `planner_error` messages carry pack identifiers, against INV-6. No injection sink was found. | Use a fixed message per code, or amend INV-6. |
| CODE-027 | `crates/wasm_bridge/src/envelope.rs:308-314` and `standard_ai_turn.rs:192-196`; `save_methods.rs:120-123` and `staff_records.rs:164-166`; `fallback_planners.rs:307-316` and `save_methods.rs:160-168,201` | Ending a turn with the bridge's key, gathering dispatches, and validate-apply-tally are each written twice. | Add `LiveMatch::end_turn` and one helper for each of the other two. |
| CODE-028 | `crates/wasm_bridge/src/bridge_error.rs:78-83` (`BridgeError::engine`) | The only caller passes `None`, so the parameter is unused. | Remove it and adjust the doc comment. |
| CODE-029 | `crates/wasm_bridge/src/dto/live_match.rs:162-172` (`MemoryStatisticsDto`) | An instance-level DTO sits in the live-match file. | Move it to a small instance DTO module. |

### Pre-Existing (Untouched, Non-Blocking)

Not counted in the totals or the verdict.

* `[PRE-EXISTING]` `crates/xtask/src/lib.rs:591-731` (`generate_in_memory`) is far longer than one screen, mostly repeated registration calls. The cut's `register_roots_by_name!` macro could shorten it. (`contract_readability`)

## 3. Recommended Action Plan

1. **Clear the Blockers.** CODE-001, CODE-002 and CODE-003 are small changes in three script files.
2. **Fix what reaches a client.** CODE-004 (type) and CODE-005 (`null` in a load request).
3. **Settle CODE-006.** Write the strategic-victory test; remove the unreachable arm.
4. **Close the test gaps.** CODE-008 to CODE-011.
5. **Fix the trial page.** CODE-007, before the next browser trial is relied on.
6. **Docs and layout.** CODE-012 to CODE-016.
7. **Nits.** As convenient; CODE-025 is worth doing early because it concerns stored credentials.
