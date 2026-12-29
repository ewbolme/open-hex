# Open-Hex Goal Progress

- **Status:** ACTIVE — Cut 7 (`llm_orchestrator`) `/sdd-egm-build` Step 4 Green Implementation **100% PASS** (`113/113` tests + `16/16` real Windows NTFS junction tests + AST `lint` + `pnpm -r build` + `xtask check` + live offline `open-hex-cli` playable probe against `open-hex-stdio-host.exe`); Confirmation 2 approved (`DEC-066`), starting Step 5 7-lens Code Critic Swarm Iteration 1
- **Timestamp:** 2026-12-29T10:42:00-06:00 (`2026-12-29T16:42:00Z`)
- **Branch:** `goal-mode` (Cut 7 starting revision `c87bc85`)
- **Goal Starting Revision:** `34e307ae8fa875fc06806dafe28199ff6e4997ca`
- **Cut 7 (`llm_orchestrator`) Starting Revision:** `c87bc85`
- **Last Completed Cut:** Cut 6 `agent_prompts_and_memory` (`VERIFIED` @ `c87bc85`; `138/138` unit tests + `12/12` Windows NTFS junction tests, `lint` PASS, `pnpm -r build` PASS, `xtask check` PASS, Code Critic Iter 4 `APPROVED` `0/3/0`)
- **Current Cut:** Cut 7 `llm_orchestrator` (depends on `sim_core`, `fog_of_war`, `tactical_executor`, `agent_prompts_and_memory` — all `VERIFIED`)
- **Current Phase:** `/sdd-egm-build llm_orchestrator` Step 4 Confirmation 2 (`DEC-066`) -> Step 5 Code Critic Swarm Iteration 1
- **Active Subagent for Reuse:** `red_worker_id = e76f1941-c364-4e43-a84c-55d0cd7937ec`; `green_worker_id = 96e2dc51-941f-4fcb-95fd-3b0e530f8f1a` *(Step 5 repairs spawn fresh `sdd_egm_green_implementer`)*
- **Test Lock State:** LOCKED (`--test-dir packages/llm-orchestrator/tests`, `20` files; `LOCK_DIGEST = 6d097ebb5e9014bde32bed545389a4b93013ac99e8513f5918c50763eebf4eb3`, `LOCK_COMMIT = 8ba6fe23`, `TEST_LOCK_VERIFIED`)
- **Last Local Commit:** `8ba6fe2` *(committing verified Green implementation & pushing to `origin/goal-mode` now)*
- **Generated ABI Version:** `PROTOCOL_ABI_VERSION = 5fabccb3b5f90f8b41c02665e2a8e84efaf99bdd43df56b0d027500ee34bda5a` (151 files across 21 root DTOs in `packages/protocol-types/generated/` + `crates/tactical_executor/src/protocol_abi.rs`)
- **Decision Ledger:** `docs/openspec/elephant-decisions.md` (`DEC-001`–`DEC-066`; next ID **`DEC-067`**)

---

## Latest Quota Guard Reading (`C:\Users\ericw\.gemini\bin\agy usage --json`)

- **Checked At:** `2026-12-29T10:37:02-06:00` (`2026-12-29T16:37:02Z`) — **ALL POOLS > 10% (CLEAR TO PROCEED)**
  - `gemini-weekly`: **`52.5%` remaining** (`0.52509`), resets `2026-12-31T22:00:39Z`
  - `gemini-5h`: **`85.8%` remaining** (`0.85790`), resets `2026-12-29T20:38:26Z`
  - `3p-weekly`: `100.0%` remaining
  - `3p-5h`: `100.0%` remaining

---

## Reconciled Section 5 Dependency-Ordered Checklist (6 / 17 Completed)

| # | Cut Slug | Depends On | Reconciled Status | Key Paths / Verification Notes |
| :-: | :--- | :--- | :--- | :--- |
| 1 | `scenario_schema` | None | **Completed & Verified (`VERIFIED`)** | `crates/scenario_schema`, `crates/xtask`, `packages/protocol-types` (`9612b6d`; `52+` native + `14` CLI + `5/5` Windows NTFS junction tests PASS) |
| 2 | `sim_core` | `scenario_schema` | **Completed & Verified (`VERIFIED`)** | `crates/sim_core`, `crates/xtask`, `packages/protocol-types` (`8e2b4f1`; native + `wasm32` parity PASS) |
| 3 | `fog_of_war` | `sim_core` | **Completed & Verified (`VERIFIED`)** | `crates/fog_of_war`, `crates/xtask`, `packages/protocol-types` (`a835662`; native + `wasm32` parity + `testkit` `ReferenceEngine` PASS) |
| 4 | `ground_and_supply` | `sim_core`, `fog_of_war` | **Completed & Verified (`VERIFIED`)** | `crates/ground_and_supply` (`4d970a5`; `93/93` native + `4/4` `wasm32`, Code Critic Iter 2 `APPROVED` `0/0/0`) |
| 5 | `tactical_executor` | `sim_core`, `fog_of_war`, `ground_and_supply` | **Completed & Verified (`VERIFIED`)** | `crates/tactical_executor`, `crates/xtask`, `packages/protocol-types` (`0dc0896`; `95/95` native+stdio, `3/3` `wasm32`, `28/28` `xtask` [+ `5/5` NTFS junction], Code Critic Iter 2 `APPROVED` `0/0/1` + `CODE-019` narrow re-check `PASS`) |
| 6 | `agent_prompts_and_memory` | `sim_core`, `fog_of_war`, `tactical_executor` | **Completed & Verified (`VERIFIED`)** | `packages/agent-prompts-and-memory` (`c87bc85`; `138/138` unit tests + `12/12` Windows NTFS junction tests, AST `lint` PASS, `xtask check` PASS, Code Critic Iter 4 `APPROVED` `0/3/0`) |
| 7 | `llm_orchestrator` | `sim_core`, `fog_of_war`, `tactical_executor`, `agent_prompts_and_memory` | **In Progress — `/sdd-egm-build` (Step 2.3 Red Commit -> Step 3 Test Rigor Audit)** *(first playable CLI land-only vertical slice)* | `docs/openspec/specs/llm_orchestrator/design.md` (3 Goldfish reviews `REV-001`–`REV-115` complete, `DEC-056`–`DEC-060`, human native Gemini retained); `packages/llm-orchestrator` (`54` Red tests across `6` test files + `7` stub/config files) |
| 8 | `economy_and_production` | `sim_core`, `fog_of_war` | Pending *(also unblocked in Rust DAG)* | `crates/economy_and_supply` / `docs/openspec/specs/economy_and_production/` |
| 9 | `campaign_and_events` | `sim_core`, `fog_of_war` | Pending *(also unblocked in Rust DAG)* | `docs/openspec/specs/campaign_and_events/` |
| 10 | `naval_and_air_ops` | `sim_core`, `fog_of_war`, `ground_and_supply` | Pending *(also unblocked in Rust DAG)* | `docs/openspec/specs/naval_and_air_ops/` |
| 11 | `turn_engine` | `sim_core`, `fog_of_war`, `ground_and_supply`, `economy_and_production`, `campaign_and_events`, `naval_and_air_ops` | Pending *(full multi-domain turn loop)* | `docs/openspec/specs/turn_engine/` |
| 12 | `match_protocol` | `turn_engine` | Pending | `docs/openspec/specs/match_protocol/` |
| 13 | `standard_ai` | `turn_engine`, `tactical_executor` | Pending | `docs/openspec/specs/standard_ai/` |
| 14 | `wasm_bridge` | `scenario_schema`, `turn_engine`, `match_protocol`, `tactical_executor`, `standard_ai` | Pending *(prerequisite: verify/install `wasm-pack` on `PATH`)* | `crates/wasm_bridge`, `packages/wasm-bridge`, `docs/openspec/specs/wasm_bridge/` |
| 15 | `map_renderer` | `wasm_bridge` | Pending | `docs/openspec/specs/map_renderer/` |
| 16 | `web_client` | `wasm_bridge`, `llm_orchestrator`, `map_renderer` | Pending *(first playable browser UI)* | `docs/openspec/specs/web_client/` |
| 17 | `europe_atlantic_scenario` | `scenario_schema` | Pending *(also unblocked in DAG; final 1939 scenario pack)* | `scenarios/europe_atlantic`, `docs/openspec/specs/europe_atlantic_scenario/` |

---

## Cut 7 (`llm_orchestrator`) Build Checkpoint

- **Design Contract:** `docs/openspec/specs/llm_orchestrator/design.md` (3 Goldfish reviews `REV-001`–`REV-115` triaged, `DEC-055`–`DEC-060`, human native Google Gemini adapter retained, concordance lint `0`, workspace health `PASS`).
- **Implementation Deferrals Carried to Green Build (9 items):** `REV-034` (`{ shell: false }`), `REV-035` (`util.parseArgs({ strict: true })` & pure-JS IEEE CRC-32 / feature-detected `zlib.crc32`), `REV-036` (`AbortSignal.any`/`AbortSignal.timeout`), `REV-037` (`finishReason === "length"` retry hint), `REV-038` (best-effort POSIX parent-dir `fsync`), `REV-073` (non-regex literal replacement in `scrubSecrets`), `REV-074` (`"wx"` temp file open flag), `REV-075` (Cut 7 browser-API allowlist in AST `scripts/lint.mjs`), `REV-108` (pre-read `lstat.size`/depth/entry caps in `packScenarioDirToOpenHexBytes`).
- **Red Target Production Stubs/Config (`<target_production_files>` seed — 7 files):**
  - `packages/llm-orchestrator/package.json`
  - `packages/llm-orchestrator/tsconfig.browser.json`
  - `packages/llm-orchestrator/tsconfig.node.json`
  - `packages/llm-orchestrator/src/browser/index.ts`
  - `packages/llm-orchestrator/src/node/index.ts`
  - `packages/llm-orchestrator/src/node/cli.ts`
  - `packages/llm-orchestrator/scripts/lint.mjs`
- **Red Test Baseline (`<target_test_files>` — 6 files, `54` tests across `19` suites):**
  - `packages/llm-orchestrator/tests/fixtures.js`
  - `packages/llm-orchestrator/tests/config_and_transport.test.js`
  - `packages/llm-orchestrator/tests/coordinator_and_retries.test.js`
  - `packages/llm-orchestrator/tests/launcher_proxy_and_zip.test.js`
  - `packages/llm-orchestrator/tests/stdio_wasm_and_storage.test.js`
  - `packages/llm-orchestrator/tests/cli_and_hygiene.test.js`
- **Prerequisites Verified:** `open-hex-stdio-host.exe` built (`CARGO_BUILD_JOBS=8` / `-j 8`), `pnpm install --offline` passes (`DEC-060`), `pnpm --filter @open-hex/llm-orchestrator build` passes exit `0`, `pnpm --filter @open-hex/llm-orchestrator test` fails True Red (`53/54` fail on `NOT_IMPLEMENTED`, `1/54` passes on normative constants parity), `pnpm --filter @open-hex/llm-orchestrator lint` fails True Red (`LINT STUB: NOT_IMPLEMENTED`).

---

## Tracked Cross-Cut Notes & Standing Environment Rules

1. **Workspace `serde_json` Pin (`DEC-016`, `DEC-033`, `DEC-037`, `CODE-003`):** Root `Cargo.toml:13` pins `serde_json = "1.0.154"`. Upgrade to `>= 1.0.157` in a dedicated cross-cut dependency maintenance commit when ready.
2. **Cut 14 Prerequisite (`wasm-pack`):** Verify/install `wasm-pack` on `PATH` before `/sdd-egm-build wasm_bridge`.
3. **User Session Directives & Windows Tooling:**
   - **Rust Build Parallelism Cap (`-j 8`):** Always set `CARGO_BUILD_JOBS=8` and pass `-j 8` on every `cargo` command (wrapped with VS BuildTools `vcvars64.bat` in sandboxed native calls).
   - **Clean Single Commands for `BypassSandbox: true`:** `git add`, `git commit`, `git push`, `C:\Users\ericw\.gemini\bin\agy usage --json`, `pnpm install`/`add`/`remove`/`update`, and Windows NTFS junction/symlink tests must each run as separate single clean literal commands.
   - **Repository Rules:** Always pass `RepoRulesFiles: ["AGENTS.md"]` + verbatim `DefaultRules` to SDD-EGM workers and auditors.
   - **Remote Push Policy:** Push verified commits to `origin/goal-mode`; keep pure-test Red baseline commits local until Green passes so `--amend` never rewrites pushed history.

---

## Exact Next Action (On Quota Wake-Up)

1. Recheck all quota pools via `C:\Users\ericw\.gemini\bin\agy usage --json` (`BypassSandbox: true`). Resume ONLY if every pool is `> 10%`; otherwise stay paused and schedule the next check.
2. Run `sdd_egm_test_diff_index.py` Iteration 4 over the 4 modified test files (`test_repair_cut7_iter4.diff`, `--clean-audited-file clean_audited_tests_cut7.json`), commit the 4 remediated test files (`test(llm_orchestrator): remediate test audit iteration 3 findings`), write `<scratch>/prior_test_audit_context_cut7_iter4.md`, and dispatch fresh `sdd_egm_synthesizer_test_audit` Iteration 4 (`Model: "Gemini Helium (XHigh)"`) over strictly those 4 files (`16` untouched files `"unchanged"`).
3. On Test Audit `APPROVED`, record Confirmation 1 (`DEC-064`), snapshot `.test_lock.json` (`--test-dir packages/llm-orchestrator/tests`), and dispatch `sdd_egm_green_implementer` (`Model: "Gemini Neon (XHigh)"`, carrying the 9 `[DEFERRED_TO_IMPLEMENTATION]` items `REV-034`–`REV-038`, `REV-073`–`REV-075`, `REV-108` + `RepoRulesFiles: ["AGENTS.md"]` + verbatim `DefaultRules`).
4. Verify `.test_lock.json`, `pnpm install --offline`, `pnpm -r build`, `pnpm --filter @open-hex/llm-orchestrator test` (`100%` pass), Windows symlink/junction tests (`BypassSandbox: true`), `pnpm --filter @open-hex/llm-orchestrator lint`, `xtask check` (`CARGO_BUILD_JOBS=8` / `-j 8`), AND run the live offline Cut 7 playable CLI probe against `open-hex-stdio-host.exe` (`inspect`, `step`, `run --mode mock --turns 2 --replay-verify --log-jsonl`, `replay`) -> Step 5 Code Critic -> Step 6 Finalization (`VERIFIED`) -> continue sequentially through Cuts 8–17!
