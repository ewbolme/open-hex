---
sdd_report_id: TAR-wasm_bridge
sdd_subsystem_id: wasm_bridge
review_dispatch: "batch; peak 4/4; eligible 4; no shortfall (grouped delivery)"
test_audit_verdict: APPROVED
compacted_agents: [sdd-egm-code-auditor-test-fidelity]
unknown_compaction_agents: []
clean_full_audited_files: []
---

# Test Audit Report: `wasm_bridge` (Iteration 2)

## Audit Summary

* **Verdict**: `APPROVED`. There is no Blocker. There are 8 Major and 2 Nit findings.
* **Where they come from**: 6 findings are in the repair delta or carry over a partly closed finding. 4 are `[EARLIER-ROUND MISS]` (all Major).
* **Before the test lock**: `design.md` still lacks text that the dispositions of TEST-017, TEST-023, TEST-024 and TEST-030 promised (TEST-039). `sdd-egm-code-auditor-test-fidelity` states that the viewport test (TEST-023) and the build-message test (TEST-017) become Blocker-level if they are locked without it.
* **Scope**: the 41 test files of the repair (40 modified, 1 new), read in full at commit `5134a37` against `docs/openspec/specs/wasm_bridge/design.md`. The audit was by reading; no test was run.
* **Dispatched**: `sdd-egm-code-auditor-test-rigor` and `sdd-egm-code-auditor-test-fidelity` (model `opus`, effort `medium`), `sdd-egm-code-auditor-test-maintainability`, `sdd-egm-code-auditor-practical-verification`.
* **Practical verification**: 🟢 PASS. The build plan and tests are proportionate to the cut.
* **Carryover**: 🟢 FAST_PASS (Carryover): 14 unchanged test files carried forward from the prior pass:
  * `crates/wasm_bridge/tests/`: `common/save_files.rs`, `scenario_reference.rs`, `stopped_turn.rs`, `wasm_exports.rs`.
  * `crates/match_protocol/`: `tests/last_clean_turn_save.rs`, `src/unit_tests/last_clean_turn_save.rs`, `src/unit_tests/mod.rs`.
  * `crates/tactical_executor/tests/match_ended_answer.rs`.
  * `crates/xtask/tests/`: `wasm_bridge_codegen.rs`, `common/mod.rs`, `fog_of_war_codegen.rs`, `sim_core_codegen.rs`, `tactical_executor_codegen.rs`.
  * `packages/wasm-bridge/tests/package_manifest.test.js`.
* **Eval rigor**: 🟢 FAST_PASS: No eval files to audit (the design declares no eval tier).
* **Compaction**: `sdd-egm-code-auditor-test-fidelity` reported `compacted: true`. It had read all 41 files before that and re-read only parts afterward. It covered every file, so no file counts as cleanly audited in full.
* **Spec ambiguity**: TEST-039 (inverted viewport) and TEST-042 (no error code for a mismatched side) need design statements. Neither is a Blocker, so nothing is escalated.
* **Not verified**: the fields `result.final_state_hash` and `result.applied_actions` used in `envelope_turns.rs` were not checked against the `tactical_executor` source. Error codes set by upstream crates were not checked against their source.
* **Noted, not counted** (carried from iteration 1, not raised again): design §2.3.4 also closes the match when the restore itself fails. No test covers it, and the iteration-1 rigor auditor saw no fixture that reaches that state through a public call.

## Summary Index

A finding that is only partly closed keeps its iteration-1 ID. New findings start at TEST-039.

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-011 | 🟡 Major | test-rigor | `replay_slot.rs:163-193` | Replay observer view and map contents are still unchecked. |
| TEST-014 | 🟡 Major | test-rigor | `instance_life.test.js:115-123` | Reclaim tests can pass without watching any linear memory. |
| TEST-039 | 🟡 Major | test-fidelity, test-rigor | `render_data.rs:123-135` | Tests rely on agreed design text that `design.md` lacks. |
| TEST-040 | 🟡 Major | test-fidelity, test-rigor | `hostile_input.rs:159-176` | Unknown-field case for `import_turn_bundle` passes even if ignored. |
| TEST-041 | 🟡 Major | test-rigor | `staff_records.rs:212-221` | [EARLIER-ROUND MISS] No live record read has other-side records. |
| TEST-042 | 🟡 Major | test-rigor | `staff_records.rs:140-150` | [EARLIER-ROUND MISS] Memory bank of the wrong side is untested. |
| TEST-043 | 🟡 Major | test-rigor | `theater_fallback.rs:143-160` | [EARLIER-ROUND MISS] Theater planner never receives misfit prior orders. |
| TEST-044 | 🟡 Major | test-rigor | `traps.test.js:125-147` | [EARLIER-ROUND MISS] Wrong-argument table leaves two gaps open. |
| TEST-045 | 🟢 Nit | test-rigor | `theater_fallback.rs:132-138` | First-view test may not tell first view from later. |
| TEST-046 | 🟢 Nit | test-maintainability | `crates/wasm_bridge/tests/` | Three small set-up blocks are copied across Rust test files. |

## Major Findings

### [🟡 Major] TEST-011: The contents of a replay's views and map are still unchecked
* **Location**: `crates/wasm_bridge/tests/replay_slot.rs:163-193` (`replay_shows_each_side_and_the_whole_map`, `render_data_of_a_replay_carries_its_own_epoch`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  assert_eq!(answer(bridge.get_observer_view("replay"))["turn"], 2);
  ```
* **Coverage Gap**:
  1. Partly closed: the live sealed match is now compared natively, but the replay half is unchanged.
  2. `turn` is also a field of `FowView`. A bridge that returns one side's fogged view as the observer view passes.
  3. The render test reads only `view_epoch` and `is_observer`. A bridge that draws the live match's final map under the replay's epoch passes.
* **Recommended Tests**:
  1. Move the replay to a middle position whose state differs from the final one.
  2. Compare the observer view, one side's view and the observer render data with a native `ReplaySession` at that position, as `won_match.rs:163-185` does for the live match.

### [🟡 Major] TEST-014: The reclaim tests can pass without watching any linear memory
* **Location**: `packages/wasm-bridge/tests/instance_life.test.js:115-123`; `packages/wasm-bridge/tests/bridge_fixtures.js:99-106` (`createObservedRuntime`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```js
  assert.equal(boundary.rawExports[0].deref(), undefined);
  assert.equal(boundary.memories[0]?.deref(), undefined);
  ```
* **Coverage Gap**:
  1. Partly closed: the raw `free` call is now counted for freed, retired and mismatched instances.
  2. `exports.rs` exports the class `WasmBridgeExports`, which has no `memory` member. If the loader returns that object, `memories` stays empty and the second line compares `undefined` with `undefined`.
  3. The first line then watches only a small JavaScript wrapper object. A loader that keeps each glue module and its memory reachable, for example through query-string imports, passes all three tests, against INV-8.
  4. `sdd-egm-code-auditor-test-fidelity` saw the same condition and did not raise it, because the iteration-1 fix allowed a loader without `memory`.
* **Recommended Tests**:
  1. Make `memory` part of what `loadNodeRawModule` returns.
  2. Assert `boundary.memories.length === 1` before the instance is ended, and drop the `?.`.

### [🟡 Major] TEST-039: Tests rely on agreed design text that is not in `design.md`
* **Location**: `crates/wasm_bridge/tests/render_data.rs:123-135` (`viewport_without_a_hex_of_the_map_has_no_chunks`); `packages/wasm-bridge/tests/build_script.test.js:64-65`; `docs/openspec/specs/wasm_bridge/design.md:370,372,915`
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`, `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
      for (case, corners) in [
          ("inverted", [16, 0, 15, 15]),
          ("off the map", [40, 20, 50, 30]),
      ] {
          let render_data = map_in(&mut bridge, corners);
  ```
* **What's Wrong**:
  1. Viewport (TEST-023, `SPEC_AMBIGUITY`): line 370 says only that the viewport is "cut to the map", and line 626 gives `INVALID_REQUEST` to input that "breaks a rule of its type". A bridge that refuses an inverted viewport fits this text and fails the test.
  2. Build message (TEST-017): nothing says that the message names both versions, which the test requires.
  3. Host build flags (TEST-030): §4.3.1 (line 915) has no `--locked --offline`.
  4. `held_chunks` (TEST-024): the fidelity auditor finds no sentence at line 372 that makes the field required. The rigor auditor reads §2.4.2 as already supporting this, since the field is not marked optional.
  5. The inverted case is also weak, because its bounds lie on two sides of a chunk edge. Code that only loops from `min_x / 16` to `max_x / 16` passes, but for `[5, 0, 3, 15]` it would return chunk 0.
* **How to Fix**:
  1. Add the agreed sentences to `design.md` before the test lock. This part needs no test change.
  2. Add an inverted viewport that lies inside one chunk.

     | Input | Expected Result |
     | :--- | :--- |
     | Viewport `[5, 0, 3, 15]` (inverted, inside one chunk) | Success with no chunks |

### [🟡 Major] TEST-040: The unknown-field case of `import_turn_bundle` passes even if the field is ignored
* **Location**: `crates/wasm_bridge/tests/hostile_input.rs:86-90,126-133,159-176` (`turn_of_another_host`, `unknown_field_is_an_invalid_request_for_every_method`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`, `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  fn turn_of_another_host() -> Value {
      let mut other_host = sandbox_match();
      send_operations(&mut other_host, &["end_turn"]);
      answer(other_host.export_turn_bundle(1))
  }
  ```
* **What's Wrong**:
  1. The repair of TEST-032 added this row. The receiving bridge has both sides local, and the bundle holds an Allied turn, so design §2.2.9 refuses it with `INVALID_REQUEST` even without the extra field.
  2. The bundle comes from `sandbox_bundle()`, while the receiver plays `mid_turn_victory_bundle()`. That is a second, unrelated reason to refuse it.
  3. `assert_invalid_request` accepts both `INVALID_REQUEST` and `MATCH_PROTOCOL_ERROR` for this method. A bridge that ignores unknown bundle fields therefore passes. The malformed-JSON test is not affected.
* **How to Fix**:
  1. Import the turn with the extra field into a host that would accept it: same scenario, same `match_id`, only `axis` local, at turn 0. A small separate test in `turn_bundles.rs` is enough.
  2. Drop this row from the unknown-field loop and keep it in the malformed-JSON loop.

     | Input | Expected Result |
     | :--- | :--- |
     | Turn bundle with one extra field, on an Axis-only host | Refused, match unchanged |
     | The same bundle without the field | `applied` |

### [🟡 Major] TEST-041: [EARLIER-ROUND MISS] No live read of staff records has the other side's records to leave out
* **Location**: `crates/wasm_bridge/tests/staff_records.rs:30-32,212-221` (`allied_records`, `replay_gives_the_records_of_any_side`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let axis = answer(bridge.get_staff_records(&records_request("replay", "axis")));
  assert_eq!(axis["dispatches"], json!([]));
  ```
* **Coverage Gap**:
  1. Only the replay read is shown to filter by side, and only for dispatches.
  2. Every live test stores records of one side and reads that same side. `hidden_enemy.rs` reads an empty store.
  3. A bridge that checks `side_id` for locality and then returns all dispatches and banks passes. That breaks INV-2 and §2.8 ("no answer to such a read mixes two").
* **Recommended Tests**:
  1. In a live match, store a dispatch and a memory bank for Britain and for Germany. Read each side and assert exactly its own records.
  2. Add a memory bank to the replay test too.

### [🟡 Major] TEST-042: [EARLIER-ROUND MISS] A memory bank whose side differs from the `side_id` argument is untested
* **Location**: `crates/wasm_bridge/tests/staff_records.rs:140-150` (`records_of_a_side_that_is_not_local_are_refused`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  failure_code(bridge.set_memory_envelope("allies", &bank)),
  ```
* **Coverage Gap**:
  1. The side is given twice: as an argument and inside the `MemoryEnvelope`. Here both name the same side that is not local.
  2. A bridge that checks only the argument lets an Allies-only host store a German bank, against §2.2.11 ("one memory bank of a local side's power").
  3. The same gap exists for a dispatch with `side_id: "allies"` and `major_power_id: "germany"`.
* **Recommended Tests**:
  1. The design names no code for this case, so assert a typed error, or pin the code in the design first.

     | Input (Allies-only host) | Expected Result |
     | :--- | :--- |
     | `set_memory_envelope("allies", <German bank>)` | Typed error, stored records unchanged |
     | Dispatch with `side_id: "allies"`, `major_power_id: "germany"` | Typed error, stored records unchanged |

### [🟡 Major] TEST-043: [EARLIER-ROUND MISS] `plan_theater_fallback` is never given prior standing orders that do not fit
* **Location**: `crates/wasm_bridge/tests/theater_fallback.rs:143-160` (`prior_standing_orders_of_the_first_call_change_every_plan`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  first_request["prior_standing_orders"] = json!(prior_orders);
  let first = answer(bridge.plan_theater_fallback(&first_request.to_string()));
  ```
* **Coverage Gap**:
  1. Design §2.5 states one rule for `playStandardAiTurn` and both planners: a value that does not fit counts as none.
  2. Only the other two methods are tested with a misfit. `TheaterFallbackRequestDto` is a type of its own, so a strict field there would answer `INVALID_REQUEST` while every test stays green.
* **Recommended Tests**:
  1. Send a misfit value in the first theater call and compare with a fresh match that has no such field.

     | Input | Expected Result |
     | :--- | :--- |
     | `prior_standing_orders: { "turn": "one" }` | Same answer as without the field, `prior_standing_orders_used: false` |

### [🟡 Major] TEST-044: [EARLIER-ROUND MISS] The wrong-argument table leaves two ways into the glue code open
* **Location**: `packages/wasm-bridge/tests/traps.test.js:125-147` (`WRONG_ARGUMENTS`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```js
  { method: "loadMatch", callArguments: [new Uint8Array(4)] },
  { method: "exportTurnBundle", callArguments: ["1"] },
  { method: "exportTurnBundle", callArguments: [1.5] },
  ```
* **Coverage Gap**:
  1. `loadMatch` is tried only with a missing request, never with a save of a wrong type. A wrapper that checks only the second argument passes, against INV-12.
  2. The raw `export_turn_bundle` takes a `u32`. A wrapper that checks only `Number.isInteger` passes both rows, yet the conversion to `u32` turns `2 ** 32 + 1` into 1, so the caller silently gets the bundle of turn 1.
* **Recommended Tests**:
  1. Add these rows to the table.

     | Input | Expected Result |
     | :--- | :--- |
     | `loadMatch("a save", LOAD_REQUEST)` | `INVALID_REQUEST` before the module is called |
     | `exportTurnBundle(-1)` | `INVALID_REQUEST` before the module is called |
     | `exportTurnBundle(2 ** 32 + 1)` | `INVALID_REQUEST` before the module is called |

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-045 | `crates/wasm_bridge/tests/theater_fallback.rs:132-138` | Nothing shows that the applied order changes the theater's plan, so planning on the current view may pass. | Plan natively after the same order and assert a difference from the first-view plan; else choose another order. |
| TEST-046 | `crates/wasm_bridge/tests/`: `hostile_input.rs:159-164` and `empty_slots.rs:115-122`; `email_match.rs:13-16,43-46` and `three_round_game.rs:14-17,28-31`; `won_match.rs:154-158` and `save_file.rs:27-31` | The first-turn export, the `MAX_POWER_TURNS` loop guard and the native save load are each copied once (borderline, says the auditor). | Put `first_turn_bundle()` and `native_session()` in `common/sessions.rs`, and one bounded-round helper in `common/bridge.rs`. |

### Prior-Finding Closure

| Prior ID | Status | Evidence |
| :--- | :--- | :--- |
| TEST-001 | RESOLVED | All three entry points compare with a native result that the prior orders change. |
| TEST-002 | RESOLVED | Start again, load and engine-fault restore are covered. |
| TEST-003 | RESOLVED | `standard_ai_turn.rs:205-217` pins the missing combination. |
| TEST-004 | RESOLVED | Applied actions are compared with the bundle's steps and with the shared host. |
| TEST-005 | HONORED (as modified) | The view refusal is pinned for both planners; no planner-error seam. |
| TEST-006 | RESOLVED | A table of seven figures. |
| TEST-007 | RESOLVED | Rows at the limit and one byte over; the `load_scenario` half stays rejected. |
| TEST-008 | RESOLVED | Both codes are pinned. |
| TEST-009 | RESOLVED | Both bad lines are tested; the exit-code-1 case stays rejected. |
| TEST-010 | RESOLVED | Answers, exit code and a healthy control are checked. |
| TEST-011 | PARTIAL | Live sealed match done; replay contents open (see TEST-011 above). |
| TEST-012 | RESOLVED | `IDEMPOTENCY_CONFLICT` and `INVALID_BOUNDARY` are pinned. |
| TEST-013 | RESOLVED | `instance_life.test.js:172-180`; the overlap case stays rejected. |
| TEST-014 | PARTIAL | Rigor: memory may go unwatched (see TEST-014 above). Fidelity: resolved. |
| TEST-015 | RESOLVED | The word check is gone. |
| TEST-016 | RESOLVED | One test with awaited subtests. |
| TEST-017 | PARTIAL | Test runs the real build command; the design sentence is missing (TEST-039). |
| TEST-018 | RESOLVED | BuildPlan names all four probe rows of §4.3.3. |
| TEST-019 | RESOLVED | BuildPlan makes the whole §4.3.1 table the final gate. |
| TEST-020 | RESOLVED | Each named helper is defined once under `common/`. |
| TEST-021 | RESOLVED | `trapInstance` and `BRITISH_TURN` are defined once. |
| TEST-022 | RESOLVED | Strategic planner added, with a positive control. |
| TEST-023 | PARTIAL | Cases added; design text missing and inverted case weak (TEST-039). |
| TEST-024 | RESOLVED | The Rust tests send `[]`; see TEST-039 on the design text. |
| TEST-025 | RESOLVED | Status and hash are compared around a draft-replay failure. |
| TEST-026 | RESOLVED | Junk file and string URL added. |
| TEST-027 | RESOLVED | Both success shapes are asserted. |
| TEST-028 | RESOLVED | Both loops are bounded. |
| TEST-029 | RESOLVED | Canned code is `ENGINE_FAULT`. |
| TEST-030 | PARTIAL | Flags are in the test; §4.3.1 lacks them (TEST-039). |
| TEST-031 | RESOLVED | The call log is cleared in each subtest. |
| TEST-032 | RESOLVED | One table of 11 rows; the new row has a masked case (TEST-040). |
| TEST-033 | RESOLVED | Staff fixtures moved to `staff_fixtures.js`. |
| TEST-034 | HONORED (REJECTED) | Not reopened. |
| TEST-035 | RESOLVED | Both `describe` comments name the design section and goal. |
| TEST-036 | RESOLVED | The module doc is widened. |
| TEST-037 | RESOLVED | BuildPlan adds both early measurements. |
| TEST-038 | RESOLVED | The browser trial tries `wasmLocation` and a missing address. |

### Pre-Existing (Untouched, Non-Blocking)

Carried forward from iteration 1. These are not counted in any total.

* `[PRE-EXISTING]` `crates/xtask/tests/tactical_executor_codegen.rs`: one file of about 900 lines covers type generation, ABI file sync, the command-line flag matrix and symlink rejection. The cut changed only its type-closure test and imports.
* `[PRE-EXISTING]` `crates/xtask/tests/common/mod.rs:15-88`: abbreviated names (`TempDir`, `pending_dirs`, `current_dir`, `rel_prefix`, `dir_entries`, `rel_path`).
