---
sdd_report_id: CCR-wasm_bridge
sdd_subsystem_id: wasm_bridge
sdd_status: OK
review_dispatch: "batch; peak 4/4; eligible 10; delivery"
sdd_code_verdict: APPROVED
active_agents: ["sdd-egm-code-auditor-authenticity", "sdd-egm-code-auditor-runtime-resilience", "sdd-egm-code-auditor-general", "sdd-egm-code-auditor-security", "sdd-egm-code-auditor-contract-readability"]
dropped_agents: []
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: ["crates/match_protocol/src/session/boundary_save.rs", "crates/match_protocol/src/session/mod.rs", "crates/tactical_executor/src/host.rs", "crates/wasm_bridge/src/bridge_core.rs", "crates/wasm_bridge/src/dto/error.rs", "crates/wasm_bridge/src/dto/mod.rs", "crates/wasm_bridge/src/dto/render.rs", "crates/wasm_bridge/src/dto/replay.rs", "crates/wasm_bridge/src/dto/scenario.rs", "crates/wasm_bridge/src/dto/scenario_reference.rs", "crates/wasm_bridge/src/dto/staff.rs", "crates/wasm_bridge/src/dto/standard_ai.rs", "crates/wasm_bridge/src/exports.rs", "crates/wasm_bridge/src/fallback_plans.rs", "crates/wasm_bridge/src/match_host.rs", "crates/wasm_bridge/src/match_methods.rs", "crates/wasm_bridge/src/reference_data.rs", "crates/wasm_bridge/src/render_data.rs", "crates/wasm_bridge/src/replay_slot.rs", "crates/wasm_bridge/src/request_json.rs", "crates/wasm_bridge/src/save_file.rs", "crates/wasm_bridge/src/scenario_methods.rs", "crates/wasm_bridge/src/scenario_slot.rs", "crates/wasm_bridge/src/turn_bundles.rs", "crates/xtask/src/lib.rs", "crates/xtask/src/wasm_bridge_roots.rs", "packages/wasm-bridge/src/argument_checks.ts", "packages/wasm-bridge/src/bridge_errors.ts", "packages/wasm-bridge/src/envelope_call.ts", "packages/wasm-bridge/src/fallback_planners.ts", "packages/wasm-bridge/src/index_node.ts", "packages/wasm-bridge/src/index_web.ts", "packages/wasm-bridge/src/module_link.ts", "packages/wasm-bridge/src/node_loader.ts", "packages/wasm-bridge/src/nodejs/wasm_bridge_factory.d.ts", "packages/wasm-bridge/src/raw_module.ts", "packages/wasm-bridge/src/raw_results.ts", "packages/wasm-bridge/src/runtime.ts", "packages/wasm-bridge/src/shared_restore.ts", "packages/wasm-bridge/src/transport_module.ts", "packages/wasm-bridge/src/web_loader.ts", "packages/wasm-bridge/trials/node_story.mjs", "packages/wasm-bridge/trials/story/ai_play.js", "packages/wasm-bridge/trials/story/envelope.js", "packages/wasm-bridge/trials/story/faulty_loader.js", "packages/wasm-bridge/trials/story/ground_orders.js", "packages/wasm-bridge/trials/story/long_story.js", "packages/wasm-bridge/trials/story/match_start.js", "packages/wasm-bridge/trials/story/measures.js", "packages/wasm-bridge/trials/story/memory_cycles.js", "packages/wasm-bridge/trials/story/person_turn.js", "packages/wasm-bridge/trials/story/render_reads.js", "packages/wasm-bridge/trials/story/replay_watch.js", "packages/wasm-bridge/trials/story/report.js", "packages/wasm-bridge/trials/story/save_and_load.js", "packages/wasm-bridge/trials/story/short_story.js", "packages/wasm-bridge/trials/story/wrapper_checks.js"]
iteration: 3
---

# Code Critic Report: `wasm_bridge`, Iteration 3 (final sweep, full reads)

## 1. Executive Summary

**Verdict: APPROVED.** There are 0 Blockers, 4 Majors and 6 Nits. No reviewer dropped out.

* **Scope.** The 57 production files that had no clean full audit, each to be read whole. No production or test diff was supplied.
* **The Majors.** Two are missing tests for documented refusals (CODE-034, CODE-035). Two are doc comments on the public surface that are missing or only repeat the name (CODE-036, CODE-037). No reviewer demonstrated wrong behaviour in the code. `general` and `security` reported no finding on either shard.
* **Prior findings.** All 33 IDs of Iterations 1 and 2 are accounted for: 29 are resolved and 4 rejected or deferred findings are honored. The five that were open after Iteration 2 (CODE-013, 030, 031, 032, 033) are closed on current-code evidence.
* **Round split.** None of the 10 active findings comes from the repair of a prior finding, and all are reported for the first time. No reviewer tagged one `[EARLIER-ROUND MISS]`, and none of the four Majors is a correctness, security or resilience defect.
* **Pruned lenses.** `agentic_security` and `prompt_governance` were not dispatched: `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` (`design.md:919` declares `Eval Scope: None` and no target is a prompt or skill blueprint).
* **Dispatch.** 10 tasks (5 lenses, 2 shards), 4 in flight at most, results delivered in groups. `authenticity`, `general` and `security` were requested on `opus` at `medium` effort, as the caller's `HeavyRoute` asks; the host reported no rejection or substitution. No retries.
* **Compaction.** All 10 tasks reported `compacted: false`. `CompactedAgents`: none. `UnknownCompactionAgents`: none.
* **Clean full audit.** `CleanFullAuditedFiles` holds all 57 files.

**Limits of this audit.**

* Every reviewer read code only. Nothing was built, run or tested.
* Neither `authenticity` shard read every listed test file in full, and without a test diff neither makes a claim about test tampering.
* `general` on shard 1 lists what it checked in each file but states a full read only for `session/mod.rs`. The other four lenses state a full read of all 20 files of that shard.
* On shard 2, `security` and `contract_readability` state 35 and 36 files read. Both checklists name all 37.

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| CODE-034 | 🟡 Major | authenticity | `scenario_slot.rs` | No test makes the scenario builder refuse a pack. |
| CODE-035 | 🟡 Major | authenticity | `replay_slot.rs` | No test covers a refused finished save when opening replays. |
| CODE-036 | 🟡 Major | contract_readability | `index_node.ts`, `index_web.ts`, `runtime.ts` | The three exported entry functions have no doc comments. |
| CODE-037 | 🟡 Major | contract_readability | `dto/*.rs` | Thirteen wire types have doc comments that only repeat names. |
| CODE-038 | 🟢 Nit | authenticity | `raw_results.ts` | The wrapper's `INTERNAL_ERROR` paths have no test. |
| CODE-039 | 🟢 Nit | authenticity | `turn_bundles.rs` | An unreachable recovery step is not listed as untested. |
| CODE-040 | 🟢 Nit | authenticity | `save_file.rs` | Redundant size check; one `SAVE_TOO_LARGE` case is untested. |
| CODE-041 | 🟢 Nit | runtime_resilience | `trials/story/ai_play.js` | One AI turn loop in the trial has no cap. |
| CODE-042 | 🟢 Nit | contract_readability | `session/boundary_save.rs`, `session/mod.rs` | The save-container input is built twice. |
| CODE-043 | 🟢 Nit | contract_readability | `reference_data.rs` | Reference data copies the hex decoding of `sim_core`. |

### [🟡 Major] CODE-034: A pack that the scenario builder refuses is never tested
* **Location**: `crates/wasm_bridge/src/scenario_slot.rs:53-54` (`ScenarioSlot::from_loaded`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  let static_scenario = StaticScenario::from_bundle(loaded.bundle)
      .map_err(|_| BridgeError::new(BridgeErrorCode::ScenarioLoadFailed))?;
  ```
* **What's Wrong**:
  1. Design §2.7.2 names the scenario builder as one of three sources of `SCENARIO_LOAD_FAILED`. The tests cover the other two: a loader refusal (`tests/scenario_slot.rs:113`) and the safe-range check (`tests/scenario_slot.rs:178`).
  2. No `wasm_bridge` test makes the builder fail, and the hand-off notes do not list it among the paths checked by reading only.
  3. The branch looks reachable with a public input. A ground unit named `dyn_u_18446744073709551615` passes `validate_canonical_bundle` and then fails in the builder with `IntegerOverflow`, as `crates/turn_engine/tests/init_and_conformance.rs:668` shows. The reviewer did not run it through the zip loader.
* **How to Fix**: Add a test in `crates/wasm_bridge/tests/scenario_slot.rs`. No production change is needed.
* **Tests to Add**: Rename one ground unit of `sandbox_bundle()` to that identifier and assert that `load_from_zip_bytes` accepts the archive. Then assert that `load_scenario` on a bridge with an open match gives `SCENARIO_LOAD_FAILED` with `scenario_error: null`, and that scenario and match stay unchanged. The same archive could be one more row in `refused_init_match_changes_nothing`.

### [🟡 Major] CODE-035: A finished save that `match_protocol` refuses is untested when opening a replay
* **Location**: `crates/wasm_bridge/src/replay_slot.rs:86-88` (`open_replay_from_save`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  let replay_session =
      ReplaySession::from_save_bytes(static_scenario, container, REPLAY_CACHE_BYTES)
          .map_err(|error| BridgeError::match_protocol(&error))?;
  ```
* **What's Wrong**:
  1. The method documents `MATCH_PROTOCOL_ERROR` when `match_protocol` refuses the container.
  2. Every refusal test of this method stops earlier: no scenario, file size, file format, damaged header, or a header without a victor. No test passes a save whose header names a victor and whose container is then refused.
  3. The ordinary case is a finished save of another scenario. `loadMatch` has that test (`tests/save_loading.rs:304`, `SCENARIO_MISMATCH`); this method does not. So neither the passed-on code nor the survival of the open replay is checked.
* **How to Fix**: Add a test in `crates/wasm_bridge/tests/replay_slot.rs`. No production change is needed.
* **Tests to Add**: Save the finished match on `tiny_two_power_bundle(2)` and open it in a bridge that holds another scenario and an open replay. Assert `MATCH_PROTOCOL_ERROR` with `SCENARIO_MISMATCH`, and an unchanged `getReplayStatus()`.

### [🟡 Major] CODE-036: The public entry functions carry no doc comment
* **Location**: `packages/wasm-bridge/src/index_node.ts:9-10`, `packages/wasm-bridge/src/index_web.ts:9-10`, `packages/wasm-bridge/src/runtime.ts:21-24` (`initWasm`, `createTransportModule`, `createSharedRestore`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  export const { initWasm, createTransportModule, createSharedRestore } =
    createBridgeRuntime(loadNodeRawModule);
  ```
  ```ts
     * Creates the function that loads the client's kept save once for each dead instance
     * (design §2.9.4). `restoreMatch` loads the save into the instance it is given.
  ```
* **What's Wrong**:
  1. The three functions a consumer imports are exported by destructuring, with no doc comment.
  2. The only text is on the members of `BridgeRuntime`, which the package entry does not export. The existing build output (`packages/wasm-bridge/dist/index_node.d.ts:4`) declares all three with no comment.
  3. The member text for `createSharedRestore` does not say what the returned function resolves to, nor that a failed restore rejects for its callers and that the next call runs again. That is stated only on the internal function (`shared_restore.ts:11-14`). The client needs it to write its recovery after a trap.
* **How to Fix**:
  1. Export the three names one at a time, each with its doc comment, so that the comment reaches the declaration files. The members are closures and do not use `this`, so plain assignment from the runtime object is safe.
  2. For `createSharedRestore`, state the result, the shared-restore rule and the failure behaviour.
  3. Check the emitted `.d.ts` of both entries.

### [🟡 Major] CODE-037: Doc comments of 13 public wire types only repeat the type name and a design section
* **Location** (under `crates/wasm_bridge/src/dto/`):
  * `standard_ai.rs:131,165,205,222,240,259` (`StandardAiTurnRequestDto`, `StandardAiTurnDto`, `StrategicFallbackRequestDto`, `StrategicFallbackDto`, `TheaterFallbackRequestDto`, `TheaterFallbackDto`)
  * `replay.rs:7,23` (`ReplayMoveDto`, `ReplayStatusDto`)
  * `staff.rs:134,145` (`StaffRecordsRequestDto`, `StaffRecordsDto`)
  * `render.rs:48` (`RenderDataRequestDto`)
  * `scenario.rs:97` (`ScenarioSummaryDto`)
  * `scenario_reference.rs:255` (`ScenarioReferenceDto`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  /// `StandardAiTurnDto` of design §2.5.1.
  #[derive(Debug, Clone, PartialEq, Eq, Serialize)]
  ```
* **What's Wrong**:
  1. The rules say that a doc comment that only repeats the name is not enough. These do not say what the message is, which method takes or returns it, or when.
  2. The text is copied into the published types: the comment of `StandardAiTurnDto` appears in `packages/protocol-types/generated/ts`, `generated/schemas` and `dist`. A consumer there has no design document behind the section number. The fields are documented, so the gap is the type-level sentence only.
  3. For triage: no earlier round raised this, and with no diff the reviewer could not tell whether these lines changed. If the rule that skips new doc comment findings on untouched lines applies to this sweep, this finding falls under it.
* **How to Fix**:
  1. Keep the design reference and add one sentence per type saying what it carries and which method takes or returns it. For example, `TheaterFallbackDto` is the reply of `plan_theater_fallback`, with one theater's plan or the planner's error.
  2. Regenerate `protocol-types`.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| CODE-038 | `packages/wasm-bridge/src/raw_results.ts:15-26,35-37,57-59` (`parseModuleJson`, `missingResult`, `textOf`, `bytesOf`) | No test covers module text that is not JSON, a missing text or missing bytes (`INTERNAL_ERROR`), and the hand-off list does not name them. The Rust exports always fill the field or an error, so the reviewer found no way for the real module to reach them. | Add one table test in `typed_methods.test.js` with `boundary.onCall = () => rawOutcome(...)`: `{ text: "no JSON" }` and `{}` for `getMatchStatus`, `{}` for `saveMatch`. Or add the paths to the hand-off list. |
| CODE-039 | `crates/wasm_bridge/src/turn_bundles.rs:60` (`import_turn_bundle`) | `MatchSession::import_turn_bundle` replays on a separate engine and leaves the session unchanged on failure, so the recovery step never acts. The hand-off list of three paths checked by reading only does not name it. | Return `refused(error)` directly, or keep the guard and add it to that list. |
| CODE-040 | `crates/wasm_bridge/src/save_file.rs:112-114` (`join_save_file`) | The caller checks the whole file again (`save_methods.rs:59`), and the `u32` conversion cannot fail after the 16 MiB check. The only oversize test (`tests/save_file.rs:188`) saves at a clean boundary, so `SAVE_TOO_LARGE` with an open-turn draft (design §2.6.2) is not asserted. | Drop the first check. In `match_that_is_too_large_to_save_is_refused_and_unchanged`, repeat the assertion after `begin_stage2`. |
| CODE-041 | `packages/wasm-bridge/trials/story/ai_play.js:16-19` (`playOneRound`) | The loop has no cap and relies on each call closing the turn, naming a victor or throwing. A regression that returned a status without advancing would hang the trial. `playToTheEnd` in the same file has `MOST_POWER_TURNS`. | Cap the power turns per round and throw when the cap is reached. |
| CODE-042 | `crates/match_protocol/src/session/boundary_save.rs:48-61` (`last_clean_turn_save_bytes`), `session/mod.rs:237-250` (`to_save_bytes`) | Nine of the twelve container fields are filled the same way in both methods, so a new field must be edited twice. | Add one private method on `MatchSession` that takes the three differing values (`latest_state_hash`, `victor`, `staff_dispatches`) and encodes. |
| CODE-043 | `crates/wasm_bridge/src/reference_data.rs:203-217` (`cities`) | It copies the hex identifier decoding of `StaticScenario::hex_coord` and does not check that the identifier is on the map. Only the bundle exists at that point. | In `from_loaded`, build the static scenario first and use `city_names()` and `hex_coord` (the bundle then needs cloning, or the city list filling in afterwards). Keeping the code, with a comment that names `hex_coord` as the source of the rule, is also defensible. |

### Prior-Finding Closure

| Prior ID | Disposition | Status | Evidence |
| :--- | :--- | :--- | :--- |
| CODE-001 | ACCEPTED (MODIFIED) | RESOLVED | Closed in Iteration 2 (`static_server.mjs:31-41`). |
| CODE-002 | ACCEPTED | RESOLVED | Closed in Iteration 2 (`build.mjs:37-49`). |
| CODE-003 | ACCEPTED | RESOLVED | Closed in Iteration 2 (`tool_versions.mjs:37-43`). |
| CODE-004 | ACCEPTED | RESOLVED | Closed in Iteration 2; test present at `typed_methods.test.js:153-157`. |
| CODE-005 | ACCEPTED | RESOLVED | Closed in Iteration 2; test present at `save_loading.rs:83-92`. |
| CODE-006 | ACCEPTED (MODIFIED) | RESOLVED | Closed in Iteration 2 (`standard_ai_turn.rs:66-70`). |
| CODE-007 | ACCEPTED | RESOLVED | Closed in Iteration 2 (`trial_page.js:16-23,52-56`). |
| CODE-008 | ACCEPTED | RESOLVED | Closed in Iteration 2; test present at `match_host_program.rs:134-140`. |
| CODE-009 | ACCEPTED (MODIFIED) | RESOLVED | `fallback_planner_failures.rs:71-117` covers the three agreed cases. |
| CODE-010 | DEFERRED | HONORED | Not reopened; `bridge_core.rs` read whole, reason unchanged. |
| CODE-011 | ACCEPTED (MODIFIED) | RESOLVED | Closed in Iteration 2 (`build_helpers.test.js:27-94`). |
| CODE-012 | ACCEPTED | RESOLVED | `host.rs:9-10` exports both functions; both host programs use them. |
| CODE-013 | ACCEPTED | RESOLVED | `bridge_types.ts:48-51` matches `transport_module.ts:32-40` and `module_link.ts:55-62,106-109`. |
| CODE-014 | ACCEPTED | RESOLVED | Closed in Iteration 2 (`fallback_policy.ts:92-97,125-130,146-151`). |
| CODE-015 | ACCEPTED | RESOLVED | Closed in Iteration 2 (`static_server.mjs:48-56`). |
| CODE-016 | ACCEPTED | RESOLVED | Closed in Iteration 2 (`tool_versions.mjs:52-55`). |
| CODE-017 | ACCEPTED | RESOLVED | Closed in Iteration 2 (`stdio.rs:118-123`). |
| CODE-018 | ACCEPTED (MODIFIED) | RESOLVED | Closed in Iteration 2 (`scratch_copy.mjs:41-43`). |
| CODE-019 | ACCEPTED | RESOLVED | Closed in Iteration 2 (`scratch_copy.mjs:45`). |
| CODE-020 | ACCEPTED | RESOLVED | Closed in Iteration 2 (`trial_run.js:15,22-23,30`). |
| CODE-021 | ACCEPTED (MODIFIED) | RESOLVED | No deadline in `web_loader.ts`, as agreed; `instance_keeper.ts:46-48` and `handoff_notes.md:129-132` leave it to the client. |
| CODE-022 | DEFERRED | HONORED | Not reopened. |
| CODE-023 | ACCEPTED | RESOLVED | Closed in Iteration 2; test present at `hostile_input.rs:173-186`. |
| CODE-024 | ACCEPTED (MODIFIED) | RESOLVED | Closed in Iteration 2 (`staff_records.rs:150`, `match_slot.rs:153-155`). |
| CODE-025 | ACCEPTED | RESOLVED | Closed in Iteration 2 (`staff_records.rs:41-42`). |
| CODE-026 | REJECTED | HONORED | Not reopened; `dto/standard_ai.rs` read whole, reason unchanged. |
| CODE-027 | ACCEPTED | RESOLVED | Closed in Iteration 2 (`match_slot.rs:79-95`, `step_effects.rs:7-29`). |
| CODE-028 | ACCEPTED | RESOLVED | Closed in Iteration 2 (`bridge_error.rs:79-81`). |
| CODE-029 | DEFERRED | HONORED | Not reopened. |
| CODE-030 | ACCEPTED | RESOLVED | `match_host_program.rs:143-178` closes both streams and requires codes 1 and 2; `open_hex_match_host.rs:26-28` ignores a failed write. |
| CODE-031 | ACCEPTED (MODIFIED) | RESOLVED | `handoff_notes.md:231-232` lists the two build time limits; matches `build.mjs:40-45` and `tool_versions.mjs:39-43`. |
| CODE-032 | ACCEPTED | RESOLVED | `staff_records.rs:89-91`, `bridge_types.ts:234-236`, `design.md:278`. |
| CODE-033 | ACCEPTED | RESOLVED | `bridge_types.ts:174-176` matches `save_methods.rs:107-111`. |

### Pre-Existing (Untouched, Non-Blocking)

Not counted in the totals or the verdict.

* `[PRE-EXISTING]` `crates/xtask/src/lib.rs:591-731` (`generate_in_memory`): about 140 lines, longer than one screen. Most of it is older root registrations; this cut added only the call at line 698. (`contract_readability`)
* `[PRE-EXISTING]` `crates/tactical_executor/src/bin/open_hex_stdio_host.rs:34,42,51` (`main`): carried from Iteration 2, where `eprintln!` was reported to panic when standard error cannot be written. The file was not a target of this sweep and was not re-examined for this.

## 3. Recommended Action Plan

1. **Add the two tests** (CODE-034, CODE-035). The input proposed for CODE-034 has not been run through the zip loader, so the first assertion of that test confirms it.
2. **Write the doc comments** (CODE-036, CODE-037). Check the emitted `.d.ts` files and regenerate `protocol-types`.
3. **Settle the small coverage gaps** (CODE-038, CODE-039, CODE-040) with tests or hand-off notes.
4. **Optional cleanups** (CODE-041, CODE-042, CODE-043). CODE-043 reorders `ScenarioSlot::from_loaded`, which is also the subject of CODE-034.
