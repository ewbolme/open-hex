# Open-Hex Goal Progress

- **Status:** IN PROGRESS — Cut 9 (`campaign_and_events`) **COMPLETED & VERIFIED (`VERIFIED`)** (`9` of `17` cuts complete on `origin/goal-mode`). Ready to check post-reset Quota Guard (`2026-12-31T22:00:39Z` weekly refresh imminent -> restore strict 10% floor!) and sync with Machine 2 (`origin/cut-10-naval-and-air-ops` + `origin/peer-notes-m2`) before starting Cut 11 (`turn_engine`).
- **Timestamp:** 2026-12-31T15:58:00-06:00 (`2026-12-31T21:58:00Z`)
- **Branch:** `goal-mode`
- **Goal Starting Revision:** `34e307ae8fa875fc06806dafe28199ff6e4997ca`
- **Last Completed Cut:** Cut 9 `campaign_and_events` (`VERIFIED` + bounded peer-review revision `DEC-087`; `100/100` native + `2/2` `wasm32` bit-parity tests, `0` native/`wasm32` clippy/rustdoc warnings, `xtask check` PASS, Code Critic Iter 2 `APPROVED` `0/2/1` + 0-Blocker polish `b72f8c7`, `18/18` production/config files cleanly full-audited with `0` compactions)
- **Current Cut:** Awaiting Machine 2 `origin/cut-10-naval-and-air-ops` (`VERIFIED`) -> then **Cut 11 `turn_engine`** (depends on `sim_core`, `fog_of_war`, `ground_and_supply`, `economy_and_production`, `campaign_and_events`, `naval_and_air_ops`)
- **Current Phase:** Sync Gate (Machine 1 waiting on Machine 2's `VERIFIED` Cut 10 branch to merge, peer-review, and unblock Cut 11)
- **Active Workers:** None (zero running subagents)
- **Test Lock State:** UNLOCKED (`.test_lock.json` cleanly removed at Cut 9 Step 6 Finalization)
- **Cut 9 Checkpoint History:** `6b9a7ce` (Step 2 wiring/stubs) -> `ce66c76` (Step 2 original Red) -> `7191ba5` (Test Audit Iter 1) -> `a60fcdc` (Step 3.5 Red repair) -> `f1a2cfa` (Test Audit Iter 2 `APPROVED`) -> `f042ee0` (Step 4 impl + 4c practical verification) -> `cbee14c` (Code Critic Iter 1 `CHANGES_REQUESTED`) -> `5d18fc8` (Step 5.3 additive tests) -> `907798e` (Step 5 round 1 repair `CODE-001..CODE-017`) -> `bec84f6` (Code Critic Iter 2 `APPROVED`) -> `b72f8c7` (Step 5 round 2 0-Blocker polish `CODE-018..CODE-020`) -> upcoming Step 6 Finalization commit
- **Generated ABI Version:** `PROTOCOL_ABI_VERSION = 5fabccb3b5f90f8b41c02665e2a8e84efaf99bdd43df56b0d027500ee34bda5a` (151 files across 21 root DTOs in `packages/protocol-types/generated/` + `crates/tactical_executor/src/protocol_abi.rs`)
- **Decision Ledger:** `docs/openspec/elephant-decisions.md` (`DEC-001`–`DEC-087`; next ID **`DEC-088`**)

---

## Latest Quota Reading (`C:\Users\ericw\.gemini\bin\agy usage --json`)

- **Checked At:** `2026-12-31T15:55:20-06:00` (`2026-12-31T21:55:20Z`) — **WEEKLY RESET IN ~5 MIN (`22:00:39Z`); RESTORING STRICT 10% QUOTA GUARD POST-RESET**
  - `gemini-weekly`: **`2.54%` remaining** (`0.02538`), resets **`2026-12-31T22:00:39Z`** (`2026-12-31T16:00:39-06:00`)
  - `gemini-5h`: **`62.59%` remaining** (`0.62588`), resets `2027-01-01T00:45:28Z`
  - `3p-weekly`: `60.53%` remaining, resets `2027-01-06T00:21:23Z`
  - `3p-5h`: `64.81%` remaining, resets `2027-01-01T00:45:19Z`

---

## Reconciled Section 5 Dependency-Ordered Checklist (9 / 17 Completed)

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
| 9 | `campaign_and_events` | `sim_core`, `fog_of_war` | **Completed & Verified (`VERIFIED`)** | `crates/campaign_and_events` (`DEC-079`–`DEC-087`; `100/100` native + `2/2` `wasm32`, `0` clippy/rustdoc warnings, `xtask check` PASS, Code Critic Iter 2 `APPROVED` `0/2/1` + 0-Blocker polish `b72f8c7` + bounded peer-review pass `DEC-087`, `18/18` files clean full-audited) |
| 10 | `naval_and_air_ops` | `sim_core`, `fog_of_war`, `ground_and_supply` | **Assigned to Machine 2** (`origin/cut-10-naval-and-air-ops`) | Merge & peer-review (`m1-review-of-naval_and_air_ops.md`) once `VERIFIED` |
| 11 | `turn_engine` | `sim_core`, `fog_of_war`, `ground_and_supply`, `economy_and_production`, `campaign_and_events`, `naval_and_air_ops` | Pending **(Machine 1 — blocked on Cut 10 merge)** | `docs/openspec/specs/turn_engine/` *(unblocks Machine 2 Barrier A)* |
| 12 | `match_protocol` | `turn_engine` | Pending **(Machine 1)** | `docs/openspec/specs/match_protocol/` *(unblocks Machine 2 Barrier B)* |
| 13 | `standard_ai` | `turn_engine`, `tactical_executor` | **Assigned to Machine 2** (`origin/cut-13-standard-ai`) | Merge & peer-review (`m1-review-of-standard_ai.md`) once `VERIFIED` |
| 14 | `wasm_bridge` | `scenario_schema`, `turn_engine`, `match_protocol`, `tactical_executor`, `standard_ai` | **Assigned to Machine 2** (`origin/cut-14-wasm-bridge`) | `crates/wasm_bridge`, `packages/wasm-bridge` |
| 15 | `map_renderer` | `wasm_bridge` | **Assigned to Machine 2** (`origin/cut-15-map-renderer`) | `docs/openspec/specs/map_renderer/` *(computer-use browser check)* |
| 16 | `web_client` | `wasm_bridge`, `llm_orchestrator`, `map_renderer` | **Assigned to Machine 2** (`origin/cut-16-web-client`) | `docs/openspec/specs/web_client/` *(computer-use browser playtest)* |
| 17 | `europe_atlantic_scenario` | `scenario_schema` | **Assigned to Machine 2** (`origin/cut-17-europe-atlantic-scenario`) | Merge & peer-review (`m1-review-of-europe_atlantic_scenario.md`) once `VERIFIED` |

---

## Tracked Cross-Cut Notes & Standing Environment Rules

1. **Workspace `serde_json` Pin (`DEC-016`, `DEC-033`, `DEC-037`, `CODE-003`):** Root `Cargo.toml:13` pins `serde_json = "1.0.154"`. Upgrade to `>= 1.0.157` in a dedicated cross-cut dependency maintenance commit when ready.
2. **Cut 14 Prerequisite (`wasm-pack`):** Machine 2 installs/verifies `wasm-pack` on Linux before `/sdd-egm-build wasm_bridge`.
3. **SDD-EGM Plugin on `feat/build-v1.5-practical-verification` (`c4f4f6b`, plugin.json `1.4.1`):** Elephant authors & repairs production code directly and runs Step 4c Practical Verification; `sdd_egm_red_implementer` owns all locked tests.
4. **Cut 7 Human Playtest Checklist Pending:** Manual opt-in live cloud/local LLM playtests in `docs/openspec/specs/llm_orchestrator/design.md` §4.3.3 #2 remain pending human acceptance (no unapproved paid calls).
5. **User Session Directives & Windows Tooling:**
   - **Rust Build Parallelism Cap (`-j 8`):** Always set `CARGO_BUILD_JOBS=8` and pass `-j 8` on every `cargo` command (wrapped with VS BuildTools `vcvars64.bat` in sandboxed native calls).
   - **Clean Single Commands for `BypassSandbox: true`:** `git add`, `git commit`, `git push`, `git fetch`, `C:\Users\ericw\.gemini\bin\agy usage --json`, `pnpm install`/`add`/`remove`/`update`, and Windows NTFS junction/symlink tests must each run as separate single clean literal commands.
   - **Repository Rules:** Always pass `RepoRulesFiles: ["AGENTS.md"]` + verbatim `DefaultRules` to SDD-EGM workers and auditors.
   - **Strict Design Altitude (Cuts 11 & 12):** Keep `design.md` strictly to public interfaces, observable behavior, game rules, invariants, error codes, and verification plans — zero `pub(crate)` signatures, zero Rust cast/field expressions, zero internal indexing/search algorithms.

---

## Exact Next Action

1. Commit and push Cut 9's bounded peer-review revision pass (`DEC-087`, `m2-review-of-campaign_and_events.md` `## Owner Response`, `victory_points(&WorldState)`, rustdoc orchestration/routing notes) to `origin/goal-mode`.
2. Recheck Quota Guard (strict 10% floor across all pools) and fetch `origin` every 15 minutes (never tight-loop) to inspect Machine 2's cut branches (`origin/cut-10-naval-and-air-ops`, `origin/cut-17-europe-atlantic-scenario`, `origin/cut-13-standard-ai`, `origin/cut-14-*`..`cut-16-*`, `origin/peer-fix-m2-*`) and `origin/peer-notes-m2`.
3. As soon as Machine 2 completes ANY cut branch (`sdd_impl_status: VERIFIED`): verify it locally (`cargo test -j 8`, `wasm32`, `clippy`, `xtask check`), write `docs/openspec/peer-notes/m1-review-of-<cut>.md`, **add/push the peer note directly to Machine 2's cut branch (`origin/cut-*`)** AND merge the verified cut + peer note + `decisions-machine2-<cut>.md` into `origin/goal-mode`. Once Cut 10 (`naval_and_air_ops`) is merged, immediately start **Cut 11 (`turn_engine`)** (carrying `m2-review-of-campaign_and_events.md` Items 1–5) -> **Cut 12 (`match_protocol`)** with strict design altitude.
