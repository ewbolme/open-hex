---
sdd_report_id: CCR-llm_orchestrator
sdd_subsystem_id: llm_orchestrator
sdd_status: OK
sdd_code_verdict: APPROVED
active_agents:
  - sdd_egm_code_auditor_authenticity
  - sdd_egm_code_auditor_security
  - sdd_egm_code_auditor_runtime_resilience
  - sdd_egm_code_auditor_general
  - sdd_egm_code_auditor_agentic_security
  - sdd_egm_code_auditor_prompt_governance
  - sdd_egm_code_auditor_contract_readability
dropped_agents: []
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - packages/llm-orchestrator/src/browser/stage3_operational.ts
  - packages/llm-orchestrator/src/node/cli_session.ts
  - packages/llm-orchestrator/src/node/cli_session_validation.ts
  - packages/llm-orchestrator/src/node/node_utils.ts
iteration: 3
---

# Code Critic Swarm Report — `llm_orchestrator` (Iteration 3 — Repair Re-Audit)

## 1. Executive Summary

The 7-lens Code Critic Swarm re-audited all **21 modified/new target production files** (`new_in_cut`: 17 `delta` + 4 `full` — `stage3_operational.ts`, `cli_session.ts`, newly split `cli_session_validation.ts`, and `node_utils.ts`) of `@open-hex/llm-orchestrator`, plus `TestDiff` across **9 modified test files** (1,220 lines) and all 20 test files reviewed by `authenticity`. All **7 unsharded critic tasks** completed cleanly with zero dropouts and explicit `compacted: false` reporting (`CompactedAgents: []`, `UnknownCompactionAgents: []`).

* **Verdict**: `APPROVED` (**0 `🔴 Blocker`**, **0 `🟡 Major`**, **3 `🟢 Nit`**; 3 active findings total).
* **Prior-Finding Closure (Iteration 2)**: All **31/31** accepted Iteration 2 findings (`CODE-001`–`CODE-031`, including all 15 `🟡 Major` items and 16 `🟢 Nit` items) are verified **`RESOLVED`** with concrete line-level code, caller, and test evidence.
* **Active Finding Breakdown**:
  * **In-delta / repair `🟢 Nit`**: **1** (`CODE-003`).
  * **`[EARLIER-ROUND MISS]` `🟢 Nit`**: **2** (`CODE-001`, `CODE-002`).
  * **`[PRE-EXISTING]` (untouched legacy)**: **0** (all 21 target files are `new_in_cut`).
* **Clean Full-Audit Rollup**:
  * `CleanFullAuditedFiles` (**4/21** audited in `full` mode this round): `packages/llm-orchestrator/src/browser/stage3_operational.ts`, `packages/llm-orchestrator/src/node/cli_session.ts`, `packages/llm-orchestrator/src/node/cli_session_validation.ts`, and `packages/llm-orchestrator/src/node/node_utils.ts`.
  * The remaining 17 `delta` files were cleanly delta-audited with zero compacted or dropped critics and retain their prior clean marks.
* **Authenticity, Test Integrity & AI API Currency**: `TestDiff` across all 9 modified test files is strictly additive with paired positive-neighbor checks, zero deleted/weakened assertions, zero skipped tests, and zero mock traps. `prompt_governance` externally re-confirmed currency for Anthropic Messages API (`anthropic-version: "2026-10-21"`, `output_config.format`, `cache_control`, `schema_enforcement_failed`), OpenAI Chat Completions (`max_completion_tokens`, `response_format`), and Google Gemini (`responseMimeType`, `responseJsonSchema`).
* **Scope Note on `agentic_security` and `prompt_governance`**: Although `design.md` §4.3.2 declares `Eval Scope: None` and there are no markdown prompt/skill blueprint files, both lenses were executed (matching Iterations 1 and 2) because `provider_http.ts`, `seat_executor.ts`, `stage3_operational.ts`, and `launcher_proxy.ts` implement direct LLM HTTP integrations and untrusted LLM output handling.

| Lens | Status | Raw Findings (`B / M / N`) | Compacted |
| :--- | :--- | :---: | :---: |
| `authenticity` | `PASS` | `0 / 0 / 0` | `false` |
| `security` | `PASS` | `0 / 0 / 0` | `false` |
| `runtime_resilience` | Completed | `0 / 0 / 1` | `false` |
| `general` | `PASS` | `0 / 0 / 0` | `false` |
| `agentic_security` | `PASS` | `0 / 0 / 0` | `false` |
| `prompt_governance` | `PASS` | `0 / 0 / 0` | `false` |
| `contract_readability` | Completed | `0 / 0 / 2` | `false` |

---

## 2. Findings Matrix

### Prior-Finding Closure

Every Iteration 2 finding (`CODE-001`–`CODE-031`, all `ACCEPTED`) is verified against Iteration 3 code, diffs, unchanged callers, and tests:

| Prior ID | Disposition | Status | Evidence |
| :--- | :--- | :---: | :--- |
| CODE-001 | ACCEPTED | `RESOLVED` | `src/browser/security.ts:455-493` trims colliding auth headers in `extractHeaderCredentialsIntoApiKeys` and trims `apiKeys` (plus scheme-token extraction on trimmed keys) in `collectAllSecretNeedles`; `tests/transport_security.test.js:278-349`. |
| CODE-002 | ACCEPTED | `RESOLVED` | `src/browser/coordinator.ts:411-427` guards both `executeStrategicPhase` and `executeOperationalPhase` with `if (!state.midTurnVictory)`; `tests/coordinator_turn_lifecycle.test.js:864-919`. |
| CODE-003 | ACCEPTED | `RESOLVED` | `src/browser/runtime_state.ts:209-212` returns early in `ProviderCircuitBreaker.recordHttpReachable` when `this.status === "OPEN" && !wasProbe`; `tests/coordinator_resilience_and_budgets.test.js:1012-1118`. |
| CODE-004 | ACCEPTED | `RESOLVED` | `src/browser/wasm_transport.ts:326-345,374-377` checks `state.shutdownRequested` right after `initializeVerifiedWasmInstance` and frees `freshInstance` via `settleRecoveryForShutdown` without calling `restoreSession`; `tests/wasm_engine_transport.test.js:619-699`. |
| CODE-005 | ACCEPTED | `RESOLVED` | `src/browser/provider_http.ts:697-726` validates non-empty string `error.code`, formats `error.message` via `formatUntrustedPrimitiveSafely` before `scrubSecrets`, and checks finite numeric `retryAfterMs`; `tests/provider_adapters.test.js:713-765`. |
| CODE-006 | ACCEPTED | `RESOLVED` | `src/node/cli_runtime.ts:57-59` normalizes all paths unconditionally via `path.resolve(cwd, rawPath)` across all 15 callers; `tests/cli_run_and_replay.test.js:686-739`. |
| CODE-007 | ACCEPTED | `RESOLVED` | `src/node/stdio_transport.ts:736-739` formats untrusted `abi_version` via `formatUntrustedPrimitiveSafely`; `tests/stdio_engine_transport.test.js:590-626`. |
| CODE-008 | ACCEPTED | `RESOLVED` | `src/node/stdio_transport.ts:461-497` attaches `error` listeners to `child.stdout`, `child.stderr`, and `child.stdin` routing non-shutdown errors through `handlePipeError` to `poisonAndKillTransport`. |
| CODE-009 | ACCEPTED | `RESOLVED` | `src/node/stdio_transport.ts:238,500-501,515` calls idempotent `state.unregisterProcessListeners()` in `poisonAndKillTransport`, `child.on("error")`, and `child.once("exit")`; `tests/stdio_engine_transport.test.js:629-673`. |
| CODE-010 | ACCEPTED | `RESOLVED` | `src/node/fs_storage.ts:225-233` rejects `targetStat.isSymbolicLink() || !targetStat.isFile()` in `resolveContainedTarget`; `tests/node_fs_storage_adapter.test.js:223-274`. |
| CODE-011 | ACCEPTED | `RESOLVED` | `src/node/fs_storage.ts:264-279` (`syncParentDirectoryDurably`) `EIO` propagation vs. `EINVAL`/`ENOTSUP` tolerance covered by `tests/node_fs_storage_adapter.test.js:277-323`. |
| CODE-012 | ACCEPTED | `RESOLVED` | `src/node/cli_session_validation.ts` negative branches (`validateScopedMemoryEnvelope` bank_kind/power/side mismatches, `validateStaffDispatches` extra key, `validateRoleTelemetry` invalid `fallbackCause`/non-hex `schemaHash`/negative `latencyMs`) covered by `tests/cli_run_and_replay.test.js:742-849`. |
| CODE-013 | ACCEPTED | `RESOLVED` | Single zero-regex `toAsciiLowerCase` exported from `src/browser/shared_helpers.ts:164-180` and imported by `src/browser/security.ts:18` and `src/node/scenario_zip_packer.ts:25` (duplicates removed). |
| CODE-014 | ACCEPTED | `RESOLVED` | `src/browser/security.ts:54-62` documents `@param text`, `@returns`, and explicit HTAB (`0x09`) rejection contrasting with `isValidHttpHeaderValue`. |
| CODE-015 | ACCEPTED | `RESOLVED` | `CORRELATION_ALLOWED_KEYS` and `isValidCorrelationContext` centralized in `src/node/node_utils.ts:24-31,157-176` and reused in `src/node/cli_session_validation.ts:35-39` and `src/node/launcher_proxy.ts:39,314,324`. |
| CODE-016 | ACCEPTED | `RESOLVED` | Unused `isCinv2PromptMemoryError` import and re-export removed from `src/browser/coordinator_helpers.ts:43-58`. |
| CODE-017 | ACCEPTED | `RESOLVED` | `src/browser/provider_http.ts:171-179` strips `content-length` from `profile.extraHeaders` in `buildCleanUpstreamHeaders`; `tests/provider_adapters.test.js:768-795`. |
| CODE-018 | ACCEPTED | `RESOLVED` | `src/browser/stage3_operational.ts:47-54` adds `"$.theater_slice"` to `TRUSTED_STAGE3_CONTEXT_PATH_PREFIXES`, matching `verifyDualViewParity`; `tests/coordinator_turn_lifecycle.test.js:922-1026`. |
| CODE-019 | ACCEPTED | `RESOLVED` | `scripts/lint.mjs:851-862,897,944-960` passes `isRoot` in `collectBrowserCodeFiles` and records a lint violation when `!isRoot` and recursive `lstatSync` throws. |
| CODE-020 | ACCEPTED | `RESOLVED` | `src/browser/wasm_transport.ts:104-117` wraps `await packScenarioDir(...)` in `try/catch` returning scrubbed `SCENARIO_ARCHIVE_ERROR`; `tests/wasm_engine_transport.test.js:703-741`. |
| CODE-021 | ACCEPTED | `RESOLVED` | Post-read `bytes.byteLength` bounds re-verified in `src/node/cli_runtime.ts:186-192` and `src/node/launcher_server.ts:244-250`. |
| CODE-022 | ACCEPTED | `RESOLVED` | `src/node/launcher_proxy.ts:87-99,167-190` fails closed on multi-valued/empty header arrays in `getSingleHeaderValue` and `validateProxyTransportHeaders`; `tests/launcher_proxy.test.js:761-847`. |
| CODE-023 | ACCEPTED | `RESOLVED` | `src/node/fs_storage.ts:294-301,449-464` skips strictly `ENOENT` in `walkStorageKeys` and rethrows unexpected errors mapped to `STORAGE_IO_ERROR`; `tests/node_fs_storage_adapter.test.js:326-368`. |
| CODE-024 | ACCEPTED | `RESOLVED` | `src/node/launcher_server.ts:289-301` clears `state.inFlightPackPromise` in `catch` only when matching `activePackPromise`. |
| CODE-025 | ACCEPTED | `RESOLVED` | `src/node/launcher_proxy.ts:736-803` uses a request-scoped `AbortController` with listener detachment in `finally` inside `executeValidatedProxyCall`. |
| CODE-026 | ACCEPTED | `RESOLVED` | `src/browser/engine_wire.ts:129-133` and `src/browser/wasm_transport.ts:2` updated from `12` to `13`, matching the 13 bound RPC methods. |
| CODE-027 | ACCEPTED | `RESOLVED` | Cohesive single-screen helpers extracted with doc comments in `src/browser/stage3_operational.ts` and `src/browser/seat_executor.ts` with behavior preserved. |
| CODE-028 | ACCEPTED | `RESOLVED` | Dedicated natural `fallback_only_mode` phrasing added to Stage 1, 2, and 3 dispatch summaries in `src/browser/coordinator_helpers.ts:441-526`. |
| CODE-029 | ACCEPTED | `RESOLVED` | Shared `scrubTheaterDirectiveEntries` extracted at `src/browser/coordinator_helpers.ts:600-642` and reused by both standing-directive scrubbers. |
| CODE-030 | ACCEPTED | `RESOLVED` | Shared `validateLauncherNumericBounds` extracted to `src/node/node_utils.ts:186-228` and reused in `src/node/cli_config.ts:207` and `src/node/launcher_server.ts:108`. |
| CODE-031 | ACCEPTED | `RESOLVED` | Strict nested schema and deep credential validators split into `src/node/cli_session_validation.ts` (775 lines), reducing `src/node/cli_session.ts` to 228 lines (re-exporting `validateCliSessionFile` at line 26). |

---

### Active Findings Index (Iteration 3)

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| CODE-001 | 🟢 Nit | `runtime_resilience` | `src/browser/seat_executor.ts:699-701` (`invokeWithTransportRetries`) | `[EARLIER-ROUND MISS]` Uses `AbortSignal.any` without per-attempt listener teardown |
| CODE-002 | 🟢 Nit | `contract_readability` | `src/browser/stage3_operational.ts:323-330` (`generateOperationalWavePlans`) | `[EARLIER-ROUND MISS]` Unreachable `fallback_only_mode` branch inside `bypassLlms` guard |
| CODE-003 | 🟢 Nit | `contract_readability` | `src/node/cli_runtime.ts:186-192` (`resolveScenarioLoadSource`) | Post-read archive-size error omits the 4-byte lower bound |

*(All paths above are relative to `packages/llm-orchestrator/`.)*

*(No `🔴 Blocker` or `🟡 Major` findings.)*

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| CODE-001 | `src/browser/seat_executor.ts:699-701` (`invokeWithTransportRetries`) | `[EARLIER-ROUND MISS]` Combines a potentially long-lived `input.externalSignal` with per-turn `input.llmBarrierSignal` via `AbortSignal.any(...)` once per semantic attempt without deterministic listener teardown when each seat call completes, risking dependent-signal retention across long matches (parallel to prior `CODE-025`). | Mirror `executeValidatedProxyCall` (`src/node/launcher_proxy.ts:736-803`) with a scoped `AbortController`, an initial pre-abort check, `{ once: true }` forwarding listeners, and explicit removal in `finally`. |
| CODE-002 | `src/browser/stage3_operational.ts:323-330` (`generateOperationalWavePlans`) | `[EARLIER-ROUND MISS]` Inside `if (bypassLlms)`, when `state.unrecoverableStage12Cause === null`, `state.input.signal?.aborted === true` is guaranteed by `bypassLlms`, leaving the `"fallback_only_mode"` ternary branch unreachable and misleading to readers. | Simplify `bypassCause` inside `if (bypassLlms)` to `state.unrecoverableStage12Cause ?? "aborted"`. |
| CODE-003 | `src/node/cli_runtime.ts:186-192` (`resolveScenarioLoadSource`) | When a `.openhex` archive is empty (0 bytes) or truncated (1–3 bytes), the error message states only the upper bound `(<= ${MAX_OPENHEX_BASE64_DECODED_BYTES} bytes)`, omitting the 4-byte ZIP header minimum. | State both bounds (`4..=${MAX_OPENHEX_BASE64_DECODED_BYTES} bytes`) or emit a distinct message for empty/truncated files vs. oversized files. |

### Pre-Existing (Untouched, Non-Blocking)

*(None — all 21 target files are `new_in_cut`.)*

---

## 3. Recommended Action Plan

1. **Verdict**: `APPROVED` — **0 `🔴 Blocker`**, **0 `🟡 Major`**, **3 `🟢 Nit`**, with **31/31** prior Iteration 2 findings verified **`RESOLVED`**. No blocking repairs remain.
2. **Optional Opportunistic Polish (`🟢 Nit`)**: Address `CODE-001` (scoped `AbortController` teardown in `invokeWithTransportRetries`), `CODE-002` (simplify unreachable `"fallback_only_mode"` branch in `generateOperationalWavePlans`), and `CODE-003` (include the 4-byte lower bound in `resolveScenarioLoadSource`'s archive-size error message) during future edits to those files.
