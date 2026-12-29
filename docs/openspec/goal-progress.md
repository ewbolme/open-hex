# Open-Hex Goal Progress

- **Status:** ACTIVE — Cut 9 (`campaign_and_events`) Goldfish Design Review Iteration 2 remediated (`REV-039`–`REV-078`, `DEC-081`, `review_triage_log.md` 78 decisions, concordance lint `0`, workspace health `PASS`). Dispatching final Goldfish Design Review Iteration 3 (`InitialFindingIdSeed: 79`), then pausing per user request before `/sdd-egm-build campaign_and_events`.
- **Timestamp:** 2026-12-29T17:43:00-06:00 (`2026-12-29T23:43:00Z`)
- **Branch:** `goal-mode`
- **Goal Starting Revision:** `34e307ae8fa875fc06806dafe28199ff6e4997ca`
- **Last Completed Cut:** Cut 8 `economy_and_production` (`VERIFIED` @ `0bf3425`; `87/87` native + `2/2` `wasm32` tests, `0` clippy warnings native/`wasm32`, `xtask check` PASS, Code Critic Iter 2 `APPROVED` `0/0/1`, `15/15` files clean full-audited)
- **Current Cut:** Cut 9 `campaign_and_events` (starting revision `0bf3425`; depends on `sim_core`, `fog_of_war` — both `VERIFIED`)
- **Current Phase:** `/sdd-egm-review campaign_and_events` — Goldfish Design Review Iteration 3 (`InitialFindingIdSeed: 79`, pausing after Cut 9 design review per user request)
- **Active Workers:** None
- **Test Lock State:** UNLOCKED (no active test lock)
- **Last Local Commit:** Pending Cut 9 Iter 2 remediation commit (prior `24bc30b` synced to `origin/goal-mode`)
- **Generated ABI Version:** `PROTOCOL_ABI_VERSION = 5fabccb3b5f90f8b41c02665e2a8e84efaf99bdd43df56b0d027500ee34bda5a` (151 files across 21 root DTOs in `packages/protocol-types/generated/` + `crates/tactical_executor/src/protocol_abi.rs`)
- **Decision Ledger:** `docs/openspec/elephant-decisions.md` (`DEC-001`–`DEC-081`; next ID **`DEC-082`**)

---

## Latest Quota Guard Reading (`C:\Users\ericw\.gemini\bin\agy usage --json`)

- **Checked At:** `2026-12-29T17:42:58-06:00` (`2026-12-29T23:42:58Z`) — **OK (ALL POOLS > 10%)**
  - `gemini-5h`: **`34.46%` remaining** (`0.34459`), resets `2026-12-30T01:38:26Z`
  - `gemini-weekly`: **`15.26%` remaining** (`0.15260`), resets `2026-12-31T22:00:39Z`
  - `3p-weekly`: `100.0%` remaining
  - `3p-5h`: `100.0%` remaining

---

## Reconciled Section 5 Dependency-Ordered Checklist (8 / 17 Completed)

| # | Cut Slug | Depends On | Reconciled Status | Key Paths / Verification Notes |
| :-: | :--- | :--- | :--- | :--- |
| 1 | `scenario_schema` | None | **Completed & Verified (`VERIFIED`)** | `crates/scenario_schema`, `crates/xtask`, `packages/protocol-types` (`9612b6d`) |
| 2 | `sim_core` | `scenario_schema` | **Completed & Verified (`VERIFIED`)** | `crates/sim_core`, `crates/xtask`, `packages/protocol-types` (`8e2b4f1`) |
| 3 | `fog_of_war` | `sim_core` | **Completed & Verified (`VERIFIED`)** | `crates/fog_of_war`, `crates/xtask`, `packages/protocol-types` (`a835662`) |
| 4 | `ground_and_supply` | `sim_core`, `fog_of_war` | **Completed & Verified (`VERIFIED`)** | `crates/ground_and_supply` (`4d970a5`; `93/93` native + `4/4` `wasm32`) |
| 5 | `tactical_executor` | `sim_core`, `fog_of_war`, `ground_and_supply` | **Completed & Verified (`VERIFIED`)** | `crates/tactical_executor`, `crates/xtask`, `packages/protocol-types` (`0dc0896`) |
| 6 | `agent_prompts_and_memory` | `sim_core`, `fog_of_war`, `tactical_executor` | **Completed & Verified (`VERIFIED`)** | `packages/agent-prompts-and-memory` (`c87bc85`; `138/138` unit + `12/12` junction tests) |
| 7 | `llm_orchestrator` | `sim_core`, `fog_of_war`, `tactical_executor`, `agent_prompts_and_memory` | **Completed & Verified (`VERIFIED`)** *(first playable CLI land-only vertical slice)* | `packages/llm-orchestrator` (`e8896e6`; `185/185` unit + `46/46` Windows NTFS junction tests + live offline CLI probe PASS, Code Critic Iter 3 `APPROVED` `0/0/3`, native Gemini `DEC-057`) |
| 8 | `economy_and_production` | `sim_core`, `fog_of_war` | **Completed & Verified (`VERIFIED`)** | `crates/economy_and_production` (`DEC-070`–`DEC-078`; `87/87` native + `2/2` `wasm32`, `0` clippy warnings, Code Critic Iter 2 `APPROVED` `0/0/1`, `15/15` files clean full-audited) |
| 9 | `campaign_and_events` | `sim_core`, `fog_of_war` | **In Progress — `/sdd-egm-review` Iter 3** | `docs/openspec/specs/campaign_and_events/design.md` (`DEC-079`–`DEC-081`; Iters 1–2 `REV-001`–`REV-078` remediated, `review_triage_log.md` 78 decisions, lint `0`, health `PASS`) |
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

1. Commit & push Cut 9 (`campaign_and_events`) Iteration 2 remediation (`REV-039`–`REV-078`, `DEC-081`, `review_triage_log.md`, `goal-progress.md`).
2. Dispatch final Goldfish Design Review Iteration 3 (`InitialFindingIdSeed: 79`), remediate/finalize if needed, commit & push, and pause cleanly per user request before `/sdd-egm-build campaign_and_events`.
