# Open-Hex Goal Progress

- **Status:** ACTIVE — Cut 7 (`llm_orchestrator`) `/sdd-egm-build` Step 5 Code Critic Iteration 2 **`APPROVED`** (`0` Blockers, `15` Majors, `16` Nits; `90/94` Iter 1 findings `RESOLVED` including all `8` Blockers; `0` compactions; all `44/44` files clean full-audited). Accepted all 31 findings (`DEC-068`); executing compact Step 5 Repair Round 2 -> delta Code Critic Iteration 3 -> Step 6 Finalization.
- **Timestamp:** 2026-12-29T12:52:00-06:00 (`2026-12-29T18:52:00Z`)
- **Branch:** `goal-mode` (Cut 7 starting revision `c87bc85`)
- **Goal Starting Revision:** `34e307ae8fa875fc06806dafe28199ff6e4997ca`
- **Cut 7 (`llm_orchestrator`) Starting Revision:** `c87bc85`
- **Last Completed Cut:** Cut 6 `agent_prompts_and_memory` (`VERIFIED` @ `c87bc85`; `138/138` unit tests + `12/12` Windows NTFS junction tests, `lint` PASS, `pnpm -r build` PASS, `xtask check` PASS, Code Critic Iter 4 `APPROVED` `0/3/0`)
- **Current Cut:** Cut 7 `llm_orchestrator` (depends on `sim_core`, `fog_of_war`, `tactical_executor`, `agent_prompts_and_memory` — all `VERIFIED`)
- **Current Phase:** `/sdd-egm-build llm_orchestrator` Step 5 Repair Round 2 (`DEC-068`: 15 Majors + 16 Nits accepted -> additive Red -> single-pass fresh Green -> delta Code Critic Iteration 3)
- **Test Lock State:** LOCKED (`--test-dir packages/llm-orchestrator/tests`, `20` files, `169` tests; `LOCK_DIGEST = 8a4e27ef15eed826db56aa90007d3796d7e2187360c7a2c3c8700730e00d62ee`, `LOCK_COMMIT = cd640283`, `TEST_LOCK_VERIFIED`) — about to unlock for Step 5.3a strictly-additive Red
- **Last Local Commit:** `9114e27` (synced to `origin/goal-mode`; about to commit Code Critic Iter 2 report + `DEC-068` as Repair Round 2 starting baseline)
- **Generated ABI Version:** `PROTOCOL_ABI_VERSION = 5fabccb3b5f90f8b41c02665e2a8e84efaf99bdd43df56b0d027500ee34bda5a` (151 files across 21 root DTOs in `packages/protocol-types/generated/` + `crates/tactical_executor/src/protocol_abi.rs`)
- **Decision Ledger:** `docs/openspec/elephant-decisions.md` (`DEC-001`–`DEC-068`; next ID **`DEC-069`**)

---

## Latest Quota Guard Reading (`C:\Users\ericw\.gemini\bin\agy usage --json`)

- **Checked At:** `2026-12-29T12:50:01-06:00` (`2026-12-29T18:50:01Z`) — **ALL POOLS > 10% (CLEAR TO PROCEED)**
  - `gemini-weekly`: **`39.7%` remaining** (`0.39727`), resets `2026-12-31T22:00:39Z`
  - `gemini-5h`: **`37.2%` remaining** (`0.37201`), resets `2026-12-29T20:38:26Z`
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
| 7 | `llm_orchestrator` | `sim_core`, `fog_of_war`, `tactical_executor`, `agent_prompts_and_memory` | **In Progress — `/sdd-egm-build` Step 5 Repair Round 2 (`DEC-068`) -> Code Critic Iter 3** *(first playable CLI land-only vertical slice)* | `docs/openspec/specs/llm_orchestrator/design.md` (`DEC-055`–`DEC-068`, native Gemini retained); `packages/llm-orchestrator` (`44` prod/config files, `20` test/helper files, `169/169` unit + `29/29` Windows NTFS junction tests PASS, Code Critic Iter 2 `APPROVED` `0/15/16`) |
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

## Tracked Cross-Cut Notes & Standing Environment Rules

1. **Workspace `serde_json` Pin (`DEC-016`, `DEC-033`, `DEC-037`, `CODE-003`):** Root `Cargo.toml:13` pins `serde_json = "1.0.154"`. Upgrade to `>= 1.0.157` in a dedicated cross-cut dependency maintenance commit when ready.
2. **Cut 14 Prerequisite (`wasm-pack`):** Verify/install `wasm-pack` on `PATH` before `/sdd-egm-build wasm_bridge`.
3. **Cut 7 Human Playtest Checklist Pending:** Manual opt-in live cloud/local LLM playtests in `docs/openspec/specs/llm_orchestrator/design.md` §4.3.3 #2 (`--mode llm` against real Gemini/OpenAI/Anthropic/Ollama endpoints and live `open-hex-cli serve` browser checks) remain pending human acceptance (no unapproved paid calls).
4. **User Session Directives & Windows Tooling:**
   - **Rust Build Parallelism Cap (`-j 8`):** Always set `CARGO_BUILD_JOBS=8` and pass `-j 8` on every `cargo` command (wrapped with VS BuildTools `vcvars64.bat` in sandboxed native calls).
   - **Clean Single Commands for `BypassSandbox: true`:** `git add`, `git commit`, `git push`, `C:\Users\ericw\.gemini\bin\agy usage --json`, `pnpm install`/`add`/`remove`/`update`, and Windows NTFS junction/symlink tests must each run as separate single clean literal commands.
   - **Repository Rules:** Always pass `RepoRulesFiles: ["AGENTS.md"]` + verbatim `DefaultRules` to SDD-EGM workers and auditors.
   - **Remote Push Policy:** Push verified commits to `origin/goal-mode`; keep pure-test Red baseline commits local until Green passes so `--amend` never rewrites pushed history.

---

## Exact Next Action

1. Commit `docs/openspec/specs/llm_orchestrator/code_critic_report.md`, `docs/openspec/elephant-decisions.md` (`DEC-068`), and `docs/openspec/goal-progress.md` to establish the exact Repair Round 2 starting revision, and push to `origin/goal-mode`.
2. Unlock `.test_lock.json`, dispatch fresh `sdd_egm_red_implementer` (`Model: "Gemini Neon (XHigh)"`) for Step 5.3a strictly-additive Red regression tests covering `CODE-001`–`CODE-012`, `CODE-017`, `CODE-018`, `CODE-020`, `CODE-022`, `CODE-023`, verify True Red + `0` edits to existing 169 passing tests, commit locally, and re-seal `.test_lock.json`.
3. Dispatch one fresh `sdd_egm_green_implementer` (`Model: "Gemini Neon (XHigh)"`) to apply all 31 fixes (`CODE-001`–`CODE-031`), verify `.test_lock.json` + full `Step 4a` suite + Windows NTFS junction tests + AST `lint` + `pnpm -r build` + `xtask check` (`-j 8`) + live offline playable CLI probe against `open-hex-stdio-host.exe`, commit & push, and run delta `sdd_egm_synthesizer_code_critic` Iteration 3 -> Step 6 Finalization (`VERIFIED`) -> start Cut 8 (`economy_and_production`).
