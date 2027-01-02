---
sdd_report_id: TAR-wasm_bridge
sdd_subsystem_id: wasm_bridge
review_dispatch: "batch; peak 4/4; eligible 4; no shortfall (grouped delivery)"
test_audit_verdict: CHANGES_REQUESTED
compacted_agents: [sdd-egm-code-auditor-test-fidelity]
unknown_compaction_agents: []
clean_full_audited_files: []
---

# Test Audit Report: `wasm_bridge` (Iteration 1)

## Audit Summary

* **Verdict**: `CHANGES_REQUESTED`. There is 1 Blocker, 20 Major and 17 Nit findings.
* **Scope**: 54 test files, all unit tier, audited against `docs/openspec/specs/wasm_bridge/design.md` on the committed Red baseline. The audit was by reading; no test was run.
* **Dispatched**: `sdd-egm-code-auditor-test-rigor`, `sdd-egm-code-auditor-test-fidelity`, `sdd-egm-code-auditor-test-maintainability`, `sdd-egm-code-auditor-practical-verification`.
* **Eval rigor**: 🟢 FAST_PASS: No eval files to audit (the design declares no eval tier).
* **Compaction**: `sdd-egm-code-auditor-test-fidelity` reported `compacted: true`. It re-read part of the files afterward and relied on its earlier read for the rest. It covered every file, so no file counts as cleanly audited in full.
* **Spec ambiguity**: TEST-023 and TEST-024 are Nits that need a design statement. Neither blocks, and there is no spec conflict to escalate.
* **Noted, not counted**: design §2.3.4 also closes the match when the restore itself fails. No test covers it, and the rigor auditor saw no fixture that reaches that state through a public call.

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-001 | 🔴 Blocker | test-rigor | `standard_ai_turn.rs:117-126` | Tests never prove prior standing orders reach the AI or planners. |
| TEST-002 | 🟡 Major | test-rigor | `theater_fallback.rs:145-153` | Cached theater results are tested only for turn close. |
| TEST-003 | 🟡 Major | test-rigor | `standard_ai_turn.rs:174-249` | AI error with an unclosable turn on a sound session is untested. |
| TEST-004 | 🟡 Major | test-rigor | `envelope_turns.rs:37-53` | No test proves a successful theater plan is recorded. |
| TEST-005 | 🟡 Major | test-rigor | `strategic_fallback.rs:59-67` | Planner errors are never produced by the real planners. |
| TEST-006 | 🟡 Major | test-rigor | `scenario_slot.rs:130-144` | Safe-integer range check is tested on one field only. |
| TEST-007 | 🟡 Major | test-rigor | `envelope_start.rs:65-110` | The 23 MiB archive limit of `init_match` is untested. |
| TEST-008 | 🟡 Major | test-rigor | `envelope_start.rs:90-102` | Failure to start a match has no pinned error code. |
| TEST-009 | 🟡 Major | test-rigor | `match_host_program.rs:21-35` | Non-UTF-8 and oversized input lines of the host are untested. |
| TEST-010 | 🟡 Major | test-rigor | `match_host_program.rs:115-122` | Discarded-turn notice test accepts any single line on standard error. |
| TEST-011 | 🟡 Major | test-rigor | `won_match.rs:127-136` | Observer view and sealed-match reads are never checked for content. |
| TEST-012 | 🟡 Major | test-rigor | `turn_bundles.rs:64-85` | A conflicting version of an applied turn bundle is untested. |
| TEST-013 | 🟡 Major | test-rigor | `instance_life.test.js:126-155` | `initWasm` retry after a failed first creation is untested. |
| TEST-014 | 🟡 Major | test-fidelity, test-rigor | `bridge_fixtures.js:112-116` | Instance release is unproven: wrong object watched, `free` uncounted. |
| TEST-015 | 🟡 Major | test-fidelity | `damaged_session.rs:88-89` | A compliant discarded-turn message can fail on one word. |
| TEST-016 | 🟡 Major | test-fidelity | `typed_methods.test.js:139-158` | Typed-method cases share one instance and depend on order. |
| TEST-017 | 🟡 Major | test-fidelity | `build_script.test.js:11,53-56` | Build-script test fixes undocumented details and skips the real build. |
| TEST-018 | 🟡 Major | practical-verification | BuildPlan item 5 | BuildPlan omits the offline-build and hand-off notes checks. |
| TEST-019 | 🟡 Major | practical-verification | BuildPlan item 5 | BuildPlan omits the design's workspace-wide regression commands. |
| TEST-020 | 🟡 Major | test-maintainability | `crates/wasm_bridge/tests/` | Rust test helpers are copied across sibling test files. |
| TEST-021 | 🟡 Major | test-maintainability | `packages/wasm-bridge/tests/` | JavaScript trap step and a constant are copied across files. |
| TEST-022 | 🟢 Nit | test-rigor | `hidden_enemy.rs:27-78` | Leak scan skips one planner and lacks a positive control. |
| TEST-023 | 🟢 Nit | test-rigor | `render_data.rs:83-112` | Inverted and off-map viewports are untested. |
| TEST-024 | 🟢 Nit | test-rigor | `render_data.rs:33-36` | Whether `held_chunks` is optional is unclear. |
| TEST-025 | 🟢 Nit | test-rigor | `save_loading.rs:301-311` | Late load failure test stops at an early check. |
| TEST-026 | 🟢 Nit | test-rigor | `instance_life.test.js:138-145` | `MODULE_LOAD_FAILED` is tested for a missing file only. |
| TEST-027 | 🟢 Nit | test-rigor | `typed_methods.test.js:79` | `importTurnBundle` and `getAssetPng` success shapes are untested. |
| TEST-028 | 🟢 Nit | test-fidelity | `email_match.rs:43` | Two game loops may never end without a turn number. |
| TEST-029 | 🟢 Nit | test-fidelity | `fallback_policy.test.js:48,57` | Canned planner error uses a bridge error code. |
| TEST-030 | 🟢 Nit | test-fidelity | `match_host_cli.test.js:26-30` | Host build inside a test may use the network. |
| TEST-031 | 🟢 Nit | test-fidelity | `traps.test.js:155-163` | One leaked call fails every later wrong-argument case. |
| TEST-032 | 🟢 Nit | test-maintainability | `hostile_input.rs:121-151` | The "every method" test silently drops `import_turn_bundle`. |
| TEST-033 | 🟢 Nit | test-maintainability | `bridge_fixtures.js:183-276` | Shared JavaScript fixtures also carry the staff fixtures. |
| TEST-034 | 🟢 Nit | test-maintainability | `package_manifest.test.js:10-39` | Import check uses a regex that reads comments and strings. |
| TEST-035 | 🟢 Nit | test-maintainability | `stopped_staff_turn.test.js:59,83` | Two `describe` blocks name no goal or design section. |
| TEST-036 | 🟢 Nit | test-maintainability | `empty_slots.rs:173-187` | Two tests here are unrelated to empty slots. |
| TEST-037 | 🟢 Nit | practical-verification | BuildPlan item 4 | BuildPlan early trials omit two required measurements. |
| TEST-038 | 🟢 Nit | practical-verification | BuildPlan item 5 | Web wrapper's `wasmLocation` and load failure are tried nowhere. |

## Blockers

### [🔴 Blocker] TEST-001: Prior standing orders can be ignored while every test stays green
* **Location**: `crates/wasm_bridge/tests/standard_ai_turn.rs:117-126` (`prior_standing_orders_are_used`); `crates/wasm_bridge/tests/strategic_fallback.rs:90-101` (`use_of_prior_standing_orders_is_reported`); `crates/wasm_bridge/tests/theater_fallback.rs:126-143` (`later_theaters_report_the_prior_orders_of_the_first_call`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let request = json!({ "prior_standing_orders": standing_orders });
  let second_turn = answer(bridge.play_standard_ai_turn(&request.to_string()));
  assert_eq!(second_turn["prior_standing_orders_used"], true);
  ```
* **Coverage Gap**:
  1. Design §2.5 says the flag is true when the value "was read and given to the AI". All three tests read only the flag.
  2. A bridge that parses the orders, sets the flag and passes `prior_standing_orders: None` to `TurnOptions` or `PlannerInput` passes the whole suite. The JavaScript policy test checks only what is sent into the raw module.
  3. A High Command's orders would then silently stop being in force.
* **Recommended Tests**:
  1. In each of the three entry points, send a prior summary that changes the plan, for example another posture or priority with `source: "high_command"`.
  2. First assert that the native result with these orders differs from the one without them, so that the fixture is proven to discriminate. Then compare the bridge's result with the native call.

     | Input | Expected Result |
     | :--- | :--- |
     | No `prior_standing_orders` | Equals the native call with `None` |
     | Prior orders that change the plan | Equals the native call with `Some(..)` and differs from the `None` result |

## Major Findings

### [🟡 Major] TEST-002: Kept theater results are checked for turn close only
* **Location**: `crates/wasm_bridge/tests/theater_fallback.rs:145-153` (`kept_answers_are_dropped_when_the_turn_closes`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  plan_for(&mut bridge, UK_MAIN);
  send_operations(&mut bridge, &["end_turn", "end_turn"]);
  ```
* **Coverage Gap**:
  1. Design §2.5.2 drops kept results when the turn is "closed, restored or loaded, or when the match is replaced or closed". Only closing is tested.
  2. If the cache survives `start_match`, `load_match` or a §2.3.4 restore, the same theater returns the old answer and reports garrison actions that are not in the new match.
* **Recommended Tests**:
  1. Add a table test over: start again, load a save from before the call, and engine-fault restore.
  2. After each, call again for the same theater and assert that the garrison action is applied as a step (`open_turn_steps` rises).

### [🟡 Major] TEST-003: An AI error on a sound session whose turn cannot be closed is untested
* **Location**: `crates/wasm_bridge/tests/standard_ai_turn.rs:174-249`
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  fn finished_turn_whose_key_is_taken_closes_the_match() {
      let bundle = multi_domain_bundle();
      let mut bridge = bridge_with_save(&bundle, &save_with_foreign_key(&bundle));
  ```
* **Coverage Gap**:
  1. Design §2.5.1 point 5 crosses two conditions: AI error or finished turn, and poisoned or sound session. Three of the four combinations are tested.
  2. The missing one must throw `STANDARD_AI_ERROR` with `match_closed: true`. A bridge that returns `MATCH_PROTOCOL_ERROR`, or leaves the half-played turn open, passes.
* **Recommended Tests**:
  1. Build a save with both the changed British stockpile (`available_ic = i64::MAX`) and a closed turn that already uses the next key.
  2. Assert the code, `standard_ai_error_code`, `[turn_discarded, match_closed] == [false, true]`, and `MATCH_NOT_OPEN` afterward.

### [🟡 Major] TEST-004: No test shows that a successful theater plan is recorded
* **Location**: `crates/wasm_bridge/tests/envelope_turns.rs:37-53` (`closed_turn_holds_every_step_that_was_taken`); `crates/wasm_bridge/tests/envelope_conformance.rs:86-90` (`hold_request`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  /// Builds the request that lets the executor hold the British theater without a plan.
  fn hold_request(match_seed: u64) -> Value {
      let request = uk_west_request(match_seed, None, FallbackPolicyMode::Hold, None);
  ```
* **Coverage Gap**:
  1. INV-10 and §2.3.1 require each change to be recorded as a step. The recording test omits `execute_theater_plan`, the main order path of a language-model staff.
  2. The only successful native plan is a hold, and nothing reads the state hash, step count or bundle after it. A bridge that loses the effects or the steps passes.
  3. Plans with real objectives are never compared with the shared host.
* **Recommended Tests**:
  1. Execute a plan with a movement objective. Assert that `applied_actions` is not empty, that the closed turn's bundle holds exactly those actions as steps, and that `state_hash` equals `final_state_hash`.
  2. Add the same plan, followed by `get_state_summary`, to the conformance script.

### [🟡 Major] TEST-005: Planner errors are never produced natively
* **Location**: `crates/wasm_bridge/tests/strategic_fallback.rs:59-67`; `crates/wasm_bridge/tests/theater_fallback.rs:64-74`
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  "standing_orders": directives_for(&input).standing_orders,
  "planner_error": null,
  ```
* **Coverage Gap**:
  1. Design §2.5.2 says "A planner error is a result, not a failure" and fixes the fields for three failing planners.
  2. Every Rust test expects `planner_error: null`, and the JavaScript tests inject canned answers. A bridge that throws on a planner error passes.
* **Recommended Tests**:
  1. Reuse the overflowing-stockpile world of `ai_error_on_a_sound_match_is_reported_and_the_turn_is_ended`, and confirm natively which planner fails on it.
  2. Call both methods and assert an `Ok` result with a filled `planner_error`, `actions: []` or `plan: null`, and an unchanged match.

### [🟡 Major] TEST-006: The JavaScript safe-range check is tested on one field
* **Location**: `crates/wasm_bridge/tests/scenario_slot.rs:130-144` (`figure_outside_the_safe_range_of_javascript_is_refused`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let infantry = bundle.unit_types.ground.get_mut(INFANTRY);
  infantry.expect("fixture: infantry").ic_cost = cost;
  ```
* **Coverage Gap**:
  1. Design §2.2.4 covers every figure that crosses as `SafeI64`, "so that no loaded scenario makes `getScenarioReference` fail".
  2. The reference also exports `manpower_cost`, `material_costs` and `refit_material_costs` of ground, naval and air types, and `tier_costs_ic` of tech tracks. Checking ground `ic_cost` alone passes.
* **Recommended Tests**:
  1. Make this a table over one field of each kind and each unit domain, plus `tier_costs_ic`.
  2. Each case first confirms that `scenario_schema` accepts the pack.

### [🟡 Major] TEST-007: The 23 MiB limit of `init_match` is untested
* **Location**: `crates/wasm_bridge/tests/envelope_start.rs:65-110` (`refused_init_match_changes_nothing`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let no_base64 = json!({ "kind": "open_hex_archive_base64", "openhex_base64": "*" });
  ```
* **Coverage Gap**:
  1. Design §2.3.1 keeps the 23 MiB limit for a decoded archive, while `loadScenario` has the larger limit of `scenario_schema`.
  2. The design asks for one shared loader, so losing the smaller limit is a likely mistake. No case would catch it.
* **Recommended Tests**:
  1. Use an otherwise valid archive padded over `MAX_OPENHEX_BASE64_DECODED_BYTES`, which stays under the 32 MiB text limit.

     | Input | Expected Result |
     | :--- | :--- |
     | Valid archive over 23 MiB, through `init_match` | Refused for its size, nothing changed |
     | Same archive, through `load_scenario` | Accepted |

### [🟡 Major] TEST-008: The failure of a match that cannot start has no pinned code
* **Location**: `crates/wasm_bridge/tests/envelope_start.rs:90-102`; no case in `crates/wasm_bridge/tests/match_slot.rs`
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  ("match cannot start", init_request(unplayable), None),
  ```
* **Coverage Gap**:
  1. The case accepts any error, including one from an earlier check that masks the real one.
  2. `start_match` on an unplayable scenario is not tested at all, although §2.2.5 lists `ENGINE_ERROR` for it.
* **Recommended Tests**:
  1. In `match_slot.rs`, load `unplayable_scenario()`, assert that loading succeeds, then pin the code of `start_match`.
  2. In `envelope_start.rs`, replace `None` with the code that the shared host gives for the same archive.

### [🟡 Major] TEST-009: Two framing rules of the native program are untested
* **Location**: `crates/wasm_bridge/tests/match_host_program.rs:21-35` (`run_program`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  fn run_program(arguments: &[&str], input: &str) -> Output {
  ```
* **Coverage Gap**:
  1. Design §2.3.5 requires `INVALID_REQUEST` for a line that is not UTF-8 and `FRAMING_LIMIT_EXCEEDED` for one over 32 MiB. Only the blank line is tested.
  2. The helper cannot send invalid UTF-8. A program that exits on either input passes.
  3. Exit code 1 for failed input or output is also untested.
* **Recommended Tests**:
  1. Let the helper take bytes, and send `abi_version` after each bad line.

     | Input line | Expected Result |
     | :--- | :--- |
     | Holds byte `0xFF` | `INVALID_REQUEST`, and the next line is answered |
     | Over 32 MiB | `FRAMING_LIMIT_EXCEEDED`, and the next line is answered |

### [🟡 Major] TEST-010: The discarded-turn notice test accepts any single line on standard error
* **Location**: `crates/wasm_bridge/tests/match_host_program.rs:115-122` (`discarded_turn_is_told_on_standard_error`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let error_text = String::from_utf8(output.stderr).expect("the text is UTF-8");
  assert_eq!(error_text.lines().count(), 1, "{error_text}");
  ```
* **Coverage Gap**:
  1. The test never reads the answers or the exit code.
  2. A program that fails at `init_match` with one line passes, and so does one that always prints a start-up line.
* **Recommended Tests**:
  1. Assert that the answers are `state_summary` and then `ENGINE_ERROR`, with exit code 0.
  2. Add a control: the same script on a healthy scenario leaves standard error empty.

### [🟡 Major] TEST-011: The contents of the observer view are never checked
* **Location**: `crates/wasm_bridge/tests/won_match.rs:127-136` (`sealed_match_opens_both_sides`); `crates/wasm_bridge/tests/replay_slot.rs:161-174`
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  answer(bridge.get_observer_view("live"));
  answer(bridge.get_staff_records(&records_request("live", "axis")));
  ```
* **Coverage Gap**:
  1. The sealed-match test discards all three answers. The replay test reads only `turn` from the observer view.
  2. A bridge that returns one side's fogged view, or empty records, passes.
  3. The test comment also promises the other side's turns, which the test does not export.
* **Recommended Tests**:
  1. Load the sealed save natively and compare `observer_view()` and `observer_render_slice()` with the bridge's answers.
  2. Store an Axis dispatch before the end and expect it back. Export a turn of the other side.

### [🟡 Major] TEST-012: A conflicting version of an applied turn is untested
* **Location**: `crates/wasm_bridge/tests/turn_bundles.rs:64-85`
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let first_turn = exported(&mut allied_host, 1);
  answer(axis_host.import_turn_bundle(&first_turn));
  ```
* **Coverage Gap**:
  1. Design §2.3.3 says two versions of one turn "conflict at the other player's host instead of both being accepted". Only an identical repeat is tested.
  2. A bridge that answers `already_applied` whenever `turn_seq` is not newer hides a split match.
* **Recommended Tests**:
  1. Play turn 1 differently on a second Allied host with the same `match_id` and seed, and import it after the original.
  2. Pin the code in `turn_after_the_next_one_is_refused`, which now accepts any string. `pbem.rs` returns `INVALID_BOUNDARY`.

     | Bundle imported | Expected Result |
     | :--- | :--- |
     | Same turn 1 again | `already_applied`, no change |
     | Different turn 1, same match and seed | `IDEMPOTENCY_CONFLICT`, no change |
     | Turn after the next one | `INVALID_BOUNDARY`, no change |

### [🟡 Major] TEST-013: `initWasm` after a failed first creation is untested
* **Location**: `packages/wasm-bridge/tests/instance_life.test.js:126-155`
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```js
  await assert.rejects(
    runtime.initWasm({ wasmLocation: `${BUILT_MODULE}.missing` }),
    bridgeError(WasmBridgeError, "MODULE_LOAD_FAILED")
  );
  ```
* **Coverage Gap**:
  1. Calls share a creation in flight, so a wrapper naturally stores a promise. If it keeps the rejected one, every later call fails until the page reloads.
  2. The only test that continues after a failure already has a live instance.
* **Recommended Tests**:
  1. Fail the first creation, then call `initWasm` again with a valid location and expect a working instance.
  2. Overlap a failing call with a forced one and expect the forced one to succeed.

### [🟡 Major] TEST-014: Instance release is not actually proven
* **Location**: `packages/wasm-bridge/tests/bridge_fixtures.js:112-116` (`createObservedRuntime`); `packages/wasm-bridge/tests/instance_life.test.js:79-136`
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`, `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```js
  const observed = observeRawExports(await loadNodeRawModule(wasmLocation), boundary);
  boundary.rawExports.push(new WeakRef(observed));
  return observed;
  ```
  ```js
  const endings = {
    freed: (_runtime, instance) => instance.free(),
    retired: (runtime) => runtime.initWasm({ forceFreshInstance: true })
  };
  ```
* **What's Wrong**:
  1. The weak reference points to the fixture's own `Proxy`, not to the module instance. The reclaim tests prove only that `runtime.js` dropped the proxy. A loader that keeps each glue instance reachable (a new query-string import, or a list) passes all three, against INV-8 and §2.2.1.
  2. The raw `free` call is never asserted. Design §2.2.1 says a live instance is freed on retirement and that a version mismatch "frees what it made". A wrapper that only drops its references passes.
* **How to Fix**:
  1. Take the weak reference on the object that `loadNodeRawModule` returns, before it is wrapped. If it exposes its `WebAssembly.Memory`, watch that too. Keep the existing length checks.
  2. Assert `countCalls(boundary, "free") === 1` after `free()`, after retirement and after `ABI_MISMATCH`, and no second call on a repeated `free()`. The dead case is already covered in `traps.test.js`.

### [🟡 Major] TEST-015: A compliant message for a discarded turn can fail on one word
* **Location**: `crates/wasm_bridge/tests/damaged_session.rs:88-89` (`engine_fault_is_answered_with_its_code_and_the_lost_turn`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`
* **Verbatim Evidence**:
  ```rust
  let message = response["error"]["message"].as_str().expect("a message");
  assert!(message.contains("discarded"), "{message}");
  ```
* **What's Wrong**:
  1. Design §2.7.2 gives the content of this message as "the open turn is gone; the match is at its last boundary". A message with exactly that text is compliant and fails here.
  2. §2.3.4 uses the word "discarded" in its description but does not pin it as message text, and says programs must not read message text.
* **How to Fix**:
  1. Remove the word check. The codes are asserted just above it, and `engine_fault_restores_the_last_boundary` already proves the discard through status, epoch and hash.
  2. If the wording matters, pin the exact text in the design first. Do not add alternative words to the check.

### [🟡 Major] TEST-016: Typed-method cases depend on one shared instance and on their order
* **Location**: `packages/wasm-bridge/tests/typed_methods.test.js:139-158` (`typed methods of an instance`, table `SESSION` at lines 47-90)
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`
* **Verbatim Evidence**:
  ```js
  test(`${method} passes its arguments on and gives the caller the result: ${gives}`, async () => {
    preparation ??= prepareSession();
    const { finishedSave, match } = await preparation;
  ```
* **What's Wrong**:
  1. All 28 cases are separate tests on one live instance, and many need state that an earlier case left. For example, `exportTurnBundle(1)` needs the turn closed by `playStandardAiTurn`.
  2. Running one case alone with `--test-name-pattern` fails on a compliant build, and one real failure makes later cases fail and hides its cause.
* **How to Fix**:
  1. Make the session one `test` with awaited subtests in table order, so that it always runs as a whole. Alternatively, give each row its own small preparation on a fresh match.

### [🟡 Major] TEST-017: The build-script test fixes an undocumented file and stream, and does not run the real build command
* **Location**: `packages/wasm-bridge/tests/build_script.test.js:11`, `:53-56`
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`
* **Verbatim Evidence**:
  ```js
  const BUILD_SCRIPT = fileURLToPath(new URL("../scripts/build.mjs", import.meta.url));
  assert.ok(build.stderr.includes(OTHER_VERSION), build.stderr);
  assert.ok(build.stderr.includes(lockedVersion()), build.stderr);
  ```
* **What's Wrong**:
  1. Design §2.9.3 names a `scripts/` directory but no file, and asks for no particular output. A compliant build fails if its script has another name or prints the versions on standard output.
  2. `package.json` still has `"build": "tsc -p tsconfig.json"` and the test never reads it. A correct `build.mjs` that the `build` command does not call passes.
* **How to Fix**:
  1. Run the command in `manifest.scripts.build` from the package directory with the fake tools on `PATH`, and search standard output and standard error together.
  2. Keep the check for both versions, so that a missing script does not count as the expected failure. Record in the design that the message names both versions.

### [🟡 Major] TEST-018: The probe tier drops the offline-build check (G-11) and the hand-off notes check
* **Location**: BuildPlan item 5; `docs/openspec/specs/wasm_bridge/design.md:927-928` (§4.3.3)
* **Auditor(s)**: `sdd-egm-code-auditor-practical-verification`
* **Verbatim Evidence**:
  ```text
  probe tier = the Node story script and the browser trial (page and worker) on 127.0.0.1 in the desktop app's browser pane
  ```
  ```markdown
  | The package builds offline (G-11) | The build command of §2.9.3 succeeds from empty `dist/` directories of all packages with networking disabled for the process. |
  ```
* **Coverage Gap**:
  1. §4.3.3 has four rows and the plan names two. Item 4 tries `wasm-pack` offline in scratch, which tests a tool assumption and not the finished build command from empty `dist/` folders. A download, or a wrong build order between packages, would go unnoticed.
  2. The hand-off notes check is absent, although the notes are the record of the client duties for Cut 16.
* **Recommended Tests**:
  1. After the build is finished, empty every package's `dist/` and run `pnpm --filter "@open-hex/wasm-bridge..." run build` with networking disabled for the process.
  2. After the Node script and the browser trial, read `handoff_notes.md` against the list in §3.1. No new automated test is needed.

### [🟡 Major] TEST-019: The verification split omits the workspace-wide regression commands
* **Location**: BuildPlan item 5; `docs/openspec/specs/wasm_bridge/design.md:901-907` (§4.3.1)
* **Auditor(s)**: `sdd-egm-code-auditor-practical-verification`
* **Verbatim Evidence**:
  ```text
  tests in `match_protocol` and `tactical_executor`, `cargo test -p xtask`, and `node --test` in `packages/wasm-bridge`
  ```
  ```markdown
  | `pnpm -r run test` and `pnpm --filter @open-hex/llm-orchestrator run lint` | The other packages with the new version constant |
  ```
* **Coverage Gap**:
  1. The cut changes `PROTOCOL_ABI_VERSION` for every consumer, changes the shared host and makes its line reader public.
  2. The plan does not name `pnpm -r run build`, `pnpm -r run test`, the orchestrator lint, `cargo test --workspace` or `cargo test -p tactical_executor --features stdio-host`. The pinned digest of §2.1 and a break in the old stdio host would be missed.
* **Recommended Tests**:
  1. Add one line to item 5: the final gate is the whole §4.3.1 table, run in its order. The machine limits of item 7 also apply to the cargo runs that `pnpm` starts.

### [🟡 Major] TEST-020: Rust test helpers are copied across sibling test files
* **Location**: all under `crates/wasm_bridge/tests/` (listed below)
* **Auditor(s)**: `sdd-egm-code-auditor-test-maintainability`
* **Verbatim Evidence**:
  ```rust
  /// Saves the match of `bridge`.
  fn save(bridge: &mut BridgeCore) -> Vec<u8> {
      bridge.save_match().expect("the match is saved")
  }
  ```
* **What's Wrong**:
  1. `save` is identical in `save_file.rs:32-35` and `save_loading.rs:22-25`.
  2. `sandbox_match` is identical in `envelope_turns.rs:19-22`, `save_file.rs:27-30` and `staff_records.rs:23-26`.
  3. `small_war_match` is identical in `standard_ai_turn.rs:26-29` and `strategic_fallback.rs:21-24`.
  4. The theater planner request (helper at `theater_fallback.rs:31-35`) is rebuilt inline at `empty_slots.rs:84-85`, `hidden_enemy.rs:39-40`, `hostile_input.rs:124-125` and `156-157`, `strategic_fallback.rs:116` and `129`, and `won_match.rs:122`.
  5. The hold-theater envelope request (helper at `envelope_conformance.rs:87-90`) is rebuilt at `envelope_local_sides.rs:20,34` and `won_match.rs:31,36`.
  6. `MATCH_SEED` is declared in both `common/sessions.rs:17` and `envelope_conformance.rs:21`, and `damaged_session.rs:51`, `envelope_local_sides.rs:20` and `won_match.rs:31` use the bare literal 1939.
* **How to Fix**:
  1. Move `save`, `sandbox_match` and `small_war_match` into `common/bridge.rs` or `common/sessions.rs`.
  2. Add `theater_request(side, power, turn, theater)`, `hold_theater_request(seed)` and one `pub const MATCH_SEED` to `common/`, and use them everywhere.

### [🟡 Major] TEST-021: The trap-the-instance step and a constant are copied across JavaScript test files
* **Location**: all under `packages/wasm-bridge/tests/` (listed below)
* **Auditor(s)**: `sdd-egm-code-auditor-test-maintainability`
* **Verbatim Evidence**:
  ```js
  function trapInstance({ boundary, instance }) {
    trapOnce(boundary, "get_match_status");
    assert.throws(() => instance.getMatchStatus(), InstanceDeadError);
  }
  ```
* **What's Wrong**:
  1. The helper is local to `transport_module.test.js:27-31`. The same step is written inline at `fallback_policy.test.js:271-272`, `instance_life.test.js:101-102`, `orchestrator_transport.test.js:142-143` and `159-160`, `shared_restore.test.js:18-19` and `54-55`, `staff_turn_restore.test.js:38-39` and `traps.test.js:88-89`.
  2. `BRITISH_TURN` is identical in `fallback_policy.test.js:20` and `typed_methods.test.js:20`.
* **How to Fix**:
  1. Export `trapInstance(match, rawName = "get_match_status")` from `bridge_fixtures.js`, mapping `save_match` to `saveMatch()` where needed, and use it at every site.
  2. Export `BRITISH_TURN` from the same file.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-022 | `crates/wasm_bridge/tests/hidden_enemy.rs:27-78` | "Every answer" omits `plan_strategic_fallback`, and nothing shows the unit's name appears when visible. | Add that planner, and assert that the Axis view of the same scenario contains the name. |
| TEST-023 | `crates/wasm_bridge/tests/render_data.rs:83-112` | Inverted and wholly off-map viewports are untested, and the design does not say what they return (`SPEC_AMBIGUITY`). | Assert that each gives a typed error or no chunks, never a panic. |
| TEST-024 | `crates/wasm_bridge/tests/render_data.rs:33-36`; `crates/xtask/tests/wasm_bridge_codegen.rs:433-441` | Rust tests omit `held_chunks`, but neither the design (§2.4.2) nor the code-generation test marks it optional (`SPEC_AMBIGUITY`). | Settle it in the design, then list it as optional or send `[]` in the Rust tests. |
| TEST-025 | `crates/wasm_bridge/tests/save_loading.rs:301-311` | The "last moment" load failure stops in step 2 of §2.6.3, before any step is replayed. | In `draft_that_breaks_the_engine_is_refused_unless_discarded`, compare open-match status and hash before and after. |
| TEST-026 | `packages/wasm-bridge/tests/instance_life.test.js:138-145` | `MODULE_LOAD_FAILED` is tried with a missing file only, and no `file:` URL string is tried. | Add a junk-bytes file to this test and a string URL to the location test. |
| TEST-027 | `packages/wasm-bridge/tests/typed_methods.test.js:79` | `importTurnBundle` is only seen refusing, so returning raw text passes; `getAssetPng` has the same gap for bytes. | Answer the raw calls with canned `text` and `bytes` outcomes; assert a parsed object and the bytes. |
| TEST-028 | `crates/wasm_bridge/tests/email_match.rs:43`; `three_round_game.rs:26` | `None <= Some(3)` is true, so a missing or stuck `turn` can loop forever. | Read it with `.as_u64().expect(..)` and cap the number of power turns. |
| TEST-029 | `packages/wasm-bridge/tests/fallback_policy.test.js:48,57` | Canned `planner_error` uses `ENGINE_ERROR`, a bridge code; `standard_ai_turn.rs:185` expects `ENGINE_FAULT`. | Use `ENGINE_FAULT` in both canned answers. |
| TEST-030 | `packages/wasm-bridge/tests/match_host_cli.test.js:26-30` | The Cargo build lacks `--locked` and `--offline`, although §4.3.1 forbids network use. | Add both flags, and add them to the command in §4.3.1. |
| TEST-031 | `packages/wasm-bridge/tests/traps.test.js:155-163` | The call log is cleared once, so one leaked call fails all later subtests. | Clear `boundary.calls` at the start of each subtest. |
| TEST-032 | `crates/wasm_bridge/tests/hostile_input.rs:121-151` | `zip` of 11 methods with 10 requests silently drops `import_turn_bundle` and pairs by position. | Keep method and request in one table; add the bundle case or document its exclusion. |
| TEST-033 | `packages/wasm-bridge/tests/bridge_fixtures.js:1-4,183-276` | One file holds both the shared instance helpers and the staff fixtures. | Move the staff helpers and `MODEL_FAILURE` into `staff_fixtures.js`. |
| TEST-034 | `packages/wasm-bridge/tests/package_manifest.test.js:10-39` | The import regex also matches comments and string literals, so it can fail for no reason. | If TypeScript is available, use `ts.preProcessFile(source).importedFiles`. |
| TEST-035 | `packages/wasm-bridge/tests/stopped_staff_turn.test.js:59,83` | Two `describe` doc comments name no goal, invariant or design section. | Prefix both with `Design §2.5.1 (G-10):`. |
| TEST-036 | `crates/wasm_bridge/tests/empty_slots.rs:173-187` | The version and memory tests are outside the file's stated empty-slot scope. | Move them to `instance_methods.rs`, or widen the module doc. |
| TEST-037 | BuildPlan item 4; `design.md:936-937` | Early trials omit resident memory across repeated instances and the save size with full memory banks. | Add both measurements to the first two trials. |
| TEST-038 | BuildPlan item 5; `packages/wasm-bridge/tests/instance_life.test.js:159-189` | Neither tests nor the browser trial try the web wrapper's `wasmLocation` or a load failure. | In the browser trial, load from a served copy, and from a missing address expecting `MODULE_LOAD_FAILED`. |

## Pre-Existing (Untouched, Non-Blocking)

These are not counted in any total.

* `[PRE-EXISTING]` `crates/xtask/tests/tactical_executor_codegen.rs`: one file of about 900 lines covers type generation, ABI file sync, the command-line flag matrix and symlink rejection. The cut changed only its type-closure test and imports.
* `[PRE-EXISTING]` `crates/xtask/tests/common/mod.rs:15-88`: abbreviated names (`TempDir`, `pending_dirs`, `current_dir`, `rel_prefix`, `dir_entries`, `rel_path`).
