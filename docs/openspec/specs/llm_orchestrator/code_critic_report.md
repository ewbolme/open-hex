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
  - packages/llm-orchestrator/scripts/lint.mjs
  - packages/llm-orchestrator/src/browser/config.ts
  - packages/llm-orchestrator/src/browser/coordinator.ts
  - packages/llm-orchestrator/src/browser/coordinator_helpers.ts
  - packages/llm-orchestrator/src/browser/engine_wire.ts
  - packages/llm-orchestrator/src/browser/fallback_policy.ts
  - packages/llm-orchestrator/src/browser/match_loop.ts
  - packages/llm-orchestrator/src/browser/provider_http.ts
  - packages/llm-orchestrator/src/browser/runtime_state.ts
  - packages/llm-orchestrator/src/browser/seat_executor.ts
  - packages/llm-orchestrator/src/browser/security.ts
  - packages/llm-orchestrator/src/browser/shared_helpers.ts
  - packages/llm-orchestrator/src/browser/stage1_report.ts
  - packages/llm-orchestrator/src/browser/stage2_strategic.ts
  - packages/llm-orchestrator/src/browser/stage3_operational.ts
  - packages/llm-orchestrator/src/browser/turn_memory.ts
  - packages/llm-orchestrator/src/browser/wasm_transport.ts
  - packages/llm-orchestrator/src/node/cli.ts
  - packages/llm-orchestrator/src/node/cli_commands.ts
  - packages/llm-orchestrator/src/node/cli_config.ts
  - packages/llm-orchestrator/src/node/cli_formatters.ts
  - packages/llm-orchestrator/src/node/cli_inspect_replay.ts
  - packages/llm-orchestrator/src/node/cli_mock_provider.ts
  - packages/llm-orchestrator/src/node/cli_run.ts
  - packages/llm-orchestrator/src/node/cli_runtime.ts
  - packages/llm-orchestrator/src/node/cli_serve.ts
  - packages/llm-orchestrator/src/node/cli_session.ts
  - packages/llm-orchestrator/src/node/cli_step.ts
  - packages/llm-orchestrator/src/node/fs_storage.ts
  - packages/llm-orchestrator/src/node/launcher_proxy.ts
  - packages/llm-orchestrator/src/node/launcher_server.ts
  - packages/llm-orchestrator/src/node/node_utils.ts
  - packages/llm-orchestrator/src/node/scenario_zip_packer.ts
  - packages/llm-orchestrator/src/node/stdio_transport.ts
iteration: 2
---

# Code Critic Swarm Report — `llm_orchestrator` (Iteration 2 — Repair Re-Audit)

## 1. Executive Summary

The 7-lens Code Critic Swarm re-audited all **35 target production files** (`new_in_cut`) of `@open-hex/llm-orchestrator` across two cohesive shards (`shard-1`: 18 browser/lint files, 17 `full` + `constants.ts` `delta`; `shard-2`: 17 Node/CLI/launcher/transport files, all `full`), plus `TestDiff` and all 20 test files reviewed by `authenticity`. All **14 sharded critic tasks** completed cleanly with zero dropouts and explicit `compacted: false` reporting (`CompactedAgents: []`, `UnknownCompactionAgents: []`, `CleanFullAuditedFiles: 34/35` — excluding `packages/llm-orchestrator/src/browser/constants.ts`, which was audited in `delta` mode this round and retains its Iteration 1 clean mark).

* **Verdict**: `APPROVED` (**0 `🔴 Blocker`**, **15 `🟡 Major`**, **16 `🟢 Nit`**; 31 deduplicated active findings total).
* **Prior-Finding Closure (Iteration 1)**: Out of **94** accepted Iteration 1 findings (`CODE-001`–`CODE-094`), **all 8 `🔴 Blocker` defects are `RESOLVED`**, **90/94** total prior findings are **`RESOLVED`**, and **4/94** are **`PARTIAL`** (`CODE-012`, `CODE-015`, `CODE-047`, `CODE-051`) — carried as active `🟡 Major` items `CODE-002`, `CODE-001`, `CODE-012`, and `CODE-011` respectively.
* **Active Finding Breakdown**:
  * **In-repair / partial-prior `🟡 Major`**: **8** (`CODE-001`, `CODE-002`, `CODE-004`, `CODE-011`, `CODE-012`, `CODE-013`, `CODE-014`, `CODE-015`).
  * **`[EARLIER-ROUND MISS]` `🟡 Major`**: **7** (`CODE-003`, `CODE-005`, `CODE-006`, `CODE-007`, `CODE-008`, `CODE-009`, `CODE-010`).
  * **`[PRE-EXISTING]` (untouched legacy)**: **0** (all 35 target files are `new_in_cut`).
* **Overall Authenticity & Test Integrity**: `TestDiff` across all 16 modified test files is strictly additive with zero deleted/weakened assertions, zero skipped tests, and zero mock traps. The Step 4.5 amendment in `tests/cli_inspect_and_step.test.js:640-664` legitimately aligns fallback/mock turn assertions with `CODE-063` (`cli_step.ts:419-424`).
* **Scope Note on `agentic_security` and `prompt_governance`**: Although `design.md` declares `Eval Scope: None` and there are no markdown blueprint files, both lenses were executed (matching Iteration 1) because `@open-hex/llm-orchestrator` integrates live OpenAI-compatible/Anthropic/Gemini HTTP APIs and handles untrusted LLM output; `agentic_security#shard-1` verified `CODE-001`/`CODE-003`/`CODE-015` (flagging the OWS-trimming gap), `agentic_security#shard-2` verified `CODE-002`/`CODE-047`/`CODE-048` (`PASS`), `prompt_governance#shard-1` verified API currency including Anthropic `"2026-10-21"` (`PASS`), and `prompt_governance#shard-2` returned `FAST_PASS`.
* **Key Non-Blocking Follow-Ups**:
  1. **Security & `CINV-3`**: Trim `secretContext.apiKeys` in `collectAllSecretNeedles` (`CODE-001`, 4-lens corroboration) and normalize absolute `--scenario` paths via `path.resolve` before `lstatSync` (`CODE-006`, 3-lens corroboration).
  2. **Coordinator & Transport Correctness / Resilience**: Guard `executeStrategicPhase` with `if (!state.midTurnVictory)` (`CODE-002`), guard `recordHttpReachable` while `status === "OPEN"` (`CODE-003`), check `shutdownRequested` before `restoreSession` (`CODE-004`), guard `unwrapProxyHttpResponse` against non-primitive `error.message` / non-string `code` (`CODE-005`), format untrusted `abi_version` safely (`CODE-007`), attach `stdout`/`stderr` `error` listeners and detach global `process` listeners on poison (`CODE-008`, `CODE-009`), and reject non-regular targets in `resolveContainedTarget` (`CODE-010`).
  3. **Test Coverage & `AGENTS.md` Layout Hygiene**: Add targeted negative tests for `syncParentDirectoryDurably` (`CODE-011`) and `cli_session.ts` nested validators (`CODE-012`), deduplicate `toAsciiLowerCase` and `CORRELATION_ALLOWED_KEYS` / `isValidCorrelationContext` (`CODE-013`, `CODE-015`), and complete JSDoc on `containsAsciiControlCharacter` (`CODE-014`).

| Lens | `shard-1` Status | `shard-2` Status | Raw Findings (`B / M / N`) | Compacted |
| :--- | :--- | :--- | :--- | :--- |
| `authenticity` | `PASS` (3 Nits) | Completed | `0 / 3 / 3` | `false` / `false` |
| `security` | Completed | Completed | `0 / 2 / 4` | `false` / `false` |
| `runtime_resilience` | Completed | Completed | `0 / 4 / 8` | `false` / `false` |
| `general` | Completed | Completed | `0 / 6 / 0` | `false` / `false` |
| `agentic_security` | Completed | `PASS` | `0 / 1 / 0` | `false` / `false` |
| `prompt_governance` | `PASS` | `FAST_PASS` | `0 / 0 / 0` | `false` / `false` |
| `contract_readability` | Completed | Completed | `0 / 3 / 7` | `false` / `false` |

---

## 2. Findings Matrix

### Prior-Finding Closure

Every Iteration 1 finding (`CODE-001`–`CODE-094`, all `ACCEPTED`) is verified against Iteration 2 code, diffs, and tests:

| Prior ID | Disposition | Status | Evidence |
| :--- | :--- | :---: | :--- |
| CODE-001 | ACCEPTED | `RESOLVED` | `src/browser/provider_http.ts:102-118,631-647` (`truncateScrubbedSnippet`, `classifyUpstreamHttpResponse`) scrub full bounded body before slicing to 256 chars; `tests/provider_adapters.test.js:578-628`. |
| CODE-002 | ACCEPTED | `RESOLVED` | `src/node/cli_session.ts:201-234` (`findForbiddenCredentialKeyDeep`) uses iterative stack + `visited` traversal with no depth cutoff; `tests/cli_run_and_replay.test.js:239-276`. |
| CODE-003 | ACCEPTED | `RESOLVED` | `src/browser/stage3_operational.ts:44-82,165-183` (`isTrustedStage3ContextCinv2Error`, `generateSingleTheaterOperationalPlan`) route LLM header hallucinations to `retryable_semantic`; `tests/coordinator_turn_lifecycle.test.js:655-694`. |
| CODE-004 | ACCEPTED | `RESOLVED` | `src/browser/stage3_operational.ts:90-106` (`buildScopedBriefForTheater`) returns `null` when no current-turn brief exists; `tests/coordinator_guards_and_match_loop.test.js:534-567`. |
| CODE-005 | ACCEPTED | `RESOLVED` | `src/browser/stage2_strategic.ts:56-93,261-278` (`recordAbortedStrategicSeat`, `executeIntelligenceSeat`) complete Case 3 cleanly on post-mutation abort; `tests/coordinator_guards_and_match_loop.test.js:570-616`. |
| CODE-006 | ACCEPTED | `RESOLVED` | `src/node/cli.ts:271-292` (`canonicalizeCliPath`, `isDirectCliInvocation`) canonicalizes script and `argv[1]` via `fs.realpathSync`; `tests/cli_serve_and_flags.test.js:214-289`. |
| CODE-007 | ACCEPTED | `RESOLVED` | `src/node/cli_mock_provider.ts:186-228` & `cli_runtime.ts:282-290` forward `profile.kind`; `tests/cli_run_and_replay.test.js:278-317`. |
| CODE-008 | ACCEPTED | `RESOLVED` | `src/node/stdio_transport.ts:319-455` defers `pumpTransportQueue` to line 454 after trailing-byte check; `tests/stdio_engine_transport.test.js:413-495`. |
| CODE-009 | ACCEPTED | `RESOLVED` | `src/browser/seat_executor.ts:99-112,211-269,804-835`, `stage2_strategic.ts:56-93,413-537`, `stage3_operational.ts:132,241-270,406-441` preserve accumulators and defer Stage 2/3 telemetry; `tests/coordinator_guards_and_match_loop.test.js:619-708`. |
| CODE-010 | ACCEPTED | `RESOLVED` | `src/browser/coordinator_helpers.ts:116-165`, `match_loop.ts:111-130,175`, `coordinator.ts:345-355` skip adapter checks for `fallbackOnlyPowers`; `tests/coordinator_guards_and_match_loop.test.js:711-743`. |
| CODE-011 | ACCEPTED | `RESOLVED` | `src/browser/coordinator.ts:322-335,367-378,432-436` (`executeMajorPowerTurn`) catches unexpected throws via `failTurn()`; `seat_executor.ts:187-199` (`emitTelemetrySafely`) isolates `onTelemetry`; `tests/coordinator_guards_and_match_loop.test.js:746-794`. |
| CODE-012 | ACCEPTED | `PARTIAL` | `src/browser/stage1_report.ts:35-45,151-158` fails closed on `getTheaterFowSlice` errors and sets `state.midTurnVictory = true` (`tests/coordinator_turn_lifecycle.test.js:697-739`), but `coordinator.ts:411-419` skips `if (!state.midTurnVictory)` before `executeStrategicPhase` (active `CODE-002`). |
| CODE-013 | ACCEPTED | `RESOLVED` | `src/browser/coordinator_helpers.ts:526-716` replaces blanket JSON scrubbing with 7 field-targeted Stage 1–3 DTO scrubbers; `tests/coordinator_turn_lifecycle.test.js:742-816`. |
| CODE-014 | ACCEPTED | `RESOLVED` | `src/browser/seat_executor.ts:479-520` (`runTransportAttempt`) checks abort signals first and calls `breaker.abandonProbe()`; `tests/coordinator_resilience_and_budgets.test.js:907-1008`. |
| CODE-015 | ACCEPTED | `PARTIAL` | `src/browser/security.ts:454-475,788-850` preserves colliding `extraHeaders` in `apiKeys` (`tests/transport_security.test.js:134-179`), but `collectAllSecretNeedles` (`:482-492`) omits `.trim()` on `apiKeys` (active `CODE-001`). |
| CODE-016 | ACCEPTED | `RESOLVED` | `src/browser/security.ts:65-81,172-185,224-451,529-588` fix IPv6 brackets, `\/`/`\u0026`/`&amp;` URLs, relative/malformed URL fallback, HTAB auth, and case-insensitive host scrubbing; `tests/transport_security.test.js:182-230`. |
| CODE-017 | ACCEPTED | `RESOLVED` | `src/browser/security.ts:54-62,102-129,680-780` (`validateOutboundUrl`, `extractRawUrlAuthority`) reject ASCII controls, anchor scheme, and stop authority at `/` or `\`; `tests/transport_security.test.js:233-256`. |
| CODE-018 | ACCEPTED | `RESOLVED` | `src/browser/config.ts:170-231` (`validateProxyUrl`) enforces exact canonical string equality; `tests/runtime_config.test.js:405-425`. |
| CODE-019 | ACCEPTED | `RESOLVED` | `src/browser/config.ts:571-594` (`validateProvidersMap`) enforces `providerKey === profile.providerId`; `tests/runtime_config.test.js:428-449`. |
| CODE-020 | ACCEPTED | `RESOLVED` | `src/browser/constants.ts:66` (`MAX_INT32_TIMEOUT_MS`), `config.ts:646-652`, `shared_helpers.ts:376-400` cap timers/sleeps at `2_147_483_647` ms; `tests/runtime_config.test.js:452-487`. |
| CODE-021 | ACCEPTED | `RESOLVED` | `tests/runtime_config.test.js:490-541` adds table-driven tests for `promptBudget`, `memoryCompaction`, `fallbackMode`, and `RoleArchetype` maps. |
| CODE-022 | ACCEPTED | `RESOLVED` | `src/browser/provider_http.ts:840-848` cancels `httpResponse.body` on blocked `3xx`/`opaqueredirect`; `tests/provider_adapters.test.js:631-665`. |
| CODE-023 | ACCEPTED | `RESOLVED` | `src/browser/shared_helpers.ts:254-286` (`encodeUint8ArrayToBase64`) uses bounded 24 KiB chunks and a reused 32 KiB buffer. |
| CODE-024 | ACCEPTED | `RESOLVED` | `src/browser/engine_wire.ts:84-105` (`validateWireResponseEnvelope`) checks `error` object and string `code`; `tests/wasm_engine_transport.test.js:421-461`. |
| CODE-025 | ACCEPTED | `RESOLVED` | `src/browser/wasm_transport.ts:211-250` (`createRecoveryDirectTransport`) re-checks `active` and `freshTrapped` after `await packDirectorySourceIfNeeded`; `tests/wasm_engine_transport.test.js:464-540`. |
| CODE-026 | ACCEPTED | `RESOLVED` | `scripts/lint.mjs:240-246,320-366,392,625-638` restrict global roots and inspect `Reflect.get`/`Object.getOwnPropertyDescriptor`; `tests/browser_hygiene_lint.test.js:224-241`. |
| CODE-027 | ACCEPTED | `RESOLVED` | `src/browser/coordinator_helpers.ts:347-516` emit plain-language theater/status/fallback labels (minor `fallback_only_mode` wording polish in `CODE-028`). |
| CODE-028 | ACCEPTED | `RESOLVED` | `isCinv2PromptMemoryError` deduplicated to `src/browser/shared_helpers.ts:122-124` (orphaned re-export noted in `CODE-016`). |
| CODE-029 | ACCEPTED | `RESOLVED` | `src/browser/coordinator.ts` reduced to 457 lines; split into `turn_memory.ts`, `stage1_report.ts`, `stage2_strategic.ts`, `stage3_operational.ts`, and `match_loop.ts`. |
| CODE-030 | ACCEPTED | `RESOLVED` | Factored `mapPromptMemoryErrorResult`, `toRetryItemsFromPromptError`, `unsealOrCreateBank`, `recordBypassedSeat`, `recordBypassedWave` in `src/browser/turn_memory.ts:135-327`. |
| CODE-031 | ACCEPTED | `RESOLVED` | `finishStage2Called` removed from `TurnExecutionState` (`src/browser/turn_memory.ts:69-108`) and all `shard-1` files. |
| CODE-032 | ACCEPTED | `RESOLVED` | `src/browser/provider_http.ts:751-905` decomposed into `buildOutboundFetchPayload`, `classifyDispatchedHttpError`, `dispatchStructuredHttpCall`, and token/header helpers. |
| CODE-033 | ACCEPTED | `RESOLVED` | `src/browser/security.ts:54-62,102-129` extract shared `containsAsciiControlCharacter` and `extractRawUrlAuthority` reused by `config.ts:26-29,153,178,188`. |
| CODE-034 | ACCEPTED | `RESOLVED` | `src/browser/seat_executor.ts:303-863` split into `acquirePermitAndTokenReservation`, `runTransportAttempt`, `handleTransportFailure`, `invokeWithTransportRetries`, and `runSingleSemanticAttempt`. |
| CODE-035 | ACCEPTED | `RESOLVED` | `src/browser/wasm_transport.ts:51-487` extracted `packDirectorySourceIfNeeded`, `recoverFromTrap`, `createRecoveryDirectTransport`, and `createQueuedDispatcher`. |
| CODE-036 | ACCEPTED | `RESOLVED` | `scripts/lint.mjs:673-797` split manifest checks into `validateExportsAndBin`, `validateRuntimeDependencies`, `validateOptionalPeer`, and `validateForbiddenDependencyFields`. |
| CODE-037 | ACCEPTED | `RESOLVED` | `src/browser/config.ts:234-470,571-742` extracted `validateProviderBaseUrl`, `validateProvidersMap`, `validatePowerProviderMap`, `validateLimitsConfig`, and `validateNestedOptionalConfigs`. |
| CODE-038 | ACCEPTED | `RESOLVED` | `src/browser/runtime_state.ts:26-70` extracted shared `enqueueAbortableWaiter` and `shiftNextLiveWaiter`. |
| CODE-039 | ACCEPTED | `RESOLVED` | `src/node/cli.ts:249-267` (`runCli`) scopes Exit `2` `try/catch` to `parser(...)` and scrubs runtime throws as Exit `1`; `tests/cli_run_and_replay.test.js:319-344`. |
| CODE-040 | ACCEPTED | `RESOLVED` | `src/node/cli_run.ts:147-189,372-383,432-437,509-515` pre-validate `--log-jsonl` and trap append failures as `STORAGE_IO_ERROR` Exit `1`; `tests/cli_run_and_replay.test.js:319-344`. |
| CODE-041 | ACCEPTED | `RESOLVED` | `src/node/cli_step.ts:510-529,582-594` return Exit `1` on pre-aborted and post-save Case 3 aborted `step`; `tests/cli_inspect_and_step.test.js:309-495`. |
| CODE-042 | ACCEPTED | `RESOLVED` | `src/node/cli_session.ts:890-917` (`applyTurnOutcomeToSession`) pushes checkpoint only when `replayStream.length > previousLength`; `tests/cli_inspect_and_step.test.js:560-611`. |
| CODE-043 | ACCEPTED | `RESOLVED` | `src/node/cli_step.ts:108-148` (`loadAndValidateStepAction`) validates against `TURN_ACTION_SCHEMA` (`ACTION_VALIDATION_FAILED`, Exit `2`); `tests/cli_inspect_and_step.test.js:613-637`. |
| CODE-044 | ACCEPTED | `RESOLVED` | `src/node/cli_run.ts:116-127,260-274,358-367` reject blank `--max-fallback-rate` and propagate override into `effectiveConfig`; `tests/cli_run_and_replay.test.js:441-514`. |
| CODE-045 | ACCEPTED | `RESOLVED` | `src/node/cli_config.ts:127-130,219-223` and `cli_session.ts:699-700` use `formatUntrustedPrimitiveSafely`; `tests/cli_run_and_replay.test.js:516-555`. |
| CODE-046 | ACCEPTED | `RESOLVED` | `src/node/cli_config.ts:162-257` & `cli_serve.ts:76-88` covered by table-driven tests in `tests/cli_serve_and_flags.test.js:291-348`. |
| CODE-047 | ACCEPTED | `PARTIAL` | Strict validation implemented at `src/node/cli_session.ts:251-587,785-800`, but `tests/cli_run_and_replay.test.js:557-674` omits negative tests for `validateScopedMemoryEnvelope`, `validateStaffDispatches`, and `validateRoleTelemetry` (active `CODE-012`). |
| CODE-048 | ACCEPTED | `RESOLVED` | `src/node/cli_session.ts:237-248` (`isValidScenarioSource`) enforces `Object.keys(candidate).length === 2`; `tests/cli_run_and_replay.test.js:574-579`. |
| CODE-049 | ACCEPTED | `RESOLVED` | `src/node/fs_storage.ts:104-116` uses `.trimEnd().toUpperCase()` on pre-dot stems; `tests/node_fs_storage_adapter.test.js:126-156`. |
| CODE-050 | ACCEPTED | `RESOLVED` | `src/node/node_utils.ts:51-65` (`isPathContainedWithinRoot`), `fs_storage.ts:190-191`, `launcher_server.ts:387,452-454` allow `..`-prefixed names; `tests/node_fs_storage_adapter.test.js:158-184`, `tests/launcher_server.test.js:246-269`. |
| CODE-051 | ACCEPTED | `PARTIAL` | `src/node/fs_storage.ts:54-64,264-279` (`syncParentDirectoryDurably`) propagates non-allowlisted `fsync` errors, but `tests/node_fs_storage_adapter.test.js` has zero unit test coverage (active `CODE-011`). |
| CODE-052 | ACCEPTED | `RESOLVED` | `src/node/launcher_proxy.ts:172-237` returns `403` for mismatched `Origin`/`Sec-Fetch-Site`, `405` for non-`POST`, `403` for missing `Origin` on `POST`; `tests/launcher_proxy.test.js:440-462`. |
| CODE-053 | ACCEPTED | `RESOLVED` | `src/node/launcher_proxy.ts:240-313,747-786` handle mid-body `close`/`shutdownSignal` and pre-fetch disconnects; `tests/launcher_proxy.test.js:465-543`. |
| CODE-054 | ACCEPTED | `RESOLVED` | `src/node/launcher_proxy.ts:685-690` cancels `upstreamResponse.body` on blocked `3xx`/`opaqueredirect`; `tests/launcher_proxy.test.js:545-603`. |
| CODE-055 | ACCEPTED | `RESOLVED` | `tests/launcher_proxy.test.js:605-673` covers streaming response byte-cap cancellation and scrubbed `502` network errors. |
| CODE-056 | ACCEPTED | `RESOLVED` | `path.resolve(...)` applied before `lstat`/`lstatSync` in `scenario_zip_packer.ts:286`, `launcher_server.ts:171-194,240`, and `fs_storage.ts:320` (`tests/scenario_zip_packer.test.js:271-296`, `tests/node_fs_storage_adapter.test.js:186-207`). Sibling `cli_runtime.ts` tracked separately as `[EARLIER-ROUND MISS]` `CODE-006`. |
| CODE-057 | ACCEPTED | `RESOLVED` | `src/node/stdio_transport.ts:211-275,367-373` clean up drain listeners and guard `onStdinFailure` against `shuttingDown`; `tests/stdio_engine_transport.test.js:497-549`. |
| CODE-058 | ACCEPTED | `RESOLVED` | `src/node/cli.ts:58-217` (313 lines total) splits parsers behind `SUBCOMMAND_PARSERS`. |
| CODE-059 | ACCEPTED | `RESOLVED` | `src/node/cli_commands.ts:1-16` is now a thin re-export barrel over `cli_formatters.ts`, `cli_runtime.ts`, `cli_inspect_replay.ts`, `cli_step.ts`, `cli_run.ts`, `cli_serve.ts`. |
| CODE-060 | ACCEPTED | `RESOLVED` | Oversized CLI handlers decomposed across the 6 single-job CLI modules (`cli_inspect_replay.ts`, `cli_step.ts`, `cli_run.ts`, `cli_serve.ts`, `cli_runtime.ts`). |
| CODE-061 | ACCEPTED | `RESOLVED` | Public exports across all 17 Node/CLI modules now carry complete JSDoc (inputs, outputs, error/exit codes). |
| CODE-062 | ACCEPTED | `RESOLVED` | Shared seed, mode, and runtime bundle helpers extracted into `src/node/cli_runtime.ts`. |
| CODE-063 | ACCEPTED | `RESOLVED` | `src/node/cli_step.ts:419-424` emits distinct `mode=fallback`, `mode=mock`, and LLM summaries; `tests/cli_inspect_and_step.test.js:640-664`. |
| CODE-064 | ACCEPTED | `RESOLVED` | `getErrnoCode` and `hasZipLocalFileSignature` consolidated in `src/node/node_utils.ts:1-117`. |
| CODE-065 | ACCEPTED | `RESOLVED` | `src/node/launcher_server.ts:76-673` decomposed with `hasForbiddenStaticPathToken` (`:387`) and `resolveContainedStaticFile` (`:452`). |
| CODE-066 | ACCEPTED | `RESOLVED` | `src/node/launcher_proxy.ts:96-863` documents `writeProxyErrorResponse` and splits validation/dispatch helpers. |
| CODE-067 | ACCEPTED | `RESOLVED` | Built-in mock provider extracted to `src/node/cli_mock_provider.ts` (228 lines). |
| CODE-068 | ACCEPTED | `RESOLVED` | All exports in `src/node/cli_session.ts` carry complete JSDoc (`@param`, `@returns`, error codes). |
| CODE-069 | ACCEPTED | `RESOLVED` | `src/node/stdio_transport.ts:78-811` decomposed into focused helpers with shared `rejectAllPendingRequests` (`:211-230`). |
| CODE-070 | ACCEPTED | `RESOLVED` | `src/browser/match_loop.ts:35-59` (`invokeTurnCompleteHook`) scrubs caught `onTurnComplete` errors via `scrubSecrets`. |
| CODE-071 | ACCEPTED | `RESOLVED` | `src/browser/provider_http.ts:162-198` (`buildCleanUpstreamHeaders`) omits default auth header when `extraHeaders` already supplies one. |
| CODE-072 | ACCEPTED | `RESOLVED` | `src/browser/provider_http.ts:321-344` (`readResponseBodyWithByteCap`) pre-checks `content-length` before `arrayBuffer()` when `response.body === null`. |
| CODE-073 | ACCEPTED | `RESOLVED` | Unused `isOpenForTurn` / `totalSpentTokens` removed from `src/browser/runtime_state.ts`. |
| CODE-074 | ACCEPTED | `RESOLVED` | `src/browser/security.ts:680-780` (`validateOutboundUrl`) returns static non-reflecting strings directly without `scrubSecrets`. |
| CODE-075 | ACCEPTED | `RESOLVED` | `src/browser/security.ts:39,388,619-667` bound inline URL candidates (`256`) and guard `scrubJsonValueStrings` with a `WeakMap`. |
| CODE-076 | ACCEPTED | `RESOLVED` | `src/browser/wasm_transport.ts:334-342,369-380` (`recoverFromTrap`) re-check `state.poisonedReason !== null` and free untrapped instances on mid-recovery poison. |
| CODE-077 | ACCEPTED | `RESOLVED` | `scripts/lint.mjs:869-888,964-970` wrap `readdirSync`/`lstatSync`/`readFileSync` in `try/catch` (nested `lstatSync` nit noted in `CODE-019`). |
| CODE-078 | ACCEPTED | `RESOLVED` | `scripts/lint.mjs:1001` uses plain-language browser-hygiene pass message without `INV-5`. |
| CODE-079 | ACCEPTED | `RESOLVED` | `scripts/lint.mjs:64` documents the standalone pre-build helper copy rationale. |
| CODE-080 | ACCEPTED | `RESOLVED` | `src/browser/coordinator_helpers.ts:492-516` emits singular/plural action counts. |
| CODE-081 | ACCEPTED | `RESOLVED` | Browser export JSDoc expanded across `config.ts`, `coordinator_helpers.ts`, `engine_wire.ts`, `provider_http.ts`, `runtime_state.ts`, `seat_executor.ts`, `security.ts` (new `containsAsciiControlCharacter` tracked as `CODE-014`). |
| CODE-082 | ACCEPTED | `RESOLVED` | `constants.ts:180` renamed to `SECRET_QUERY_PARAMETER_SET` and generic local names replaced across browser/lint modules. |
| CODE-083 | ACCEPTED | `RESOLVED` | `src/node/cli_serve.ts:138-176` starts `try { ... } finally { await handle.close(); }` immediately after binding. |
| CODE-084 | ACCEPTED | `RESOLVED` | Unused `CliRuntimeIo` import removed; `MAX_CALL_TIMEOUT_MS` reused (`cli_config.ts:171-172`, `cli_serve.ts:81-82`, `launcher_server.ts:118`, `launcher_proxy.ts:461-465`). |
| CODE-085 | ACCEPTED | `RESOLVED` | `src/node/node_utils.ts:77-117` (`readBoundedRegularUtf8File`) enforces `isFile()` and pre/post-read byte caps across `cli_config.ts:45`, `cli_session.ts:827`, `cli_step.ts:116`. |
| CODE-086 | ACCEPTED | `RESOLVED` | `src/node/cli_formatters.ts:118-124` (`formatCountLabel`) pluralizes labels across `cli_inspect_replay.ts:210` and `cli_run.ts:242,245`; `inspect` prints grouped lines. |
| CODE-087 | ACCEPTED | `RESOLVED` | `src/node/launcher_proxy.ts:421-432` strips `content-length` alongside `content-type`. |
| CODE-088 | ACCEPTED | `RESOLVED` | `src/node/launcher_proxy.ts:24-27,710-715` reuse `readResponseBodyWithByteCap` from `browser/provider_http.ts`. |
| CODE-089 | ACCEPTED | `RESOLVED` | `X-Content-Type-Options: nosniff` emitted in `launcher_proxy.ts:145-147,737-740` and `launcher_server.ts:88-89,368-370,513-514`. |
| CODE-090 | ACCEPTED | `RESOLVED` | `src/node/launcher_server.ts:82,286-315,362-364` clear `inFlightPackPromise` and guard `writeHead` against `writableEnded`/`destroyed` (catch guard nit noted in `CODE-024`). |
| CODE-091 | ACCEPTED | `RESOLVED` | `src/node/scenario_zip_packer.ts:242,440-452` verify `rawBytes.length === file.expectedSize`. |
| CODE-092 | ACCEPTED | `RESOLVED` | `src/node/stdio_transport.ts:462-463` copies `stderrTail`, `:247,529-534,631` detach `exit` listener, and `:669-687` cap timeouts to `MAX_INT32_TIMEOUT_MS`. |
| CODE-093 | ACCEPTED | `RESOLVED` | `src/node/stdio_transport.ts:78-84` renamed to `isExistingRegularFile`. |
| CODE-094 | ACCEPTED | `RESOLVED` | `src/node/launcher_server.ts:75` tightens `writeJsonStatus` comment; helpers extracted across `fs_storage.ts`, `cli_session.ts`, `launcher_server.ts`, `scenario_zip_packer.ts`. |

---

### Active Findings Index (Iteration 2)

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| CODE-001 | 🟡 Major | `authenticity / security / general / agentic_security` | `src/browser/security.ts:454-492` (`collectAllSecretNeedles`) | `apiKeys` missing `.trim()`, leaking OWS-trimmed credentials |
| CODE-002 | 🟡 Major | `general` | `src/browser/coordinator.ts:411-419` (`executeMajorPowerTurn`) | Missing `midTurnVictory` guard before `executeStrategicPhase` |
| CODE-003 | 🟡 Major | `runtime_resilience / general` | `src/browser/runtime_state.ts:206-220` (`recordHttpReachable`) | Clears `trippedTurnKey` while circuit breaker remains `OPEN` |
| CODE-004 | 🟡 Major | `runtime_resilience / general` | `src/browser/wasm_transport.ts:331-355` (`recoverFromTrap`) | Ignores `shutdownRequested` before invoking `restoreSession` |
| CODE-005 | 🟡 Major | `runtime_resilience` | `src/browser/provider_http.ts:684-748` (`unwrapProxyHttpResponse`) | Unsafe `String()` coercion turns proxy errors retryable |
| CODE-006 | 🟡 Major | `authenticity / security / general` | `src/node/cli_runtime.ts:56-58,142-163` (`resolveCliPath`) | Unnormalized absolute paths bypass scenario symlink check |
| CODE-007 | 🟡 Major | `general` | `src/node/stdio_transport.ts:716-730` (`performStartupAbiHandshake`) | Non-primitive `abi_version` triggers uncaught `TypeError` |
| CODE-008 | 🟡 Major | `runtime_resilience` | `src/node/stdio_transport.ts:458-485` (`attachChildProcessListeners`) | Missing `error` listeners on `stdout` and `stderr` |
| CODE-009 | 🟡 Major | `runtime_resilience` | `src/node/stdio_transport.ts:233-239` (`poisonAndKillTransport`) | Poisoned transport leaks global `process` listeners |
| CODE-010 | 🟡 Major | `runtime_resilience` | `src/node/fs_storage.ts:223-231` (`resolveContainedTarget`) | Permits FIFOs/devices that can block `readStorageEntry` |
| CODE-011 | 🟡 Major | `authenticity` | `src/node/fs_storage.ts:54-64,264-279` (`syncParentDirectoryDurably`) | Non-allowlisted directory `fsync` error path untested |
| CODE-012 | 🟡 Major | `authenticity` | `src/node/cli_session.ts:273-304,376-386,468-587` | Nested `sealedMemories`/telemetry rejection branches untested |
| CODE-013 | 🟡 Major | `authenticity / contract_readability` | `src/browser/security.ts:65-81` & `src/node/scenario_zip_packer.ts:159-161` | Duplicated `toAsciiLowerCase` helper across sibling modules |
| CODE-014 | 🟡 Major | `contract_readability` | `src/browser/security.ts:54-62` (`containsAsciiControlCharacter`) | Exported helper lacks `@param`/`@returns` and HTAB note |
| CODE-015 | 🟡 Major | `contract_readability` | `src/node/cli_session.ts:85-92,251-270` & `src/node/launcher_proxy.ts:50-57,316-349` | Duplicated `CORRELATION_ALLOWED_KEYS` and `CorrelationContext` validator |

*(All paths above are relative to `packages/llm-orchestrator/`.)*

---

### [🟡 Major] CODE-001: OWS-Padded `apiKeys` and Colliding Auth Headers Miss Trimmed Secret Scrubbing (Partial Fix of Prior `CODE-015`)
* **Location**: `packages/llm-orchestrator/src/browser/security.ts:454-492` (`extractHeaderCredentialsIntoApiKeys`, `collectAllSecretNeedles`)
* **Contributing Lenses**: `authenticity / security / general / agentic_security`
* **Verbatim Evidence**:
  ```ts
  if (secretContext.apiKeys) {
    for (const rawKey of secretContext.apiKeys) {
      if (typeof rawKey === "string" && rawKey.length > 0) {
        addTokenVariants(exactNeedles, rawKey);
        const schemeToken = extractAuthSchemeToken(rawKey);
  ```
* **What's Wrong**: `validateProviderDialectFields` (`config.ts:427-452`) and `validateProviderExtraHeaders` (`config.ts:288-307`) accept `apiKey` and `AUTH_HEADER_NAME_SET` values with leading/trailing SP (`0x20`) or HTAB (`0x09`) because `isValidHttpHeaderValue` permits OWS and only `.trim().length === 0` is rejected. Per RFC 9110 / Fetch, outbound headers strip OWS in transit. While `collectAllSecretNeedles` adds `headerValue.trim()` for `secretContext.headers` (`security.ts:501-505`), it omits `rawKey.trim()` for `secretContext.apiKeys` (`:482-492`), and `extractHeaderCredentialsIntoApiKeys` (`:465-467`) pushes untrimmed `AUTH_HEADER_NAME_SET` values into `apiKeys`. A whitespace-padded Gemini `profile.apiKey` or a colliding non-scheme auth header preserved exclusively in `apiKeys` fails to redact its trimmed wire value if echoed in upstream error bodies, LLM output, telemetry, or `.jsonl` logs (`CINV-3` / `INV-2`).
* **How to Fix**: In `collectAllSecretNeedles` (`security.ts:482-492`), compute `const trimmed = rawKey.trim();` and call `addTokenVariants(exactNeedles, trimmed)` whenever `trimmed.length > 0 && trimmed !== rawKey` (and push the trimmed variant in `extractHeaderCredentialsIntoApiKeys` for parity).
* **Tests to Add**: Regression tests in `packages/llm-orchestrator/tests/transport_security.test.js` covering both an OWS-padded Gemini `apiKey` and a colliding OWS-padded `x-api-key` header in `buildScrubContextFromProfile` / `buildScrubContextFromConfig`.

### [🟡 Major] CODE-002: `executeMajorPowerTurn` Omits `if (!state.midTurnVictory)` Before `executeStrategicPhase` (Partial Fix of Prior `CODE-012`)
* **Location**: `packages/llm-orchestrator/src/browser/coordinator.ts:411-419` (`executeMajorPowerTurn`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
  const strategicResult = await executeStrategicPhase(state, strategicStages);
  if (!strategicResult.ok) {
    return failTurn(state, strategicResult.error);
  }
  ```
* **What's Wrong**: When Stage 1 `executeReportSeat` receives `MATCH_ENDED` from `getTheaterFowSlice(...)`, `stage1_report.ts:41-42,153-156` sets `state.midTurnVictory = true` and returns `okResult(undefined)`. However, `executeMajorPowerTurn` immediately calls `executeStrategicPhase(state, strategicStages)` without checking `if (!state.midTurnVictory)` (unlike line 421 before `executeOperationalPhase`). `executeStrategicPhase` can then return `ABORTED` on a canceled signal or invoke `transport.beginStage2()` on an already-ended match—risking a failed turn and poisoned transport instead of sealing terminal victory (`matchEnded: true`, `endTurnResult: null`) directly.
* **How to Fix**: Guard `executeStrategicPhase` in `executeMajorPowerTurn` with `if (!state.midTurnVictory)` so Stage 1 victory short-circuits straight into `finalizeAndSealTurn(state)`.
* **Tests to Add**: A test in `packages/llm-orchestrator/tests/coordinator_turn_lifecycle.test.js` returning `MATCH_ENDED` from Stage 1 `getTheaterFowSlice` and asserting `beginStage2()` is never called and `PowerTurnOutcome.matchEnded === true`.

### [🟡 Major] CODE-003: `[EARLIER-ROUND MISS]` `ProviderCircuitBreaker.recordHttpReachable` Clears `trippedTurnKey` While Remaining `OPEN`
* **Location**: `packages/llm-orchestrator/src/browser/runtime_state.ts:206-220` (`ProviderCircuitBreaker.recordHttpReachable`)
* **Contributing Lenses**: `runtime_resilience / general`
* **Verbatim Evidence**:
  ```ts
  recordHttpReachable(wasProbe: boolean): void {
    this.consecutiveFailures = 0;
    this.trippedTurnKey = null;
    if (wasProbe || this.status === "HALF_OPEN") {
      this.status = "CLOSED";
      this.probeInFlight = false;
      this.settleAllWaiters({ kind: "proceed" });
    }
  }
  ```
* **What's Wrong**: When two seats enter concurrently while `CLOSED`, `Seat A` exhausts retries and trips `(status: "OPEN", trippedTurnKey: turnKey)`, and then already-in-flight `Seat B` completes HTTP-reachably (e.g., `200 OK` invalid JSON, refusal, or `400`) and calls `recordHttpReachable(false)`, `this.trippedTurnKey` is cleared to `null` while `this.status` stays `"OPEN"`. Subsequent calls in the same turn evaluate `this.trippedTurnKey === turnKey` as `false` and prematurely promote `OPEN -> HALF_OPEN` instead of short-circuiting per `design.md` §2.3.2.
* **How to Fix**: Return immediately at the start of `recordHttpReachable(wasProbe)` when `this.status === "OPEN" && !wasProbe` so stale pre-trip completions cannot clear `trippedTurnKey` or reset `consecutiveFailures`.
* **Tests to Add**: A concurrent same-turn test in `packages/llm-orchestrator/tests/coordinator_resilience_and_budgets.test.js` verifying a late HTTP-reachable completion does not clear `trippedTurnKey` while `OPEN`.

### [🟡 Major] CODE-004: `recoverFromTrap` Ignores `state.shutdownRequested` Before Calling `options.restoreSession`
* **Location**: `packages/llm-orchestrator/src/browser/wasm_transport.ts:331-355` (`recoverFromTrap`)
* **Contributing Lenses**: `runtime_resilience / general`
* **Verbatim Evidence**:
  ```ts
  if (state.poisonedReason !== null) {
    freeUntrappedInstance(freshInstance);
    state.currentInstance = null;
    settleRecoveryCallers(state, affectedCallers, state.poisonedReason);
    return;
  }

  const directRecovery = createRecoveryDirectTransport(freshInstance, options.packScenarioDir);
  let restoreSucceeded = false;
  try {
    const restoreOutcome = await options.restoreSession(directRecovery.transport, options.storage);
  ```
* **What's Wrong**: If `transport.shutdown()` runs while `initializeVerifiedWasmInstance(wasmModule, true)` is pending, `recoverFromTrap` checks `state.poisonedReason !== null` but only checks `state.shutdownRequested` *after* `options.restoreSession(...)` finishes—executing storage reads, directory packing, and replay RPCs on a shutting-down transport only to free `freshInstance` afterward.
* **How to Fix**: Check `if (state.shutdownRequested)` immediately alongside `state.poisonedReason !== null` right after `initializeVerifiedWasmInstance` resolves, freeing `freshInstance`, clearing `state.currentInstance = null`, settling `affectedCallers` with the shutdown error, and returning early.
* **Tests to Add**: A test in `packages/llm-orchestrator/tests/wasm_engine_transport.test.js` calling `shutdown()` during `initWasm({ forceFreshInstance: true })` and asserting `restoreSession` is not called.

### [🟡 Major] CODE-005: `[EARLIER-ROUND MISS]` Unsafe `String()` Coercion in `unwrapProxyHttpResponse` Turns Non-Retryable Proxy Errors Retryable
* **Location**: `packages/llm-orchestrator/src/browser/provider_http.ts:684-748` (`unwrapProxyHttpResponse`)
* **Contributing Lenses**: `runtime_resilience`
* **Verbatim Evidence**:
  ```ts
  const code = errorPayload.error.code;
  const retryable = NON_RETRYABLE_PROXY_ERROR_CODES.has(code)
    ? false
    : Boolean(errorPayload.error.retryable);
  return errorResult(
    code,
    scrubSecrets(String(errorPayload.error.message ?? "Proxy error."), scrubContext),
    retryable,
  ```
* **What's Wrong**: A malformed proxy JSON error payload such as `{"error":{"code":"PROXY_ORIGIN_FORBIDDEN","message":{"toString":null}}}` causes `String(errorPayload.error.message)` to throw `TypeError`. Because `unwrapProxyHttpResponse` executes inside `dispatchStructuredHttpCall`'s `try/catch` (`provider_http.ts:812-905`), `classifyDispatchedHttpError` turns that `TypeError` into a **retryable** `PROVIDER_TRANSIENT_ERROR`, masking the original error and bypassing `NON_RETRYABLE_PROXY_ERROR_CODES`. `errorPayload.error.code` is also not checked to be a string.
* **How to Fix**: Require `typeof errorPayload.error.code === "string"` (returning a non-retryable malformed-payload error otherwise), and format `errorPayload.error.message` using `typeof errorPayload.error.message === "string" ? errorPayload.error.message : formatUntrustedPrimitiveSafely(errorPayload.error.message ?? "Proxy error.")`.
* **Tests to Add**: A test in `packages/llm-orchestrator/tests/provider_adapters.test.js` returning a proxy error with `message: { toString: null }` and non-string `code`, asserting non-retryable failure without `TypeError`.

### [🟡 Major] CODE-006: `[EARLIER-ROUND MISS]` Unnormalized Absolute Paths in `resolveCliPath` Bypass Symlink Rejection
* **Location**: `packages/llm-orchestrator/src/node/cli_runtime.ts:56-58,142-163` (`resolveCliPath`, `resolveScenarioLoadSource`)
* **Contributing Lenses**: `authenticity / security / general`
* **Verbatim Evidence**:
  ```ts
  export function resolveCliPath(cwd: string, rawPath: string): string {
    return path.isAbsolute(rawPath) ? rawPath : path.resolve(cwd, rawPath);
  }
  ```
  ```ts
  const resolvedPath = resolveCliPath(cwd, rawScenarioPath);
  let targetStat: fs.Stats;
  try {
    targetStat = fs.lstatSync(resolvedPath);
  ```
* **What's Wrong**:
  1. Unlike `scenario_zip_packer.ts:286`, `launcher_server.ts:174,191,240`, and `fs_storage.ts:320` (fixed under `CODE-056`), `resolveCliPath` returns absolute paths verbatim without passing them through `path.resolve(...)`. Trailing separators (`/`) or `/.` segments cause `fs.lstatSync` to dereference symlinked scenario directories (`isSymbolicLink() === false`), bypassing symlink rejection in `open-hex-cli run`, `inspect`, and `step`.
  2. On Windows (`win32`), drive-relative root paths like `"/scenarios/demo"` satisfy `path.isAbsolute(rawPath)` and drop `io.cwd`'s drive letter, resolving against ambient `process.cwd()`.
* **How to Fix**: Simplify `resolveCliPath` to `return path.resolve(cwd, rawPath);`.
* **Tests to Add**: CLI regression tests verifying `--scenario <linked_dir>`, `--scenario <linked_dir>/`, and `--scenario <linked_dir>/.` exit `2` with `SCENARIO_ARCHIVE_ERROR` where OS link creation is permitted.

### [🟡 Major] CODE-007: `[EARLIER-ROUND MISS]` Uncaught `TypeError` in `performStartupAbiHandshake` on Non-Primitive `abi_version`
* **Location**: `packages/llm-orchestrator/src/node/stdio_transport.ts:716-730` (`performStartupAbiHandshake`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
  const receivedAbi =
    startupResponse.value.kind === "abi_version" ? startupResponse.value.abi_version : "unknown";
  state.shuttingDown = true;
  state.unregisterProcessListeners();
  forceKillChild(state.child);
  return errorResult(
    "ABI_VERSION_MISMATCH",
    `open-hex-stdio-host ABI "${receivedAbi}" does not match expected "${PROTOCOL_ABI_VERSION}".`,
    false
  );
  ```
* **What's Wrong**: If a corrupted or incompatible stdio host emits `{"kind":"abi_version","abi_version":{"toString":null}}\n`, `validateWireResponseEnvelope` accepts it and the template literal `${receivedAbi}` throws an uncaught `TypeError: Cannot convert object to primitive value`, rejecting `createStdioEngineTransport` instead of returning `ABI_VERSION_MISMATCH` (CLI Exit `2`).
* **How to Fix**: Import `formatUntrustedPrimitiveSafely` from `../../dist/browser/shared_helpers.js` and wrap `startupResponse.value.abi_version` before interpolating.
* **Tests to Add**: A test in `packages/llm-orchestrator/tests/stdio_engine_transport.test.js` replying with `abi_version: { toString: null }` and asserting `{ ok: false, error: { code: "ABI_VERSION_MISMATCH" } }`.

### [🟡 Major] CODE-008: `[EARLIER-ROUND MISS]` Missing `error` Listeners on `child.stdout` and `child.stderr` in `StdioEngineTransport`
* **Location**: `packages/llm-orchestrator/src/node/stdio_transport.ts:458-485` (`attachChildProcessListeners`)
* **Contributing Lenses**: `runtime_resilience`
* **Verbatim Evidence**:
  ```ts
  state.child.stderr.on("data", (chunk: Buffer) => { ... });
  state.child.stdin.on("error", () => { ... });
  state.child.stdout.on("data", (chunk: Buffer) => {
    handleStdoutDataChunk(state, chunk);
  });
  ```
* **What's Wrong**: While `child.stdin` registers an `error` listener, `child.stdout` and `child.stderr` do not. An OS pipe `error` event (e.g., `EIO` / `ECONNRESET`) on either readable stream throws as an uncaught exception and crashes the Node host process instead of poisoning the transport with `ENGINE_PROCESS_CRASHED`.
* **How to Fix**: Attach `state.child.stdout.on("error", ...)` and `state.child.stderr.on("error", ...)` inside `attachChildProcessListeners`, ignoring errors when `state.shuttingDown` is `true` and otherwise calling `poisonAndKillTransport` with `ENGINE_PROCESS_CRASHED` plus `formatStderrDiagnostic(state)`.

### [🟡 Major] CODE-009: `[EARLIER-ROUND MISS]` `poisonAndKillTransport` Leaves Global `process` Listeners Registered
* **Location**: `packages/llm-orchestrator/src/node/stdio_transport.ts:233-239` (`poisonAndKillTransport`)
* **Contributing Lenses**: `runtime_resilience`
* **Verbatim Evidence**:
  ```ts
  function poisonAndKillTransport(state: StdioTransportState, reason: OrchestratorError): void {
    if (state.poisonedReason === null) {
      state.poisonedReason = reason;
    }
    forceKillChild(state.child);
    rejectAllPendingRequests(state, state.poisonedReason);
  }
  ```
* **What's Wrong**: `state.unregisterProcessListeners()` is called only on explicit `shutdown()` and startup handshake failures, not when a child exits unexpectedly or is killed via `poisonAndKillTransport`. Callers discarding a poisoned transport without calling `shutdown()` leak persistent `process` listeners and dead `ChildProcess` closures.
* **How to Fix**: Call `state.unregisterProcessListeners()` inside `poisonAndKillTransport` (and in `child.once("exit", ...)` once exited); `process.off` is already idempotent.

### [🟡 Major] CODE-010: `[EARLIER-ROUND MISS]` `resolveContainedTarget` Permits Non-Regular Files (FIFOs / Devices)
* **Location**: `packages/llm-orchestrator/src/node/fs_storage.ts:223-231` (`resolveContainedTarget`)
* **Contributing Lenses**: `runtime_resilience`
* **Verbatim Evidence**:
  ```ts
  const targetStat = fs.lstatSync(targetPath);
  if (targetStat.isSymbolicLink() || targetStat.isDirectory()) {
    return errorResult(
      "STORAGE_IO_ERROR",
      "Storage target must not be a symbolic link or directory.",
      false
    );
  }
  ```
* **What's Wrong**: Unlike `node_utils.ts:88` and `scenario_zip_packer.ts:222`, `resolveContainedTarget` only rejects symlinks and directories. If a FIFO, socket, or device node sits at a storage key path, `readStorageEntry` calls `fs.promises.readFile(...)` and can block indefinitely without a timeout.
* **How to Fix**: Replace `targetStat.isSymbolicLink() || targetStat.isDirectory()` with `targetStat.isSymbolicLink() || !targetStat.isFile()` and update the error message.

### [🟡 Major] CODE-011: Untested Non-Allowlisted Directory `fsync` Error Propagation (Partial Fix of Prior `CODE-051`)
* **Location**: `packages/llm-orchestrator/src/node/fs_storage.ts:54-64,264-279` (`syncParentDirectoryDurably`, `IGNORED_DIRECTORY_FSYNC_ERROR_CODES`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```ts
  } catch (caughtError) {
    const errorCode = getErrnoCode(caughtError);
    if (!IGNORED_DIRECTORY_FSYNC_ERROR_CODES.has(errorCode)) {
      throw caughtError;
    }
  }
  ```
* **What's Wrong**: Production error propagation is fixed, but `packages/llm-orchestrator/tests/node_fs_storage_adapter.test.js` has zero tests exercising either non-allowlisted `EIO` propagation or allowlisted `EINVAL`/`ENOTSUP` tolerance.
* **How to Fix**: Add a unit test temporarily wrapping `fs.promises.open` (in `try/finally`, scoped to the target directory) verifying `EIO` returns `STORAGE_IO_ERROR` and `EINVAL`/`ENOTSUP` returns `{ ok: true }`.

### [🟡 Major] CODE-012: Untested Negative Validation Paths in `cli_session.ts` (Partial Fix of Prior `CODE-047`)
* **Location**: `packages/llm-orchestrator/src/node/cli_session.ts:273-304,376-386,468-587` (`validateScopedMemoryEnvelope`, `validateStaffDispatches`, `validateRoleTelemetry`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```ts
  if (candidate.bank_kind !== expectedKind || candidate.major_power_id !== powerId) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      `Session sealedMemories.${powerId}.${expectedKind}Envelope scope does not match owning power or bank kind.`,
      false
    );
  }
  ```
* **What's Wrong**: `tests/cli_run_and_replay.test.js:557-674` tests unknown keys on `sealedMemories.<power>` and `priorTheaterPlans` scope mismatches, leaving all failure branches of `validateScopedMemoryEnvelope`, `validateStaffDispatches`, and `validateRoleTelemetry` untested.
* **How to Fix**: Extend the table-driven `CODE-047` test in `packages/llm-orchestrator/tests/cli_run_and_replay.test.js` to assert Exit `2` (`SESSION_INTEGRITY_ERROR`) for swapped `bank_kind`, cross-faction `major_power_id`/`side_id`, malformed/extra-key `staffDispatches`, and malformed `roleTelemetry` (invalid `fallbackCause`, non-hex `schemaHash`, negative `latencyMs`).

### [🟡 Major] CODE-013: Duplicated `toAsciiLowerCase` Helper Across `browser/security.ts` and `node/scenario_zip_packer.ts`
* **Location**: `packages/llm-orchestrator/src/browser/security.ts:65-81` and `packages/llm-orchestrator/src/node/scenario_zip_packer.ts:159-161` (`toAsciiLowerCase`)
* **Contributing Lenses**: `authenticity / contract_readability`
* **Verbatim Evidence**:
  ```ts
  // src/browser/security.ts:65-67
  function toAsciiLowerCase(text: string): string {
    let converted = "";
  ```
  ```ts
  // src/node/scenario_zip_packer.ts:159-161
  function toAsciiLowerCase(input: string): string {
    return input.replace(/[A-Z]/g, (character) => character.toLowerCase());
  }
  ```
* **What's Wrong**: Two modules independently define private `toAsciiLowerCase` helpers with diverging implementations (non-regex loop vs. regex `.replace`), breaching `AGENTS.md` Layout ("Never copy a helper.").
* **How to Fix**: Export the single zero-regex `toAsciiLowerCase` implementation from `src/browser/shared_helpers.ts` and import it in both `browser/security.ts` and `node/scenario_zip_packer.ts`.

### [🟡 Major] CODE-014: Exported `containsAsciiControlCharacter` Lacks `@param` / `@returns` Doc Comment
* **Location**: `packages/llm-orchestrator/src/browser/security.ts:54-62` (`containsAsciiControlCharacter`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  /** Reports whether `text` contains any ASCII control character (`0x00..=0x1f` or `0x7f`). */
  export function containsAsciiControlCharacter(text: string): boolean {
  ```
* **What's Wrong**: Exported from `security.ts` and imported cross-module (`config.ts:26`), yet lacks `@param`, `@returns`, and explicit mention that HTAB (`0x09`) is rejected (unlike `isValidHttpHeaderValue`).
* **How to Fix**: Expand the JSDoc with `@param text`, `@returns`, and the HTAB distinction.

### [🟡 Major] CODE-015: Duplicated `CORRELATION_ALLOWED_KEYS` and `CorrelationContext` Validator
* **Location**: `packages/llm-orchestrator/src/node/cli_session.ts:85-92,251-270` (`CORRELATION_ALLOWED_KEYS`, `isValidCorrelationContext`) and `packages/llm-orchestrator/src/node/launcher_proxy.ts:50-57,316-349` (`CORRELATION_ALLOWED_KEYS`, `validateCorrelationParity`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  const CORRELATION_ALLOWED_KEYS: ReadonlySet<string> = new Set([
    "match_id",
    "turn_seq",
    "major_power_id",
    "stage_id",
    "role_id",
    "attempt"
  ]);
  ```
* **What's Wrong**: Both modules copy the 6-key allowlist and 6-field validator (with slight drift in key-count checking), breaching `AGENTS.md` Layout.
* **How to Fix**: Move `CORRELATION_ALLOWED_KEYS` and `isValidCorrelationContext` into `src/node/node_utils.ts` (or `src/browser/shared_helpers.ts`) and reuse them from both callers.

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| CODE-016 | `src/browser/coordinator_helpers.ts:46,60` | Orphaned import and re-export of `isCinv2PromptMemoryError` with zero remaining callers. | Remove the unused import and `export { isCinv2PromptMemoryError };`. |
| CODE-017 | `src/browser/provider_http.ts:171-175` (`buildCleanUpstreamHeaders`) | Does not strip `content-length` from `profile.extraHeaders` (unlike `launcher_proxy.ts:428`). | Add `lowered === "content-length"` to the skip guard. |
| CODE-018 | `src/browser/stage3_operational.ts:44-48` (`TRUSTED_STAGE3_CONTEXT_PATH_PREFIXES`) | Omits `"$.theater_slice"` emitted by upstream `verifyDualViewParity` (`audit.ts:1182-1190`). | Add `"$.theater_slice"` for defense-in-depth. |
| CODE-019 | `scripts/lint.mjs:851-904` (`collectBrowserCodeFiles`) | Silently skips nested subdirectories if recursive `lstatSync` throws. | Pass `isRoot` and append a violation when `!isRoot` and `lstatSync` throws. |
| CODE-020 | `src/browser/wasm_transport.ts:89-111` (`packDirectorySourceIfNeeded`) | Unexpected rejections from injected `packScenarioDir` escape `initMatch`. | Wrap `await packScenarioDir(...)` in `try/catch` returning `SCENARIO_ARCHIVE_ERROR`. |
| CODE-021 | `src/node/cli_runtime.ts:166-185`, `src/node/launcher_server.ts:253-267` | `.openhex` archive reads validate `stat.size` pre-read without re-checking `bytes.byteLength` post-read. | Re-verify `bytes.byteLength` bounds immediately after reading (matching `node_utils.ts`). |
| CODE-022 | `src/node/launcher_proxy.ts:96-108` (`getSingleHeaderValue`) | Multi-valued header arrays silently return `headerValue[0]` instead of failing closed. | Return `headerValue.length === 1 ? headerValue[0] : undefined`. |
| CODE-023 | `src/node/fs_storage.ts:293-298` (`walkStorageKeys`) | Bare `catch` swallows non-`ENOENT` `lstatSync` errors during `listKeys()`. | Continue only on `ENOENT` and rethrow unexpected metadata errors. |
| CODE-024 | `src/node/launcher_server.ts:305-315` (`resolveOrPackScenarioDirectory`) | `catch` clears `state.inFlightPackPromise` unconditionally without identity check. | Capture `activePackPromise` and clear only when `state.inFlightPackPromise === activePackPromise`. |
| CODE-025 | `src/node/launcher_proxy.ts:787-791` (`executeValidatedProxyCall`) | `AbortSignal.any` couples per-request signals to long-lived `context.shutdownSignal`. | Use a request-scoped `AbortController` with `{ once: true }` listener detached in `finally`. |
| CODE-026 | `src/browser/engine_wire.ts:127,130`, `src/browser/wasm_transport.ts:2` | Doc comments state `12` RPC methods; `buildEngineTransportRpcMethods` actually binds `13`. | Update both doc comments from `12` to `13`. |
| CODE-027 | `src/browser/stage3_operational.ts:193-303` (`generateOperationalWavePlans`) | Borderline length (111 lines; also `seat_executor.ts:436-544,763-863` at 109/101 lines) with inline aborted record builder. | Optionally extract the aborted-seat record builder to match `stage2_strategic.ts`. |
| CODE-028 | `src/browser/coordinator_helpers.ts:347-350,443-446,474-478` | `"due to standard defensive orders"` reads slightly tautologically for `fallback_only_mode`. | Handle `fallback_only_mode` with a dedicated natural phrase in Stage 1/2 summaries. |
| CODE-029 | `src/browser/coordinator_helpers.ts:585-624` | Repeats the 5-line `theater_directives.map(...)` scrub block in two functions. | Extract a small `scrubTheaterDirectiveEntries` helper. |
| CODE-030 | `src/node/cli_config.ts:162-201`, `src/node/launcher_server.ts:96-142` | Duplicates 4-field `LocalLauncherConfig` numeric range checks with different message prefixes. | Extract shared `validateLauncherNumericBounds` into `node_utils.ts`. |
| CODE-031 | `src/node/cli_session.ts:1-1007` | Combines strict nested schema/credential validation (`:50-814`) and file I/O/replay (`:824-1007`). | Optionally split validators into `cli_session_validation.ts`. |

### Pre-Existing (Untouched, Non-Blocking)

*(None — all 35 target files are `new_in_cut`.)*

---

## 3. Recommended Action Plan

1. **Verdict**: Zero `🔴 Blocker` defects remain; all 8 Iteration 1 Blockers and 90/94 prior findings are verified closed (`sdd_code_verdict: APPROVED`).
2. **High-Value Non-Blocking Follow-Ups (`🟡 Major`, recommended in a small polish pass)**:
   * Close the 4 partial prior findings: trim `apiKeys` in `collectAllSecretNeedles` (`CODE-001`), guard `executeStrategicPhase` with `if (!state.midTurnVictory)` (`CODE-002`), and add negative tests for `syncParentDirectoryDurably` (`CODE-011`) and `cli_session.ts` nested validators (`CODE-012`).
   * Fix the remaining correctness/resilience `[EARLIER-ROUND MISS]` items: `ProviderCircuitBreaker.recordHttpReachable` (`CODE-003`), `recoverFromTrap` `shutdownRequested` (`CODE-004`), `unwrapProxyHttpResponse` safe formatting (`CODE-005`), `resolveCliPath` `path.resolve` normalization (`CODE-006`), `performStartupAbiHandshake` safe `abi_version` formatting (`CODE-007`), `stdout`/`stderr` `error` listeners & listener cleanup (`CODE-008`, `CODE-009`), and `resolveContainedTarget` `!targetStat.isFile()` (`CODE-010`).
   * Clean up Iteration 2 helper/doc items: share `toAsciiLowerCase` (`CODE-013`), expand `containsAsciiControlCharacter` JSDoc (`CODE-014`), and share `CORRELATION_ALLOWED_KEYS` / `isValidCorrelationContext` (`CODE-015`).
3. **Optional Polish (`🟢 Nit`)**: Resolve `CODE-016`–`CODE-031` opportunistically during future edits to the affected modules.
