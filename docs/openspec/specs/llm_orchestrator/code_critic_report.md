---
sdd_report_id: CCR-llm_orchestrator
sdd_subsystem_id: llm_orchestrator
sdd_status: OK
sdd_code_verdict: CHANGES_REQUESTED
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
  - packages/llm-orchestrator/package.json
  - packages/llm-orchestrator/scripts/lint.mjs
  - packages/llm-orchestrator/src/browser/config.ts
  - packages/llm-orchestrator/src/browser/constants.ts
  - packages/llm-orchestrator/src/browser/coordinator.ts
  - packages/llm-orchestrator/src/browser/coordinator_helpers.ts
  - packages/llm-orchestrator/src/browser/engine_wire.ts
  - packages/llm-orchestrator/src/browser/fallback_policy.ts
  - packages/llm-orchestrator/src/browser/index.ts
  - packages/llm-orchestrator/src/browser/provider_http.ts
  - packages/llm-orchestrator/src/browser/provider_mock.ts
  - packages/llm-orchestrator/src/browser/runtime_state.ts
  - packages/llm-orchestrator/src/browser/seat_executor.ts
  - packages/llm-orchestrator/src/browser/security.ts
  - packages/llm-orchestrator/src/browser/shared_helpers.ts
  - packages/llm-orchestrator/src/browser/types.ts
  - packages/llm-orchestrator/src/browser/wasm_bridge_peer.d.ts
  - packages/llm-orchestrator/src/browser/wasm_transport.ts
  - packages/llm-orchestrator/src/node/cli.ts
  - packages/llm-orchestrator/src/node/cli_commands.ts
  - packages/llm-orchestrator/src/node/cli_config.ts
  - packages/llm-orchestrator/src/node/cli_session.ts
  - packages/llm-orchestrator/src/node/fs_storage.ts
  - packages/llm-orchestrator/src/node/index.ts
  - packages/llm-orchestrator/src/node/launcher_proxy.ts
  - packages/llm-orchestrator/src/node/launcher_server.ts
  - packages/llm-orchestrator/src/node/scenario_zip_packer.ts
  - packages/llm-orchestrator/src/node/stdio_transport.ts
  - packages/llm-orchestrator/src/node/workspace_paths.ts
  - packages/llm-orchestrator/tsconfig.browser.json
  - packages/llm-orchestrator/tsconfig.node.json
iteration: 1
---

# Code Critic Swarm Report — `llm_orchestrator` (Iteration 1)

## 1. Executive Summary

The 7-lens Code Critic Swarm audited all **31 production files** (`new_in_cut`, `ReadMode: full`) of `@open-hex/llm-orchestrator` across two cohesive shards (`shard-1`: 20 browser/manifest/lint/tsconfig files; `shard-2`: 11 Node/CLI/launcher/transport files), plus all 20 test files reviewed by `authenticity`. All **14 sharded critic tasks** completed cleanly with zero dropouts and explicit `compacted: false` reporting (`CompactedAgents: []`, `UnknownCompactionAgents: []`, `CleanFullAuditedFiles: 31/31`).

* **Verdict**: `CHANGES_REQUESTED` (**8 `🔴 Blocker`**, **61 `🟡 Major`**, **25 `🟢 Nit`**; 94 deduplicated findings total).
* **Overall Authenticity**: Zero mock traps, hardcoded stubs, fake algorithms, or test tampering were found. Tests exercise the real compiled `open-hex-stdio-host` binary, real `127.0.0.1` HTTP servers, real atomic filesystem writes/symlinks, and real `.openhex` ZIP archives.
* **Key Blocking Themes**:
  1. **Credential redaction & fail-closed session guards (`CINV-3`)**: `provider_http.ts` truncates non-2xx upstream error bodies before calling `scrubSecrets`, leaking partial/boundary-straddling credentials (`CODE-001`), and `cli_session.ts` fails open at JSON nesting depth `> 32` (`CODE-002`).
  2. **Coordinator turn-lifecycle & `EngineTransport` poisoning**: Stage 3 LLM header hallucinations trigger `fatal_cinv2` transport poisoning (`CODE-003`), stale `intelBank` sector briefs break Turn `N > 1` Stage 3 prompts (`CODE-004`), and post-mutation cancellation inside `executeIntelligenceSeat` poisons `EngineTransport` instead of completing Case 3 (`CODE-005`).
  3. **CLI & stdio framing correctness**: `isDirectCliInvocation` silently exits `0` through symlinked `bin` paths (`CODE-006`), `--mode mock --config <file>` fails unconditionally for non-`"mock"` provider profiles (`CODE-007`), and `StdioEngineTransport` misattributes unsolicited trailing `stdout` bytes in the same chunk as Request 1's response (`CODE-008`).
* **Major Themes**: Correctness/edge-case defects across URL/proxy validation, `fallbackOnlyPowers`, Case 3 telemetry/token accounting, short-`apiKey` blanket scrubbing, `HALF_OPEN` probe abort handling, `onTelemetry`/`runCli` error classification, `cli_session.ts` unvalidated `priorTheaterPlans`, `..`-prefix path containment, symlinked root normalization, proxy abort/method ordering, 32-bit `setTimeout` overflow, missing unit tests on validation/error paths, and `AGENTS.md` / `DefaultRules` maintainability issues (oversized files/functions, duplicated helpers, incomplete internal doc comments, and raw IDs in player-facing dispatch summaries).
* **Scope Note**: Iteration 1 full audit; all 31 files are `new_in_cut`, so all 94 active findings apply to this cut (`[PRE-EXISTING]: 0`, `[EARLIER-ROUND MISS]: 0`).

| Lens | `shard-1` Status | `shard-2` Status | Raw Findings (`B / M / N`) | Compacted |
| :--- | :--- | :--- | :--- | :--- |
| `authenticity` | Completed | Completed | `0 / 12 / 7` | `false` / `false` |
| `security` | Completed | Completed | `2 / 6 / 4` | `false` / `false` |
| `runtime_resilience` | Completed | Completed | `0 / 10 / 8` | `false` / `false` |
| `general` | Completed | Completed | `7 / 21 / 0` | `false` / `false` |
| `agentic_security` | Completed | Completed | `0 / 4 / 1` | `false` / `false` |
| `prompt_governance` | Completed | `FAST_PASS` (no prompts/SDKs) | `0 / 0 / 1` | `false` / `false` |
| `contract_readability` | Completed | Completed | `0 / 24 / 9` | `false` / `false` |

---

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| CODE-001 | 🔴 Blocker | `authenticity / security / general / agentic_security` | `src/browser/provider_http.ts:591-608` (`classifyUpstreamHttpResponse`) | Upstream error body truncated before `scrubSecrets`, leaking credentials |
| CODE-002 | 🔴 Blocker | `security / general / agentic_security` | `src/node/cli_session.ts:55-60` (`findForbiddenCredentialKeyDeep`) | Fail-open depth cutoff bypasses `CREDENTIAL_CONFIG_KEYS` session guard |
| CODE-003 | 🔴 Blocker | `authenticity / security / general` | `src/browser/coordinator.ts:1229-1244` (`generateOperationalWavePlans`) | Stage 3 LLM header hallucination poisons `EngineTransport` |
| CODE-004 | 🔴 Blocker | `general` | `src/browser/coordinator.ts:1104-1114` (`buildScopedBriefForTheater`) | Stale `intelBank` brief breaks Turn `N > 1` Stage 3 prompts |
| CODE-005 | 🔴 Blocker | `authenticity / general` | `src/browser/coordinator.ts:610-612` (`executeIntelligenceSeat`) | Post-mutation abort in intelligence seat poisons `EngineTransport` |
| CODE-006 | 🔴 Blocker | `authenticity / general` | `src/node/cli.ts:234-272` (`isDirectCliInvocation`) | Direct CLI guard fails silently via symlinked `bin` paths |
| CODE-007 | 🔴 Blocker | `authenticity / general` | `src/node/cli_commands.ts:374-398` (`prepareRuntimeConfigAndProviders`) | `--mode mock --config` fails for non-`"mock"` provider profiles |
| CODE-008 | 🔴 Blocker | `general` | `src/node/stdio_transport.ts:463-477` (`createStdioEngineTransport`) | Unsolicited trailing `stdout` bytes misattributed to queued Request 2 |
| CODE-009 | 🟡 Major | `authenticity / general` | `src/browser/coordinator.ts:802-807,843-848,1261-1290,1322-1339` | Case 3 cancellation drops or contradicts telemetry and tokens |
| CODE-010 | 🟡 Major | `authenticity / general` | `src/browser/coordinator.ts:1931` (`runMatchLoop`) | `runMatchLoop` rejects `fallbackOnlyPowers` missing unused adapters |
| CODE-011 | 🟡 Major | `runtime_resilience` | `src/browser/coordinator.ts:1871-1909` (`runMajorPowerTurn`) | Uncaught callback or transport throws bypass `failTurn()` |
| CODE-012 | 🟡 Major | `runtime_resilience` | `src/browser/coordinator.ts:318-323` (`executeReportWaves`) | `getTheaterFowSlice` failures silently swallowed into `turnStartFow` |
| CODE-013 | 🟡 Major | `general` | `src/browser/coordinator_helpers.ts:369-382` (`scrubTranslatedStage2Output`) | Blanket JSON scrubbing corrupts protocol IDs on short `apiKey` |
| CODE-014 | 🟡 Major | `authenticity / general` | `src/browser/seat_executor.ts:389-401` (`invokeWithTransportRetries`) | Thrown `AbortError` during `HALF_OPEN` probe re-trips breaker |
| CODE-015 | 🟡 Major | `security / general / agentic_security` | `src/browser/security.ts:530-535` (`buildScrubContextFromProfile`) | Header spread overwrites colliding `profile.extraHeaders` credentials |
| CODE-016 | 🟡 Major | `security / agentic_security` | `src/browser/security.ts:68-78,127-149,166-255` (`scrubSecrets` helpers) | Redactor misses IPv6, escaped/relative URLs, HTAB auth, case |
| CODE-017 | 🟡 Major | `security` | `src/browser/security.ts:454-504` (`validateOutboundUrl`) | URL parser differential bypasses loopback and userinfo checks |
| CODE-018 | 🟡 Major | `authenticity / security / general` | `src/browser/config.ts:152-215` (`validateProxyUrl`) | `validateProxyUrl` accepts non-canonical host, port, and path forms |
| CODE-019 | 🟡 Major | `general` | `src/browser/config.ts:696-701` (`validateRuntimeConfig`) | Ignores `providers` map key parity with `profile.providerId` |
| CODE-020 | 🟡 Major | `runtime_resilience` | `src/browser/config.ts:557-569` (`validateLimitsConfig`) | Uncapped timeout/retry limits overflow 32-bit `setTimeout` |
| CODE-021 | 🟡 Major | `authenticity` | `src/browser/config.ts:295-336,617-656,735-744` (`validateRuntimeConfig`) | Fail-closed nested config validation branches lack unit tests |
| CODE-022 | 🟡 Major | `runtime_resilience` | `src/browser/provider_http.ts:824-840` (`createHttpProviderAdapter`) | Disallowed `3xx` redirects leave response body uncanceled |
| CODE-023 | 🟡 Major | `runtime_resilience` | `src/browser/shared_helpers.ts:147-162` (`encodeUint8ArrayToBase64`) | Severe heap amplification encoding max-size 23 MiB archives |
| CODE-024 | 🟡 Major | `runtime_resilience / general` | `src/browser/engine_wire.ts:63-86,231` (`validateWireResponseEnvelope`) | Malformed engine error envelope throws unhandled `TypeError` |
| CODE-025 | 🟡 Major | `general` | `src/browser/wasm_transport.ts:157-170` (`createRecoveryDirectTransport`) | Async `packScenarioDir` can invoke freed `WasmBridgeInstance` |
| CODE-026 | 🟡 Major | `security` | `scripts/lint.mjs:215-237,486-515` (`inspectPropertyOrElementAccess`) | Browser-hygiene denylist bypassable via aliasing and `Reflect.get` |
| CODE-027 | 🟡 Major | `contract_readability` | `src/browser/coordinator_helpers.ts:305-318,354-366` | Player-facing `redactedSummary` leaks raw IDs and enum tokens |
| CODE-028 | 🟡 Major | `contract_readability` | `src/browser/fallback_policy.ts:16-20` (`CINV2_ERROR_CODES`) | Copied `CINV2_ERROR_CODES` set duplicates `coordinator_helpers.ts` |
| CODE-029 | 🟡 Major | `contract_readability` | `src/browser/coordinator.ts:1-2057` | Oversized multi-job file with multi-screen functions |
| CODE-030 | 🟡 Major | `contract_readability` | `src/browser/coordinator.ts:185-239,1065-1075,1525-1585` | Repeated `CINV-2` error mapping, unsealing, and bypass boilerplate |
| CODE-031 | 🟡 Major | `contract_readability` | `src/browser/coordinator.ts:146,1085` (`finishStage2Called`) | Write-only dead internal state field on `TurnExecutionState` |
| CODE-032 | 🟡 Major | `contract_readability` | `src/browser/provider_http.ts:316-322,366-535,699-705,725-902` | Oversized `createHttpProviderAdapter` and repeated token/header logic |
| CODE-033 | 🟡 Major | `contract_readability` | `src/browser/security.ts:165-250,445-465,558-575` | Hand-rolled URL scanner and repeated authority/header logic |
| CODE-034 | 🟡 Major | `contract_readability` | `src/browser/seat_executor.ts:266-525,535-688` | Oversized `invokeWithTransportRetries` and `executeRoleSeat` functions |
| CODE-035 | 🟡 Major | `contract_readability` | `src/browser/wasm_transport.ts:150-170,219-523` | Oversized `createWasmEngineTransport` and duplicated packing block |
| CODE-036 | 🟡 Major | `contract_readability` | `scripts/lint.mjs:605-746` (`validatePackageManifest`) | Oversized 140-line manifest validator function |
| CODE-037 | 🟡 Major | `contract_readability` | `src/browser/config.ts:421-515,667-774` | Oversized `validateProviderProfile` and `validateRuntimeConfig` functions |
| CODE-038 | 🟡 Major | `contract_readability` | `src/browser/runtime_state.ts:43-77,128-174,217-247` | Duplicated abortable-waiter queue lifecycle boilerplate |
| CODE-039 | 🟡 Major | `authenticity / runtime_resilience / general` | `src/node/cli.ts:69-236` (`runCli`) | Broad `try/catch` misclassifies runtime errors as exit `2` |
| CODE-040 | 🟡 Major | `authenticity / runtime_resilience` | `src/node/cli_commands.ts:430-458,1185-1198` (`appendScrubbedJsonlRecord`) | Unguarded `--log-jsonl` writes escape mid-turn inside `onTelemetry` |
| CODE-041 | 🟡 Major | `authenticity / general` | `src/node/cli_commands.ts:951-1036` (`executeStepCommand`) | `step` exits `0` after Case 3 cancel, ignores pre-abort |
| CODE-042 | 🟡 Major | `authenticity / general` | `src/node/cli_commands.ts:461-485` (`applyTurnOutcomeToSession`) | Duplicate checkpoint index pushed on zero-entry turns |
| CODE-043 | 🟡 Major | `general` | `src/node/cli_commands.ts:885-890` (`executeStepCommand`) | Malformed `--action-json` exits `1` with engine-binary message |
| CODE-044 | 🟡 Major | `authenticity / general` | `src/node/cli_commands.ts:1068-1085` (`executeRunCommand`) | `--max-fallback-rate ""` coerces to `0`, diverges from JSON |
| CODE-045 | 🟡 Major | `general` | `src/node/cli_config.ts:82-89,161` (`loadNodeRuntimeConfigFile`) | Non-primitive version field throws uncaught `TypeError` |
| CODE-046 | 🟡 Major | `authenticity` | `src/node/cli_config.ts:160-221` (`loadLocalLauncherConfigFile`) | Launcher config validation and `--call-timeout-ms` bounds untested |
| CODE-047 | 🟡 Major | `agentic_security` | `src/node/cli_session.ts:291-318` (`validateCliSessionFile`) | Unvalidated `sealedMemories` and `priorTheaterPlans` enter LLM turns |
| CODE-048 | 🟡 Major | `authenticity / security / general / agentic_security` | `src/node/cli_session.ts:83-96` (`isValidScenarioSource`) | Extra keys accepted on `CliSessionFile.scenarioSource` |
| CODE-049 | 🟡 Major | `security` | `src/node/fs_storage.ts:119-125` (`validateStorageKeySegments`) | Space-before-dot evades Windows reserved device stem denylist |
| CODE-050 | 🟡 Major | `general` | `src/node/fs_storage.ts:129-135` (`isContainedWithinRoot`) | `startsWith("..")` rejects valid `..`-prefixed keys and assets |
| CODE-051 | 🟡 Major | `authenticity / runtime_resilience / contract_readability` | `src/node/fs_storage.ts:48-56,245-263` (`syncParentDirectoryBestEffort`) | Empty catch branch swallows directory `fsync` I/O errors |
| CODE-052 | 🟡 Major | `general` | `src/node/launcher_proxy.ts:136-168` (`validateProxyTransportHeaders`) | `GET /api/llm/proxy` without `Origin` returns `403` not `405` |
| CODE-053 | 🟡 Major | `runtime_resilience / general` | `src/node/launcher_proxy.ts:204-255,571-590` | Missing `"close"`/`shutdownSignal` listeners and disconnect abort race |
| CODE-054 | 🟡 Major | `security / runtime_resilience` | `src/node/launcher_proxy.ts:618-665` (`handleProxyLlmRequest`) | Disallowed `3xx` redirects leave upstream body uncanceled |
| CODE-055 | 🟡 Major | `authenticity` | `src/node/launcher_proxy.ts:496-515,729-743` | Streaming response byte-cap and network error branches untested |
| CODE-056 | 🟡 Major | `general` | `src/node/scenario_zip_packer.ts:150-165` (`collectArchiveFiles`) | Unnormalized root `lstat` lets trailing `/` bypass symlink check |
| CODE-057 | 🟡 Major | `runtime_resilience / general` | `src/node/stdio_transport.ts:296-325` (`createStdioEngineTransport`) | Backpressure drain listeners `SIGKILL` during graceful `shutdown()` |
| CODE-058 | 🟡 Major | `contract_readability` | `src/node/cli.ts:59-236` (`runCli`) | Oversized 178-line `runCli` inlining all subcommand parsers |
| CODE-059 | 🟡 Major | `contract_readability` | `src/node/cli_commands.ts:1-1405` | Multiple unrelated responsibilities combined in one file |
| CODE-060 | 🟡 Major | `contract_readability` | `src/node/cli_commands.ts:334-1405` | Five oversized command and setup functions (97–353 lines) |
| CODE-061 | 🟡 Major | `contract_readability` | `src/node/cli_commands.ts:160-1304` | Incomplete doc comments on six public exports |
| CODE-062 | 🟡 Major | `contract_readability` | `src/node/cli_commands.ts:548-1160` | Repeated seed, mode, and `preloadedRuntime` logic |
| CODE-063 | 🟡 Major | `contract_readability` | `src/node/cli_commands.ts:987` (`executeStepCommand`) | Misleading `"Completed LLM turn"` output in fallback mode |
| CODE-064 | 🟡 Major | `contract_readability` | `src/node/launcher_server.ts:50-56,244-250` | Copied `getErrnoCode` and ZIP magic check helpers |
| CODE-065 | 🟡 Major | `contract_readability` | `src/node/launcher_server.ts:78-663` | Four oversized functions and repeated path-token checks |
| CODE-066 | 🟡 Major | `contract_readability` | `src/node/launcher_proxy.ts:93-105,321-462,521-750` | Incomplete `writeProxyErrorResponse` doc and oversized functions |
| CODE-067 | 🟡 Major | `contract_readability` | `src/node/cli_config.ts:1-6,267-395` | Config loader mixed with 129-line mock provider |
| CODE-068 | 🟡 Major | `contract_readability` | `src/node/cli_session.ts:321-351` | Incomplete doc comments on session read/write exports |
| CODE-069 | 🟡 Major | `contract_readability` | `src/node/stdio_transport.ts:183-704` (`createStdioEngineTransport`) | 522-line factory with duplicated queue-draining logic |

*(All paths above are relative to `packages/llm-orchestrator/`.)*

---

### [🔴 Blocker] CODE-001: Upstream Error Body Truncated Before `scrubSecrets`, Leaking Live Credentials
* **Location**: `packages/llm-orchestrator/src/browser/provider_http.ts:591-608` (`classifyUpstreamHttpResponse`)
* **Contributing Lenses**: `authenticity / security / general / agentic_security`
* **Verbatim Evidence**:
  ```ts
  if (upstream.status < 200 || upstream.status >= 300) {
    const retryAfterMs = parseRetryAfterMs(upstream.headers["retry-after"]);
    const scrubbedBodySnippet = scrubSecrets(upstream.bodyText.slice(0, 256), scrubContext);
    if (TRANSIENT_HTTP_STATUS_SET.has(upstream.status)) {
  ```
* **What's Wrong**:
  1. `classifyUpstreamHttpResponse` slices `upstream.bodyText` to 256 characters *before* calling `scrubSecrets`. Because `scrubSecrets` matches complete literal needles (`apiKey`, auth/custom headers, provider `baseUrl`, inline URL `userinfo` and secret query parameters), any echoed secret straddling offset 256 (e.g., `"a".repeat(244) + "sk-canary-secret-1234567890"`) is truncated into a prefix that no longer matches, and any credential longer than 256 characters (such as JWT/OAuth Bearer tokens) can never be matched.
  2. Inline URL `userinfo` straddling offset 256 (e.g., `"a".repeat(235) + "https://alice:SuperPass99@internal.host/v1"`) loses `@internal.host/v1`, preventing `collectInlineUrlSecretsFromText` from recognizing `userinfo`.
  3. Up to `secret.length - 1` plaintext characters escape into `OrchestratorError.message`, `RoleDispatchRecord.redactedErrorSummary` (where a second `scrubSecrets` pass still cannot match the amputated prefix), `.jsonl` logs, and persisted `CliSessionFile.roleTelemetry`, violating `CINV-3` (`INV-2`).
* **How to Fix**: Call `scrubSecrets(upstream.bodyText, scrubContext)` on the full (already `maxResponseBytes`-bounded) `upstream.bodyText` first, then slice the redacted result to 256 characters (adjusting the cut boundary if needed so a trailing `"[REDACTED]"` token is not split).
* **Tests to Add**: Add a case in `packages/llm-orchestrator/tests/provider_adapters.test.js` placing canary API keys and inline `user:pass@host` URLs across character offset 256 (plus a `> 256`-char Bearer token) in a non-2xx error body and asserting zero plaintext prefix leakage.

### [🔴 Blocker] CODE-002: Fail-Open Depth Cutoff Bypasses `CREDENTIAL_CONFIG_KEYS` Exclusion in `validateCliSessionFile`
* **Location**: `packages/llm-orchestrator/src/node/cli_session.ts:55-60` (`findForbiddenCredentialKeyDeep`, called by `validateCliSessionFile` at `:225`)
* **Contributing Lenses**: `security / general / agentic_security`
* **Verbatim Evidence**:
  ```ts
  /** Recursively scans a parsed JSON value for any forbidden `CREDENTIAL_CONFIG_KEYS` property. */
  function findForbiddenCredentialKeyDeep(candidate: unknown, depth = 0): string | null {
    if (depth > 32) {
      return null;
    }
  ```
* **What's Wrong**:
  1. `findForbiddenCredentialKeyDeep` enforces the `CINV-3` / `INV-2` invariant prohibiting `CREDENTIAL_CONFIG_KEYS` (`apiKey`, `apiKeyEnv`, `extraHeaders`, `baseUrl`) anywhere inside `CliSessionFile` on both read and write, yet silently returns `null` (fail-open) once `depth > 32`.
  2. Because `validateCliSessionFile` only validates shallow container types on `sealedMemories`, `staffDispatches`, `roleTelemetry`, and `replayStream[i].action`, embedding `{"apiKey": "...", "extraHeaders": {...}, "baseUrl": "..."}` inside 33 nested arrays or objects (~120 bytes of valid JSON) completely bypasses validation. All CLI commands accept the session, and `executeStepCommand` re-persists those unvalidated fields atomically.
* **How to Fix**: Replace the fail-open cutoff with an explicit iterative stack traversal that scans arbitrary nesting depths without call-stack overflow, or return a distinct depth-exceeded result mapped fail-closed to `SESSION_INTEGRITY_ERROR` above a safe ceiling.
* **Tests to Add**: Add a test in `packages/llm-orchestrator/tests/cli_run_and_replay.test.js` (or `cli_inspect_and_step.test.js`) wrapping `apiKey` at JSON nesting depth 35 inside `sealedMemories` or `roleTelemetry` and asserting `SESSION_INTEGRITY_ERROR` (exit `2`).

### [🔴 Blocker] CODE-003: Stage 3 LLM Header Hallucination Permanently Poisons `EngineTransport` with `CINV2_ISOLATION_VIOLATION`
* **Location**: `packages/llm-orchestrator/src/browser/coordinator.ts:1229-1244` (`generateOperationalWavePlans`)
* **Contributing Lenses**: `authenticity / security / general`
* **Verbatim Evidence**:
  ```ts
  if (!parsed.ok) {
    if (isCinv2PromptMemoryError(parsed.error)) {
      return { kind: "fatal_cinv2", message: parsed.error.message };
    }
    const cause: FallbackCause =
  ```
* **What's Wrong**:
  1. Cut 6's `parseAndValidateTheaterOperationalOutput` (`packages/agent-prompts-and-memory/src/stage3_validator.ts:377-424`) returns `CROSS_FACTION_ISOLATION_VIOLATION` both for trusted context-view audits (`$.fowView.*`, `$.theaterSlice.*`, `$.expectedScope.*`) and for untrusted LLM JSON header hallucinations (`$` or `plan_bundle.<subplan>.major_power_id`).
  2. Because `generateOperationalWavePlans` treats every `isCinv2PromptMemoryError` as `fatal_cinv2` (contrary to Stages 1–2 and `design.md` §2.3.1), a hallucinated or prompt-injected Stage 3 LLM response naming a foreign `side_id`/`major_power_id` bypasses bounded semantic retries and `FallbackPolicy`, aborts the turn with `CINV2_ISOLATION_VIOLATION`, and calls `failTurn` -> `transport.poison(...)` after Stage 2 mutations have already committed—permanently killing `open-hex-stdio-host` or bricking the match transport.
* **How to Fix**: Treat `TAINTED_GROUND_TRUTH_FIELD`, `MEMORY_SCOPE_MISMATCH`, and `CROSS_FACTION_ISOLATION_VIOLATION` whose detail path targets trusted engine/caller context (`$.fowView`, `$.theaterSlice`, `$.expectedScope`) as `fatal_cinv2`; route untrusted LLM payload header mismatches (`$` or `plan_bundle.*`) to `retryable_semantic` so bounded semantic retries and single-theater fallback isolate adversarial LLM output without poisoning `EngineTransport`.
* **Tests to Add**: Add a unit test in `packages/llm-orchestrator/tests/coordinator_turn_lifecycle.test.js` where a Stage 3 LLM emits a foreign `side_id`/`major_power_id` and assert semantic retry / single-theater fallback executes without poisoning `transport`.

### [🔴 Blocker] CODE-004: Stale `intelBank` Sector Brief Passed as Explicit `sectorBrief` Breaks Turn `N > 1` Stage 3 Prompts
* **Location**: `packages/llm-orchestrator/src/browser/coordinator.ts:1104-1114` (`buildScopedBriefForTheater`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
  const fromBank = state.intelBank.analytical.sector_briefs.find(
    (brief) => brief.theater_command_id === theaterCommandId
  );
  if (fromBank !== undefined) {
    return {
      side_id: state.sideId,
      major_power_id: state.majorPowerId,
      turn: state.intelBank.analytical.last_analytical_turn,
      brief: fromBank
    };
  }
  ```
* **What's Wrong**: When `intelligence_office` succeeds on Turn 1 (`last_analytical_turn === 1`) and degrades non-fatally on Turn 2 (`state.intelligenceOutput === null`, or is absent in a custom topology), `buildScopedBriefForTheater` wraps the Turn 1 `fromBank` brief as an explicit `sectorBrief` with `turn: 1` and passes it to Cut 6 `buildOperationalPrompt` alongside `waveFow` (`turn: 2`). Cut 6's `auditSectorBriefInput` enforces `scopedBrief.turn === activeTurn` for explicit `sectorBrief` inputs and rejects it with `SCHEMA_VALIDATION_FAILED (TURN_MISMATCH)`, deterministically forcing every Stage 3 theater seat that had a prior-turn brief into `schema_validation_failed` fallback with zero LLM calls (defeating `INV-4` continuity). Cut 6 already reads prior-turn briefs safely from `intelBank.analytical.sector_briefs` when `sectorBrief` is `null`.
* **How to Fix**: Remove the `fromBank` branch from `buildScopedBriefForTheater` so it returns a `ScopedTheaterSectorBrief` strictly when `state.intelligenceOutput` contains a current-turn brief and returns `null` otherwise.
* **Tests to Add**: Add a multi-turn test in `packages/llm-orchestrator/tests/coordinator_guards_and_match_loop.test.js` where Turn 1 `intelligence_office` produces a sector brief, Turn 2 `intelligence_office` degrades non-fatally, and Turn 2 Stage 3 theater seats still invoke the LLM successfully.

### [🔴 Blocker] CODE-005: Post-Mutation External Cancellation in `executeIntelligenceSeat` Poisons `EngineTransport`
* **Location**: `packages/llm-orchestrator/src/browser/coordinator.ts:610-612` (`executeIntelligenceSeat`)
* **Contributing Lenses**: `authenticity / general`
* **Verbatim Evidence**:
  ```ts
  if (outcome.kind === "aborted") {
    return errorResult("ABORTED", "Turn externally aborted during intelligence seat.", false);
  }
  ```
* **What's Wrong**: In a valid phase-monotonic `RoleTopology` where a strategic action wave commits `>= 1` mutation before an `intelligence_office` wave (`state.committedMutationCount >= 1`), external cancellation (`input.signal`) during `executeIntelligenceSeat` unconditionally returns `errorResult("ABORTED", ...)`. `runMajorPowerTurn` then invokes `failTurn`, permanently poisoning `EngineTransport`, skipping `finishStage2()`, and stranding committed Stage 2 mutations—violating `design.md` §2.3.1 Case 3, which requires deterministic zero-LLM completion via `resolveStrategicFallback(..., cause: "aborted")` -> `finishStage2()` -> Stage 3 fallback -> Step 5 returning `{ ok: true, value: PowerTurnOutcome }`.
* **How to Fix**: Check `state.committedMutationCount >= 1` when `outcome.kind === "aborted"` in `executeIntelligenceSeat`; when true, discard uncommitted analytical deltas, emit the seat's `"aborted"` `RoleDispatchRecord` and `StaffDispatchEntry`, set `state.unrecoverableStage12Cause = "aborted"`, and return `okResult(undefined)` so `executeStrategicPhase` completes Case 3 deterministically without poisoning `transport`.
* **Tests to Add**: Add a multi-wave Case 3 test in `packages/llm-orchestrator/tests/coordinator_guards_and_match_loop.test.js` aborting `input.signal` during a post-mutation `intelligence_office` seat and asserting `finishStage2()` runs, `transport` stays unpoisoned, and `PowerTurnOutcome` records `"aborted"`.

### [🔴 Blocker] CODE-006: `isDirectCliInvocation` Fails Silently When `open-hex-cli` Is Invoked Through a Symlink
* **Location**: `packages/llm-orchestrator/src/node/cli.ts:234-272` (`isDirectCliInvocation`)
* **Contributing Lenses**: `authenticity / general`
* **Verbatim Evidence**:
  ```ts
  const resolvedArgument = path.resolve(entryArgument);
  if (process.platform === "win32") {
    return SCRIPT_FILE_PATH.toLowerCase() === resolvedArgument.toLowerCase();
  }
  return SCRIPT_FILE_PATH === resolvedArgument;
  ```
* **What's Wrong**: `package.json` exposes `"bin": { "open-hex-cli": "./dist/node/cli.js" }`. When invoked through a symlink (standard POSIX `node_modules/.bin/open-hex-cli`, `npm link`, or symlinked workspace paths), Node canonicalizes `import.meta.url` into `SCRIPT_FILE_PATH` while leaving `process.argv[1]` as the symlink path. Because `path.resolve` does not dereference symlinks, `isDirectCliInvocation()` returns `false`, causing `open-hex-cli` to exit `0` silently without executing any subcommand. Lines `234-272` also have zero test coverage because all CLI tests call `runCli(...)` programmatically.
* **How to Fix**: Canonicalize both `SCRIPT_FILE_PATH` and `entryArgument` with `fs.realpathSync` (wrapped in `try/catch` falling back to `path.resolve`) inside `isDirectCliInvocation()`.
* **Tests to Add**: Add a subprocess test spawning `dist/node/cli.js` directly (and through a symlink where supported by the OS) verifying subcommand execution and exit-code propagation.

### [🔴 Blocker] CODE-007: `--mode mock --config <file>` Unconditionally Fails With `INVALID_CONFIGURATION` for Non-`"mock"` Profiles
* **Location**: `packages/llm-orchestrator/src/node/cli_commands.ts:374-398` (`prepareRuntimeConfigAndProviders`) & `packages/llm-orchestrator/src/node/cli_config.ts:269-394` (`createBuiltInCliMockProvider`)
* **Contributing Lenses**: `authenticity / general`
* **Verbatim Evidence**:
  ```ts
  if (mode === "mock") {
    if (configFlag) {
      ...
      for (const [providerKey, profile] of Object.entries(config.providers)) {
        providers[providerKey] = createBuiltInCliMockProvider(getRoleTopology, profile.providerId);
      }
  ```
* **What's Wrong**: `design.md` §2.3.5 allows `--mode mock --config <config.json>` to run offline against a real config's `powerProviderMap`, `limits`, and `fallbackMode`. However, `createBuiltInCliMockProvider` hardcodes `{ providerId, kind: "mock" }` rather than matching `profile.kind`. When `validateExecutionBaseInputs` (`src/browser/coordinator_helpers.ts:126-132`) checks `adapter.kind !== profile.kind`, every config declaring `openai_compatible`, `anthropic`, or `gemini` providers unconditionally fails with `INVALID_CONFIGURATION` (exit `2`).
* **How to Fix**: Add an optional `kind: ProviderKind = "mock"` parameter to `createBuiltInCliMockProvider` (passing `{ providerId, kind }` to `createMockProviderAdapter`) and forward `profile.kind` from `prepareRuntimeConfigAndProviders` when `mode === "mock"`.
* **Tests to Add**: Add tests in `packages/llm-orchestrator/tests/cli_run_and_replay.test.js` covering `run --mode mock --config <file>` and `run --mode fallback --config <file>` against a config declaring an `openai_compatible` provider.

### [🔴 Blocker] CODE-008: Unsolicited Trailing `stdout` Bytes Misattributed to Queued Request 2 in `StdioEngineTransport`
* **Location**: `packages/llm-orchestrator/src/node/stdio_transport.ts:463-477` (`createStdioEngineTransport`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
  handleCompletedStdoutFrame(fullFrame);
  if (poisonedReason !== null || shuttingDown) {
    return;
  }
  if (offset < chunk.length && inFlight === null) {
    poisonAndKill(
  ```
* **What's Wrong**: If Request 1 is `inFlight`, Request 2 is queued in `pendingQueue`, and the child emits `<response1>\n<unsolicited_frame>\n` in a single `stdout` chunk before Request 2 has even been written to `child.stdin`, `handleCompletedStdoutFrame(fullFrame)` resolves Request 1 and synchronously invokes `pumpQueue()`, setting `inFlight = Request 2`. When control returns to line 467, `inFlight === null` is `false`, so the unsolicited-output check is skipped and `<unsolicited_frame>` is parsed as Request 2's response—silently desynchronizing the RPC stream instead of poisoning and killing the child.
* **How to Fix**: Defer `pumpQueue()` until *after* checking `if (offset < chunk.length)` in the `data` handler so any trailing bytes in the chunk after the first `\n` immediately call `poisonAndKill(...)` before Request 2 is ever dispatched.
* **Tests to Add**: Add a unit test in `packages/llm-orchestrator/tests/stdio_engine_transport.test.js` emitting two newline-delimited frames in one `stdout` chunk while a second request is queued, asserting immediate transport poisoning and rejection of Request 2.

---

### [🟡 Major] CODE-009: Case 3 External Cancellation Drops or Contradicts Seat Telemetry, Dispatches, and Token Accounting
* **Location**: `packages/llm-orchestrator/src/browser/coordinator.ts:802-807, 843-848, 1261-1290, 1322-1339` (`executeStrategicActionSeat`, `generateOperationalWavePlans`, `commitOperationalWavePlans`)
* **Contributing Lenses**: `authenticity / general`
* **Verbatim Evidence**:
  ```ts
  if (outcome.kind === "aborted") {
    if (state.committedMutationCount >= 1) {
      state.unrecoverableStage12Cause = "aborted";
      return okResult({ highCommandSucceeded: false });
    }
    return errorResult("ABORTED", "Turn externally aborted during strategic wave.", false);
  }
  ```
* **What's Wrong**:
  1. When `high_command` consumes tokens on semantic attempt 0 and aborts on attempt 1 (post-mutation), `executeRoleSeat` drops `accumulators` and `executeStrategicActionSeat` (`:802-806`) emits zero `RoleDispatchRecord` and zero `StaffDispatchEntry`, skewing `totalRoleSeats` and omitting consumed tokens from `roundRemainingTokens`.
  2. When `input.signal` aborts after `high_command` passes `executeRoleSeat` (`status: "succeeded"` already emitted to `onTelemetry`) but before its first `applyAction` (`:843-848`), telemetry falsely reports `"succeeded"` while fallback replaces the seat and no `StaffDispatchEntry` is emitted.
  3. In Stage 3, an aborted `executeRoleSeat` loses accumulated attempts/usage/latency when replaced by `emitBypassedSeatRecord` (`:1265-1290`), and mutating `state.roleTelemetry[telemetryIndex]` in `commitOperationalWavePlans` (`:1329-1339`) leaves live `onTelemetry` (`.jsonl` logs) contradicting `PowerTurnOutcome.roleTelemetry`.
* **How to Fix**: Return accumulated `SeatAccumulators` alongside `{ kind: "aborted" }` from `executeRoleSeat`, and defer `onTelemetry` emission for action-committing Stage 2/3 seats until final commit-vs-abort disposition is known so each seat emits one accurate cumulative `RoleDispatchRecord` and matching `StaffDispatchEntry`.
* **Tests to Add**: Add Case 3 abort tests in `packages/llm-orchestrator/tests/coordinator_guards_and_match_loop.test.js` asserting `roleTelemetry`, `onTelemetry`, `staffDispatches`, and token totals match on post-mutation aborts.

### [🟡 Major] CODE-010: `runMatchLoop` Rejects `fallbackOnlyPowers` Whose Unused Provider Adapters Are Omitted
* **Location**: `packages/llm-orchestrator/src/browser/coordinator.ts:1931` (`runMatchLoop`) and `packages/llm-orchestrator/src/browser/coordinator_helpers.ts:113-131` (`validateExecutionBaseInputs`)
* **Contributing Lenses**: `authenticity / general`
* **Verbatim Evidence**:
  ```ts
  // coordinator.ts:1931
  const validatedConfigResult = validateExecutionBaseInputs(input, false);
  ```
  ```ts
  // coordinator_helpers.ts:113-122
  if (!bypassProviderChecks) {
    for (const providerId of Object.values(validatedConfig.value.powerProviderMap)) {
      const profile = validatedConfig.value.providers[providerId];
      const adapter = input.providers?.[providerId];
  ```
* **What's Wrong**: `design.md` §2.3.1 Step 1 requires verifying `input.providers[providerId]` presence and `kind` parity strictly for non-`fallbackOnly` powers in `config.powerProviderMap`. `runMatchLoop` does not pass `input.fallbackOnlyPowers` to `validateExecutionBaseInputs`, so omitting an unused adapter for a power explicitly marked `fallbackOnlyPowers: { [powerId]: true }` fails immediately with `INVALID_CONFIGURATION`.
* **How to Fix**: Pass `input.fallbackOnlyPowers` to `validateExecutionBaseInputs` and iterate `Object.entries(validatedConfig.value.powerProviderMap)`, skipping entries where `fallbackOnlyPowers?.[powerId] === true`.
* **Tests to Add**: Add a test in `packages/llm-orchestrator/tests/coordinator_guards_and_match_loop.test.js` mapping a `fallbackOnlyPowers` power to a distinct provider ID whose adapter is intentionally omitted from `input.providers`.

### [🟡 Major] CODE-011: Uncaught Callback or Transport Exceptions in `runMajorPowerTurn` Bypass `failTurn()`
* **Location**: `packages/llm-orchestrator/src/browser/coordinator.ts:1871-1909` (`runMajorPowerTurn`) and `packages/llm-orchestrator/src/browser/seat_executor.ts:228` (`buildAndEmitSeatRecord`)
* **Contributing Lenses**: `runtime_resilience`
* **Verbatim Evidence**:
  ```ts
  try {
    const reportStages = plan.stages.filter((stage) => stage.phase === "report");
    const strategicStages = plan.stages.filter((stage) => stage.phase === "strategic");
    const operationalStages = plan.stages.filter((stage) => stage.phase === "operational");
    ...
  } finally {
    if (stage12Timer !== undefined) {
      clearTimeout(stage12Timer);
    }
    if (turnTimer !== undefined) {
      clearTimeout(turnTimer);
    }
  }
  ```
* **What's Wrong**: `runMajorPowerTurn` has a `try ... finally` with no `catch` handler, and injected hooks (`input.onTelemetry`, custom `fallbackPolicy`, or unexpected throws from a custom `EngineTransport`) are unguarded. A thrown error escapes uncaught and skips `failTurn(state, error)`, leaving `input.transport` unpoisoned after partial Stage 2/3 mutations.
* **How to Fix**: Add a `catch` block in `runMajorPowerTurn` constructing a structured `OrchestratorError`, invoking `failTurn(state, error)` (poisoning `transport` whenever `beginStage2Called` is true), and returning the failed `OrchestratorResult`. Also isolate `input.onTelemetry?.(record)` inside `try/catch` so observer errors cannot abort an in-progress turn.

### [🟡 Major] CODE-012: Silent Swallowing of `getTheaterFowSlice` Failures in Stage 1 `executeReportWaves`
* **Location**: `packages/llm-orchestrator/src/browser/coordinator.ts:318-323` (`executeReportWaves`)
* **Contributing Lenses**: `runtime_resilience`
* **Verbatim Evidence**:
  ```ts
  const sliceResult = await state.input.transport.getTheaterFowSlice(
    state.majorPowerId,
    seat.commandNodeId,
    state.sideId
  );
  const theaterSlice = sliceResult.ok ? sliceResult.value : undefined;
  ```
* **What's Wrong**: Any `getTheaterFowSlice` failure—including `MATCH_ENDED`, `ENGINE_PROCESS_CRASHED`, `ENGINE_TIMEOUT`, `ABI_VERSION_MISMATCH`, or `WASM_RUNTIME_RECOVERY_FAILED`—is silently discarded and replaced with `undefined`, widening prompt input to `state.turnStartFow` instead of failing closed like Stage 3 `executeOperationalPhase` (`:1465-1474`).
* **How to Fix**: Mirror `executeOperationalPhase`: when `!sliceResult.ok`, map `isMatchEndedError(sliceResult.error)` to `midTurnVictory` and propagate all other transport errors as `fatal_engine`.

### [🟡 Major] CODE-013: Blanket `scrubJsonValueStrings` Corrupts Validated Protocol IDs, Enums, and `TurnAction`s for Short `apiKey`
* **Location**: `packages/llm-orchestrator/src/browser/coordinator_helpers.ts:369-382` (`scrubTranslatedStage2Output`, `scrubTheaterPlanBundle`) and `packages/llm-orchestrator/src/browser/coordinator.ts:384, 605, 1246`
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
  export function scrubTranslatedStage2Output(
    output: TranslatedStage2Output,
    scrubContext: SecretScrubContext
  ): TranslatedStage2Output {
    return scrubJsonValueStrings(output, scrubContext);
  }
  ```
* **What's Wrong**: Because `apiKeys` of all lengths are scrubbed (`design.md` §2.3.2), a valid short key like `"uk"` or `"or"` causes blanket `scrubJsonValueStrings` to rewrite validated protocol scope headers, enum tags, and `TurnAction` fields *after* Cut 6 parsing and `validateAction` succeed (`major_power_id: "uk"` -> `"[REDACTED]"`, tripping `CROSS_FACTION_ISOLATION_VIOLATION` in Stage 2; `"build_military_factory"` -> `"build_military_fact[REDACTED]y"` before `applyAction`; `"patrol_or_move"` corrupted before `executeTheaterPlan`).
* **How to Fix**: Replace blanket `scrubJsonValueStrings` on parsed Stage 1–3 DTOs with field-targeted scrubbers that redact only free-text narrative, rationale, note, summary, and standing-directive strings while leaving validated IDs, enum tags, scope headers, and `TurnAction` payloads untouched.

### [🟡 Major] CODE-014: Thrown `AbortError` or Exception During `HALF_OPEN` Probe Falsely Re-Trips Circuit Breaker `OPEN`
* **Location**: `packages/llm-orchestrator/src/browser/seat_executor.ts:389-401` (`invokeWithTransportRetries`)
* **Contributing Lenses**: `authenticity / general`
* **Verbatim Evidence**:
  ```ts
    } catch {
      lease.releaseUnspent();
      releasePermit();
      if (isHalfOpenProbe) {
        breaker.recordTransientExhausted(true, turnKey, limits.outageConsecutiveFailures);
  ```
* **What's Wrong**: When a mock or custom `LlmProviderAdapter` rejects with `AbortError` during a `HALF_OPEN` probe after `input.externalSignal` aborts or `llmBarrierSignal` times out, the `catch` block ignores both abort signals, calls `breaker.recordTransientExhausted(true, ...)` (falsely re-tripping the breaker `OPEN` and failing coalesced waiters with `OUTAGE_SHORT_CIRCUIT`), and suppresses `{ kind: "aborted" }` / `"timeout"`.
* **How to Fix**: Check `input.externalSignal?.aborted` and `input.llmBarrierSignal.aborted` first inside the `catch` block (after releasing `lease` and permit), calling `if (isHalfOpenProbe) breaker.abandonProbe()` and returning `{ kind: "aborted" }` or `"timeout"` fallback before treating non-abort throws as transport failures.

### [🟡 Major] CODE-015: `buildScrubContextFromProfile` Drops Colliding `profile.extraHeaders` Credentials
* **Location**: `packages/llm-orchestrator/src/browser/security.ts:530-535` (`buildScrubContextFromProfile`)
* **Contributing Lenses**: `security / general / agentic_security`
* **Verbatim Evidence**:
  ```ts
  const headers: Record<string, string> = {
    ...(profile.extraHeaders ?? {}),
    ...(extraContext?.headers ?? {})
  };
  ```
* **What's Wrong**: Flat object spread lets `extraContext.headers` silently overwrite any identically named auth or custom secret header in `profile.extraHeaders` (e.g., `X-Api-Key` or `X-Tenant-Token` from a shared multi-provider context). Unlike `buildScrubContextFromConfig`, overwritten values are not preserved in `apiKeys`, so the adapter's own live credential drops out of redaction and can leak in errors and logs.
* **How to Fix**: Extract every `AUTH_HEADER_NAME_SET` header value (all lengths) and every non-allowlisted custom header value (`>= 4` trimmed chars) from both `profile.extraHeaders` and `extraContext?.headers` into `apiKeys` before merging `headers`.

### [🟡 Major] CODE-016: Secret Redactor Parser Differentials Miss IPv6 Query Secrets, Escaped/Relative URLs, HTAB Auth, and Uppercase Hosts
* **Location**: `packages/llm-orchestrator/src/browser/security.ts:68-78, 127-149, 166-255` (`extractAuthSchemeToken`, `collectUrlSecrets`, `collectInlineUrlSecretsFromText`)
* **Contributing Lenses**: `security / agentic_security`
* **Verbatim Evidence**:
  ```ts
        character === ">" ||
        character === ")" ||
        character === "]" ||
        character === "}" ||
        character === "," ||
  ```
* **What's Wrong**:
  1. **IPv6 literal terminator (`:188-206`)**: Breaking unconditionally on `]` truncates `http://[::1]:11434/v1?api_key=SECRET` to `http://[::1`, dropping all query secrets on canonical `[::1]` and other IPv6 URLs.
  2. **Escaped inline URLs (`:166-255`)**: `queryString.split("&")` misses Go JSON `\u0026` and HTML `&amp;` separators, and `text.indexOf("://")` misses JSON-escaped `\/` slashes.
  3. **Relative/malformed context URLs (`:127-149`)**: `new URL(trimmed)` throws on relative redirect `Location` headers (`/oauth/cb?token=...`) and malformed rejected URLs (`https://user:Pass@127.0.0.1:99999/?api_key=...`), returning early without extracting secrets; `searchParams` also converts `+` to space, omitting raw `+`-bearing tokens.
  4. **HTAB-separated auth schemes (`:68-78`)**: `AUTH_SCHEME_PREFIXES` matches only ASCII spaces, missing `Authorization: Bearer\t<token>` even though `isValidHttpHeaderValue` permits `0x09`.
  5. **Case-sensitive hostname/origin redaction**: Lowercased `origin`/`host`/`hostname` miss uppercase/mixed-case occurrences (e.g., `API.INTERNAL.CORP`) echoed in error text.
* **How to Fix**: Track RFC 3986 IPv6 `[...]` bracket depth inside the URL authority; scan normalized copies with `\/` unescaped and split query pairs on `&`, `&amp;`, and case-insensitive `\u0026`; fall back to a dummy base origin and raw authority/query extraction (preserving `+`) when `new URL` throws; accept space/tab whitespace after `bearer`/`basic`/`token`; and consider case-insensitive matching for non-loopback hostnames/origins.

### [🟡 Major] CODE-017: `validateOutboundUrl` WHATWG URL Parser Differential Bypasses Canonical Loopback and Empty-Userinfo Checks
* **Location**: `packages/llm-orchestrator/src/browser/security.ts:454-504` (`validateOutboundUrl`)
* **Contributing Lenses**: `security`
* **Verbatim Evidence**:
  ```ts
  const schemeSeparator = trimmed.indexOf("://");
  if (schemeSeparator < 0) {
    return errorResult("TRANSPORT_SECURITY_VIOLATION", ...);
  }
  const slashAfterAuthority = trimmed.indexOf("/", schemeSeparator + 3);
  const rawAuthority = slashAfterAuthority >= 0 ? trimmed.slice(schemeSeparator + 3, slashAfterAuthority) : trimmed.slice(schemeSeparator + 3);
  ```
* **What's Wrong**: Because `indexOf("://")` is not anchored immediately after the scheme and WHATWG `new URL()` accepts schemeless-slash special URLs (`http:host/path`) while stripping embedded `\t`/`\r`/`\n`, a `://` inside the path desynchronizes `rawAuthority` from the parsed authority: `http:0x7f000001/://127.0.0.1` and `http:127.1/://localhost` bypass canonical loopback checks, and `https:@api.example.com/://x` bypasses the empty-userinfo `@` check.
* **How to Fix**: Reject ASCII control characters (`\0`–`\x1f`, `\x7f`) up front, require `trimmed.toLowerCase().startsWith("http://") || trimmed.toLowerCase().startsWith("https://")`, and terminate `rawAuthority` at the first `/` or `\` after the anchored `://`.

### [🟡 Major] CODE-018: `validateProxyUrl` Accepts Non-Canonical Loopback Hosts, Leading-Zero Ports, Userinfo, and Traversal Paths
* **Location**: `packages/llm-orchestrator/src/browser/config.ts:152-215` (`validateProxyUrl`)
* **Contributing Lenses**: `authenticity / security / general`
* **Verbatim Evidence**:
  ```ts
  const portNumber = Number(parsedUrl.port);
  if (!isSafeIntegerInRange(portNumber, 1024, 65535)) { ... }
  return okResult(rawProxyUrl);
  ```
* **What's Wrong**: Checking only WHATWG-normalized `parsedUrl` properties and returning `rawProxyUrl` verbatim accepts non-canonical forms that violate `design.md` §2.2.3: `"http:@127.0.0.1:41731/api/llm/proxy"` (`schemeSeparator === -1` bypasses `rawAuthority.includes("@")`), `"http://0x7f000001:41731/api/llm/proxy"`, `"http://127.1:41731/api/llm/proxy"`, `"http://127.0.0.1:041731/api/llm/proxy"`, `"http://127.0.0.1:41731/x/../api/llm/proxy"`, and padded whitespace.
* **How to Fix**: After verifying `portNumber` in `1024..=65535`, require strict canonical string equality `rawProxyUrl === \`http://127.0.0.1:${portNumber}/api/llm/proxy\`` and fail closed with `INVALID_CONFIGURATION` otherwise.
* **Tests to Add**: Add negative cases in `packages/llm-orchestrator/tests/runtime_config.test.js` for `0x7f000001`, `127.1`, `http:@127.0.0.1`, leading-zero port, and dot-segment `proxyUrl` values.

### [🟡 Major] CODE-019: `validateRuntimeConfig` Ignores `providers` Map Key Parity With `profile.providerId`
* **Location**: `packages/llm-orchestrator/src/browser/config.ts:696-701` (`validateRuntimeConfig`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
  for (const [, rawProfile] of Object.entries(rawConfig.providers)) {
    const profileCheck = validateProviderProfile(rawProfile);
    if (!profileCheck.ok) {
      return profileCheck;
    }
  }
  ```
* **What's Wrong**: Discarding `providerKey` allows empty keys and configs where two distinct map entries (`openai_west`, `anthropic_east`) share `profile.providerId: "shared"`. At runtime, `seat_executor.ts` keys `ProviderCircuitBreaker` and `AbortableSemaphore` by `profile.providerId`, causing an outage on one provider to short-circuit and throttle the unrelated provider.
* **How to Fix**: Enforce `providerKey.trim().length > 0 && providerKey === profileCheck.value.profile.providerId` inside the `Object.entries(rawConfig.providers)` loop, returning `INVALID_CONFIGURATION` on mismatch.

### [🟡 Major] CODE-020: Uncapped 32-Bit `setTimeout` Overflow on `powerTurnTimeoutMs`, `roundTimeoutMs`, and `retryAfterCapMs`
* **Location**: `packages/llm-orchestrator/src/browser/config.ts:557-569` (`validateLimitsConfig`), `src/browser/coordinator.ts:1812-1819` (`runMajorPowerTurn`), `src/browser/shared_helpers.ts:206-223` (`defaultAbortableSleep`)
* **Contributing Lenses**: `runtime_resilience`
* **Verbatim Evidence**:
  ```ts
  ["powerTurnTimeoutMs", 1, Number.MAX_SAFE_INTEGER],
  ["roundTimeoutMs", 1, Number.MAX_SAFE_INTEGER],
  ...
  ["retryAfterCapMs", 0, Number.MAX_SAFE_INTEGER],
  ["outageConsecutiveFailures", 1, Number.MAX_SAFE_INTEGER]
  ```
* **What's Wrong**: Values exceeding the signed 32-bit timer ceiling (`2_147_483_647` ms, ~24.85 days) overflow in Node and browsers and silently fire in `1 ms`—immediately aborting turns into fallback or turning `Retry-After` backoff into a `1 ms` retry storm. `defaultAbortableSleep` also passes `NaN`/`Infinity` straight into `setTimeout`.
* **How to Fix**: Cap `powerTurnTimeoutMs`, `roundTimeoutMs`, and `retryAfterCapMs` in `validateLimitsConfig` at `2_147_483_647` (or a tighter domain ceiling), and clamp `delayMs` inside `defaultAbortableSleep` to finite integers in `[0, 2_147_483_647]`.

### [🟡 Major] CODE-021: Untested Fail-Closed Validation Branches in `validateRuntimeConfig`
* **Location**: `packages/llm-orchestrator/src/browser/config.ts:295-336, 617-656, 735-744` (`validateProviderRoleMaps`, `validateNestedOptionalConfigs`, `validateRuntimeConfig`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```ts
  if (configRecord.promptBudget !== undefined) {
    if (!isPlainObject(configRecord.promptBudget)) {
      return errorResult("INVALID_CONFIGURATION", "promptBudget must be a plain object.", false);
    }
    const unknownBudgetKey = findUnknownObjectKey(configRecord.promptBudget, PROMPT_BUDGET_ALLOWED_KEYS);
  ```
* **What's Wrong**: Non-plain-object and unknown-key rejection inside `promptBudget` and `memoryCompaction`, invalid `fallbackMode` values, and unknown `RoleArchetype` keys in `roleModels` / `maxOutputTokensByRole` have zero test coverage in `tests/runtime_config.test.js`.
* **How to Fix**: Add table-driven negative test cases covering each nested allowlist and enum branch.
* **Tests to Add**: Table-driven tests in `packages/llm-orchestrator/tests/runtime_config.test.js` for `promptBudget`, `memoryCompaction`, `fallbackMode`, `roleModels`, and `maxOutputTokensByRole`.

### [🟡 Major] CODE-022: Uncanceled Response Body on Disallowed `3xx` Redirects in `createHttpProviderAdapter`
* **Location**: `packages/llm-orchestrator/src/browser/provider_http.ts:824-840` (`createHttpProviderAdapter`)
* **Contributing Lenses**: `runtime_resilience`
* **Verbatim Evidence**:
  ```ts
  if (
    httpResponse.type === "opaqueredirect" ||
    (httpResponse.status >= 300 && httpResponse.status < 400)
  ) {
    const locationHeader = httpResponse.headers.get("location") ?? "";
    ...
    return errorResult("TRANSPORT_SECURITY_VIOLATION", ...);
  }
  ```
* **What's Wrong**: Returning early on a `3xx` or `opaqueredirect` response without canceling `httpResponse.body` retains underlying `undici`/browser stream and keep-alive socket resources until GC or idle timeout.
* **How to Fix**: Call `await httpResponse.body?.cancel().catch(() => undefined);` before returning `TRANSPORT_SECURITY_VIOLATION`.

### [🟡 Major] CODE-023: Severe Transient Heap Amplification in `encodeUint8ArrayToBase64`
* **Location**: `packages/llm-orchestrator/src/browser/shared_helpers.ts:147-162` (`encodeUint8ArrayToBase64`)
* **Contributing Lenses**: `runtime_resilience`
* **Verbatim Evidence**:
  ```ts
  const chunks: string[] = [];
  for (let i = 0; i < bytes.length; i += 3) {
    ...
    chunks.push(
      BASE64_ALPHABET[(triplet >> 18) & 0x3f]!,
      BASE64_ALPHABET[(triplet >> 12) & 0x3f]!,
      hasSecond ? BASE64_ALPHABET[(triplet >> 6) & 0x3f]! : "=",
      hasThird ? BASE64_ALPHABET[triplet & 0x3f]! : "="
    );
  }
  return chunks.join("");
  ```
* **What's Wrong**: Pushing four 1-character strings per 3 input bytes allocates ~32.16 million JS array elements for a single archive at `MAX_OPENHEX_BASE64_DECODED_BYTES` (23 MiB), creating hundreds of megabytes of transient V8 heap/GC pressure that can OOM constrained browser tabs or workers.
* **How to Fix**: Encode in bounded byte chunks (e.g., 16–48 KiB multiples of 3 bytes) writing ASCII bytes into a `Uint8Array` decoded via `TextDecoder("ascii")` or `btoa` over slices.

### [🟡 Major] CODE-024: Malformed Engine Error Envelope Throws Unhandled `TypeError`
* **Location**: `packages/llm-orchestrator/src/browser/engine_wire.ts:63-86, 231` (`validateWireResponseEnvelope`, `expectResponseKind`, `mapWireEngineError`)
* **Contributing Lenses**: `runtime_resilience / general`
* **Verbatim Evidence**:
  ```ts
  if (!isPlainObject(parsed) || typeof parsed.kind !== "string") {
    return errorResult("ENGINE_TRANSPORT_ERROR", "Engine returned a malformed response envelope without a string kind.", false);
  }
  return okResult(parsed as unknown as EngineTransportResponse);
  ```
* **What's Wrong**: A malformed response such as `{"kind":"error"}` or `{"kind":"error","error":null}` passes `validateWireResponseEnvelope` and throws an unhandled `TypeError` inside `expectResponseKind` -> `mapWireEngineError` (and `validateAction` at `:231`) instead of returning `{ ok: false, error: { code: "ENGINE_TRANSPORT_ERROR" } }`.
* **How to Fix**: Verify inside `validateWireResponseEnvelope` that when `parsed.kind === "error"`, `isPlainObject(parsed.error) && typeof parsed.error.code === "string"`, returning `ENGINE_TRANSPORT_ERROR` otherwise; guard `validation_error` and `fow_error_code` against `undefined` in `mapWireEngineError`.

### [🟡 Major] CODE-025: Async `packScenarioDir` in `createRecoveryDirectTransport` Can Invoke a Freed `WasmBridgeInstance`
* **Location**: `packages/llm-orchestrator/src/browser/wasm_transport.ts:157-170` (`createRecoveryDirectTransport`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
    const packed = await packScenarioDir(request.source.path);
    if (!packed.ok) {
      return packed;
    }
    request = { ...request, source: { kind: "open_hex_archive_base64", openhex_base64: encodeUint8ArrayToBase64(packed.value) } };
  }
  const invocation = invokeWasmInstanceDirect(freshInstance, request);
  ```
* **What's Wrong**: If `options.restoreSession` settles while `packScenarioDir` is still pending, `recoverFromTrap`'s `finally` block sets `active = false` and frees `freshInstance`. When `packScenarioDir` subsequently resolves, `dispatchDirect` proceeds straight to `invokeWasmInstanceDirect(freshInstance, request)` without re-checking `active` or `freshTrapped`.
* **How to Fix**: Re-check `if (!active)` and `if (freshTrapped)` immediately after `await packScenarioDir(...)` before calling `invokeWasmInstanceDirect`.

### [🟡 Major] CODE-026: AST Browser-Hygiene Linter Denylist Bypassable via Global-Root Aliasing and `Reflect.get`
* **Location**: `packages/llm-orchestrator/scripts/lint.mjs:215-237, 486-515` (`isGlobalRootExpression`, `inspectPropertyOrElementAccess`)
* **Contributing Lenses**: `security`
* **Verbatim Evidence**:
  ```js
  } else if (
    FORBIDDEN_BROWSER_IDENTIFIERS.has(propertyName) &&
    isGlobalRootExpression(node.expression)
  ) {
    violations.push(`${relativePath}: forbidden global property access "${propertyName}" detected`);
  }
  ```
* **What's Wrong**: Standalone references to `globalThis`/`window`/`self` and `Reflect`/`Object` reflection helpers are allowed, so aliasing (`const host = globalThis; host.process`), comma expressions (`(0, globalThis)["Function"]`), spread/coercion (`({ ...globalThis }).process`), or `Reflect.get(globalThis, "process")` bypass the `INV-5` browser-hygiene and no-`eval` guard.
* **How to Fix**: Restrict `globalThis`/`window`/`self` references to direct non-computed static property accesses (rejecting aliasing, passing, spread, and comma wrapping), and inspect `Reflect.get`/`Object.getOwnPropertyDescriptor` calls targeting `"constructor"`, `"getBuiltinModule"`, or `FORBIDDEN_BROWSER_IDENTIFIERS`.

### [🟡 Major] CODE-027: Player-Facing `StaffDispatchEntry.redactedSummary` Leaks Raw IDs and Enum Tokens
* **Location**: `packages/llm-orchestrator/src/browser/coordinator_helpers.ts:305-318, 354-366` (`formatStage1DispatchSummary`, `formatStage3DispatchSummary`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  if (report !== null) {
    return scrubSecrets(
      `Theater ${theaterCommandId} Report (${report.sector_status}): ${report.frontline_assessment}`,
      scrubContext
    );
  }
  ```
* **What's Wrong**: Both formatters interpolate raw `theaterCommandId` identifiers directly (and Stage 1 interpolates raw `report.sector_status` enum strings), violating `design.md` §2.2.4's plain-language Staff Dispatch Inspector requirement.
* **How to Fix**: Resolve a human-readable theater label (with a plain-text ID fallback formatter) and map `report.sector_status` through a plain-language helper consistent with `describeFallbackCausePlain`.

### [🟡 Major] CODE-028: Copied `CINV2_ERROR_CODES` Set Duplicates `coordinator_helpers.ts`
* **Location**: `packages/llm-orchestrator/src/browser/fallback_policy.ts:16-20` (`CINV2_ERROR_CODES`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  const CINV2_ERROR_CODES: ReadonlySet<string> = new Set([
    "TAINTED_GROUND_TRUTH_FIELD",
    "CROSS_FACTION_ISOLATION_VIOLATION",
    "MEMORY_SCOPE_MISMATCH"
  ]);
  ```
* **What's Wrong**: Exact duplicate of `CINV2_PROMPT_MEMORY_ERROR_CODES` / `isCinv2PromptMemoryError` in `coordinator_helpers.ts:50-55`, breaching `AGENTS.md` Layout ("Never copy a helper.").
* **How to Fix**: Move `isCinv2PromptMemoryError` and its backing set into `shared_helpers.ts` (or import from `coordinator_helpers.ts`) so both modules share one source of truth.

### [🟡 Major] CODE-029: Oversized Multi-Responsibility `coordinator.ts` With Multi-Screen Functions
* **Location**: `packages/llm-orchestrator/src/browser/coordinator.ts:1-2057` (`executeReportWaves`, `executeIntelligenceSeat`, `executeStrategicActionSeat`, `executeStrategicPhase`, `generateOperationalWavePlans`, `commitOperationalWavePlans`, `runMajorPowerTurn`, `runMatchLoop`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  export async function runMajorPowerTurn(
    input: RunMajorPowerTurnInput
  ): Promise<OrchestratorResult<PowerTurnOutcome>> {
  ```
* **What's Wrong**: At 2,057 lines, `coordinator.ts` combines memory envelopes, Stage 1, Stage 2, Stage 3, turn lifecycle, and match-loop orchestration in one file, with core functions spanning 140–280 lines each (`AGENTS.md` Layout).
* **How to Fix**: Split into phase-focused modules (`turn_memory.ts`, `stage1_report.ts`, `stage2_strategic.ts`, `stage3_operational.ts`, `match_loop.ts`) and extract setup/outcome helpers so each function fits on one screen.

### [🟡 Major] CODE-030: Repeated `CINV-2` / Memory Error Mapping, Unsealing, and Bypassed-Seat Boilerplate
* **Location**: `packages/llm-orchestrator/src/browser/coordinator.ts:185-239, 1065-1075, 1525-1585` (`unsealOrCreateMemoryBanks`, `resolveAndApplyStrategicFallback`, `executeStrategicPhase`, `finalizeAndSealTurn`, `runMajorPowerTurn`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  if (!synthesized.ok) {
    return errorResult(
      isCinv2PromptMemoryError(synthesized.error)
        ? "CINV2_ISOLATION_VIOLATION"
        : "MEMORY_ENVELOPE_ERROR",
      synthesized.error.message,
      false
    );
  }
  ```
* **What's Wrong**: The `CINV2_ISOLATION_VIOLATION` / `MEMORY_ENVELOPE_ERROR` mapping repeats 8 times, `unsealOrCreateMemoryBanks` duplicates intel/strategic unsealing, and `recordBypassedWave` / `generateOperationalWavePlans` duplicate bypassed-seat recording (`AGENTS.md` Layout).
* **How to Fix**: Factor `mapPromptMemoryErrorResult`, `unsealOrCreateBank`, and `recordBypassedSeat` helpers and reuse them across all sites.

### [🟡 Major] CODE-031: Write-Only Dead Internal State Field `TurnExecutionState.finishStage2Called`
* **Location**: `packages/llm-orchestrator/src/browser/coordinator.ts:146, 1085` (`TurnExecutionState.finishStage2Called`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
    beginStage2Called: boolean;
    finishStage2Called: boolean;
    committedMutationCount: number;
  ```
* **What's Wrong**: `finishStage2Called` is initialized to `false`, assigned `true` at line 1085, and never read anywhere.
* **How to Fix**: Remove `finishStage2Called`, or read it if a post-Stage-2 transition guard is intended.

### [🟡 Major] CODE-032: Oversized `createHttpProviderAdapter` and Repeated Token/Header Logic
* **Location**: `packages/llm-orchestrator/src/browser/provider_http.ts:316-322, 366-535, 699-705, 725-902` (`collectLowercaseHeaders`, dialect parsers, `unwrapProxyHttpResponse`, `createHttpProviderAdapter`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  const inputTokens =
    typeof usageObject.prompt_tokens === "number" && Number.isFinite(usageObject.prompt_tokens)
      ? Math.max(0, Math.floor(usageObject.prompt_tokens))
      : 0;
  ```
* **What's Wrong**: `createHttpProviderAdapter` spans 178 lines combining validation and HTTP execution, the finite non-negative token clamp repeats 11 times across the three dialect parsers, and `unwrapProxyHttpResponse` repeats `collectLowercaseHeaders` (`AGENTS.md` Layout).
* **How to Fix**: Extract `toNonNegativeTokenCount`, generalize `collectLowercaseHeaders` to accept `Headers` or plain objects, and extract `dispatchStructuredHttpCall`.

### [🟡 Major] CODE-033: Hand-Rolled Inline URL Scanner and Repeated Authority/Header-Classification Logic
* **Location**: `packages/llm-orchestrator/src/browser/security.ts:165-250, 445-465, 558-575` (`collectInlineUrlSecretsFromText`, `validateOutboundUrl`, `buildScrubContextFromConfig`) and `src/browser/config.ts:171-180` (`validateProxyUrl`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  const authorityStart = schemeSeparator + 3 - urlStart;
  const slashIndex = candidateUrl.indexOf("/", authorityStart);
  const queryIndex = candidateUrl.indexOf("?", authorityStart);
  const hashIndex = candidateUrl.indexOf("#", authorityStart);
  ```
* **What's Wrong**: `collectInlineUrlSecretsFromText` hand-parses URLs via `indexOf`/`split` instead of delegating valid candidates to `new URL(...)`, `validateProxyUrl` and `validateOutboundUrl` repeat raw authority extraction/checks, and `collectAllSecretNeedles`/`buildScrubContextFromConfig` duplicate custom-header sensitivity classification.
* **How to Fix**: Extract shared `extractRawUrlAuthority` and `isSensitiveCustomHeader` helpers, and delegate well-formed inline URL candidates to `new URL(...)` with raw fallback only for malformed/truncated URLs.

### [🟡 Major] CODE-034: Oversized Seat-Execution Functions in `seat_executor.ts`
* **Location**: `packages/llm-orchestrator/src/browser/seat_executor.ts:266-525, 535-688` (`invokeWithTransportRetries`, `executeRoleSeat`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  async function invokeWithTransportRetries<Parsed>(
    input: ExecuteRoleSeatInput<Parsed>,
    assembled: AssembledPrompt,
    model: string,
    maxOutputTokens: number,
    accumulators: SeatAccumulators
  ): Promise<
  ```
* **What's Wrong**: `invokeWithTransportRetries` (~260 lines) and `executeRoleSeat` (~154 lines) combine breaker logic, permit/token leases, retries, backoff, hashing, telemetry, and feedback assembly in single functions (`AGENTS.md` Layout).
* **How to Fix**: Split into `runTransportAttempt`, `handleTransportFailure`, and retry-feedback assembly helpers.

### [🟡 Major] CODE-035: Oversized `createWasmEngineTransport` and Duplicated `directory_path` Packing
* **Location**: `packages/llm-orchestrator/src/browser/wasm_transport.ts:150-170, 219-523` (`createRecoveryDirectTransport`, `createWasmEngineTransport`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  if (packScenarioDir === undefined) {
    return errorResult("SCENARIO_ARCHIVE_ERROR", "WASM transport requires packScenarioDir to load directory_path scenarios.", false);
  }
  const packed = await packScenarioDir(request.source.path);
  ```
* **What's Wrong**: `createWasmEngineTransport` spans ~305 lines, and `directory_path` -> `packScenarioDir` -> `encodeUint8ArrayToBase64` is repeated verbatim in `createRecoveryDirectTransport` and `initMatch` (`AGENTS.md` Layout).
* **How to Fix**: Extract `packDirectorySourceIfNeeded`, `recoverFromTrap`, and `createQueuedDispatcher` as top-level helpers.

### [🟡 Major] CODE-036: Oversized `validatePackageManifest` in `scripts/lint.mjs`
* **Location**: `packages/llm-orchestrator/scripts/lint.mjs:605-746` (`validatePackageManifest`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```js
  /** Validates Cut 7's `package.json` split-build exports, `bin`, zero-3P dependencies, and optional peer. */
  function validatePackageManifest(manifest) {
    const violations = [];
  ```
* **What's Wrong**: At ~140 lines, `validatePackageManifest` combines exports, `bin`, runtime dependencies, peer dependencies, and forbidden dependency-field checks in one function (`AGENTS.md` Layout).
* **How to Fix**: Split into `validateExportsAndBin`, `validateRuntimeDependencies`, `validateOptionalPeer`, and `validateForbiddenDependencyFields`.

### [🟡 Major] CODE-037: Long Validation Functions in `config.ts`
* **Location**: `packages/llm-orchestrator/src/browser/config.ts:421-515, 667-774` (`validateProviderProfile`, `validateRuntimeConfig`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  export function validateRuntimeConfig(
    rawConfig: unknown
  ): OrchestratorResult<RuntimeOrchestratorConfig> {
    if (!isPlainObject(rawConfig)) {
  ```
* **What's Wrong**: `validateProviderProfile` (~95 lines) and `validateRuntimeConfig` (~108 lines) mix multiple validation phases in single functions (`AGENTS.md` Layout).
* **How to Fix**: Extract `validateProviderBaseUrl` and `validatePowerProviderMap` helpers.

### [🟡 Major] CODE-038: Duplicated Abortable-Waiter Queue Lifecycle in `runtime_state.ts`
* **Location**: `packages/llm-orchestrator/src/browser/runtime_state.ts:43-77, 128-174, 217-247` (`AbortableSemaphore.acquire`, `ProviderCircuitBreaker.enter`, `abandonProbe`, `settleAllWaiters`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  const handleAbort = (): void => {
    if (waiter.settled) {
      return;
    }
    waiter.settled = true;
    const waiterIndex = this.waiters.indexOf(waiter);
  ```
* **What's Wrong**: Identical `settled`/cleanup/`splice`/`{ once: true }` waiter management repeats between `AbortableSemaphore` and `ProviderCircuitBreaker`, and skipped-settled shifting repeats in `abandonProbe`/`settleAllWaiters` (`AGENTS.md` Layout).
* **How to Fix**: Extract shared `enqueueAbortableWaiter` and `shiftNextLiveWaiter` helpers.

### [🟡 Major] CODE-039: Broad `try/catch` in `runCli` Misclassifies Runtime Exceptions as Unscrubbed Exit Code `2`
* **Location**: `packages/llm-orchestrator/src/node/cli.ts:69-236` (`runCli`)
* **Contributing Lenses**: `authenticity / runtime_resilience / general`
* **Verbatim Evidence**:
  ```ts
  } catch (caughtError) {
    const detail =
      caughtError instanceof Error ? caughtError.message : "Invalid command-line arguments.";
    io.stderr(`Argument error: ${detail}`);
    return 2;
  }
  ```
* **What's Wrong**: A single `try/catch` encloses both `parseArgs(...)` and every `await execute*Command(...)` call. Any unexpected runtime or I/O exception escaping a command handler (such as `--log-jsonl` throwing `EISDIR`/`EACCES`) is printed unscrubbed as `"Argument error: ..."` and returns exit code `2` instead of exit code `1` per `design.md` §2.3.5.
* **How to Fix**: Restrict the Exit `2` `try/catch` strictly to `parseArgs(...)`, and handle unexpected command execution exceptions separately with a scrubbed runtime error and Exit Code `1`.
* **Tests to Add**: Add a test in `packages/llm-orchestrator/tests/cli_run_and_replay.test.js` passing an existing directory path to `--log-jsonl` and asserting exit code `1`.

### [🟡 Major] CODE-040: Unguarded Synchronous `--log-jsonl` I/O Inside `onTelemetry` Escapes Mid-Turn
* **Location**: `packages/llm-orchestrator/src/node/cli_commands.ts:430-458, 1185-1198` (`appendScrubbedJsonlRecord`, `executeRunCommand`)
* **Contributing Lenses**: `authenticity / runtime_resilience`
* **Verbatim Evidence**:
  ```ts
  function appendScrubbedJsonlRecord(
    logFilePath: string,
    record: RoleDispatchRecord,
    scrubContext: SecretScrubContext
  ): void {
    fs.mkdirSync(path.dirname(logFilePath), { recursive: true });
    const scrubbed = scrubJsonValueStrings(record, scrubContext);
    fs.appendFileSync(logFilePath, `${JSON.stringify(scrubbed)}\n`, "utf8");
  }
  ```
* **What's Wrong**: `seat_executor.ts` invokes `onTelemetry` without `try/catch`. If `--log-jsonl` is unwritable (`EACCES`, `ENOSPC`, `ENOTDIR`, `EISDIR`), the raw filesystem exception escapes `executeRoleSeat` and `runMatchLoop` mid-turn—skipping `onTurnComplete` session persistence and `failTurn()` poisoning—and propagates into `runCli`'s `Argument error` handler (exit `2`).
* **How to Fix**: Pre-validate/prepare the `--log-jsonl` parent directory and target writability before starting the engine subprocess, and wrap `appendScrubbedJsonlRecord` in `try/catch` capturing the failure cleanly as `STORAGE_IO_ERROR` (exit `1`).

### [🟡 Major] CODE-041: `executeStepCommand` Exits `0` After Case 3 Cancellation and Ignores Pre-Aborted `io.signal`
* **Location**: `packages/llm-orchestrator/src/node/cli_commands.ts:951-1036` (`executeStepCommand`)
* **Contributing Lenses**: `authenticity / general`
* **Verbatim Evidence**:
  ```ts
  const writeResult = await writeCliSessionFileAtomic(sessionPath, updatedSession);
  if (!writeResult.ok) {
    return emitErrorAndExitCode(io, writeResult.error, scrubContext);
  }
  ...
  return 0;
  ```
* **What's Wrong**: `design.md` §2.3.5 requires both `run` and `step` to save atomically and return Exit Code `1` after cooperative Case 3 cancellation. Unlike `runMatchLoop`, `executeStepCommand` calls `runMajorPowerTurn` directly, saves `updatedSession`, and unconditionally returns `0` without checking `io.signal?.aborted`. It also fails to check pre-aborted `io.signal?.aborted` before mutating state via `--action-json`/`--action-file`/`--end-turn`.
* **How to Fix**: Reject pre-aborted `io.signal` before spawning/mutating (`ABORTED`, exit `1`), and check `if (io.signal?.aborted)` immediately after `writeCliSessionFileAtomic` succeeds in the `--run-llm-turn` branch to emit `ABORTED` and return exit `1`.
* **Tests to Add**: Add unit tests in `packages/llm-orchestrator/tests/cli_inspect_and_step.test.js` covering both pre-aborted and Case 3 mid-turn aborted `step` invocations.

### [🟡 Major] CODE-042: `applyTurnOutcomeToSession` Appends Duplicate Checkpoint Index on Zero-Entry Turns
* **Location**: `packages/llm-orchestrator/src/node/cli_commands.ts:461-485` (`applyTurnOutcomeToSession`)
* **Contributing Lenses**: `authenticity / general`
* **Verbatim Evidence**:
  ```ts
  if (outcome.endTurnResult !== null) {
    replayStream.push({ kind: "end_turn" });
  }
  if (replayStream.length > 0) {
    checkpoints.push({
      afterStreamIndex: replayStream.length - 1,
      stateHash: outcome.finalStateHash
    });
  }
  ```
* **What's Wrong**: Running `step --session <existing> --run-llm-turn` on a non-empty session whose match already has `victor !== null` short-circuits with zero new actions and `endTurnResult: null`. Because `replayStream.length > 0` remains true, a duplicate checkpoint with the same `afterStreamIndex` is appended, causing `writeCliSessionFileAtomic` -> `validateSessionCheckpoints` to fail with `SESSION_INTEGRITY_ERROR` (exit `2`).
* **How to Fix**: Record `const previousLength = replayStream.length;` before appending entries and push a checkpoint only when `replayStream.length > previousLength`.

### [🟡 Major] CODE-043: Malformed `--action-json` / `--action-file` Exits `1` With Misleading Engine-Binary Error
* **Location**: `packages/llm-orchestrator/src/node/cli_commands.ts:885-890` (`executeStepCommand`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
  if (parsedAction !== null) {
    const validationResult = await transport.validateAction(parsedAction);
    if (!validationResult.ok) {
      return emitErrorAndExitCode(io, validationResult.error, scrubContext);
    }
  ```
* **What's Wrong**: Syntactically valid JSON that fails `TurnAction` deserialization (e.g., `--action-json '{"bad": true}'`) passes `isPlainObject`, fails inside `open-hex-stdio-host` with `INVALID_REQUEST`, maps to `ENGINE_TRANSPORT_ERROR`, and exits `1` telling the operator to rebuild `open-hex-stdio-host` instead of exiting `2` with an action-schema error (`design.md` §2.3.5).
* **How to Fix**: Validate `parsedAction` locally against Cut 6's `TURN_ACTION_SCHEMA` (or map `causeCode === "INVALID_REQUEST"` from `validateAction` to `ACTION_VALIDATION_FAILED` / `INVALID_CONFIGURATION`) so invalid action JSON exits `2`.

### [🟡 Major] CODE-044: `--max-fallback-rate` Accepts Empty Strings as `0` and Diverges From JSON `benchmarkInvalidated`
* **Location**: `packages/llm-orchestrator/src/node/cli_commands.ts:1068-1085` (`executeRunCommand`)
* **Contributing Lenses**: `authenticity / general`
* **Verbatim Evidence**:
  ```ts
  if (options.maxFallbackRate !== undefined) {
    const parsedRate = Number(options.maxFallbackRate);
    if (!Number.isFinite(parsedRate) || parsedRate < 0 || parsedRate > 1) {
  ```
* **What's Wrong**:
  1. `--max-fallback-rate ""` or whitespace coerces via `Number("") === 0` and silently passes validation instead of rejecting with `INVALID_CONFIGURATION` (exit `2`).
  2. `runtime.config` is passed to `runMatchLoop` (`:1173`) without applying `explicitMaxFallbackRate` to `config.limits.benchmarkMaxFallbackRate`, so `--max-fallback-rate 0.80 --json` with `fallbackRate === 0.50` exits `0` while JSON stdout reports `benchmarkInvalidated: true`.
* **How to Fix**: Reject `options.maxFallbackRate.trim().length === 0` before calling `Number(...)`, and override `limits.benchmarkMaxFallbackRate` on the config passed to `runMatchLoop` when `explicitMaxFallbackRate !== undefined`.
* **Tests to Add**: Add table-driven tests in `packages/llm-orchestrator/tests/cli_run_and_replay.test.js` covering invalid `--max-fallback-rate` values (including `""`) and `--max-fallback-rate` JSON parity.

### [🟡 Major] CODE-045: Non-Primitive `config_version` / `session_version` Throws Uncaught `TypeError`
* **Location**: `packages/llm-orchestrator/src/node/cli_config.ts:82-89, 161` (`loadNodeRuntimeConfigFile`, `loadLocalLauncherConfigFile`) and `src/node/cli_session.ts:238` (`validateCliSessionFile`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
  if (rawConfig.config_version !== CONFIG_VERSION) {
    return errorResult(
      "INCOMPATIBLE_CONFIG_VERSION",
      `Unsupported config_version "${String(rawConfig.config_version)}" in "${configPath}"; expected "${CONFIG_VERSION}".`,
      false
    );
  }
  ```
* **What's Wrong**: Valid JSON containing `{"config_version": {"toString": 1}}` or `{"session_version": {"toString": 1}}` causes `String(...)` to throw `TypeError: Cannot convert object to primitive value`, crashing programmatic callers instead of returning `INCOMPATIBLE_CONFIG_VERSION` / `SESSION_INTEGRITY_ERROR`.
* **How to Fix**: Format untrusted version values with a safe primitive-only helper (falling back to `typeof rawVersion` for objects/symbols).

### [🟡 Major] CODE-046: Untested `LocalLauncherConfig` Validation and `--call-timeout-ms` Bounds
* **Location**: `packages/llm-orchestrator/src/node/cli_config.ts:160-221` (`loadLocalLauncherConfigFile`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```ts
  export function loadLocalLauncherConfigFile(
    configPath: string
  ): OrchestratorResult<LocalLauncherConfig> {
  ```
* **What's Wrong**: `tests/cli_serve_and_flags.test.js` never tests `LocalLauncherConfig` `config_version` mismatches, unknown keys, out-of-range `port`/`callTimeoutMs`/`proxyMaxRequestBytes`/`proxyMaxResponseBytes`, unreadable config paths, or invalid `--call-timeout-ms` CLI bounds.
* **How to Fix**: Add table-driven negative tests in `packages/llm-orchestrator/tests/cli_serve_and_flags.test.js` exercising each validation branch.
* **Tests to Add**: Invalid `LocalLauncherConfig` version, unknown keys, numeric bound violations, unreadable paths, and invalid `--call-timeout-ms`.

### [🟡 Major] CODE-047: Unvalidated `sealedMemories` and Unsealed `priorTheaterPlans` Flow Into Downstream LLM Turns
* **Location**: `packages/llm-orchestrator/src/node/cli_session.ts:291-318` (`validateCliSessionFile`)
* **Contributing Lenses**: `agentic_security`
* **Verbatim Evidence**:
  ```ts
  if (!isPlainObject(candidate.sealedMemories)) {
    return errorResult(
      "SESSION_INTEGRITY_ERROR",
      "Session sealedMemories must be a plain object.",
      false
    );
  }
  ```
* **What's Wrong**: `validateCliSessionFile` checks only `isPlainObject(candidate.sealedMemories)` (and shallow `Array.isArray` on `staffDispatches`/`roleTelemetry`) before casting `candidate as unknown as CliSessionFile`. When `step --run-llm-turn` reloads a session, `replaySessionOnTransport` does not cover `sealedMemories`, and unsealed plaintext `priorTheaterPlans` flows straight into Stage 3 LLM context and `FallbackPolicy` (`repeat_prior_plan`), allowing tampered or cross-faction-poisoned `priorTheaterPlans` to inject crafted `objectives`/`notes` or mismatched faction IDs without failing closed.
* **How to Fix**: Strictly validate every `sealedMemories[powerId]` entry (exact keys `intelEnvelope`, `strategicEnvelope`, `priorTheaterPlans`; `priorTheaterPlans` entries matching `TheaterPlanBundle` with `major_power_id === powerId`, `theater_command_id === theaterId`, and zero unknown keys), plus element shapes for `staffDispatches` and `roleTelemetry`.

### [🟡 Major] CODE-048: Unchecked Extra Keys on `CliSessionFile.scenarioSource`
* **Location**: `packages/llm-orchestrator/src/node/cli_session.ts:83-96` (`isValidScenarioSource`)
* **Contributing Lenses**: `authenticity / security / general / agentic_security`
* **Verbatim Evidence**:
  ```ts
  if (candidate.kind === "directory_path") {
    return typeof candidate.path === "string" && candidate.path.trim().length > 0;
  }
  ```
* **What's Wrong**: Unlike `validateReplayStream` and `validateSessionCheckpoints`, `isValidScenarioSource` omits `Object.keys(candidate).length === 2`, accepting unknown keys that later fail inside Rust `ScenarioLoadSource` (`#[serde(deny_unknown_fields)]`) as `ENGINE_TRANSPORT_ERROR` (exit `1`) instead of `SESSION_INTEGRITY_ERROR` (exit `2`).
* **How to Fix**: Enforce `Object.keys(candidate).length === 2` on both `directory_path` and `open_hex_archive_base64` branches.

### [🟡 Major] CODE-049: Space-Before-Dot Evasion of Windows Reserved Device Stem Denylist
* **Location**: `packages/llm-orchestrator/src/node/fs_storage.ts:119-125` (`validateStorageKeySegments`)
* **Contributing Lenses**: `security`
* **Verbatim Evidence**:
  ```ts
  const dotIndex = segment.indexOf(".");
  const baseStem = (dotIndex >= 0 ? segment.slice(0, dotIndex) : segment).toUpperCase();
  if (WINDOWS_RESERVED_STEMS.has(baseStem)) {
  ```
* **What's Wrong**: Win32 path normalization (`RtlIsDosDeviceName_U`) strips trailing spaces before the first dot, so keys such as `"CON .json"` or `"NUL .save"` evade `WINDOWS_RESERVED_STEMS.has("CON ")` and resolve to Windows DOS device objects (`\\.\CON`, `\\.\NUL`).
* **How to Fix**: Use `.trimEnd().toUpperCase()` on the pre-dot stem (and consider also rejecting superscript `COM¹`–`COM³` / `LPT¹`–`LPT³`).

### [🟡 Major] CODE-050: Containment Check `startsWith("..")` Breaks Valid `..`-Prefixed Keys and Static Assets
* **Location**: `packages/llm-orchestrator/src/node/fs_storage.ts:129-135` (`isContainedWithinRoot`) and `src/node/launcher_server.ts:494-501` (`handleStaticAssetRequest`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
  function isContainedWithinRoot(realRoot: string, candidateRealPath: string): boolean {
    const relativePath = path.relative(realRoot, candidateRealPath);
    return (
      relativePath === "" ||
      (!relativePath.startsWith("..") && !path.isAbsolute(relativePath))
    );
  }
  ```
* **What's Wrong**: `writeBytesAtomic("..cache/state.json", bytes)` succeeds and `listKeys()` returns it, yet every subsequent read/write/delete fails permanently with `STORAGE_IO_ERROR` because `path.relative` yields `"..cache"`, matching `startsWith("..")`. `launcher_server.ts` identically returns HTTP `403` for valid in-root files like `GET /..bundle.js`.
* **How to Fix**: Replace `relativePath.startsWith("..")` with `relativePath === ".." || relativePath.startsWith(\`..${path.sep}\`)` in both modules.

### [🟡 Major] CODE-051: Empty Non-Allowlisted `catch` Branch Silently Swallows Directory `fsync` I/O Errors
* **Location**: `packages/llm-orchestrator/src/node/fs_storage.ts:48-56, 245-263` (`IGNORED_DIR_FSYNC_ERROR_CODES`, `syncParentDirectoryBestEffort`)
* **Contributing Lenses**: `authenticity / runtime_resilience / contract_readability`
* **Verbatim Evidence**:
  ```ts
  } catch (caughtError) {
    const code = getErrnoCode(caughtError);
    if (!IGNORED_DIR_FSYNC_ERROR_CODES.has(code)) {
      // Ignore best-effort directory fsync failures on filesystems that do not support it.
    }
  }
  ```
* **What's Wrong**: The negated `if` block is empty, silently swallowing genuine durability/I/O errors (`EIO`, `ENOSPC`, `EROFS`) outside `IGNORED_DIR_FSYNC_ERROR_CODES` and leaving the allowlist set dead code.
* **How to Fix**: Propagate non-allowlisted `fsync` errors so `writeBytesAtomic` fails closed on real I/O failures (or remove the dead check with an accurate comment if full suppression is intended).

### [🟡 Major] CODE-052: `GET /api/llm/proxy` Without `Origin` Returns `403` Instead of `405 Method Not Allowed`
* **Location**: `packages/llm-orchestrator/src/node/launcher_proxy.ts:136-168` (`validateProxyTransportHeaders`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
  const originHeader = getSingleHeaderValue(request.headers, "origin");
  if (originHeader !== expectedOrigin) {
    return {
      statusCode: 403,
      error: createOrchestratorError(
  ```
* **What's Wrong**: Same-origin `GET` requests omit `Origin` per the Fetch specification. Checking `originHeader !== expectedOrigin` before `request.method !== "POST"` causes `GET /api/llm/proxy` with a valid `Host` header to return `403` instead of `405` (`design.md` §2.3.3).
* **How to Fix**: Reject present-but-mismatched `Origin`/`Sec-Fetch-Site` with `403`, then reject `request.method !== "POST"` with `405`, and then require `originHeader === expectedOrigin` on `POST` (`403` when missing or `"null"`).

### [🟡 Major] CODE-053: Missing `"close"` / `shutdownSignal` Listeners and Disconnect Race in Proxy Body Handling
* **Location**: `packages/llm-orchestrator/src/node/launcher_proxy.ts:204-255, 571-590` (`readProxyRequestBodyWithCap`, `handleProxyLlmRequest`)
* **Contributing Lenses**: `runtime_resilience / general`
* **Verbatim Evidence**:
  ```ts
      request.on("data", onData);
      request.on("end", onEnd);
      request.on("error", onAbort);
      request.on("aborted", onAbort);
    });
  ```
* **What's Wrong**:
  1. `readProxyRequestBodyWithCap` relies on deprecated `"aborted"` and omits `request.on("close", ...)` (for `!request.complete`) and `context.shutdownSignal`, pinning chunks until `requestTimeout` (up to `300 s`).
  2. If the client closes its socket while `await readProxyRequestBodyWithCap(...)` resolves, `response` emits `"close"` before `handleProxyLlmRequest` attaches `onResponseClose` (`:585`), dispatching an un-aborted upstream `fetch` for an already-disconnected client.
* **How to Fix**: Register `request.on("close", () => { if (!request.complete) finish({ kind: "aborted" }); })` and a `context.shutdownSignal` abort listener (cleaning both up in `finish`), and after attaching listeners in `handleProxyLlmRequest`, abort and return early if `response.closed || response.destroyed || context.shutdownSignal.aborted || (!request.complete && request.closed)`.

### [🟡 Major] CODE-054: Disallowed `3xx` Redirect Rejection Leaves Upstream Response Body Uncanceled
* **Location**: `packages/llm-orchestrator/src/node/launcher_proxy.ts:618-665` (`handleProxyLlmRequest`)
* **Contributing Lenses**: `security / runtime_resilience`
* **Verbatim Evidence**:
  ```ts
  if (
    upstreamResponse.type === "opaqueredirect" ||
    (upstreamResponse.status >= 300 && upstreamResponse.status < 400)
  ) {
    ...
    writeProxyErrorResponse(...);
    return;
  }
  ```
* **What's Wrong**: Returning early on a blocked `3xx` redirect without calling `upstreamResponse.body?.cancel()` retains `undici` response buffers and sockets until GC or idle timeout.
* **How to Fix**: Call `await upstreamResponse.body?.cancel().catch(() => undefined);` before returning on the blocked redirect branch.

### [🟡 Major] CODE-055: Untested Streaming Upstream Response Byte-Cap and Network Error Redaction Paths
* **Location**: `packages/llm-orchestrator/src/node/launcher_proxy.ts:496-515, 729-743` (`readUpstreamResponseWithByteCap`, `handleProxyLlmRequest`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```ts
  async function readUpstreamResponseWithByteCap(
    upstreamResponse: Response,
    maxBytes: number
  ): Promise<OrchestratorResult<string>> {
  ```
* **What's Wrong**: `tests/launcher_proxy.test.js` covers post-read serialized envelope overflow, but never exercises streaming chunk overflow (`totalBytes > maxBytes` + `reader.cancel()`) or non-timeout `fetchFn` network rejections returning `502 PROVIDER_TRANSIENT_ERROR` with secret scrubbing.
* **How to Fix**: Add targeted unit tests covering streaming byte-cap cancellation and scrubbed network error responses.
* **Tests to Add**: Cases in `packages/llm-orchestrator/tests/launcher_proxy.test.js`.

### [🟡 Major] CODE-056: Root `lstat` Without `path.resolve` Lets Symlinked Roots With Trailing `/` or `/.` Bypass Symlink Rejection
* **Location**: `packages/llm-orchestrator/src/node/scenario_zip_packer.ts:150-165` (`collectArchiveFiles`), `src/node/launcher_server.ts:155`, `src/node/fs_storage.ts:326`
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```ts
  try {
    rootStat = await fs.promises.lstat(scenarioDirectory);
  } catch { ... }
  if (rootStat.isSymbolicLink() || !rootStat.isDirectory()) {
  ```
* **What's Wrong**: On POSIX, `lstat("/tmp/symlink_scenario/")` or `"/tmp/symlink_scenario/."` dereferences the symlink before inspecting metadata, returning `isSymbolicLink() === false` and bypassing root symlink rejection across all three modules.
* **How to Fix**: Normalize root paths with `path.resolve(...)` before calling `lstat` / `lstatSync` in `scenario_zip_packer.ts`, `launcher_server.ts`, and `fs_storage.ts`.

### [🟡 Major] CODE-057: Backpressured `stdin` Drain Listeners Trigger `SIGKILL` and Poison Transport During Graceful `shutdown()`
* **Location**: `packages/llm-orchestrator/src/node/stdio_transport.ts:296-325` (`createStdioEngineTransport`)
* **Contributing Lenses**: `runtime_resilience / general`
* **Verbatim Evidence**:
  ```ts
  const onStdinFailure = (): void => {
    cleanupDrainListeners();
    poisonAndKill(
      createOrchestratorError(
        "ENGINE_PROCESS_CRASHED",
  ```
* **What's Wrong**: When a large outbound write triggers `stdin` backpressure and `shutdown()` runs before `"drain"` fires, closing `child.stdin` or clean child exit triggers `onStdinFailure`, which is neither cleaned up in `shutdown()` nor guarded by `if (shuttingDown || poisonedReason !== null) return;`, sending `SIGKILL` and poisoning the transport during graceful shutdown.
* **How to Fix**: Track the active `cleanupDrainListeners` callback, call it inside `shutdown()` and `poisonAndKill()`, and return early from `onStdinFailure` when `shuttingDown || poisonedReason !== null`.

### [🟡 Major] CODE-058: Oversized 178-Line `runCli` Inlining All Five Subcommand Parsers
* **Location**: `packages/llm-orchestrator/src/node/cli.ts:59-236` (`runCli`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  export async function runCli(
    argumentsList: readonly string[],
    runtimeIo?: CliRuntimeIo
  ): Promise<number> {
  ```
* **What's Wrong**: `runCli` inlines five `parseArgs` definitions and option mappings inside one 178-line function (`AGENTS.md` Layout).
* **How to Fix**: Extract per-subcommand parser/dispatcher helpers or a declarative parser table.

### [🟡 Major] CODE-059: Multiple Unrelated Responsibilities Combined in `cli_commands.ts`
* **Location**: `packages/llm-orchestrator/src/node/cli_commands.ts:1-1405` (module)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  /**
   * Modular command handlers, scenario/transport builders, JSONL telemetry logging,
   * human-readable plain-text formatters, and deterministic exit-code mapping for
   * `open-hex-cli` (`run`, `inspect`, `step`, `replay`, `serve`) (`design.md` §2.3.5).
   */
  ```
* **What's Wrong**: One 1,405-line file mixes exit-code mapping, formatters, builders, JSONL logging, and all five subcommands (`AGENTS.md` Layout).
* **How to Fix**: Split into cohesive modules (shared CLI helpers/formatters, runtime setup, and subcommand handlers).

### [🟡 Major] CODE-060: Five Oversized Functions in `cli_commands.ts`
* **Location**: `packages/llm-orchestrator/src/node/cli_commands.ts:334-1405` (`prepareRuntimeConfigAndProviders`, `executeInspectCommand`, `executeStepCommand`, `executeRunCommand`, `executeServeCommand`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  export async function executeStepCommand(
    options: StepCommandOptions,
    io: ResolvedCliIo
  ): Promise<number> {
  ```
* **What's Wrong**: All five functions exceed one-screen readability: 113, 97, 353, 266, and 105 lines (`AGENTS.md` Layout).
* **How to Fix**: Decompose each handler into focused helpers for flag validation, loading, execution, output formatting, and abort waiting.

### [🟡 Major] CODE-061: Incomplete Doc Comments on Six Public Exports in `cli_commands.ts`
* **Location**: `packages/llm-orchestrator/src/node/cli_commands.ts:160-1304` (`mapErrorCodeToExitCode`, `executeInspectCommand`, `executeReplayCommand`, `executeStepCommand`, `executeRunCommand`, `executeServeCommand`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  /** Maps an `OrchestratorErrorCode` to its deterministic `open-hex-cli` exit code (`0`–`4`). */
  export function mapErrorCodeToExitCode(code: OrchestratorErrorCode): number {
  ```
* **What's Wrong**: Five command handlers only restate their names, and `mapErrorCodeToExitCode` inaccurately states ``(`0`–`4`)`` even though it only returns `1`–`4` (`AGENTS.md` Doc comments).
* **How to Fix**: Document inputs, side effects, and exit codes on all six exports, and correct `mapErrorCodeToExitCode` to `1`–`4`.

### [🟡 Major] CODE-062: Repeated Seed, Mode, and `preloadedRuntime` Validation Logic in `cli_commands.ts`
* **Location**: `packages/llm-orchestrator/src/node/cli_commands.ts:548-1160` (`executeInspectCommand`, `executeStepCommand`, `executeRunCommand`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  const runtime =
    preloadedRuntime ??
    (() => {
      const prepared = prepareRuntimeConfigAndProviders(modeRaw, options.config, io, () => liveRoleTopology!);
      if (!prepared.ok) { return prepared; }
      return prepared.value;
    })();
  ```
* **What's Wrong**: Seed defaulting/validation, `--mode` validation, and the `preloadedRuntime` fallback IIFE repeat across subcommands (`AGENTS.md` Layout).
* **How to Fix**: Extract `resolveAndValidateSeed`, `parseCliExecutionMode`, and `resolveRuntimeBundle`.

### [🟡 Major] CODE-063: Misleading `"Completed LLM turn"` Output in Default Fallback Mode
* **Location**: `packages/llm-orchestrator/src/node/cli_commands.ts:987` (`executeStepCommand`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  stepSummaryLine = `Completed LLM turn (${turnResult.value.sideId} / ${turnResult.value.majorPowerId}); state_hash=${latestStateHash}; ${nextCursor}`;
  ```
* **What's Wrong**: Default `step --run-llm-turn` runs in `"fallback"` mode (zero LLM calls), yet tells the operator an LLM turn completed.
* **How to Fix**: State clearly whether the turn ran in LLM, mock, or fallback mode (matching `executeRunCommand`).

### [🟡 Major] CODE-064: Copied `getErrnoCode` and ZIP Signature Check Helpers in `launcher_server.ts`
* **Location**: `packages/llm-orchestrator/src/node/launcher_server.ts:50-56, 244-250` (duplicated from `fs_storage.ts:59-65` and `cli_commands.ts:283-289`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  function getErrorCode(caughtError: unknown): string {
    if (typeof caughtError === "object" && caughtError !== null && "code" in caughtError) {
      const code = (caughtError as { readonly code?: unknown }).code;
      return typeof code === "string" ? code : "";
    }
    return "";
  }
  ```
* **What's Wrong**: Verbatim copies of `getErrnoCode` and the 4-byte `PK\x03\x04` signature check breach `AGENTS.md` Layout.
* **How to Fix**: Move both helpers into a shared Node utility module imported by all three callers.

### [🟡 Major] CODE-065: Oversized Functions and Repeated Path-Token Checks in `launcher_server.ts`
* **Location**: `packages/llm-orchestrator/src/node/launcher_server.ts:78-663` (`validateLauncherOptions`, `handleScenarioEndpoint`, `handleStaticAssetRequest`, `startLocalLauncherServer`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  function handleStaticAssetRequest(
    request: http.IncomingMessage,
    response: http.ServerResponse,
    webDistDir: string
  ): void {
  ```
* **What's Wrong**: All four functions span 98–178 lines, and `\0`/`\\`/`..` validation repeats three times inside `handleStaticAssetRequest` (`AGENTS.md` Layout).
* **How to Fix**: Extract path-token safety, static resolution/streaming, option validation, and pack-coalescing helpers.

### [🟡 Major] CODE-066: Incomplete `writeProxyErrorResponse` Doc Comment and Oversized Proxy Functions
* **Location**: `packages/llm-orchestrator/src/node/launcher_proxy.ts:93-105, 321-462, 521-750` (`writeProxyErrorResponse`, `validateProxyPayload`, `handleProxyLlmRequest`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  /** Writes a typed `ProxyErrorResponse` with `X-OpenHex-Proxy-Error: 1` and zero CORS headers. */
  export function writeProxyErrorResponse(
  ```
* **What's Wrong**: `writeProxyErrorResponse` omits `@param` descriptions and its `closeConnection` socket-destruction side effect; `validateProxyPayload` (~142 lines) and `handleProxyLlmRequest` (~230 lines) exceed one screen.
* **How to Fix**: Expand JSDoc on `writeProxyErrorResponse` and extract header/timeout/URL validation and upstream forwarding/envelope helpers.

### [🟡 Major] CODE-067: Config Loader Mixed With 129-Line Built-In Mock Provider in `cli_config.ts`
* **Location**: `packages/llm-orchestrator/src/node/cli_config.ts:1-6, 267-395` (`createBuiltInCliMockProvider`, module)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  export function createBuiltInCliMockProvider(
    getRoleTopology: () => RoleTopology,
    providerId = "cli_mock"
  ): LlmProviderAdapter {
  ```
* **What's Wrong**: Combines config file loading and mock LLM payload generation in one file, with a 129-line inline provider builder (`AGENTS.md` Layout).
* **How to Fix**: Move the mock provider into `cli_mock_provider.ts` and split archetype payload builders into small helpers.

### [🟡 Major] CODE-068: Incomplete Public Doc Comments in `cli_session.ts`
* **Location**: `packages/llm-orchestrator/src/node/cli_session.ts:321-351` (`readAndValidateCliSessionFile`, `writeCliSessionFileAtomic`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  /** Reads and validates a `CliSessionFile` from disk without reflecting malformed JSON excerpts. */
  export function readAndValidateCliSessionFile(
    sessionPath: string
  ): OrchestratorResult<CliSessionFile> {
  ```
* **What's Wrong**: Both public exports use one-line summaries omitting `@param`, `@returns`, and returned error codes (`SESSION_INTEGRITY_ERROR`, `STORAGE_IO_ERROR`).
* **How to Fix**: Document inputs, return values, and returned error codes matching `validateCliSessionFile`.

### [🟡 Major] CODE-069: 522-Line `createStdioEngineTransport` With Duplicated Queue-Draining Logic
* **Location**: `packages/llm-orchestrator/src/node/stdio_transport.ts:183-704` (`createStdioEngineTransport`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```ts
  export async function createStdioEngineTransport(
    options: StdioTransportOptions = {}
  ): Promise<OrchestratorResult<EngineTransport>> {
  ```
* **What's Wrong**: Almost the entire 704-line module resides inside one 522-line function, repeating `inFlight`/`pendingQueue` clearing across `poisonAndKill`, `pumpQueue`, and `shutdown` (`AGENTS.md` Layout).
* **How to Fix**: Extract helpers for stdout frame parsing, queue management (single `rejectAllPending(error)`), signal registration, and shutdown orchestration.

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| CODE-070 | `src/browser/coordinator.ts:2009-2023` (`runMatchLoop`) | `onTurnComplete` caught error message is emitted without `scrubSecrets`. | Run `reason` through `scrubSecrets(..., buildScrubContextFromConfig(config))`. |
| CODE-071 | `src/browser/provider_http.ts:105-147` (`buildCleanUpstreamHeaders`) | Supplying both `apiKey` and a differently named `extraHeaders` auth header sends two auth headers. | Reject dual-auth profiles in `config.ts` or omit `defaultAuthHeader` when `hasCustomAuthHeader` is true. |
| CODE-072 | `src/browser/provider_http.ts:268-277` (`readResponseBodyWithByteCap`) | When `response.body === null`, `arrayBuffer()` buffers before checking `maxBytes`. | Check `content-length` against `maxBytes` before calling `arrayBuffer()`. |
| CODE-073 | `src/browser/runtime_state.ts:122-124,345-347` | `isOpenForTurn` and `totalSpentTokens` are unused internal APIs. | Remove them, or wire `totalSpentTokens` into `runMatchLoop`. |
| CODE-074 | `src/browser/security.ts:432-441` (`validateOutboundUrl`) | Static error string passed through `scrubSecrets`, risking corrupted prose on short tokens (`?key=not`). | Return the static non-reflecting string directly without scrubbing it. |
| CODE-075 | `src/browser/security.ts:257-291,342-358` | `scrubJsonValueStrings` lacks cycle detection; `scrubSecrets` is `O(needles * segments)`. | Guard with a `WeakSet<object>` and bound inline URL needle extraction or use single-pass matching. |
| CODE-076 | `src/browser/wasm_transport.ts:354-369` (`recoverFromTrap`) | Does not check `poisonedReason !== null` before installing `freshInstance`. | Free untrapped `freshInstance` and settle waiters with `poisonedReason` if poisoned mid-recovery. |
| CODE-077 | `scripts/lint.mjs:789-795,859-863` | Unguarded `readdirSync`, `lstatSync`, and `readFileSync` can throw out of `lintPackage`. | Wrap in `try/catch` and append violation strings. |
| CODE-078 | `scripts/lint.mjs:896-898` (`main`) | Pass message cites unexplained internal ID `INV-5`. | Explain browser-hygiene and import-boundary checks in plain language. |
| CODE-079 | `scripts/lint.mjs:64-82` | `compareCodePoints` and `isPlainObject` duplicate `shared_helpers.ts` (pre-build constraint). | Add a one-line comment explaining the standalone pre-build copy (or share a tiny `.mjs` helper). |
| CODE-080 | `src/browser/coordinator_helpers.ts:358-360` | `formatStage3DispatchSummary` prints `"action(s)"`. | Use singular/plural phrasing (`1 operational action` vs. `N operational actions`). |
| CODE-081 | Internal browser exports (`config.ts`, `coordinator_helpers.ts`, `engine_wire.ts`, `provider_http.ts`, `runtime_state.ts`, `seat_executor.ts`, `security.ts`) | Thin one-line doc comments omit inputs, return values, and error codes (notably `validateProxyUrl`, `validateExecutionBaseInputs`, `mapWireEngineError`, `validateWireResponseEnvelope`, `ProviderCircuitBreaker`, `TurnTokenBudgetTracker`). | Expand JSDoc to document inputs, return values, transitions, and returned error codes. |
| CODE-082 | `constants.ts:177`, `security.ts:144,175`, `provider_http.ts:317,327`, `scripts/lint.mjs:757,765` | Isolated abbreviations/generic local names (`SECRET_QUERY_PARAM_SET`, `paramKey`, `code`, `result`, `parsed`, `stat`). | Rename to full descriptive terms (`SECRET_QUERY_PARAMETER_SET`, `parameterName`, `charCode`, `loweredHeaders`, `responseBody`, `configStat`, `parsedConfig`). |
| CODE-083 | `src/node/cli_commands.ts:1365-1404` (`executeServeCommand`) | `try/finally` calling `handle.close()` starts after `io.stdout`, risking a leaked listening socket. | Start `try { ... } finally { await handle.close(); }` immediately after binding `handle`. |
| CODE-084 | `src/node/cli_commands.ts:25,1333-1339` | Unused `CliRuntimeIo` import and hardcoded `290_000` ceiling. | Remove the unused import and reuse `MAX_CALL_TIMEOUT_MS`. |
| CODE-085 | `src/node/cli_commands.ts:760-775`, `src/node/cli_session.ts:318-338` | Operator JSON reads lack pre-read regular-file and byte-size bounds. | Verify `stat.isFile()` and enforce an explicit max byte cap before `readFileSync`. |
| CODE-086 | `src/node/cli_commands.ts:488-508,1289` | Single-line pipe-joined `inspect` output; `"Power turn N"` / `"1 checkpoints"` pluralization polish. | Print grouped summary lines for `inspect` and pluralize turn/checkpoint counts cleanly. |
| CODE-087 | `src/node/launcher_proxy.ts:418-425` (`validateProxyPayload`) | Caller-supplied `Content-Length` is not stripped before forwarding. | Strip `content-length` alongside `content-type` so the proxy owns request framing. |
| CODE-088 | `src/node/launcher_proxy.ts:469-515` (`readUpstreamResponseWithByteCap`) | Duplicates `readResponseBodyWithByteCap` from `src/browser/provider_http.ts:256-306`. | Export and reuse `readResponseBodyWithByteCap`. |
| CODE-089 | `src/node/launcher_server.ts:525-530` | Responses omit `X-Content-Type-Options: nosniff`. | Add `"X-Content-Type-Options": "nosniff"` on static, scenario, and JSON responses. |
| CODE-090 | `src/node/launcher_server.ts:292-345` (`handleScenarioEndpoint`) | Retains `inFlightPackPromise` after caching; skips `writableEnded`/`destroyed` check before `writeHead(200)`. | Clear `inFlightPackPromise = null` after caching and guard `writeHead(200)`. |
| CODE-091 | `src/node/scenario_zip_packer.ts:39-43,270` | `DiscoveredArchiveFile.expectedSize` is populated and never read. | Remove `expectedSize` (or assert `rawBytes.length === file.expectedSize`). |
| CODE-092 | `src/node/stdio_transport.ts:204-219,393-398,660-678` | `stderrTail` slab retention, un-detached `exit` listener on `shutdown()`, and uncapped 32-bit timeout options. | Copy tail bytes, detach `exit` listener in `finish()`, and cap timeout options at `2_147_483_647` ms. |
| CODE-093 | `src/node/stdio_transport.ts:57-63` | `isExistingExecutableFile` only checks `isFile()`, not executable permissions. | Rename to `isExistingRegularFile`. |
| CODE-094 | `src/node/fs_storage.ts:298-438`, `cli_session.ts:206-318`, `launcher_server.ts:59`, `scenario_zip_packer.ts:155-282` | `writeJsonStatus` comment says plain-text though it only sends JSON; three helpers mildly exceed one screen (113–141 lines). | Tighten the `writeJsonStatus` comment and optionally extract small inner helpers. |

---

## 3. Recommended Action Plan

1. **Phase 1 — Fix All 8 `🔴 Blocker` Defects First**:
   * **Security / `CINV-3`**: Scrub full bounded `upstream.bodyText` before `.slice(0, 256)` (`CODE-001`) and make `findForbiddenCredentialKeyDeep` fail-closed/iterative (`CODE-002`).
   * **Coordinator / `EngineTransport` Poisoning**: Separate untrusted Stage 3 LLM header mismatches from context-view `fatal_cinv2` (`CODE-003`), drop the stale `fromBank` branch in `buildScopedBriefForTheater` (`CODE-004`), and implement Case 3 post-mutation cancellation inside `executeIntelligenceSeat` (`CODE-005`).
   * **CLI & Stdio Framing**: Realpath-canonicalize `isDirectCliInvocation` (`CODE-006`), pass `profile.kind` to `createBuiltInCliMockProvider` (`CODE-007`), and move `pumpQueue()` after the trailing-byte check in `stdio_transport.ts` (`CODE-008`).
2. **Phase 2 — Fix High-Impact Security, Correctness & Resilience `🟡 Major` Findings**:
   * Fix Case 3 telemetry/token accounting (`CODE-009`), `fallbackOnlyPowers` validation (`CODE-010`), `runMajorPowerTurn` catch/poisoning (`CODE-011`), Stage 1 `getTheaterFowSlice` propagation (`CODE-012`), field-targeted LLM output scrubbing (`CODE-013`), `HALF_OPEN` probe abort handling (`CODE-014`), `buildScrubContextFromProfile` header preservation (`CODE-015`), redactor parser differentials (`CODE-016`), `validateOutboundUrl` & `validateProxyUrl` canonical checks (`CODE-017`, `CODE-018`), `providers` key parity (`CODE-019`), 32-bit timer caps (`CODE-020`), redirect body cancellation (`CODE-022`, `CODE-054`), chunked base64 encoding (`CODE-023`), malformed engine error envelope checks (`CODE-024`), WASM recovery post-await check (`CODE-025`), and AST linter aliasing/reflection guards (`CODE-026`).
   * Fix Node/CLI defects: `runCli` `try/catch` scoping & guarded `--log-jsonl` (`CODE-039`, `CODE-040`), `step` Case 3/pre-abort exit codes (`CODE-041`), duplicate checkpoint guard (`CODE-042`), invalid `--action-json` exit `2` (`CODE-043`), `--max-fallback-rate` empty string + JSON parity (`CODE-044`), non-primitive version formatting (`CODE-045`), `sealedMemories`/`priorTheaterPlans` and `scenarioSource` strict validation (`CODE-047`, `CODE-048`), Windows space-before-dot stem check (`CODE-049`), `..`-prefix containment (`CODE-050`), directory `fsync` error handling (`CODE-051`), proxy `405` ordering & disconnect race (`CODE-052`, `CODE-053`), `path.resolve` before root `lstat` (`CODE-056`), and `stdin` drain shutdown race (`CODE-057`).
   * Add missing test coverage (`CODE-021`, `CODE-046`, `CODE-055`) plus regression tests for every Phase 1–2 fix.
3. **Phase 3 — Address `AGENTS.md` Readability & Layout Majors and Nits**:
   * Refactor oversized modules/functions and extract shared helpers (`CODE-027`–`CODE-038`, `CODE-058`–`CODE-069`), fixing player-facing dispatch/CLI wording (`CODE-027`, `CODE-063`) and doc comments (`CODE-061`, `CODE-066`, `CODE-068`).
   * Resolve remaining `🟢 Nit` polish items (`CODE-070`–`CODE-094`) opportunistically during repair commits.
