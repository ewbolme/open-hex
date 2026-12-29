# Open-Hex Goal Progress

- **Status:** ACTIVE — Cut 8 (`economy_and_production`) Goldfish Design Review completed across 3 full 7-lens iterations (`105` total decisions `REV-001`–`REV-105`, `0` unresolved blockers, `DEC-073`; concordance lint `0`, workspace health `PASS`). Entering `/sdd-egm-build economy_and_production` Step 2 Red Phase.
- **Timestamp:** 2026-12-29T15:03:15-06:00 (`2026-12-29T21:03:15Z`)
- **Branch:** `goal-mode`
- **Goal Starting Revision:** `34e307ae8fa875fc06806dafe28199ff6e4997ca`
- **Last Completed Cut:** Cut 7 `llm_orchestrator` (`VERIFIED` @ `e8896e6`; `185/185` unit tests + `46/46` Windows NTFS junction/symlink tests + live offline playable CLI probe against `open-hex-stdio-host.exe` + AST `lint` PASS + `pnpm -r build` PASS + `xtask check` PASS, Code Critic Iter 3 `APPROVED` `0/0/3`, all `45/45` files clean full-audited)
- **Current Cut:** Cut 8 `economy_and_production` (starting revision `e8896e6`; depends on `sim_core`, `fog_of_war` — both `VERIFIED`)
- **Current Phase:** `/sdd-egm-build economy_and_production` — Step 2 Red Phase (after committing Iter 3 remediation)
- **Active Workers:** None
- **Test Lock State:** UNLOCKED (no active test lock)
- **Last Local Commit:** Pending Cut 8 Iter 3 remediation commit (prior `07a89e2` synced to `origin/goal-mode`)
- **Generated ABI Version:** `PROTOCOL_ABI_VERSION = 5fabccb3b5f90f8b41c02665e2a8e84efaf99bdd43df56b0d027500ee34bda5a` (151 files across 21 root DTOs in `packages/protocol-types/generated/` + `crates/tactical_executor/src/protocol_abi.rs`)
- **Decision Ledger:** `docs/openspec/elephant-decisions.md` (`DEC-001`–`DEC-073`; next ID **`DEC-074`**)

---

## Latest Quota Guard Reading (`C:\Users\ericw\.gemini\bin\agy usage --json`)

- **Checked At:** `2026-12-29T15:03:05-06:00` (`2026-12-29T21:03:05Z`) — **OK (ALL POOLS > 10%)**
  - `gemini-5h`: **`89.66%` remaining** (`0.89656`), resets `2026-12-30T01:38:26Z`
  - `gemini-weekly`: **`28.26%` remaining** (`0.28257`), resets `2026-12-31T22:00:39Z`
  - `3p-weekly`: `100.0%` remaining
  - `3p-5h`: `100.0%` remaining

---

## Reconciled Section 5 Dependency-Ordered Checklist (7 / 17 Completed)

| # | Cut Slug | Depends On | Reconciled Status | Key Paths / Verification Notes |
| :-: | :--- | :--- | :--- | :--- |
| 1 | `scenario_schema` | None | **Completed & Verified (`VERIFIED`)** | `crates/scenario_schema`, `crates/xtask`, `packages/protocol-types` (`9612b6d`) |
| 2 | `sim_core` | `scenario_schema` | **Completed & Verified (`VERIFIED`)** | `crates/sim_core`, `crates/xtask`, `packages/protocol-types` (`8e2b4f1`) |
| 3 | `fog_of_war` | `sim_core` | **Completed & Verified (`VERIFIED`)** | `crates/fog_of_war`, `crates/xtask`, `packages/protocol-types` (`a835662`) |
| 4 | `ground_and_supply` | `sim_core`, `fog_of_war` | **Completed & Verified (`VERIFIED`)** | `crates/ground_and_supply` (`4d970a5`; `93/93` native + `4/4` `wasm32`) |
| 5 | `tactical_executor` | `sim_core`, `fog_of_war`, `ground_and_supply` | **Completed & Verified (`VERIFIED`)** | `crates/tactical_executor`, `crates/xtask`, `packages/protocol-types` (`0dc0896`) |
| 6 | `agent_prompts_and_memory` | `sim_core`, `fog_of_war`, `tactical_executor` | **Completed & Verified (`VERIFIED`)** | `packages/agent-prompts-and-memory` (`c87bc85`; `138/138` unit + `12/12` junction tests) |
| 7 | `llm_orchestrator` | `sim_core`, `fog_of_war`, `tactical_executor`, `agent_prompts_and_memory` | **Completed & Verified (`VERIFIED`)** *(first playable CLI land-only vertical slice)* | `packages/llm-orchestrator` (`e8896e6`; `185/185` unit + `46/46` Windows NTFS junction tests + live offline CLI probe PASS, Code Critic Iter 3 `APPROVED` `0/0/3`, native Gemini `DEC-057`) |
| 8 | `economy_and_production` | `sim_core`, `fog_of_war` | **In Progress — `/sdd-egm-build` Step 2 Red Phase** | `docs/openspec/specs/economy_and_production/{design.md,goldfish_review_report.md,review_triage_log.md}` (`DEC-070`–`DEC-073`; 105 review decisions, 0 blockers, lint `0`, health `PASS`) |
| 9 | `campaign_and_events` | `sim_core`, `fog_of_war` | Pending | `docs/openspec/specs/campaign_and_events/` |
| 10 | `naval_and_air_ops` | `sim_core`, `fog_of_war`, `ground_and_supply` | Pending | `docs/openspec/specs/naval_and_air_ops/` |
| 11 | `turn_engine` | `sim_core`, `fog_of_war`, `ground_and_supply`, `economy_and_production`, `campaign_and_events`, `naval_and_air_ops` | Pending | `docs/openspec/specs/turn_engine/` |
| 12 | `match_protocol` | `turn_engine` | Pending | `docs/openspec/specs/match_protocol/` |
| 13 | `standard_ai` | `turn_engine`, `tactical_executor` | Pending | `docs/openspec/specs/standard_ai/` |
| 14 | `wasm_bridge` | `scenario_schema`, `turn_engine`, `match_protocol`, `tactical_executor`, `standard_ai` | Pending *(prerequisite: verify/install `wasm-pack` on `PATH`)* | `crates/wasm_bridge`, `packages/wasm-bridge`, `docs/openspec/specs/wasm_bridge/` |
| 15 | `map_renderer` | `wasm_bridge` | Pending | `docs/openspec/specs/map_renderer/` |
| 16 | `web_client` | `wasm_bridge`, `llm_orchestrator`, `map_renderer` | Pending *(first playable browser UI)* | `docs/openspec/specs/web_client/` |
| 17 | `europe_atlantic_scenario` | `scenario_schema` | Pending | `scenarios/europe_atlantic`, `docs/openspec/specs/europe_atlantic_scenario/` |

---

## Tracked Cross-Cut Notes & Standing Environment Rules

1. **Workspace `serde_json` Pin (`DEC-016`, `DEC-033`, `DEC-037`, `CODE-003`):** Root `Cargo.toml:13` pins `serde_json = "1.0.154"`. Upgrade to `>= 1.0.157` in a dedicated cross-cut dependency maintenance commit when ready.
2. **Cut 14 Prerequisite (`wasm-pack`):** Verify/install `wasm-pack` on `PATH` before `/sdd-egm-build wasm_bridge`.
3. **Cut 7 Human Playtest Checklist Pending:** Manual opt-in live cloud/local LLM playtests in `docs/openspec/specs/llm_orchestrator/design.md` §4.3.3 #2 remain pending human acceptance (no unapproved paid calls).
4. **User Session Directives & Windows Tooling:**
   - **Rust Build Parallelism Cap (`-j 8`):** Always set `CARGO_BUILD_JOBS=8` and pass `-j 8` on every `cargo` command (wrapped with VS BuildTools `vcvars64.bat` in sandboxed native calls).
   - **Clean Single Commands for `BypassSandbox: true`:** `git add`, `git commit`, `git push`, `C:\Users\ericw\.gemini\bin\agy usage --json`, `pnpm install`/`add`/`remove`/`update`, and Windows NTFS junction/symlink tests must each run as separate single clean literal commands.
   - **Repository Rules:** Always pass `RepoRulesFiles: ["AGENTS.md"]` + verbatim `DefaultRules` to SDD-EGM workers and auditors.
   - **Remote Push Policy:** Push verified commits to `origin/goal-mode`; keep pure-test Red baseline commits local until Green passes so `--amend` never rewrites pushed history.

---

## Exact Next Action

1. Commit & push Cut 8 (`economy_and_production`) Goldfish Review Iteration 3 remediation (`design.md`, `goldfish_review_report.md`, `review_triage_log.md`, `elephant-decisions.md`, `goal-progress.md`).
2. Execute `/sdd-egm-build economy_and_production`: Red (`Model: "Gemini Neon (XHigh)"`, `--test-dir crates/economy_and_production/tests`) -> True Red proof (`CARGO_BUILD_JOBS=8` / `-j 8` with `vcvars64.bat`) -> local Red commit -> Step 3 Test Rigor Audit (`Model: "Gemini Helium (XHigh)"`) -> Confirmation 1 & `.test_lock.json` snapshot -> Step 4 Green (`Model: "Gemini Neon (XHigh)"`, carrying all 8 Table 2 deferrals `REV-031`–`REV-033`, `REV-065`–`REV-067`, `REV-096`–`REV-097`) -> `Step 4a` native + `wasm32` tests & clippy + `xtask check` -> Confirmation 2 -> Step 5 Code Critic Swarm -> Step 6 Finalization (`VERIFIED`).
3. Continue sequentially through Cuts 9–17 and final end-to-end MVP verification.
