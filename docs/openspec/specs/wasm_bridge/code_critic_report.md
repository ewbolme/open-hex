---
sdd_report_id: CCR-wasm_bridge
sdd_subsystem_id: wasm_bridge
sdd_status: OK
review_dispatch: "batch; peak 4/4; eligible 5; delivery"
sdd_code_verdict: APPROVED
active_agents: ["sdd-egm-code-auditor-authenticity", "sdd-egm-code-auditor-runtime-resilience", "sdd-egm-code-auditor-general", "sdd-egm-code-auditor-security", "sdd-egm-code-auditor-contract-readability"]
dropped_agents: []
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: ["crates/match_protocol/src/lib.rs", "crates/match_protocol/src/scanner.rs", "crates/tactical_executor/src/bin/open_hex_stdio_host.rs", "crates/tactical_executor/src/host/program_arguments.rs", "crates/tactical_executor/src/lib.rs", "crates/wasm_bridge/src/bin/open_hex_match_host.rs", "crates/wasm_bridge/src/bridge_error.rs", "crates/wasm_bridge/src/dto/live_match.rs", "crates/wasm_bridge/src/envelope.rs", "crates/wasm_bridge/src/fallback_planners.rs", "crates/wasm_bridge/src/lib.rs", "crates/wasm_bridge/src/match_slot.rs", "crates/wasm_bridge/src/save_methods.rs", "crates/wasm_bridge/src/staff_records.rs", "crates/wasm_bridge/src/standard_ai_turn.rs", "crates/wasm_bridge/src/step_effects.rs", "packages/wasm-bridge/scripts/build.mjs", "packages/wasm-bridge/scripts/tool_versions.mjs", "packages/wasm-bridge/src/bridge_types.ts", "packages/wasm-bridge/src/fallback_policy.ts", "packages/wasm-bridge/src/instance.ts", "packages/wasm-bridge/src/instance_keeper.ts", "packages/wasm-bridge/trials/browser/scratch_copy.mjs", "packages/wasm-bridge/trials/browser/static_server.mjs", "packages/wasm-bridge/trials/browser/trial_page.js"]
iteration: 2
---

# Code Critic Report: `wasm_bridge`, Iteration 2

## 1. Executive Summary

**Verdict: APPROVED.** There are 0 Blockers, 1 Major and 4 Nits. No reviewer dropped out.

* **Prior findings.** Of the 29 findings of Iteration 1, 24 are resolved, 1 is partly resolved (CODE-013) and 4 rejected or deferred findings are honored. All three prior Blockers are resolved.
* **The open Major.** One new sentence in the public TypeScript types names the wrong error for a replaced instance. The runtime behaves as designed.
* **Round split.** All 5 active findings come from the repair delta: 1 incomplete repair and 4 Nits on repaired code or its comments. There are 0 `[EARLIER-ROUND MISS]` findings.
* **Amended requirements.** The reviewers found that the code matches the amended texts for INV-6 and INV-11.
* **Test integrity.** `authenticity` read the whole test diff. Every change is an addition; no assertion or bound was weakened or skipped.
* **Pruned lenses.** `agentic_security` and `prompt_governance` were not dispatched: `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` (the design declares `Eval Scope: None` and no target is a prompt or skill blueprint).
* **Dispatch.** 5 tasks (5 lenses, 1 shard), 4 in flight at most, results delivered in batches. `authenticity`, `general` and `security` were launched on `opus` at `medium` effort, as the caller's `HeavyRoute` asks.
* **Compaction.** `CompactedAgents`: none. `UnknownCompactionAgents`: none.
* **Clean full audit.** `CleanFullAuditedFiles` holds 25 of the 26 `full` files. `crates/tactical_executor/src/host.rs` is left off because `contract_readability` reported that it read only the repair hunk. The 3 `delta` files are not listed.

**Limits of this audit.**

* Every reviewer read code only. Nothing was built, run or tested, so "resolved" means that the code and the test assertions were read.
* `authenticity`, `general` and `runtime_resilience` report a full read of `host.rs`.

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| CODE-013 | 🟡 Major | general / contract_readability | `src/bridge_types.ts` | Handle comment names the wrong error for a replaced instance. |
| CODE-030 | 🟢 Nit | authenticity | `bin/open_hex_match_host.rs` | No test covers an unwritable standard error. |
| CODE-031 | 🟢 Nit | authenticity | `scripts/tool_versions.mjs`, `scripts/build.mjs` | The two new timeout branches have no test. |
| CODE-032 | 🟢 Nit | contract_readability | `staff_records.rs` | `getStaffRecords` docs omit an error that is now passed on. |
| CODE-033 | 🟢 Nit | contract_readability | `src/bridge_types.ts` | `loadMatch` comment omits one refusal. |

### [🟡 Major] CODE-013: The `TransportHandle` comment names the wrong error for a replaced instance
* **Location**: `packages/wasm-bridge/src/bridge_types.ts:48-50` (`TransportHandle`)
* **Contributing Lenses**: `general / contract_readability`
* **Verbatim Evidence**:
  ```ts
   * `abiVersion` and `handleRequest` throw an `InstanceDeadError` when the instance is dead, and a
   * `WasmBridgeError` with `INSTANCE_FREED` when this handle was freed or the instance was freed
   * or replaced.
  ```
* **What's Wrong**:
  1. CODE-013 asked for errors and side effects to be documented. They are now, but this sentence is wrong for a replaced instance, so the repair is partial.
  2. Take a handle with `createTransportModule().initWasm()`, call `initWasm({ forceFreshInstance: true })`, then call `handleRequest` on the old handle. `general` reports that it throws `InstanceDeadError` with `INSTANCE_DEAD` (`transport_module.ts:36-38`, expected by `transport_module.test.js:84-99`).
  3. Design §2.7.2 says the same: a handle throws `InstanceDeadError` once its instance is dead or replaced, also when it was replaced while live.
  4. A client that follows the comment would miss the signal that starts recovery. The runtime is correct.
  5. The other four reviewers marked CODE-013 resolved and did not raise this sentence.
* **How to Fix**: Change only the comment. Say that both calls throw `InstanceDeadError` once the instance is dead or replaced. Say that they throw `WasmBridgeError` with `INSTANCE_FREED` when the handle itself was freed, or while the instance is freed and not yet replaced.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| CODE-030 | `crates/wasm_bridge/src/bin/open_hex_match_host.rs:24-28` (`report`); test `crates/wasm_bridge/tests/match_host_program.rs:119-140` | The new test closes only standard output, so a return to `eprintln!` would pass it. | Add a case that also drops standard error and expects code 1; for the usage branch expect code 2. |
| CODE-031 | `packages/wasm-bridge/scripts/tool_versions.mjs:41-43` (`installedWasmBindgenVersion`), `scripts/build.mjs:42-45` (`runTool`) | Neither `ETIMEDOUT` branch is exercised; both read as correct. | Accept, or list them with the untested paths in the hand-off notes. |
| CODE-032 | `crates/wasm_bridge/src/staff_records.rs:87-92` (`get_staff_records`), `packages/wasm-bridge/src/bridge_types.ts:229-233` | The public docs leave out `MATCH_PROTOCOL_ERROR` from a memory-bank read, and so does the design row; no reachable path was found. | Add the error to the Rust `# Errors` section and the TypeScript comment. |
| CODE-033 | `packages/wasm-bridge/src/bridge_types.ts:170-178` (`loadMatch`) | It omits that a default-form match identifier inside a save is refused unless every playable side is local (`save_methods.rs:107-111`). | State that condition, as the Rust doc at `save_methods.rs:93-95` does. |

### Prior-Finding Closure

| Prior ID | Disposition | Status | Evidence |
| :--- | :--- | :--- | :--- |
| CODE-001 | ACCEPTED (MODIFIED) | RESOLVED | `static_server.mjs:31-41` reads the path inside the `try`; a bad path gets 404. |
| CODE-002 | ACCEPTED | RESOLVED | `build.mjs:37-49` limits each tool and reports its error. |
| CODE-003 | ACCEPTED | RESOLVED | `tool_versions.mjs:37-43` has a 30 s limit with its own error. |
| CODE-004 | ACCEPTED | RESOLVED | `bridge_types.ts:93`, `instance.ts:104`; test `typed_methods.test.js:154-157`. |
| CODE-005 | ACCEPTED | RESOLVED | `dto/live_match.rs:83-93`; test `save_loading.rs:85-92`. |
| CODE-006 | ACCEPTED (MODIFIED) | RESOLVED | `standard_ai_turn.rs:66-70` returns `MATCH_ENDED` and leaves the match open. |
| CODE-007 | ACCEPTED | RESOLVED | `trial_page.js:16-23,52-56` gives `FAILED` for worker and page errors. |
| CODE-008 | ACCEPTED | RESOLVED | `open_hex_match_host.rs:26-28`; test `match_host_program.rs:136-140`; see CODE-030. |
| CODE-009 | ACCEPTED (MODIFIED) | RESOLVED | `unit_tests/fallback_planner_failures.rs:71-117` covers the three agreed cases, as three tests. |
| CODE-010 | DEFERRED | HONORED | Gap recorded at `handoff_notes.md:226-231`. |
| CODE-011 | ACCEPTED (MODIFIED) | RESOLVED | `build_helpers.test.js:27-94` covers the glue guards and the lock file case. |
| CODE-012 | ACCEPTED | RESOLVED | `host/program_arguments.rs:9-38` serves both entry points. |
| CODE-013 | ACCEPTED | PARTIAL | `bridge_types.ts:44-235` names errors; lines 48-50 are wrong. |
| CODE-014 | ACCEPTED | RESOLVED | `fallback_policy.ts:92-97,125-130,146-151`. |
| CODE-015 | ACCEPTED | RESOLVED | `static_server.mjs:48-56`, caller `serve.mjs:19`. |
| CODE-016 | ACCEPTED | RESOLVED | `tool_versions.mjs:52-55`. |
| CODE-017 | ACCEPTED | RESOLVED | `stdio.rs:118-123`, used at lines 131, 135 and 162. |
| CODE-018 | ACCEPTED (MODIFIED) | RESOLVED | `scratch_copy.mjs:41-43` refuses a non-empty directory. |
| CODE-019 | ACCEPTED | RESOLVED | `scratch_copy.mjs:45` (`filesDirectory`). |
| CODE-020 | ACCEPTED | RESOLVED | `trial_run.js:15,22-23,30` (`FILES_ADDRESS`). |
| CODE-021 | ACCEPTED (MODIFIED) | RESOLVED | `instance_keeper.ts:46-48` documents the client's deadline. |
| CODE-022 | DEFERRED | HONORED | Hand-off note at `handoff_notes.md:133-136`. |
| CODE-023 | ACCEPTED | RESOLVED | `staff_records.rs:72-76`; test `hostile_input.rs:175-186`. |
| CODE-024 | ACCEPTED (MODIFIED) | RESOLVED | `staff_records.rs:150` passes the error on; `match_slot.rs:153-155` documents `null`. |
| CODE-025 | ACCEPTED | RESOLVED | `staff_records.rs:41-42` scans before the cut; test `tests/staff_records.rs:239-256`. |
| CODE-026 | REJECTED | HONORED | The diff does not invalidate the rationale. |
| CODE-027 | ACCEPTED | RESOLVED | `match_slot.rs:79-95`, `staff_records.rs:181-188`, `step_effects.rs:7-29`. |
| CODE-028 | ACCEPTED | RESOLVED | `bridge_error.rs:79-81`, caller `fallback_planners.rs:118`. |
| CODE-029 | DEFERRED | HONORED | The diff does not invalidate the rationale. |

### Pre-Existing (Untouched, Non-Blocking)

Not counted in the totals or the verdict.

* `[PRE-EXISTING]` `crates/tactical_executor/src/bin/open_hex_stdio_host.rs:34,42,51` (`main`): `eprintln!` panics when standard error cannot be written, which CODE-008 fixed in the match host only. (`authenticity`, `runtime_resilience`)
* `[PRE-EXISTING]` `crates/xtask/src/lib.rs:591-731` (`generate_in_memory`): far longer than one screen. Carried from Iteration 1 and not re-examined. (`contract_readability`)

## 3. Recommended Action Plan

1. **Correct the handle comment** (CODE-013).
2. **Complete the two method docs** in the same edit (CODE-032, CODE-033).
3. **Settle the test gaps.** Add the tests of CODE-030, and add them or a hand-off note for CODE-031.
4. **Optional.** Apply the stderr fix to the older host as well (pre-existing).
